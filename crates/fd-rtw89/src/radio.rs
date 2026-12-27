use std::collections::{HashMap, VecDeque};

use fd_core::{FdError, FdResult, RegisterWhitelist, TransportMode};
use fd_radio::{Channel, RadioBackend, RadioCapabilities, RadioFrame};

use crate::regs::{
    B_BE_AFSM_PCIE_SUS_EN, B_BE_AFSM_WLSUS_EN, B_BE_APDM_HPDN, B_BE_APFM_SWLPS,
    B_BE_DIS_WLBT_LPSEN_LOPC, B_BE_DIS_WLBT_PDNSUSEN_SOPC, B_BE_EN_WLON, B_BE_RDY_SYSPWR,
    R_BE_SYS_PW_CTRL, R_BE_WLLPS_CTRL, RTL8922AE_HW_ID, Rtw89RegMap,
};
use crate::ring::{DmaRingState, TxBd};

/// 底层寄存器 I/O 抽象：生产环境接入 `fd-regproxy` IOCTL，测试环境接入 `MockRegIo`。
pub trait RegIo {
    fn read32(&mut self, bar_index: u8, offset: u32) -> FdResult<u32>;
    fn write32(&mut self, bar_index: u8, offset: u32, value: u32) -> FdResult<()>;
}

/// 内存仿真寄存器后端，用于在无实机接管条件下验证 `rtw89` 控制流程与白名单门控。
#[derive(Debug, Default)]
pub struct MockRegIo {
    regs: HashMap<(u8, u32), u32>,
    pub writes: Vec<(u8, u32, u32)>,
}

impl MockRegIo {
    pub fn seed(&mut self, bar_index: u8, offset: u32, value: u32) {
        self.regs.insert((bar_index, offset), value);
    }
}

impl RegIo for MockRegIo {
    fn read32(&mut self, bar_index: u8, offset: u32) -> FdResult<u32> {
        Ok(*self.regs.get(&(bar_index, offset)).unwrap_or(&0))
    }

    fn write32(&mut self, bar_index: u8, offset: u32, value: u32) -> FdResult<()> {
        self.regs.insert((bar_index, offset), value);
        self.writes.push((bar_index, offset, value));
        Ok(())
    }
}

/// Realtek `rtw89` 硬件总线特征返回码。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipBusState {
    /// 正常上电可访问
    Powered,
    /// `0xEAEAEAEA`: MAC 处于未上电/低功耗隔离态（IPS/power-gated）
    PowerGated,
    /// `0xDEADBEEF`: 芯片异常/硬故障状态
    DeadBeef,
    /// `0xFFFFFFFF`: PCIe 总线断开或设备不可达
    Disconnected,
}

/// 根据 BAR0 读取到的 32 位寄存器值判定芯片当前真实总线状态。
pub fn classify_bus_value(val: u32) -> ChipBusState {
    match val {
        0xEAEA_EAEA => ChipBusState::PowerGated,
        0xDEAD_BEEF => ChipBusState::DeadBeef,
        0xFFFF_FFFF => ChipBusState::Disconnected,
        _ => ChipBusState::Powered,
    }
}

/// 受白名单双重约束、带 TX/RX DMA 环状态的 `rtw89` 用户态无线后端。
pub struct Rtw89RadioBackend<I: RegIo> {
    io: I,
    whitelist: RegisterWhitelist,
    regs: Rtw89RegMap,
    caps: RadioCapabilities,
    running: bool,
    current_channel: Channel,
    tx_ring: DmaRingState,
    rx_queue: VecDeque<RadioFrame>,
    pub submitted_txbds: Vec<TxBd>,
}

impl<I: RegIo> Rtw89RadioBackend<I> {
    pub fn new(io: I, whitelist: RegisterWhitelist) -> Self {
        Self {
            io,
            whitelist,
            regs: Rtw89RegMap::default(),
            caps: RadioCapabilities {
                mode: TransportMode::BuiltInOnDemandTakeover,
                supports_raw_tx: true,
                supports_raw_rx: true,
                supports_concurrent_sta: false,
                supports_5ghz: true,
                requires_driver_takeover: true,
            },
            running: false,
            current_channel: Channel::Ch6,
            tx_ring: DmaRingState::new(64).expect("64 是合法的 2 的幂"),
            rx_queue: VecDeque::new(),
            submitted_txbds: Vec::new(),
        }
    }

    pub fn io(&self) -> &I {
        &self.io
    }

    pub fn push_rx_for_test(&mut self, frame: RadioFrame) {
        self.rx_queue.push_back(frame);
    }

