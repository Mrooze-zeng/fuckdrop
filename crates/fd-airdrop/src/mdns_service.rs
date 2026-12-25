use crate::https::AIRDROP_DEFAULT_PORT;

pub const AIRDROP_SERVICE_TYPE: &str = "_airdrop._tcp.local";

/// `_airdrop._tcp.local` mDNS TXT 服务记录结构。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirDropServiceRecord {
    pub instance_id: String,
    pub port: u16,
    /// AirDrop 能力位掩码（flags）
    pub flags: u32,
}

impl AirDropServiceRecord {
    pub fn default_receiver(instance_id: impl Into<String>) -> Self {
        Self {
            instance_id: instance_id.into(),
            port: AIRDROP_DEFAULT_PORT,
            // 常用兼容位：支持 Discover / Ask / Upload
            flags: 0x03FB,
        }
    }

    pub fn txt_entries(&self) -> Vec<String> {
        vec![format!("flags={}", self.flags)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_expected_airdrop_txt_record() {
        let rec = AirDropServiceRecord::default_receiver("0123456789ab");
        assert_eq!(rec.port, 8771);
        assert_eq!(rec.txt_entries(), vec!["flags=1019".to_string()]);
    }
}
