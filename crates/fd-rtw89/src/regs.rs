/// Realtek RTL8922AE (10EC:8922) 控制面寄存器语义抽象。
///
/// 注意：以下偏移在实机挂载 `fd_regproxy.dll` 前必须与 Linux `rtw89_8922ae`
/// 头文件逐项核对，并同步更新 `fd-core::policy` 与 `fd_regproxy_policy.h`。
pub const RTL8922AE_HW_ID: &str = "PCI\\VEN_10EC&DEV_8922";

#[derive(Debug, Clone, Copy)]
pub struct Rtw89RegMap {
    pub bar_index: u8,
    pub chip_ctrl: u32,
    pub dma_ctrl: u32,
    pub chip_info: u32,
}

impl Default for Rtw89RegMap {
    fn default() -> Self {
        Self {
            bar_index: 0,
            chip_ctrl: 0x0004,
            dma_ctrl: 0x0010,
            chip_info: 0x0200,
        }
    }
}
