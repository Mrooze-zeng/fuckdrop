use std::collections::HashMap;

use fd_core::{FdResult, RegisterWhitelist, TransportMode};
use fd_radio::{Channel, RadioBackend, RadioCapabilities, RadioFrame};

use crate::regs::{RTL8922AE_HW_ID, Rtw89RegMap};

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

/// 受白名单双重约束的 `rtw89` 用户态无线后端。
pub struct Rtw89RadioBackend<I: RegIo> {
    io: I,
    whitelist: RegisterWhitelist,
    regs: Rtw89RegMap,
    caps: RadioCapabilities,
    running: bool,
    current_channel: Channel,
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
        }
    }

    pub fn io(&self) -> &I {
        &self.io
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
}

impl<I: RegIo> RadioBackend for Rtw89RadioBackend<I> {
    fn id(&self) -> &str {
        "rtw89-8922ae"
    }

    fn capabilities(&self) -> &RadioCapabilities {
        &self.caps
    }

    fn start(&mut self) -> FdResult<()> {
        let _chip = self.checked_read32(self.regs.chip_info)?;
        self.checked_write32(self.regs.chip_ctrl, 0x0001)?;
        self.checked_write32(self.regs.dma_ctrl, 0x0001)?;
        self.running = true;
        Ok(())
    }

    fn stop(&mut self) -> FdResult<()> {
        // 先静默 DMA 再关闭控制位，降低遗留 Code 10 风险
        self.checked_write32(self.regs.dma_ctrl, 0x0000)?;
        self.checked_write32(self.regs.chip_ctrl, 0x0000)?;
        self.running = false;
        Ok(())
    }

    fn set_channel(&mut self, channel: Channel) -> FdResult<()> {
        self.current_channel = channel;
        Ok(())
    }

    fn send_frame(&mut self, _frame: &RadioFrame) -> FdResult<()> {
        // 真实 TX DMA ring 投递在实机挂载 fd_regproxy.dll 后启用
        Ok(())
    }

    fn recv_frame(&mut self) -> FdResult<Option<RadioFrame>> {
        Ok(None)
    }

    fn reset(&mut self) -> FdResult<()> {
        self.checked_write32(self.regs.dma_ctrl, 0x0000)?;
        self.checked_write32(self.regs.chip_ctrl, 0x0000)?;
        self.running = false;
        self.current_channel = Channel::Ch6;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_and_stop_enforce_whitelist_and_quiesce_dma_first() {
        let mut mock = MockRegIo::default();
        mock.seed(0, 0x0200, 0x8922_0001);
        let mut radio = Rtw89RadioBackend::new(mock, RegisterWhitelist::with_default_profiles());

        radio.start().unwrap();
        assert!(radio.running);
        radio.stop().unwrap();
        assert!(!radio.running);

        let writes = &radio.io().writes;
        assert_eq!(writes.len(), 4);
        // 停止顺序必须是先清 dma_ctrl (0x0010)，再清 chip_ctrl (0x0004)
        assert_eq!(writes[2], (0, 0x0010, 0x0000));
        assert_eq!(writes[3], (0, 0x0004, 0x0000));
    }
}
