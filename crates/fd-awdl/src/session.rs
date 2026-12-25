use fd_core::FdResult;
use fd_radio::{RadioBackend, RadioFrame};

use crate::election::{ElectionParams, ElectionState};
use crate::frame::{AwdlActionFrame, AwdlSubtype};
use crate::peer::{PeerEntry, PeerTable};
use crate::schedule::AwScheduler;
use crate::tlv::{AwdlTlv, TlvType};

/// AWDL 会话状态机：把无线后端、AW 信道调度、Action 帧编解码、
/// 选举收敛与对等节点表整合为可直接驱动真实或仿真后端的统一引擎。
pub struct AwdlSession<B: RadioBackend> {
    pub radio: B,
    pub scheduler: AwScheduler,
    pub peers: PeerTable,
    pub election: ElectionState,
    pub service_hint: String,
}

impl<B: RadioBackend> AwdlSession<B> {
    pub fn new(radio: B, self_addr: [u8; 6], self_metric: u32) -> Self {
        Self {
            radio,
            scheduler: AwScheduler::new(),
            peers: PeerTable::new(),
            election: ElectionState::new(self_addr, self_metric),
            service_hint: "_airdrop._tcp.local".to_string(),
        }
    }

    /// 在当前 AW 时隙广播一帧 PSF（携带选举参数、信道序列与服务响应提示）。
    pub fn broadcast_psf(&mut self, slot: usize, timestamp_us: u64) -> FdResult<RadioFrame> {
        let ch = self.scheduler.channel_for_slot(slot);
        self.radio.set_channel(ch)?;
        let action = AwdlActionFrame::new(
            AwdlSubtype::Psf,
            timestamp_us as u32,
            vec![
                self.election.current.to_tlv(),
                AwdlTlv::new(TlvType::ChannelSequence, vec![6, 44, 149]),
                AwdlTlv::new(TlvType::ServiceResponse, self.service_hint.as_bytes().to_vec()),
            ],
        );
        let frame = RadioFrame {
            channel: ch,
            rssi_dbm: -35,
            timestamp_us,
            payload: action.encode()?,
        };
        self.radio.send_frame(&frame)?;
        Ok(frame)
    }

    /// 轮询接收一帧 AWDL Action 帧，更新 `PeerTable` 与 `ElectionState`。
    pub fn poll_once(&mut self, now_ms: u64) -> FdResult<bool> {
        let Some(frame) = self.radio.recv_frame()? else {
            return Ok(false);
        };
        let action = AwdlActionFrame::decode(&frame.payload)?;
        let mut peer_election = None;
        let mut service_name = String::from("awdl-peer");

        for tlv in &action.tlvs {
            match tlv.tlv_type {
                TlvType::ElectionParams => {
                    if let Ok(ep) = ElectionParams::from_tlv(tlv) {
                        peer_election = Some(ep);
                    }
                }
                TlvType::ServiceResponse => {
                    if let Ok(s) = std::str::from_utf8(&tlv.value) {
                        service_name = s.to_string();
                    }
                }
                _ => {}
            }
        }

        if let Some(ep) = peer_election {
            self.election.observe(&ep);
            self.peers.upsert(PeerEntry {
                mac: ep.self_addr,
                name: service_name,
                last_seen_ms: now_ms,
                rssi_dbm: frame.rssi_dbm,
                preferred_channel: frame.channel,
            });
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fd_core::TransportMode;
    use fd_radio::MockRadioBackend;

    #[test]
    fn two_sessions_discover_and_converge_to_same_master() {
        let mac_a = [0x02, 0x00, 0x00, 0x00, 0x00, 0x01];
        let mac_b = [0x02, 0x00, 0x00, 0x00, 0x00, 0x02];

        let mut sess_a = AwdlSession::new(
            MockRadioBackend::new("mock-a", TransportMode::BuiltInOnDemandTakeover),
            mac_a,
            100,
        );
        let mut sess_b = AwdlSession::new(
            MockRadioBackend::new("mock-b", TransportMode::DedicatedUsbAwdl),
            mac_b,
            600,
        );
        sess_a.radio.start().unwrap();
        sess_b.radio.start().unwrap();

        let frame_from_a = sess_a.broadcast_psf(0, 0).unwrap();
        let frame_from_b = sess_b.broadcast_psf(0, 1000).unwrap();

        // 交叉投递
        sess_a.radio.push_rx_frame(frame_from_b);
        sess_b.radio.push_rx_frame(frame_from_a);

        assert!(sess_a.poll_once(100).unwrap());
        assert!(sess_b.poll_once(100).unwrap());

        assert_eq!(sess_a.peers.len(), 1);
        assert_eq!(sess_b.peers.len(), 1);
        assert!(!sess_a.election.is_master());
        assert!(sess_b.election.is_master());
        assert_eq!(sess_a.election.current.master_addr, mac_b);
        assert_eq!(sess_b.election.current.master_addr, mac_b);
    }
}
