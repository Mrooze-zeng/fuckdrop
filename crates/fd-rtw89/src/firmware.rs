use fd_core::{FdError, FdResult};

/// Linux `rtw89` multi-firmware 条目（16 字节 `struct rtw89_mfw_info`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MfwEntry {
    pub cv: u8,
    pub fw_type: u8,
    pub shift: u32,
    pub size: u32,
}

/// 解析后的 `rtw8922a_fw.bin` 头部摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FwHeaderSummary {
    pub total_len: usize,
    pub sig: u8,
    pub fw_count: u8,
    pub entries: Vec<MfwEntry>,
}

/// 解析并严格校验真实 Linux `rtw89` multi-firmware (`mfw_hdr`) 头部。
pub fn parse_fw_header(blob: &[u8]) -> FdResult<FwHeaderSummary> {
    if blob.len() < 16 {
        return Err(FdError::Protocol("rtw89 固件文件过短（小于 16 字节 mfw 头）".to_string()));
    }
    let sig = blob[0];
    let fw_count = blob[1];
    if sig != 0xFF {
        return Err(FdError::Protocol(format!(
            "非法的 rtw89 mfw 签名: 0x{sig:02X} (预期 0xFF)"
        )));
    }
    if fw_count == 0 {
        return Err(FdError::Protocol("rtw89 mfw 子固件数量为 0".to_string()));
    }

    let header_end = 16usize + (fw_count as usize) * 16usize;
    if blob.len() < header_end {
        return Err(FdError::Protocol("rtw89 mfw 条目表截断".to_string()));
    }

    let mut entries = Vec::with_capacity(fw_count as usize);
    for i in 0..(fw_count as usize) {
        let base = 16 + i * 16;
        let cv = blob[base];
        let fw_type = blob[base + 1];
        let shift = u32::from_le_bytes(blob[base + 4..base + 8].try_into().unwrap());
        let size = u32::from_le_bytes(blob[base + 8..base + 12].try_into().unwrap());
        let end = (shift as usize)
            .checked_add(size as usize)
            .ok_or_else(|| FdError::Protocol("rtw89 mfw 子固件偏移溢出".to_string()))?;
        if end > blob.len() {
            return Err(FdError::Protocol(format!(
                "rtw89 mfw 条目 #{i} 越界: end={end} > total={}",
                blob.len()
            )));
        }
        entries.push(MfwEntry {
            cv,
            fw_type,
            shift,
            size,
        });
    }

    Ok(FwHeaderSummary {
        total_len: blob.len(),
        sig,
        fw_count,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_mfw_header_and_rejects_bad_sig() {
        assert!(parse_fw_header(&[0u8; 8]).is_err());

        let mut blob = vec![0u8; 128];
        blob[0] = 0xFF;
        blob[1] = 0x01;
        blob[16] = 0x00; // cv
        blob[17] = 0x01; // fw_type
        blob[20..24].copy_from_slice(&0x20u32.to_le_bytes()); // shift
        blob[24..28].copy_from_slice(&0x40u32.to_le_bytes()); // size

        let hdr = parse_fw_header(&blob).unwrap();
        assert_eq!(hdr.sig, 0xFF);
        assert_eq!(hdr.fw_count, 1);
        assert_eq!(hdr.entries[0].shift, 0x20);
        assert_eq!(hdr.entries[0].size, 0x40);

        blob[0] = 0x00;
        assert!(parse_fw_header(&blob).is_err());
    }
}
