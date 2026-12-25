/// Realtek RTL8922AE (10EC:8922, BE/Wi-Fi 7 世代) 控制面寄存器语义抽象。
///
/// 对应 Linux `rtw89/rtw8922ae.c` 的 PCIe 控制面字段命名：
/// `R_BE_HAXI_INIT_CFG1`、`R_BE_HAXI_DMA_STOP1`、`R_BE_HAXI_DMA_BUSY1`、
/// `R_BE_RXBD_RWPTR_CLR1_V1`、`R_BE_TXBD_RWPTR_CLR1`、`R_BE_PCIE_HRPWM`、`R_BE_PCIE_CRPWM`。
///
/// 重要：以下偏移为受控开发占位值；实机挂载 `fd_regproxy.dll` 之前，
/// 必须对照 Linux `rtw89/reg.h` 逐项填入真实十六进制偏移并同步更新
/// `crates/fd-core/src/policy.rs` 与 `driver/fd-regproxy/fd_regproxy_policy.h`。
pub const RTL8922AE_HW_ID: &str = "PCI\\VEN_10EC&DEV_8922";

#[derive(Debug, Clone, Copy)]
pub struct Rtw89RegMap {
    pub bar_index: u8,
    pub haxi_init_cfg1: u32,
    pub haxi_dma_stop1: u32,
    pub haxi_dma_busy1: u32,
    pub rxbd_rwptr_clr1_v1: u32,
    pub txbd_rwptr_clr1: u32,
    pub pcie_hrpwm: u32,
    pub pcie_crpwm: u32,
    pub chip_info: u32,
}

impl Default for Rtw89RegMap {
    fn default() -> Self {
        Self {
            bar_index: 0,
            haxi_init_cfg1: 0x0004,
            haxi_dma_stop1: 0x0010,
            haxi_dma_busy1: 0x0204,
            rxbd_rwptr_clr1_v1: 0x0014,
            txbd_rwptr_clr1: 0x0018,
            pcie_hrpwm: 0x001C,
            pcie_crpwm: 0x0208,
            chip_info: 0x0200,
        }
    }
}
