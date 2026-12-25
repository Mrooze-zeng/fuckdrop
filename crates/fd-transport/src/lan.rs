use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fd_core::{FdError, FdResult};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, ServerConfig, ServerConnection, StreamOwned};

use crate::hash::{sha256_file, to_hex};
use crate::protocol::{ResumeReply, TransferAck, TransferOffer};

fn write_frame(w: &mut impl Write, payload: &[u8]) -> FdResult<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| FdError::Protocol("帧长度超过 u32".to_string()))?;
    w.write_all(&len.to_be_bytes())?;
    w.write_all(payload)?;
    w.flush()?;
    Ok(())
}

fn read_frame(r: &mut impl Read) -> FdResult<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf)?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > 16 * 1024 * 1024 {
        return Err(FdError::Protocol("收到异常超大帧".to_string()));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

fn sanitize_file_name(name: &str) -> FdResult<&str> {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| FdError::Protocol(format!("非法文件名: {name}")))?;
    if base.is_empty() || base == "." || base == ".." {
        return Err(FdError::Protocol(format!("非法文件名: {name}")));
    }
    Ok(base)
}

/// 断点续传持久化路径：`<save_dir>/<hash16>.fdpart` 和 `<save_dir>/<hash16>.fdmeta`。
fn part_paths(save_dir: &Path, sha256: &[u8; 32]) -> (PathBuf, PathBuf) {
    let prefix = &to_hex(sha256)[..16];
    (
        save_dir.join(format!("{prefix}.fdpart")),
        save_dir.join(format!("{prefix}.fdmeta")),
    )
}

fn read_meta_offset(meta_path: &Path, expected_total: u64, expected_hex: &str) -> u64 {
    let Ok(raw) = fs::read_to_string(meta_path) else {
        return 0;
    };
    let mut total = None;
    let mut hash = None;
    let mut offset = 0u64;
    for line in raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            match k {
                "total" => total = v.parse::<u64>().ok(),
                "sha256" => hash = Some(v.to_string()),
                "offset" => offset = v.parse::<u64>().unwrap_or(0),
                _ => {}
            }
        }
    }
    if total == Some(expected_total) && hash.as_deref() == Some(expected_hex) {
        offset.min(expected_total)
    } else {
        0
    }
}

fn write_meta_offset(meta_path: &Path, total: u64, hash_hex: &str, offset: u64) -> FdResult<()> {
    fs::write(
        meta_path,
        format!("total={total}\nsha256={hash_hex}\noffset={offset}\n"),
    )?;
    Ok(())
}

/// 在任意双向字节流（裸 TCP 或 TLS `StreamOwned`）上接收文件并支持断点续传 + SHA-256 校验。
pub fn receive_file_stream(
    stream: &mut (impl Read + Write),
    save_dir: &Path,
) -> FdResult<(PathBuf, u64)> {
    fs::create_dir_all(save_dir)?;
    let offer_raw = read_frame(stream)?;
    let offer = TransferOffer::decode(&offer_raw)?;
    let safe_name = sanitize_file_name(&offer.file_name)?;
    let expected_hex = to_hex(&offer.sha256);

    let (part_path, meta_path) = part_paths(save_dir, &offer.sha256);
    let mut resume_offset = read_meta_offset(&meta_path, offer.total_bytes, &expected_hex);
    if part_path.exists() {
        let actual_len = fs::metadata(&part_path)?.len();
        resume_offset = resume_offset.min(actual_len);
    } else {
        resume_offset = 0;
    }

    write_frame(stream, &ResumeReply { resume_offset }.encode())?;

    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .read(true)
        .open(&part_path)?;
    file.set_len(resume_offset)?;
    file.seek(SeekFrom::Start(resume_offset))?;

    let mut received = resume_offset;
    let mut buf = vec![0u8; offer.chunk_size.max(4096) as usize];
    while received < offer.total_bytes {
        let to_read = (offer.total_bytes - received).min(buf.len() as u64) as usize;
        let n = stream.read(&mut buf[..to_read])?;
        if n == 0 {
            let _ = write_meta_offset(&meta_path, offer.total_bytes, &expected_hex, received);
            return Err(FdError::Io(format!(
                "传输中断，已持久化断点 {received}/{} 字节",
                offer.total_bytes
            )));
        }
        file.write_all(&buf[..n])?;
        received += n as u64;
        write_meta_offset(&meta_path, offer.total_bytes, &expected_hex, received)?;
    }
    file.flush()?;
    drop(file);

    let actual_sha = sha256_file(&part_path)?;
    if actual_sha != offer.sha256 {
        let _ = fs::remove_file(&part_path);
        let _ = fs::remove_file(&meta_path);
        let _ = write_frame(
            stream,
            &TransferAck {
                ok: false,
                received_bytes: received,
            }
            .encode(),
        );
        return Err(FdError::Protocol("SHA-256 校验失败，已清理损坏临时文件".to_string()));
    }

    let final_path = save_dir.join(safe_name);
    fs::rename(&part_path, &final_path)?;
    let _ = fs::remove_file(&meta_path);

    write_frame(
        stream,
        &TransferAck {
            ok: true,
            received_bytes: received,
        }
        .encode(),
    )?;
    Ok((final_path, received))
}

