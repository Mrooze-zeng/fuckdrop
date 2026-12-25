use fd_core::{FdError, FdResult};

/// 常见 `rtw89` 子固件类型标识。
pub const FW_TYPE_NORMAL: u8 = 1;
pub const FW_TYPE_WOWLAN: u8 = 3;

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

/// 用于 H2D / DMA 环投递的固件分块。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FwChunk<'a> {
    pub index: usize,
    pub offset: usize,
    pub data: &'a [u8],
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

/// 按芯片版本（`cv`）与固件类型（如 `FW_TYPE_NORMAL`）筛选最匹配的子固件条目。
pub fn select_firmware_entry(
    summary: &FwHeaderSummary,
    target_cv: u8,
    fw_type: u8,
) -> FdResult<MfwEntry> {
    if let Some(exact) = summary
        .entries
        .iter()
        .copied()
        .find(|e| e.cv == target_cv && e.fw_type == fw_type)
    {
        return Ok(exact);
    }
    Err(FdError::Protocol(format!(
        "未找到匹配的 rtw89 子固件: cv={target_cv}, fw_type={fw_type}"
    )))
}

/// 安全切片出指定 `MfwEntry` 对应的原始二进制载荷。
pub fn slice_firmware_entry<'a>(blob: &'a [u8], entry: &MfwEntry) -> FdResult<&'a [u8]> {
    let start = entry.shift as usize;
    let end = start
        .checked_add(entry.size as usize)
        .ok_or_else(|| FdError::Protocol("子固件切片偏移溢出".to_string()))?;
    if end > blob.len() {
        return Err(FdError::Protocol("子固件切片越界".to_string()));
    }
    Ok(&blob[start..end])
}

/// 将子固件载荷切分为适合 PCIe H2D DMA 投递的分块序列。
pub fn fw_download_chunks<'a>(section: &'a [u8], max_chunk_bytes: usize) -> FdResult<Vec<FwChunk<'a>>> {
    if max_chunk_bytes == 0 || max_chunk_bytes % 4 != 0 {
        return Err(FdError::Protocol(
            "固件分块大小必须为正数且 4 字节对齐".to_string(),
        ));
    }
    let mut chunks = Vec::new();
    let mut offset = 0usize;
    let mut index = 0usize;
    while offset < section.len() {
        let end = (offset + max_chunk_bytes).min(section.len());
        chunks.push(FwChunk {
            index,
            offset,
            data: &section[offset..end],
        });
        offset = end;
        index += 1;
    }
    Ok(chunks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_selects_slices_and_chunks_mfw() {
        assert!(parse_fw_header(&[0u8; 8]).is_err());

        let mut blob = vec![0u8; 160];
        blob[0] = 0xFF;
        blob[1] = 0x02;
        // entry 0: cv=0, type=NORMAL, shift=0x30, size=0x28
        blob[16] = 0;
        blob[17] = FW_TYPE_NORMAL;
        blob[20..24].copy_from_slice(&0x30u32.to_le_bytes());
        blob[24..28].copy_from_slice(&0x28u32.to_le_bytes());
        // entry 1: cv=1, type=NORMAL, shift=0x58, size=0x20
        blob[32] = 1;
        blob[33] = FW_TYPE_NORMAL;
        blob[36..40].copy_from_slice(&0x58u32.to_le_bytes());
        blob[40..44].copy_from_slice(&0x20u32.to_le_bytes());
        blob[0x30] = 0xAA;

        let hdr = parse_fw_header(&blob).unwrap();
        let entry = select_firmware_entry(&hdr, 0, FW_TYPE_NORMAL).unwrap();
        let section = slice_firmware_entry(&blob, &entry).unwrap();
        assert_eq!(section.len(), 0x28);
        assert_eq!(section[0], 0xAA);

        let chunks = fw_download_chunks(section, 16).unwrap();
        assert_eq!(chunks.len(), 3); // 16 + 16 + 8
        assert_eq!(chunks[2].data.len(), 8);
        assert!(fw_download_chunks(section, 15).is_err());

        blob[0] = 0x00;
        assert!(parse_fw_header(&blob).is_err());
    }
}
