use std::collections::VecDeque;

use fd_core::{FdError, FdResult, TransportMode};

use crate::backend::{Channel, RadioBackend, RadioCapabilities, RadioFrame};

/// 内存仿真无线后端，用于在没有物理 USB/AWDL 网卡的环境下做完整端到端单测与协议仿真。
#[derive(Debug)]
pub struct MockRadioBackend {
    id: String,
    caps: RadioCapabilities,
    running: bool,
    current_channel: Channel,
    tx_log: Vec<RadioFrame>,
    rx_queue: VecDeque<RadioFrame>,
}

impl MockRadioBackend {
    pub fn new(id: impl Into<String>, mode: TransportMode) -> Self {
        Self {
            id: id.into(),
            caps: RadioCapabilities {
                mode,
                supports_raw_tx: true,
                supports_raw_rx: true,
                supports_concurrent_sta: !mode.disrupts_primary_wifi(),
                supports_5ghz: true,
                requires_driver_takeover: mode.disrupts_primary_wifi(),
            },
            running: false,
            current_channel: Channel::Ch6,
            tx_log: Vec::new(),
            rx_queue: VecDeque::new(),
        }
    }

    pub fn push_rx_frame(&mut self, frame: RadioFrame) {
        self.rx_queue.push_back(frame);
    }

    pub fn tx_log(&self) -> &[RadioFrame] {
        &self.tx_log
    }

    pub fn current_channel(&self) -> Channel {
        self.current_channel
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

impl RadioBackend for MockRadioBackend {
    fn id(&self) -> &str {
        &self.id
    }

    fn capabilities(&self) -> &RadioCapabilities {
        &self.caps
    }

    fn start(&mut self) -> FdResult<()> {
        self.running = true;
        Ok(())
    }

    fn stop(&mut self) -> FdResult<()> {
        self.running = false;
        Ok(())
    }

    fn set_channel(&mut self, channel: Channel) -> FdResult<()> {
        if !self.running {
            return Err(FdError::Backend("射频未启动，无法切换信道".to_string()));
        }
        self.current_channel = channel;
        Ok(())
    }

    fn send_frame(&mut self, frame: &RadioFrame) -> FdResult<()> {
        if !self.running {
            return Err(FdError::Backend("射频未启动，无法发送帧".to_string()));
        }
        self.tx_log.push(frame.clone());
        Ok(())
    }

    fn recv_frame(&mut self) -> FdResult<Option<RadioFrame>> {
        if !self.running {
            return Ok(None);
        }
        Ok(self.rx_queue.pop_front())
    }

    fn reset(&mut self) -> FdResult<()> {
        self.running = false;
        self.current_channel = Channel::Ch6;
        self.rx_queue.clear();
        Ok(())
    }
}
