use fd_core::{FdError, FdResult};

use crate::tlv::AwdlTlv;

/// Apple OUI（AWDL Vendor-Specific Action 帧标识）。
pub const APPLE_OUI: [u8; 3] = [0x00, 0x17, 0xF2];
/// AWDL Action 帧类别（Vendor Specific = 127 / 0x7F）。
pub const ACTION_CATEGORY_VENDOR_SPECIFIC: u8 = 0x7F;
/// AWDL OUI 子类型标识。
pub const AWDL_OUI_TYPE: u8 = 0x08;
/// 当前基础协议版本。
pub const AWDL_VERSION_1_0: u8 = 0x10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AwdlSubtype {
    /// Periodic Synchronization Frame
    Psf,
    /// Master Indication Frame
    Mif,
    Unknown(u8),
}

impl AwdlSubtype {
    pub fn to_wire(self) -> u8 {
        match self {
            Self::Psf => 0x00,
            Self::Mif => 0x03,
            Self::Unknown(v) => v,
        }
    }

    pub fn from_wire(v: u8) -> Self {
        match v {
            0x00 => Self::Psf,
            0x03 => Self::Mif,
            other => Self::Unknown(other),
        }
    }
}

/// AWDL Vendor-Specific Action 帧结构。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwdlActionFrame {
    pub subtype: AwdlSubtype,
    pub version: u8,
    pub phy_tx_time_us: u32,
    pub target_tx_time_us: u32,
    pub tlvs: Vec<AwdlTlv>,
}

impl AwdlActionFrame {
    pub fn new(subtype: AwdlSubtype, phy_tx_time_us: u32, tlvs: Vec<AwdlTlv>) -> Self {
        Self {
            subtype,
            version: AWDL_VERSION_1_0,
            phy_tx_time_us,
            target_tx_time_us: phy_tx_time_us,
            tlvs,
        }
    }

    pub fn encode(&self) -> FdResult<Vec<u8>> {
        let mut buf = Vec::with_capacity(64);
        // 简明 Action 头：Category(1) + OUI(3) + OUI_Type(1) + Version(1) + Subtype(1) + Reserved(1)
        // + PhyTxTime(4) + TargetTxTime(4) = 16 字节固定头
        buf.push(ACTION_CATEGORY_VENDOR_SPECIFIC);
        buf.extend_from_slice(&APPLE_OUI);
        buf.push(AWDL_OUI_TYPE);
        buf.push(self.version);
        buf.push(self.subtype.to_wire());
        buf.push(0x00);
        buf.extend_from_slice(&self.phy_tx_time_us.to_le_bytes());
        buf.extend_from_slice(&self.target_tx_time_us.to_le_bytes());

        for tlv in &self.tlvs {
            buf.extend_from_slice(&tlv.encode()?);
        }
        Ok(buf)
    }

    pub fn decode(bytes: &[u8]) -> FdResult<Self> {
        if bytes.len() < 16 {
            return Err(FdError::Protocol("AWDL Action 帧长度不足 16 字节".to_string()));
        }
        if bytes[0] != ACTION_CATEGORY_VENDOR_SPECIFIC {
            return Err(FdError::Protocol("非 Vendor-Specific Action 帧".to_string()));
        }
        if bytes[1..4] != APPLE_OUI {
            return Err(FdError::Protocol("非 Apple OUI 帧".to_string()));
        }
        if bytes[4] != AWDL_OUI_TYPE {
            return Err(FdError::Protocol("非 AWDL 子类型帧".to_string()));
        }
        let version = bytes[5];
        let subtype = AwdlSubtype::from_wire(bytes[6]);
        let phy_tx_time_us = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        let target_tx_time_us = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
        let tlvs = AwdlTlv::decode_all(&bytes[16..])?;
        Ok(Self {
            subtype,
            version,
            phy_tx_time_us,
            target_tx_time_us,
            tlvs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tlv::TlvType;

    #[test]
    fn action_frame_roundtrip() {
        let frame = AwdlActionFrame::new(
            AwdlSubtype::Psf,
            123_456,
            vec![
                AwdlTlv::new(TlvType::ChannelSequence, vec![6, 44, 149]),
                AwdlTlv::new(TlvType::ServiceResponse, b"_airdrop._tcp.local".to_vec()),
            ],
        );
        let wire = frame.encode().unwrap();
        let decoded = AwdlActionFrame::decode(&wire).unwrap();
        assert_eq!(decoded, frame);
    }

    #[test]
    fn rejects_non_apple_oui() {
        let mut wire = AwdlActionFrame::new(AwdlSubtype::Mif, 0, vec![])
            .encode()
            .unwrap();
        wire[1] = 0xAA;
        assert!(AwdlActionFrame::decode(&wire).is_err());
    }
}