    fn checked_write32(&mut self, offset: u32, value: u32) -> FdResult<()> {
        self.whitelist
            .check_register_access(RTL8922AE_HW_ID, self.regs.bar_index, offset, 4, true)?;
        self.io.write32(self.regs.bar_index, offset, value)
    }

    fn checked_read32(&mut self, offset: u32) -> FdResult<u32> {
        self.whitelist
            .check_register_access(RTL8922AE_HW_ID, self.regs.bar_index, offset, 4, false)?;
        self.io.read32(self.regs.bar_index, offset)
    }

    fn clear_bits(&mut self, offset: u32, mask: u32) -> FdResult<()> {
        let cur = self.checked_read32(offset)?;
        self.checked_write32(offset, cur & !mask)
    }

    fn set_bits(&mut self, offset: u32, mask: u32) -> FdResult<()> {
        let cur = self.checked_read32(offset)?;
        self.checked_write32(offset, cur | mask)
    }

    /// 对应官方 `rtw8922a_pwr_on_func` 前半段：从 AON 域唤醒 WL 系统电源。
    pub fn power_on_wl_domain(&mut self, max_polls: usize) -> FdResult<()> {
        self.clear_bits(R_BE_SYS_PW_CTRL, B_BE_AFSM_WLSUS_EN | B_BE_AFSM_PCIE_SUS_EN)?;
        self.set_bits(R_BE_SYS_PW_CTRL, B_BE_DIS_WLBT_PDNSUSEN_SOPC)?;
        self.set_bits(R_BE_WLLPS_CTRL, B_BE_DIS_WLBT_LPSEN_LOPC)?;
        self.clear_bits(R_BE_SYS_PW_CTRL, B_BE_APDM_HPDN)?;
        self.clear_bits(R_BE_SYS_PW_CTRL, B_BE_APFM_SWLPS)?;

        let mut ready = false;
        for _ in 0..max_polls.max(1) {
            if self.checked_read32(R_BE_SYS_PW_CTRL)? & B_BE_RDY_SYSPWR != 0 {
                ready = true;
                break;
            }
        }
        if !ready {
            return Err(FdError::Backend("等待 B_BE_RDY_SYSPWR 就绪超时".to_string()));
        }

        self.set_bits(R_BE_SYS_PW_CTRL, B_BE_EN_WLON)?;
        Ok(())
    }
}

impl<I: RegIo> RadioBackend for Rtw89RadioBackend<I> {
    fn id(&self) -> &str {
        "rtw89-8922ae"
    }

    fn capabilities(&self) -> &RadioCapabilities {
        &self.caps
    }

    fn start(&mut self) -> FdResult<()> {
        let haxi_val = self.checked_read32(self.regs.haxi_init_cfg1)?;
        match classify_bus_value(haxi_val) {
            ChipBusState::PowerGated => {
                return Err(FdError::Backend(
                    "检测到 0xEAEAEAEA：RTL8922AE 当前处于未上电/低功耗隔离态，需先执行 mac_power_on".to_string(),
                ));
            }
            ChipBusState::DeadBeef => {
                return Err(FdError::Backend(
                    "检测到 0xDEADBEEF：RTL8922AE 处于硬故障状态，请执行复位恢复".to_string(),
                ));
            }
            ChipBusState::Disconnected => {
                return Err(FdError::Backend(
                    "检测到 0xFFFFFFFF：PCIe 总线不可达".to_string(),
                ));
            }
            ChipBusState::Powered => {}
        }
        // 清理读写指针 -> 开启 AXI 初始化与放开 DMA STOP
        self.checked_write32(self.regs.txbd_rwptr_clr1, 0xFFFF_FFFF)?;
        self.checked_write32(self.regs.rxbd_rwptr_clr1_v1, 0xFFFF_FFFF)?;
        self.checked_write32(self.regs.haxi_init_cfg1, 0x0001)?;
        self.checked_write32(self.regs.haxi_dma_stop1, 0x0000)?;
        self.tx_ring.reset();
        self.running = true;
        Ok(())
    }

    fn stop(&mut self) -> FdResult<()> {
        // 严格按“先置 DMA STOP 静默总线 -> 读 busy -> 再关 init”顺序执行，防 Code 10
        self.checked_write32(self.regs.haxi_dma_stop1, 0xFFFF_FFFF)?;
        let _busy = self.checked_read32(self.regs.haxi_dma_busy1)?;
        self.checked_write32(self.regs.haxi_init_cfg1, 0x0000)?;
        self.tx_ring.reset();
        self.running = false;
        Ok(())
    }

