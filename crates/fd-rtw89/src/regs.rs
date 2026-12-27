/// Realtek RTL8922AE (10EC:8922, BE/Wi-Fi 7 世代) 控制面寄存器映射。
///
/// 以下偏移均已从官方 `torvalds/linux` / `morrownr/rtw89` `reg.h` 核对：
/// - `R_BE_SYS_ISO_CTRL`                = `0x0000`
/// - `R_BE_SYS_CLK_CTRL`                = `0x0008`
/// - `R_BE_RSV_CTRL`                    = `0x001C`
/// - `R_BE_PLATFORM_ENABLE`             = `0x0088`
/// - `R_BE_PMC_DBG_CTRL2`               = `0x00CC`
/// - `R_BE_SYS_CFG5`                    = `0x0170`
/// - `R_BE_WCPU_FW_CTRL`                = `0x01E0`
/// - `R_BE_HAXI_INIT_CFG1`              = `0xB000`
/// - `R_BE_HAXI_DMA_STOP1`              = `0xB010`
/// - `R_BE_HAXI_MST_WDT_TIMEOUT_SEL_V1` = `0xB02C`
/// - `R_BE_HAXI_IDCT_MSK`               = `0xB0B8`
/// - `R_BE_HAXI_IDCT`                   = `0xB0BC`
pub const RTL8922AE_HW_ID: &str = "PCI\\VEN_10EC&DEV_8922";

pub const R_BE_SYS_ISO_CTRL: u32 = 0x0000;
pub const R_BE_SYS_PW_CTRL: u32 = 0x0004;
pub const R_BE_SYS_CLK_CTRL: u32 = 0x0008;
pub const R_BE_RSV_CTRL: u32 = 0x001C;
pub const R_BE_PLATFORM_ENABLE: u32 = 0x0088;
pub const R_BE_WLLPS_CTRL: u32 = 0x0090;
pub const R_BE_PMC_DBG_CTRL2: u32 = 0x00CC;
pub const R_BE_SYS_CFG5: u32 = 0x0170;
pub const R_BE_WCPU_FW_CTRL: u32 = 0x01E0;
pub const R_BE_HAXI_INIT_CFG1: u32 = 0xB000;
pub const R_BE_HAXI_DMA_STOP1: u32 = 0xB010;
pub const R_BE_HAXI_MST_WDT_TIMEOUT_SEL_V1: u32 = 0xB02C;
pub const R_BE_HAXI_IDCT_MSK: u32 = 0xB0B8;
pub const R_BE_HAXI_IDCT: u32 = 0xB0BC;

// R_BE_SYS_PW_CTRL (0x0004) 官方位定义
pub const B_BE_DIS_WLBT_PDNSUSEN_SOPC: u32 = 1 << 18;
pub const B_BE_RDY_SYSPWR: u32 = 1 << 17;
pub const B_BE_EN_WLON: u32 = 1 << 16;
pub const B_BE_APDM_HPDN: u32 = 1 << 15;
pub const B_BE_AFSM_PCIE_SUS_EN: u32 = 1 << 12;
pub const B_BE_AFSM_WLSUS_EN: u32 = 1 << 11;
pub const B_BE_APFM_SWLPS: u32 = 1 << 10;

// R_BE_WLLPS_CTRL (0x0090) 官方位定义
pub const B_BE_DIS_WLBT_LPSEN_LOPC: u32 = 1 << 1;

#[derive(Debug, Clone, Copy)]
pub struct Rtw89RegMap {
    pub bar_index: u8,
    pub sys_iso_ctrl: u32,
    pub sys_clk_ctrl: u32,
    pub rsv_ctrl: u32,
    pub platform_enable: u32,
    pub wcpu_fw_ctrl: u32,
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
            sys_iso_ctrl: R_BE_SYS_ISO_CTRL,
            sys_clk_ctrl: R_BE_SYS_CLK_CTRL,
            rsv_ctrl: R_BE_RSV_CTRL,
            platform_enable: R_BE_PLATFORM_ENABLE,
            wcpu_fw_ctrl: R_BE_WCPU_FW_CTRL,
            haxi_init_cfg1: R_BE_HAXI_INIT_CFG1,
            haxi_dma_stop1: R_BE_HAXI_DMA_STOP1,
            haxi_dma_busy1: 0x0204,
            rxbd_rwptr_clr1_v1: 0xB014,
            txbd_rwptr_clr1: 0xB018,
            haxi_idct_msk: R_BE_HAXI_IDCT_MSK,
            haxi_idct: R_BE_HAXI_IDCT,
            chip_info: 0x0200,
        }
    }
}
