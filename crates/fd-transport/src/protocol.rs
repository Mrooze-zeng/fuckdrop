use fd_core::{FdError, FdResult};

pub const MAGIC_OFFER: &[u8; 4] = b"FDO2";
pub const MAGIC_RESUME: &[u8; 4] = b"FDR2";
pub const MAGIC_ACK: &[u8; 4] = b"FDA2";
pub const DEFAULT_CHUNK_SIZE: usize = 64 * 1024;

/// 传输邀约头（包含文件名、总大小、整文件 SHA-256 摘要、建议分块大小）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferOffer {
    pub file_name: String,
    pub total_bytes: u64,
    pub sha256: [u8; 32],
    pub chunk_size: u32,
}

impl TransferOffer {
    pub fn new(file_name: impl Into<String>, total_bytes: u64, sha256: [u8; 32]) -> Self {
        Self {
            file_name: file_name.into(),
            total_bytes,
            sha256,
            chunk_size: DEFAULT_CHUNK_SIZE as u32,
        }
    }

    pub fn encode(&self) -> FdResult<Vec<u8>> {
        let name_bytes = self.file_name.as_bytes();
        let name_len = u16::try_from(name_bytes.len())
            .map_err(|_| FdError::Protocol("文件名过长".to_string()))?;
        let mut buf = Vec::with_capacity(4 + 2 + name_bytes.len() + 8 + 32 + 4);
        buf.extend_from_slice(MAGIC_OFFER);
        buf.extend_from_slice(&name_len.to_be_bytes());
        buf.extend_from_slice(name_bytes);
        buf.extend_from_slice(&self.total_bytes.to_be_bytes());
        buf.extend_from_slice(&self.sha256);
        buf.extend_from_slice(&self.chunk_size.to_be_bytes());
        Ok(buf)
    }

    pub fn decode(buf: &[u8]) -> FdResult<Self> {
        if buf.len() < 6 || &buf[..4] != MAGIC_OFFER {
            return Err(FdError::Protocol("非法的 Offer 魔数".to_string()));
        }
        let name_len = u16::from_be_bytes([buf[4], buf[5]]) as usize;
        let expected = 6 + name_len + 8 + 32 + 4;
        if buf.len() != expected {
            return Err(FdError::Protocol("Offer 帧长度不匹配".to_string()));
        }
        let file_name = String::from_utf8(buf[6..6 + name_len].to_vec())
            .map_err(|_| FdError::Protocol("文件名非合法 UTF-8".to_string()))?;
        let mut off = 6 + name_len;
        let total_bytes = u64::from_be_bytes(buf[off..off + 8].try_into().unwrap());
        off += 8;
        let mut sha256 = [0u8; 32];
        sha256.copy_from_slice(&buf[off..off + 32]);
        off += 32;
        let chunk_size = u32::from_be_bytes(buf[off..off + 4].try_into().unwrap());
        if chunk_size == 0 {
            return Err(FdError::Protocol("分块大小不能为 0".to_string()));
        }
        Ok(Self {
            file_name,
            total_bytes,
            sha256,
            chunk_size,
        })
    }
}

/// 接收端返回给发送端的断点偏移确认。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResumeReply {
    pub resume_offset: u64,
}

impl ResumeReply {
    pub fn encode(&self) -> [u8; 12] {
        let mut buf = [0u8; 12];
        buf[..4].copy_from_slice(MAGIC_RESUME);
        buf[4..12].copy_from_slice(&self.resume_offset.to_be_bytes());
        buf
    }

    pub fn decode(buf: &[u8]) -> FdResult<Self> {
        if buf.len() != 12 || &buf[..4] != MAGIC_RESUME {
            return Err(FdError::Protocol("非法的 Resume 响应".to_string()));
        }
        Ok(Self {
            resume_offset: u64::from_be_bytes(buf[4..12].try_into().unwrap()),
        })
    }
}

/// 整文件校验完成后的最终回执。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferAck {
    pub ok: bool,
    pub received_bytes: u64,
}

impl TransferAck {
    pub fn encode(&self) -> [u8; 13] {
        let mut buf = [0u8; 13];
        buf[..4].copy_from_slice(MAGIC_ACK);
        buf[4] = u8::from(self.ok);
        buf[5..13].copy_from_slice(&self.received_bytes.to_be_bytes());
        buf
    }

    pub fn decode(buf: &[u8]) -> FdResult<Self> {
        if buf.len() != 13 || &buf[..4] != MAGIC_ACK {
            return Err(FdError::Protocol("非法的 Ack 响应".to_string()));
        }
        Ok(Self {
            ok: buf[4] != 0,
            received_bytes: u64::from_be_bytes(buf[5..13].try_into().unwrap()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256_bytes;

    #[test]
    fn offer_resume_ack_roundtrip() {
        let offer = TransferOffer::new("video.mp4", 1024 * 1024, sha256_bytes(b"hello"));
        let enc = offer.encode().unwrap();
        assert_eq!(TransferOffer::decode(&enc).unwrap(), offer);

        let resume = ResumeReply {
            resume_offset: 65536,
        };
        assert_eq!(ResumeReply::decode(&resume.encode()).unwrap(), resume);

        let ack = TransferAck {
            ok: true,
            received_bytes: 1024 * 1024,
        };
        assert_eq!(TransferAck::decode(&ack.encode()).unwrap(), ack);
    }
}
