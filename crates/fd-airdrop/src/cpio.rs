use std::path::Path;

use fd_core::{FdError, FdResult};

const CPIO_NEWC_MAGIC: &[u8; 6] = b"070701";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpioEntry {
    pub name: String,
    pub data: Vec<u8>,
}

fn pad4(len: usize) -> usize {
    (4 - (len % 4)) % 4
}

fn sanitize_entry_name(raw: &str) -> FdResult<String> {
    let trimmed = raw.trim_start_matches("./").trim_start_matches('/');
    let base = Path::new(trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| FdError::Protocol(format!("非法 CPIO 文件名: {raw}")))?;
    if base.is_empty() || base == "." || base == ".." {
        return Err(FdError::Protocol(format!("非法 CPIO 文件名: {raw}")));
    }
    Ok(base.to_string())
}

fn write_hex8(out: &mut Vec<u8>, val: usize) {
    out.extend_from_slice(format!("{val:08X}").as_bytes());
}

fn read_hex8(buf: &[u8]) -> FdResult<usize> {
    let s = std::str::from_utf8(buf)
        .map_err(|_| FdError::Protocol("CPIO 头部十六进制字段非 UTF-8".to_string()))?;
    usize::from_str_radix(s, 16)
        .map_err(|_| FdError::Protocol(format!("非法 CPIO 十六进制值: {s}")))
}

fn push_newc_record(out: &mut Vec<u8>, name: &str, data: &[u8], mode: usize, ino: usize) {
    let name_with_nul = name.len() + 1;
    out.extend_from_slice(CPIO_NEWC_MAGIC);
    write_hex8(out, ino); // ino
    write_hex8(out, mode); // mode (0100644 for regular file)
    write_hex8(out, 0); // uid
    write_hex8(out, 0); // gid
    write_hex8(out, 1); // nlink
    write_hex8(out, 0); // mtime
    write_hex8(out, data.len()); // filesize
    write_hex8(out, 0); // devmajor
    write_hex8(out, 0); // devminor
    write_hex8(out, 0); // rdevmajor
    write_hex8(out, 0); // rdevminor
    write_hex8(out, name_with_nul); // namesize
    write_hex8(out, 0); // check

    out.extend_from_slice(name.as_bytes());
    out.push(0);
    let name_pad = pad4(110 + name_with_nul);
    out.resize(out.len() + name_pad, 0);

    out.extend_from_slice(data);
    let data_pad = pad4(data.len());
    out.resize(out.len() + data_pad, 0);
}

/// 将文件列表打包为 AirDrop `/Upload` 常用的 `newc` (070701) CPIO 归档字节流。
pub fn encode_cpio_newc(entries: &[CpioEntry]) -> FdResult<Vec<u8>> {
    let mut out = Vec::new();
    for (idx, e) in entries.iter().enumerate() {
        let safe_name = sanitize_entry_name(&e.name)?;
        push_newc_record(&mut out, &format!("./{safe_name}"), &e.data, 0o100644, idx + 1);
    }
    push_newc_record(&mut out, "TRAILER!!!", &[], 0, 0);
    Ok(out)
}

/// 解包 `newc` (070701) CPIO 归档并做文件名净化（防路径穿越）。
pub fn decode_cpio_newc(bytes: &[u8]) -> FdResult<Vec<CpioEntry>> {
    let mut out = Vec::new();
    let mut off = 0usize;
    while off + 110 <= bytes.len() {
        if &bytes[off..off + 6] != CPIO_NEWC_MAGIC {
            return Err(FdError::Protocol("非法的 CPIO newc 魔数".to_string()));
        }
        let filesize = read_hex8(&bytes[off + 54..off + 62])?;
        let namesize = read_hex8(&bytes[off + 94..off + 102])?;
        if namesize == 0 {
            return Err(FdError::Protocol("CPIO 文件名长度为 0".to_string()));
        }
        let name_start = off + 110;
        let name_end = name_start + namesize;
        if name_end > bytes.len() {
            return Err(FdError::Protocol("CPIO 文件名越界".to_string()));
        }
        let raw_name = std::str::from_utf8(&bytes[name_start..name_end - 1])
            .map_err(|_| FdError::Protocol("CPIO 文件名非 UTF-8".to_string()))?;
        let data_start = name_end + pad4(110 + namesize);
        let data_end = data_start
            .checked_add(filesize)
            .ok_or_else(|| FdError::Protocol("CPIO 文件长度溢出".to_string()))?;
        if data_end > bytes.len() {
            return Err(FdError::Protocol("CPIO 文件载荷越界".to_string()));
        }

        if raw_name == "TRAILER!!!" {
            break;
        }
        let safe_name = sanitize_entry_name(raw_name)?;
        out.push(CpioEntry {
            name: safe_name,
            data: bytes[data_start..data_end].to_vec(),
        });
        off = data_end + pad4(filesize);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpio_newc_roundtrip_and_sanitizes_traversal() {
        let entries = vec![
            CpioEntry {
                name: "../evil/photo.heic".to_string(),
                data: b"HEIC-DATA".to_vec(),
            },
            CpioEntry {
                name: "note.txt".to_string(),
                data: b"hello airdrop".to_vec(),
            },
        ];
        let archive = encode_cpio_newc(&entries).unwrap();
        let decoded = decode_cpio_newc(&archive).unwrap();
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].name, "photo.heic");
        assert_eq!(decoded[0].data, b"HEIC-DATA");
        assert_eq!(decoded[1].name, "note.txt");
        assert_eq!(decoded[1].data, b"hello airdrop");
    }
}
