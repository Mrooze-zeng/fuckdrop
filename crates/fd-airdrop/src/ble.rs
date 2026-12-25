use fd_core::{FdError, FdResult};

/// Apple Bluetooth SIG Company Identifier (`0x004C`).
pub const APPLE_COMPANY_ID: u16 = 0x004C;
/// Apple Continuity 协议中 AirDrop 广播类型 (`0x05`).
pub const AIRDROP_CONTINUITY_TYPE: u8 = 0x05;

/// AirDrop BLE 近场唤醒广播载荷（Manufacturer Specific Data 内层结构）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirDropBleAdv {
    pub version: u8,
    /// 4 个可选的身份短哈希（邮箱/手机号 SHA-256 前 2 字节，仅用于“仅联系人”模式）
    pub hash_1: [u8; 2],
    pub hash_2: [u8; 2],
    pub hash_3: [u8; 2],
    pub hash_4: [u8; 2],
}

impl Default for AirDropBleAdv {
    fn default() -> Self {
        Self::everyone()
    }
}

impl AirDropBleAdv {
    /// “所有人”可见模式（身份短哈希全零）。
    pub fn everyone() -> Self {
        Self {
            version: 0x01,
            hash_1: [0, 0],
            hash_2: [0, 0],
            hash_3: [0, 0],
            hash_4: [0, 0],
        }
    }

    /// 编码为 BLE Manufacturer Specific Data 字节流（含 2 字节 little-endian Company ID）。
    pub fn encode(&self) -> Vec<u8> {
        // 格式: CompanyID(2 LE) + Type(1) + Length(1=18) + ZeroPadding(8) + Version(1) + 4*Hash(8) + Tail(1)
        let mut out = Vec::with_capacity(22);
        out.extend_from_slice(&APPLE_COMPANY_ID.to_le_bytes());
        out.push(AIRDROP_CONTINUITY_TYPE);
        out.push(18);
        out.extend_from_slice(&[0u8; 8]);
        out.push(self.version);
        out.extend_from_slice(&self.hash_1);
        out.extend_from_slice(&self.hash_2);
        out.extend_from_slice(&self.hash_3);
        out.extend_from_slice(&self.hash_4);
        out.push(0x00);
        out
    }

    pub fn decode(bytes: &[u8]) -> FdResult<Self> {
        if bytes.len() < 22 {
            return Err(FdError::Protocol("AirDrop BLE 广播载荷过短".to_string()));
        }
        let company = u16::from_le_bytes([bytes[0], bytes[1]]);
        if company != APPLE_COMPANY_ID {
            return Err(FdError::Protocol("非 Apple Company ID".to_string()));
        }
        if bytes[2] != AIRDROP_CONTINUITY_TYPE {
            return Err(FdError::Protocol("非 AirDrop Continuity 类型".to_string()));
        }
        if bytes[3] != 18 {
            return Err(FdError::Protocol("非法的 AirDrop 广播载荷长度".to_string()));
        }
        let version = bytes[12];
        let mut hash_1 = [0u8; 2];
        let mut hash_2 = [0u8; 2];
        let mut hash_3 = [0u8; 2];
        let mut hash_4 = [0u8; 2];
        hash_1.copy_from_slice(&bytes[13..15]);
        hash_2.copy_from_slice(&bytes[15..17]);
        hash_3.copy_from_slice(&bytes[17..19]);
        hash_4.copy_from_slice(&bytes[19..21]);
        Ok(Self {
            version,
            hash_1,
            hash_2,
            hash_3,
            hash_4,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ble_adv_roundtrip() {
        let adv = AirDropBleAdv {
            version: 0x01,
            hash_1: [0x12, 0x34],
            hash_2: [0x56, 0x78],
            hash_3: [0x00, 0x00],
            hash_4: [0x00, 0x00],
        };
        let wire = adv.encode();
        assert_eq!(wire.len(), 22);
        assert_eq!(AirDropBleAdv::decode(&wire).unwrap(), adv);
    }

    #[test]
    fn rejects_wrong_company_id() {
        let mut wire = AirDropBleAdv::everyone().encode();
        wire[0] = 0xFF;
        assert!(AirDropBleAdv::decode(&wire).is_err());
    }
}
