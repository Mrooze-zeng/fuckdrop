use fd_core::{FdError, FdResult};

/// 简化版 PCIe TXBD（Transmit Buffer Descriptor，16 字节 4 字节对齐布局）。
/// 实机启用前需与 Linux `rtw89/pci.h` 的 `struct rtw89_pci_tx_bd_32` 字段逐位复核。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TxBd {
    pub length: u16,
    pub flags: u16,
    pub dma_addr_low: u32,
    pub dma_addr_high: u32,
    pub meta: u32,
}

impl TxBd {
    pub const WIRE_SIZE: usize = 16;
    pub const FLAG_LS: u16 = 0x8000; // Last Segment

    pub fn encode(&self) -> [u8; Self::WIRE_SIZE] {
        let mut out = [0u8; Self::WIRE_SIZE];
        out[0..2].copy_from_slice(&self.length.to_le_bytes());
        out[2..4].copy_from_slice(&self.flags.to_le_bytes());
        out[4..8].copy_from_slice(&self.dma_addr_low.to_le_bytes());
        out[8..12].copy_from_slice(&self.dma_addr_high.to_le_bytes());
        out[12..16].copy_from_slice(&self.meta.to_le_bytes());
        out
    }

    pub fn decode(buf: &[u8]) -> FdResult<Self> {
        if buf.len() != Self::WIRE_SIZE {
            return Err(FdError::Protocol("TXBD 描述符长度必须为 16 字节".to_string()));
        }
        Ok(Self {
            length: u16::from_le_bytes(buf[0..2].try_into().unwrap()),
            flags: u16::from_le_bytes(buf[2..4].try_into().unwrap()),
            dma_addr_low: u32::from_le_bytes(buf[4..8].try_into().unwrap()),
            dma_addr_high: u32::from_le_bytes(buf[8..12].try_into().unwrap()),
            meta: u32::from_le_bytes(buf[12..16].try_into().unwrap()),
        })
    }
}

/// 固定容量无锁风格环形队列索引管理器（跟踪 host_idx / hw_idx）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmaRingState {
    pub capacity: u16,
    pub host_idx: u16,
    pub hw_idx: u16,
}

impl DmaRingState {
    pub fn new(capacity: u16) -> FdResult<Self> {
        if capacity < 2 || !capacity.is_power_of_two() {
            return Err(FdError::Protocol(
                "DMA 环容量必须 >= 2 且为 2 的幂".to_string(),
            ));
        }
        Ok(Self {
            capacity,
            host_idx: 0,
            hw_idx: 0,
        })
    }

    pub fn available(&self) -> u16 {
        let used = self.host_idx.wrapping_sub(self.hw_idx) & (self.capacity - 1);
        self.capacity - 1 - used
    }

    pub fn is_empty(&self) -> bool {
        self.host_idx == self.hw_idx
    }

    pub fn push_host(&mut self) -> FdResult<u16> {
        if self.available() == 0 {
            return Err(FdError::Backend("DMA TX/RX 环已满".to_string()));
        }
        let slot = self.host_idx;
        self.host_idx = (self.host_idx + 1) & (self.capacity - 1);
        Ok(slot)
    }

    pub fn complete_hw(&mut self) -> FdResult<u16> {
        if self.is_empty() {
            return Err(FdError::Backend("DMA 环无待完成描述符".to_string()));
        }
        let slot = self.hw_idx;
        self.hw_idx = (self.hw_idx + 1) & (self.capacity - 1);
        Ok(slot)
    }

    pub fn reset(&mut self) {
        self.host_idx = 0;
        self.hw_idx = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn txbd_roundtrip_and_ring_wraparound() {
        let bd = TxBd {
            length: 256,
            flags: TxBd::FLAG_LS,
            dma_addr_low: 0x1000_2000,
            dma_addr_high: 0x0000_0001,
            meta: 0x42,
        };
        assert_eq!(TxBd::decode(&bd.encode()).unwrap(), bd);

        let mut ring = DmaRingState::new(4).unwrap();
        assert_eq!(ring.available(), 3);
        assert_eq!(ring.push_host().unwrap(), 0);
        assert_eq!(ring.push_host().unwrap(), 1);
        assert_eq!(ring.push_host().unwrap(), 2);
        assert!(ring.push_host().is_err()); // 环满保护
        assert_eq!(ring.complete_hw().unwrap(), 0);
        assert_eq!(ring.push_host().unwrap(), 3); // 正确回绕
        ring.reset();
        assert!(ring.is_empty());
    }
}