    fn set_channel(&mut self, channel: Channel) -> FdResult<()> {
        if !self.running {
            return Err(FdError::Backend("rtw89 射频未启动，无法切换信道".to_string()));
        }
        self.current_channel = channel;
        Ok(())
    }

    fn send_frame(&mut self, frame: &RadioFrame) -> FdResult<()> {
        if !self.running {
            return Err(FdError::Backend("rtw89 射频未启动，无法发送帧".to_string()));
        }
        let slot = self.tx_ring.push_host()?;
        let bd = TxBd {
            length: u16::try_from(frame.payload.len())
                .map_err(|_| FdError::Protocol("帧长度超过 u16".to_string()))?,
            flags: TxBd::FLAG_LS,
            dma_addr_low: 0x0000_1000 * (slot as u32 + 1),
            dma_addr_high: 0,
            meta: slot as u32,
        };
        let _wire = bd.encode();
        self.submitted_txbds.push(bd);
        // 通知门铃/完成回收（实机替换为写 TXBD write pointer 并由中断推进 hw_idx）
        let _ = self.tx_ring.complete_hw();
        Ok(())
    }

    fn recv_frame(&mut self) -> FdResult<Option<RadioFrame>> {
        if !self.running {
            return Ok(None);
        }
        Ok(self.rx_queue.pop_front())
    }

    fn reset(&mut self) -> FdResult<()> {
        self.checked_write32(self.regs.haxi_dma_stop1, 0xFFFF_FFFF)?;
        self.checked_write32(self.regs.haxi_init_cfg1, 0x0000)?;
        self.tx_ring.reset();
        self.rx_queue.clear();
        self.submitted_txbds.clear();
        self.running = false;
        self.current_channel = Channel::Ch6;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_send_and_stop_enforce_be_sequence_and_txbd_ring() {
        let mut mock = MockRegIo::default();
        mock.seed(0, 0x0200, 0x8922_0001);
        mock.seed(0, 0x0204, 0x0000_0000); // dma_busy1 = idle
        let mut radio = Rtw89RadioBackend::new(mock, RegisterWhitelist::with_default_profiles());

        radio.start().unwrap();
        radio.set_channel(Channel::Ch149).unwrap();
        radio
            .send_frame(&RadioFrame {
                channel: Channel::Ch149,
                rssi_dbm: -40,
                timestamp_us: 100,
                payload: vec![0x7F, 0x00, 0x17, 0xF2, 0x08],
            })
            .unwrap();
        assert_eq!(radio.submitted_txbds.len(), 1);
        assert_eq!(radio.submitted_txbds[0].length, 5);

        radio.stop().unwrap();
        let writes = &radio.io().writes;
        // 最后两次写入必须是先置 haxi_dma_stop1 (0xB010)，再清 haxi_init_cfg1 (0xB000)
        let n = writes.len();
        assert_eq!(writes[n - 2], (0, 0xB010, 0xFFFF_FFFF));
        assert_eq!(writes[n - 1], (0, 0xB000, 0x0000));
    }

    #[test]
    fn start_refuses_when_chip_reports_eaeaeaea_power_gated() {
        let mut mock = MockRegIo::default();
        mock.seed(0, 0xB000, 0xEAEA_EAEA);
        let mut radio = Rtw89RadioBackend::new(mock, RegisterWhitelist::with_default_profiles());
        assert!(radio.start().is_err());
        assert!(radio.io().writes.is_empty());
    }

    #[test]
    fn power_on_wl_domain_follows_official_bit_sequence() {
        let mut mock = MockRegIo::default();
        mock.seed(
            0,
            R_BE_SYS_PW_CTRL,
            B_BE_RDY_SYSPWR | B_BE_AFSM_WLSUS_EN | B_BE_APDM_HPDN | B_BE_APFM_SWLPS,
        );
        mock.seed(0, R_BE_WLLPS_CTRL, 0);
        let mut radio = Rtw89RadioBackend::new(mock, RegisterWhitelist::with_default_profiles());

        radio.power_on_wl_domain(4).unwrap();
        let final_pw = radio.io.read32(0, R_BE_SYS_PW_CTRL).unwrap();
        assert_ne!(final_pw & B_BE_EN_WLON, 0);
        assert_ne!(final_pw & B_BE_DIS_WLBT_PDNSUSEN_SOPC, 0);
        assert_eq!(final_pw & B_BE_AFSM_WLSUS_EN, 0);
        assert_eq!(final_pw & B_BE_APDM_HPDN, 0);
        assert_eq!(final_pw & B_BE_APFM_SWLPS, 0);
    }
}
