use fd_core::{FdResult, TransportMode};

/// 常用 AWDL / Wi-Fi 信道定义。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// 2.4GHz Ch 6 (2437 MHz)
    Ch6,
    /// 5GHz Ch 44 (5220 MHz)
    Ch44,
    /// 5GHz Ch 149 (5745 MHz)
    Ch149,
    Custom {
        number: u8,
        freq_mhz: u16,
    },
}

impl Channel {
    pub fn number(&self) -> u8 {
        match self {
            Self::Ch6 => 6,
            Self::Ch44 => 44,
            Self::Ch149 => 149,
            Self::Custom { number, .. } => *number,
        }
    }

    pub fn freq_mhz(&self) -> u16 {
        match self {
            Self::Ch6 => 2437,
            Self::Ch44 => 5220,
            Self::Ch149 => 5745,
            Self::Custom { freq_mhz, .. } => *freq_mhz,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadioCapabilities {
    pub mode: TransportMode,
    pub supports_raw_tx: bool,
    pub supports_raw_rx: bool,
    pub supports_concurrent_sta: bool,
    pub supports_5ghz: bool,
    pub requires_driver_takeover: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadioFrame {
    pub channel: Channel,
    pub rssi_dbm: i8,
    pub timestamp_us: u64,
    pub payload: Vec<u8>,
}

/// 统一无线后端抽象。
///
/// 将 Intel/MTK/Realtek 用户态驱动、专用 USB WinUSB 后端、ESP32 协处理器
/// 以及未来的 Wi-Fi Aware (NAN) 后端彻底与上层协议栈解耦。
pub trait RadioBackend {
    fn id(&self) -> &str;
    fn capabilities(&self) -> &RadioCapabilities;
    fn start(&mut self) -> FdResult<()>;
    fn stop(&mut self) -> FdResult<()>;
    fn set_channel(&mut self, channel: Channel) -> FdResult<()>;
    fn send_frame(&mut self, frame: &RadioFrame) -> FdResult<()>;
    fn recv_frame(&mut self) -> FdResult<Option<RadioFrame>>;
    /// 执行硬件级干净复位，配合看门狗防止 Code 10。
    fn reset(&mut self) -> FdResult<()>;
}
