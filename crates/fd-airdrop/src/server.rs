use std::io::{Read, Write};

use fd_core::{FdError, FdResult};

use crate::https::{AskRequest, DiscoverRequest, ReceiverSession};

fn write_http_json(stream: &mut impl Write, status: &str, json_body: &str) -> FdResult<()> {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json_body}",
        json_body.len()
    );
    stream.write_all(resp.as_bytes())?;
    stream.flush()?;
    Ok(())
}

/// 读取一帧简化 HTTP/1.1 请求，返回 `(method, path, body)`。
pub fn read_http_request(stream: &mut impl Read) -> FdResult<(String, String, Vec<u8>)> {
    let mut raw = Vec::new();
    let mut byte = [0u8; 1];
    while !raw.ends_with(b"\r\n\r\n") {
        let n = stream.read(&mut byte)?;
        if n == 0 {
            return Err(FdError::Protocol("HTTP 请求头不完整".to_string()));
        }
        raw.push(byte[0]);
        if raw.len() > 16 * 1024 {
            return Err(FdError::Protocol("HTTP 请求头过大".to_string()));
        }
    }

    let head = String::from_utf8(raw)
        .map_err(|_| FdError::Protocol("HTTP 请求头非 UTF-8".to_string()))?;
    let mut lines = head.split("\r\n");
    let first = lines
        .next()
        .ok_or_else(|| FdError::Protocol("缺少 HTTP 请求行".to_string()))?;
    let mut parts = first.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| FdError::Protocol("缺少 HTTP method".to_string()))?
        .to_string();
    let path = parts
        .next()
        .ok_or_else(|| FdError::Protocol("缺少 HTTP path".to_string()))?
        .to_string();

    let mut content_len = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().unwrap_or(0);
            }
        }
    }
    if content_len > 64 * 1024 * 1024 {
        return Err(FdError::Protocol("HTTP 请求体超出测试上限".to_string()));
    }

    let mut body = vec![0u8; content_len];
    if content_len > 0 {
        stream.read_exact(&mut body)?;
    }
    Ok((method, path, body))
}

/// 在任意双向流（裸流或 `rustls::StreamOwned`）上处理一次 AirDrop HTTPS 请求。
pub fn serve_airdrop_http_once(
    stream: &mut (impl Read + Write),
    session: &mut ReceiverSession,
) -> FdResult<Option<Vec<u8>>> {
    let (method, path, body) = read_http_request(stream)?;
    if method != "POST" {
        write_http_json(stream, "405 Method Not Allowed", r#"{"error":"method"}"#)?;
        return Ok(None);
    }

    match path.as_str() {
        "/Discover" => {
            let req = DiscoverRequest {
                sender_id: "peer".to_string(),
                sender_computer_name: "Apple-Device".to_string(),
            };
            let resp = session.handle_discover(&req);
            let json = format!(
                r#"{{"ReceiverComputerName":"{}","ReceiverModelName":"{}"}}"#,
                resp.receiver_computer_name, resp.receiver_model_name
            );
            write_http_json(stream, "200 OK", &json)?;
            Ok(None)
        }
        "/Ask" => {
            let req = AskRequest {
                sender_computer_name: "Apple-Device".to_string(),
                file_name: "incoming.bin".to_string(),
                total_bytes: body.len() as u64,
            };
            match session.handle_ask(&req) {
                Ok(resp) => {
                    let status = if resp.accepted { "200 OK" } else { "401 Unauthorized" };
                    let json = format!(
                        r#"{{"Accepted":{},"Reason":"{}"}}"#,
                        resp.accepted, resp.reason
                    );
                    write_http_json(stream, status, &json)?;
                }
                Err(e) => {
                    let json = format!(r#"{{"Accepted":false,"Reason":"{e}"}}"#);
                    write_http_json(stream, "409 Conflict", &json)?;
                }
            }
            Ok(None)
        }
        "/Upload" => match session.handle_upload(&body) {
            Ok(n) => {
                let json = format!(r#"{{"Ok":true,"ReceivedBytes":{n}}}"#);
                write_http_json(stream, "200 OK", &json)?;
                Ok(Some(body))
            }
            Err(e) => {
                let json = format!(r#"{{"Ok":false,"Error":"{e}"}}"#);
                write_http_json(stream, "409 Conflict", &json)?;
                Ok(None)
            }
        },
        _ => {
            write_http_json(stream, "404 Not Found", r#"{"error":"not_found"}"#)?;
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    fn post(addr: std::net::SocketAddr, path: &str, body: &[u8]) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        let header = format!(
            "POST {path} HTTP/1.1\r\nHost: airdrop.local\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        s.write_all(header.as_bytes()).unwrap();
        s.write_all(body).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        resp
    }

    #[test]
    fn http_discover_ask_upload_flow() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let h = thread::spawn(move || {
            let mut sess = ReceiverSession::new("Windows-PC", "MacBookPro", true);
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let res = serve_airdrop_http_once(&mut stream, &mut sess).unwrap();
                if let Some(bytes) = res {
                    return bytes;
                }
            }
            Vec::new()
        });

        let r1 = post(addr, "/Discover", b"{}");
        assert!(r1.contains("200 OK") && r1.contains("Windows-PC"));
        let r2 = post(addr, "/Ask", b"{}");
        assert!(r2.contains("200 OK") && r2.contains("\"Accepted\":true"));
        let r3 = post(addr, "/Upload", b"airdrop-payload-bytes");
        assert!(r3.contains("200 OK") && r3.contains("\"ReceivedBytes\":21"));

        let received = h.join().unwrap();
        assert_eq!(received, b"airdrop-payload-bytes");
    }

    #[test]
    fn read_http_request_parses_body() {
        let raw = b"POST /Ask HTTP/1.1\r\nContent-Length: 4\r\n\r\ntest";
        let mut cursor = Cursor::new(raw);
        let (m, p, b) = read_http_request(&mut cursor).unwrap();
        assert_eq!(m, "POST");
        assert_eq!(p, "/Ask");
        assert_eq!(b, b"test");
    }
}