/// 在任意双向字节流（裸 TCP 或 TLS `StreamOwned`）上发送文件，支持从对端返回偏移断点续传。
pub fn send_file_stream(
    stream: &mut (impl Read + Write),
    file_path: &Path,
) -> FdResult<u64> {
    let file_name = file_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| FdError::Protocol("无法提取文件名".to_string()))?;
    let total_bytes = fs::metadata(file_path)?.len();
    let sha256 = sha256_file(file_path)?;
    let offer = TransferOffer::new(file_name, total_bytes, sha256);

    write_frame(stream, &offer.encode()?)?;
    let reply_raw = read_frame(stream)?;
    let reply = ResumeReply::decode(&reply_raw)?;
    let mut offset = reply.resume_offset.min(total_bytes);

    let mut file = File::open(file_path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; offer.chunk_size as usize];
    while offset < total_bytes {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n])?;
        offset += n as u64;
    }
    stream.flush()?;

    let ack_raw = read_frame(stream)?;
    let ack = TransferAck::decode(&ack_raw)?;
    if !ack.ok {
        return Err(FdError::Protocol("对端报告文件校验失败".to_string()));
    }
    Ok(reply.resume_offset)
}

/// 零入侵 LAN 加密接收端（基于 `rustls` TLS）。
pub struct TlsLanServer {
    listener: TcpListener,
    tls_config: Arc<ServerConfig>,
}

impl TlsLanServer {
    pub fn bind(addr: SocketAddr, tls_config: Arc<ServerConfig>) -> FdResult<Self> {
        let listener = TcpListener::bind(addr)?;
        Ok(Self {
            listener,
            tls_config,
        })
    }

    pub fn local_addr(&self) -> FdResult<SocketAddr> {
        Ok(self.listener.local_addr()?)
    }

    pub fn accept_one(&self, save_dir: &Path) -> FdResult<(PathBuf, u64)> {
        let (tcp, _) = self.listener.accept()?;
        let conn = ServerConnection::new(Arc::clone(&self.tls_config))
            .map_err(|e| FdError::Backend(format!("创建 TLS 服务端会话失败: {e}")))?;
        let mut tls_stream = StreamOwned::new(conn, tcp);
        receive_file_stream(&mut tls_stream, save_dir)
    }
}

