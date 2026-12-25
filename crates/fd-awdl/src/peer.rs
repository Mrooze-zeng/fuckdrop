use std::collections::HashMap;

use fd_radio::Channel;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerEntry {
    pub mac: [u8; 6],
    pub name: String,
    pub last_seen_ms: u64,
    pub rssi_dbm: i8,
    pub preferred_channel: Channel,
}

#[derive(Debug, Default)]
pub struct PeerTable {
    peers: HashMap<[u8; 6], PeerEntry>,
}

impl PeerTable {
    pub fn new() -> Self {
        Self {
            peers: HashMap::new(),
        }
    }

    pub fn upsert(&mut self, entry: PeerEntry) {
        self.peers.insert(entry.mac, entry);
    }

    pub fn get(&self, mac: &[u8; 6]) -> Option<&PeerEntry> {
        self.peers.get(mac)
    }

    pub fn prune_older_than(&mut self, now_ms: u64, ttl_ms: u64) -> usize {
        let before = self.peers.len();
        self.peers
            .retain(|_, p| now_ms.saturating_sub(p.last_seen_ms) <= ttl_ms);
        before - self.peers.len()
    }

    pub fn len(&self) -> usize {
        self.peers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.peers.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upserts_and_prunes_stale_peers() {
        let mut table = PeerTable::new();
        table.upsert(PeerEntry {
            mac: [0x02, 0x11, 0x22, 0x33, 0x44, 0x55],
            name: "iPhone".to_string(),
            last_seen_ms: 1_000,
            rssi_dbm: -45,
            preferred_channel: Channel::Ch149,
        });
        assert_eq!(table.len(), 1);
        assert_eq!(table.prune_older_than(5_000, 10_000), 0);
        assert_eq!(table.prune_older_than(20_000, 10_000), 1);
        assert!(table.is_empty());
    }
}
