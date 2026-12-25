/// Realtek RTL8922AE (10EC:8922, BE/Wi-Fi 7 世代) 控制面寄存器映射。
///
/// 以下核心偏移已直接从官方 `torvalds/linux` `drivers/net/wireless/realtek/rtw89/reg.h` 核对：
/// - `R_BE_HAXI_INIT_CFG1`              = `0xB000`
/// - `R_BE_HAXI_DMA_STOP1`              = `0xB010`
/// - `R_BE_HAXI_MST_WDT_TIMEOUT_SEL_V1` = `0xB02C`
/// - `R_BE_HAXI_IDCT_MSK`               = `0xB0B8`
/// - `R_BE_HAXI_IDCT`                   = `0xB0BC`
pub const RTL8922AE_HW_ID: &str = "PCI\\VEN_10EC&DEV_8922";

pub const R_BE_HAXI_INIT_CFG1: u32 = 0xB000;
pub const R_BE_HAXI_DMA_STOP1: u32 = 0xB010;
pub const R_BE_HAXI_MST_WDT_TIMEOUT_SEL_V1: u32 = 0xB02C;
pub const R_BE_HAXI_IDCT_MSK: u32 = 0xB0B8;
pub const R_BE_HAXI_IDCT: u32 = 0xB0BC;

#[derive(Debug, Clone, Copy)]
pub struct Rtw89RegMap {
    pub bar_index: u8,
    pub haxi_init_cfg1: u32,
    pub haxi_dma_stop1: u32,
    pub haxi_dma_busy1: u32,
    pub rxbd_rwptr_clr1_v1: u32,
    pub txbd_rwptr_clr1: u32,
    pub haxi_idct_msk: u32,
    pub haxi_idct: u32,
    pub chip_info: u32,
}

impl Default for Rtw89RegMap {
    fn default() -> Self {
        Self {
            bar_index: 0,
            haxi_init_cfg1: R_BE_HAXI_INIT_CFG1,
            haxi_dma_stop1: R_BE_HAXI_DMA_STOP1,
            // 待继续从 rtw89 源码补齐精确值（暂位于受控读取/HAXI 窗口内）
            haxi_dma_busy1: 0x0204,
            rxbd_rwptr_clr1_v1: 0xB014,
            txbd_rwptr_clr1: 0xB018,
            haxi_idct_msk: R_BE_HAXI_IDCT_MSK,
            haxi_idct: R_BE_HAXI_IDCT,
            chip_info: 0x0200,
        }
    }
}
