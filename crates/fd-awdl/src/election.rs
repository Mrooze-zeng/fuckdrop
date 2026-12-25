use fd_core::{FdError, FdResult};

use crate::tlv::{AwdlTlv, TlvType};

/// AWDL Master 选举参数。
///
/// 节点按 `(metric, mac)` 降序选举（metric 越大越优先，相同时 MAC 字典序大者胜出）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElectionParams {
    pub master_metric: u32,
    pub self_metric: u32,
    pub master_addr: [u8; 6],
    pub self_addr: [u8; 6],
    pub hop_count: u8,
}

impl ElectionParams {
    pub fn self_master(self_addr: [u8; 6], self_metric: u32) -> Self {
        Self {
            master_metric: self_metric,
            self_metric,
            master_addr: self_addr,
            self_addr,
            hop_count: 0,
        }
    }

    pub fn to_tlv(&self) -> AwdlTlv {
        let mut v = Vec::with_capacity(21);
        v.extend_from_slice(&self.master_metric.to_be_bytes());
        v.extend_from_slice(&self.self_metric.to_be_bytes());
        v.extend_from_slice(&self.master_addr);
        v.extend_from_slice(&self.self_addr);
        v.push(self.hop_count);
        AwdlTlv::new(TlvType::ElectionParams, v)
    }

    pub fn from_tlv(tlv: &AwdlTlv) -> FdResult<Self> {
        if tlv.tlv_type != TlvType::ElectionParams || tlv.value.len() != 21 {
            return Err(FdError::Protocol("非法的 ElectionParams TLV".to_string()));
        }
        let v = &tlv.value;
        let master_metric = u32::from_be_bytes(v[0..4].try_into().unwrap());
        let self_metric = u32::from_be_bytes(v[4..8].try_into().unwrap());
        let mut master_addr = [0u8; 6];
        master_addr.copy_from_slice(&v[8..14]);
        let mut self_addr = [0u8; 6];
        self_addr.copy_from_slice(&v[14..20]);
        let hop_count = v[20];
        Ok(Self {
            master_metric,
            self_metric,
            master_addr,
            self_addr,
            hop_count,
        })
    }
}

/// 节点选举状态机：接收对端 `ElectionParams` 后自动收敛到同一 Master。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElectionState {
    pub current: ElectionParams,
}

impl ElectionState {
    pub fn new(self_addr: [u8; 6], self_metric: u32) -> Self {
        Self {
            current: ElectionParams::self_master(self_addr, self_metric),
        }
    }

    /// 吸收对端选举参数；若对方 Master 更优则返回 `true` 并切换跟随。
    pub fn observe(&mut self, peer: &ElectionParams) -> bool {
        let peer_rank = (peer.master_metric, peer.master_addr);
        let my_rank = (self.current.master_metric, self.current.master_addr);
        if peer_rank > my_rank {
            self.current.master_metric = peer.master_metric;
            self.current.master_addr = peer.master_addr;
            self.current.hop_count = peer.hop_count.saturating_add(1);
            true
        } else {
            false
        }
    }

    pub fn is_master(&self) -> bool {
        self.current.master_addr == self.current.self_addr
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn election_tlv_roundtrip_and_convergence() {
        let p = ElectionParams::self_master([0x02, 0, 0, 0, 0, 0x02], 500);
        let tlv = p.to_tlv();
        assert_eq!(ElectionParams::from_tlv(&tlv).unwrap(), p);

        let mut node_a = ElectionState::new([0x02, 0, 0, 0, 0, 0x01], 100);
        let mut node_b = ElectionState::new([0x02, 0, 0, 0, 0, 0x02], 500);

        assert!(node_a.observe(&node_b.current));
        assert!(!node_b.observe(&node_a.current));
        assert!(!node_a.is_master());
        assert!(node_b.is_master());
        assert_eq!(node_a.current.master_addr, node_b.current.master_addr);
        assert_eq!(node_a.current.hop_count, 1);
    }
}
