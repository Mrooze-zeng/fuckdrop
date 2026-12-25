use std::collections::VecDeque;

use fd_core::{FdError, FdResult, TransportMode};
use fd_radio::{Channel, RadioBackend, RadioCapabilities, RadioFrame};

/// 底层 USB Bulk/Control 传输抽象，便于接入 Windows `WinUSB` / `nusb` 与测试替身。
pub trait UsbTransport {
    fn open(&mut self) -> FdResult<()>;
    fn close(&mut self) -> FdResult<()>;
    fn set_channel_ctrl(&mut self, channel: Channel) -> FdResult<()>;
    fn bulk_tx(&mut self, data: &[u8]) -> FdResult<()>;
    fn bulk_rx(&mut self) -> FdResult<Option<Vec<u8>>>;
    fn reset_pipe(&mut self) -> FdResult<()>;
}

/// 内存仿真 USB 传输层。
#[derive(Debug, Default)]
pub struct MockUsbTransport {
    pub opened: bool,
    pub channel: Option<Channel>,
    pub tx_packets: Vec<Vec<u8>>,
    pub rx_queue: VecDeque<Vec<u8>>,
}

impl UsbTransport for MockUsbTransport {
    fn open(&mut self) -> FdResult<()> {
        self.opened = true;
        Ok(())
    }
    fn close(&mut self) -> FdResult<()> {
        self.opened = false;
        Ok(())
    }
    fn set_channel_ctrl(&mut self, channel: Channel) -> FdResult<()> {
        if !self.opened {
            return Err(FdError::Backend("USB 设备未打开".to_string()));
        }
        self.channel = Some(channel);
        Ok(())
    }
    fn bulk_tx(&mut self, data: &[u8]) -> FdResult<()> {
        if !self.opened {
            return Err(FdError::Backend("USB 设备未打开".to_string()));
        }
        self.tx_packets.push(data.to_vec());
        Ok(())
    }
    fn bulk_rx(&mut self) -> FdResult<Option<Vec<u8>>> {
        if !self.opened {
            return Ok(None);
        }
        Ok(self.rx_queue.pop_front())
    }
    fn reset_pipe(&mut self) -> FdResult<()> {
        self.rx_queue.clear();
        Ok(())
    }
}

/// 基于微软自带 `WinUSB` 签名的专用 USB 网卡后端。
///
/// 优势：无需关闭 Secure Boot、无需测试签名、完全不影响内置 Wi-Fi 与 VPN。
pub struct WinUsbRadioBackend<T: UsbTransport> {
    id: String,
    transport: T,
    caps: RadioCapabilities,
    current_channel: Channel,
    running: bool,
}

impl<T: UsbTransport> WinUsbRadioBackend<T> {
    pub fn new(id: impl Into<String>, transport: T) -> Self {
        Self {
            id: id.into(),
            transport,
            caps: RadioCapabilities {
                mode: TransportMode::DedicatedUsbAwdl,
                supports_raw_tx: true,
                supports_raw_rx: true,
                supports_concurrent_sta: true,
                supports_5ghz: true,
                requires_driver_takeover: false,
            },
            current_channel: Channel::Ch6,
            running: false,
        }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }
}

impl<T: UsbTransport> RadioBackend for WinUsbRadioBackend<T> {
    fn id(&self) -> &str {
        &self.id
    }

    fn capabilities(&self) -> &RadioCapabilities {
        &self.caps
    }

    fn start(&mut self) -> FdResult<()> {
        self.transport.open()?;
        self.transport.set_channel_ctrl(self.current_channel)?;
        self.running = true;
        Ok(())
    }

    fn stop(&mut self) -> FdResult<()> {
        self.transport.close()?;
        self.running = false;
        Ok(())
    }

    fn set_channel(&mut self, channel: Channel) -> FdResult<()> {
        self.transport.set_channel_ctrl(channel)?;
        self.current_channel = channel;
        Ok(())
    }

    fn send_frame(&mut self, frame: &RadioFrame) -> FdResult<()> {
        self.transport.bulk_tx(&frame.payload)
    }

    fn recv_frame(&mut self) -> FdResult<Option<RadioFrame>> {
        let Some(payload) = self.transport.bulk_rx()? else {
            return Ok(None);
        };
        Ok(Some(RadioFrame {
            channel: self.current_channel,
            rssi_dbm: -40,
            timestamp_us: 0,
            payload,
        }))
    }

    fn reset(&mut self) -> FdResult<()> {
        self.transport.reset_pipe()?;
        self.current_channel = Channel::Ch6;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winusb_backend_never_requires_builtin_takeover() {
        let mut backend = WinUsbRadioBackend::new("usb-t3u", MockUsbTransport::default());
        assert!(!backend.capabilities().requires_driver_takeover);
        assert!(backend.capabilities().supports_concurrent_sta);

        backend.start().unwrap();
        backend.set_channel(Channel::Ch149).unwrap();
        backend
            .send_frame(&RadioFrame {
                channel: Channel::Ch149,
                rssi_dbm: -38,
                timestamp_us: 100,
                payload: vec![0x7F, 0x00, 0x17, 0xF2],
            })
            .unwrap();
        assert_eq!(backend.transport().tx_packets.len(), 1);
        backend.stop().unwrap();
    }
}
