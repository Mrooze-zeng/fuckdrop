use fd_core::{FdError, FdResult};

/// 常见 AWDL TLV 类型标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlvType {
    SynchronizationParams,
    ElectionParams,
    ChannelSequence,
    ServiceResponse,
    Unknown(u8),
}

impl TlvType {
    pub fn to_wire(self) -> u8 {
        match self {
            Self::SynchronizationParams => 0x04,
            Self::ElectionParams => 0x05,
            Self::ChannelSequence => 0x06,
            Self::ServiceResponse => 0x02,
            Self::Unknown(v) => v,
        }
    }

    pub fn from_wire(v: u8) -> Self {
        match v {
            0x02 => Self::ServiceResponse,
            0x04 => Self::SynchronizationParams,
            0x05 => Self::ElectionParams,
            0x06 => Self::ChannelSequence,
            other => Self::Unknown(other),
        }
    }
}

/// AWDL TLV 记录：1 字节类型 + 2 字节大端长度 + 载荷。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwdlTlv {
    pub tlv_type: TlvType,
    pub value: Vec<u8>,
}

impl AwdlTlv {
    pub fn new(tlv_type: TlvType, value: Vec<u8>) -> Self {
        Self { tlv_type, value }
    }

    pub fn encode(&self) -> FdResult<Vec<u8>> {
        let len = u16::try_from(self.value.len())
            .map_err(|_| FdError::Protocol("TLV 载荷超过 u16 最大长度".to_string()))?;
        let mut out = Vec::with_capacity(3 + self.value.len());
        out.push(self.tlv_type.to_wire());
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&self.value);
        Ok(out)
    }

    pub fn decode_all(mut bytes: &[u8]) -> FdResult<Vec<Self>> {
        let mut out = Vec::new();
        while !bytes.is_empty() {
            if bytes.len() < 3 {
                return Err(FdError::Protocol("TLV 头部截断".to_string()));
            }
            let tlv_type = TlvType::from_wire(bytes[0]);
            let len = u16::from_be_bytes([bytes[1], bytes[2]]) as usize;
            bytes = &bytes[3..];
            if bytes.len() < len {
                return Err(FdError::Protocol("TLV 载荷截断".to_string()));
            }
            out.push(Self {
                tlv_type,
                value: bytes[..len].to_vec(),
            });
            bytes = &bytes[len..];
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tlv_roundtrip() {
        let a = AwdlTlv::new(TlvType::ChannelSequence, vec![6, 44, 149]);
        let b = AwdlTlv::new(TlvType::ServiceResponse, b"airdrop".to_vec());
        let mut buf = a.encode().unwrap();
        buf.extend_from_slice(&b.encode().unwrap());

        let decoded = AwdlTlv::decode_all(&buf).unwrap();
        assert_eq!(decoded, vec![a, b]);
    }
}