/// 通过 `rustls` TLS 加密通道发送文件（支持指纹固定与断点续传），返回本次续传起始偏移。
pub fn send_file_tls(
    addr: SocketAddr,
    file_path: &Path,
    tls_config: Arc<ClientConfig>,
) -> FdResult<u64> {
    let tcp = TcpStream::connect(addr)?;
    let server_name = ServerName::try_from("fuckdrop.local".to_string())
        .map_err(|e| FdError::Backend(format!("构造 ServerName 失败: {e}")))?;
    let conn = ClientConnection::new(tls_config, server_name)
        .map_err(|e| FdError::Backend(format!("创建 TLS 客户端会话失败: {e}")))?;
    let mut tls_stream = StreamOwned::new(conn, tcp);
    send_file_stream(&mut tls_stream, file_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256_bytes;
    use crate::tls::{build_client_config, build_server_config, load_or_generate_identity};
    use std::thread;

    #[test]
    fn tls_transfer_and_pinning_verification() {
        let dir = std::env::temp_dir().join("fuckdrop_test_tls_transfer");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let cert_path = dir.join("cert.pem");
        let key_path = dir.join("key.pem");
        let (certs, key, fp) =
            load_or_generate_identity(&cert_path, &key_path, "fuckdrop.local").unwrap();

        let src_file = dir.join("sample.bin");
        let payload = vec![0x5Au8; 150 * 1024]; // 超过 2 个 64KiB 分块
        fs::write(&src_file, &payload).unwrap();

        let save_dir = dir.join("recv");
        let server_cfg = build_server_config(certs, key).unwrap();
        let server = TlsLanServer::bind("127.0.0.1:0".parse().unwrap(), server_cfg).unwrap();
        let addr = server.local_addr().unwrap();

        let handle = thread::spawn(move || server.accept_one(&save_dir).unwrap());
        let client_cfg = build_client_config(Some(fp)).unwrap();
        let resumed_from = send_file_tls(addr, &src_file, client_cfg).unwrap();
        assert_eq!(resumed_from, 0);

        let (saved_path, total) = handle.join().unwrap();
        assert_eq!(total, payload.len() as u64);
        assert_eq!(fs::read(saved_path).unwrap(), payload);

        // 错误指纹必须被拒绝
        let server_cfg2 = build_server_config(
            load_or_generate_identity(&cert_path, &key_path, "fuckdrop.local")
                .unwrap()
                .0,
            load_or_generate_identity(&cert_path, &key_path, "fuckdrop.local")
                .unwrap()
                .1,
        )
        .unwrap();
        let server2 = TlsLanServer::bind("127.0.0.1:0".parse().unwrap(), server_cfg2).unwrap();
        let addr2 = server2.local_addr().unwrap();
        let save_dir2 = dir.join("recv2");
        let h2 = thread::spawn(move || server2.accept_one(&save_dir2));
        let wrong_fp = [0xFFu8; 32];
        let bad_client = build_client_config(Some(wrong_fp)).unwrap();
        assert!(send_file_tls(addr2, &src_file, bad_client).is_err());
        let _ = h2.join();

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resume_continues_from_saved_partial_offset() {
        let dir = std::env::temp_dir().join("fuckdrop_test_resume");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let src_file = dir.join("large.bin");
        let payload: Vec<u8> = (0..(130 * 1024)).map(|i| (i % 251) as u8).collect();
        fs::write(&src_file, &payload).unwrap();
        let digest = sha256_bytes(&payload);
        let hex = to_hex(&digest);

        let save_dir = dir.join("recv");
        fs::create_dir_all(&save_dir).unwrap();
        let (part_path, meta_path) = part_paths(&save_dir, &digest);
        let partial_len = 70 * 1024usize;
        fs::write(&part_path, &payload[..partial_len]).unwrap();
        write_meta_offset(&meta_path, payload.len() as u64, &hex, partial_len as u64).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let save_dir_c = save_dir.clone();
        let h = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            receive_file_stream(&mut s, &save_dir_c).unwrap()
        });

        let mut client = TcpStream::connect(addr).unwrap();
        let resumed_from = send_file_stream(&mut client, &src_file).unwrap();
        assert_eq!(resumed_from, partial_len as u64);

        let (final_path, total) = h.join().unwrap();
        assert_eq!(total, payload.len() as u64);
        assert_eq!(fs::read(final_path).unwrap(), payload);
        assert!(!meta_path.exists());
        assert!(!part_path.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
