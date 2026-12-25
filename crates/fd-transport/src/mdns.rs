use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

use fd_core::{FdError, FdResult};
use socket2::{Domain, Protocol, Socket, Type};

pub const MDNS_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
pub const MDNS_PORT: u16 = 5353;
pub const SERVICE_TYPE: &str = "_fuckdrop._tcp.local";

/// 通过 mDNS 广播或发现的局域网对端节点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPeer {
    pub instance_name: String,
    pub host: String,
    pub ip: Ipv4Addr,
    pub port: u16,
    pub fingerprint_hex: String,
}

fn encode_dns_name(buf: &mut Vec<u8>, name: &str) -> FdResult<()> {
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(FdError::Protocol(format!("非法 DNS 标签: {label}")));
        }
        buf.push(label.len() as u8);
        buf.extend_from_slice(label.as_bytes());
    }
    buf.push(0);
    Ok(())
}

fn decode_dns_name(pkt: &[u8], mut offset: usize) -> FdResult<(String, usize)> {
    let mut labels = Vec::new();
    let mut jumped = false;
    let mut end_offset = offset;
    let mut hops = 0;

    loop {
        if offset >= pkt.len() || hops > 32 {
            return Err(FdError::Protocol("DNS 名称解析越界或压缩指针循环".to_string()));
        }
        let len = pkt[offset];
        if len == 0 {
            if !jumped {
                end_offset = offset + 1;
            }
            break;
        }
        if len & 0xC0 == 0xC0 {
            if offset + 1 >= pkt.len() {
                return Err(FdError::Protocol("DNS 压缩指针截断".to_string()));
            }
            let ptr = (((len & 0x3F) as usize) << 8) | (pkt[offset + 1] as usize);
            if !jumped {
                end_offset = offset + 2;
                jumped = true;
            }
            offset = ptr;
            hops += 1;
            continue;
        }
        let start = offset + 1;
        let end = start + (len as usize);
        if end > pkt.len() {
            return Err(FdError::Protocol("DNS 标签长度越界".to_string()));
        }
        let s = String::from_utf8(pkt[start..end].to_vec())
            .map_err(|_| FdError::Protocol("DNS 标签非 UTF-8".to_string()))?;
        labels.push(s);
        offset = end;
    }
    Ok((labels.join("."), end_offset))
}

/// 构造 mDNS PTR 查询包，主动发现局域网内 `_fuckdrop._tcp.local` 服务。
pub fn build_query_packet() -> FdResult<Vec<u8>> {
    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(&0u16.to_be_bytes()); // ID = 0
    buf.extend_from_slice(&0u16.to_be_bytes()); // Flags = query
    buf.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT = 1
    buf.extend_from_slice(&0u16.to_be_bytes()); // ANCOUNT = 0
    buf.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT = 0
    buf.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT = 0
    encode_dns_name(&mut buf, SERVICE_TYPE)?;
    buf.extend_from_slice(&12u16.to_be_bytes()); // QTYPE = PTR
    buf.extend_from_slice(&1u16.to_be_bytes()); // QCLASS = IN
    Ok(buf)
}

/// 构造 mDNS 响应包（PTR + SRV + TXT + A 记录）。
pub fn build_announce_packet(peer: &DiscoveredPeer, ttl_secs: u32) -> FdResult<Vec<u8>> {
    let mut buf = Vec::with_capacity(256);
    let fq_instance = format!("{}.{}", peer.instance_name, SERVICE_TYPE);
    let fq_host = format!("{}.local", peer.host.trim_end_matches(".local"));

    buf.extend_from_slice(&0u16.to_be_bytes()); // ID = 0
    buf.extend_from_slice(&0x8400u16.to_be_bytes()); // QR=1, AA=1
    buf.extend_from_slice(&0u16.to_be_bytes()); // QDCOUNT = 0
    buf.extend_from_slice(&4u16.to_be_bytes()); // ANCOUNT = 4 (PTR, SRV, TXT, A)
    buf.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT = 0
    buf.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT = 0

    // 1. PTR
    encode_dns_name(&mut buf, SERVICE_TYPE)?;
    buf.extend_from_slice(&12u16.to_be_bytes()); // TYPE PTR
    buf.extend_from_slice(&1u16.to_be_bytes()); // CLASS IN
    buf.extend_from_slice(&ttl_secs.to_be_bytes());
    let mut rdata = Vec::new();
    encode_dns_name(&mut rdata, &fq_instance)?;
    buf.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
    buf.extend_from_slice(&rdata);

    // 2. SRV
    encode_dns_name(&mut buf, &fq_instance)?;
    buf.extend_from_slice(&33u16.to_be_bytes()); // TYPE SRV
    buf.extend_from_slice(&0x8001u16.to_be_bytes()); // cache-flush + IN
    buf.extend_from_slice(&ttl_secs.to_be_bytes());
    let mut rdata = Vec::new();
    rdata.extend_from_slice(&0u16.to_be_bytes()); // priority
    rdata.extend_from_slice(&0u16.to_be_bytes()); // weight
    rdata.extend_from_slice(&peer.port.to_be_bytes());
    encode_dns_name(&mut rdata, &fq_host)?;
    buf.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
    buf.extend_from_slice(&rdata);

    // 3. TXT (fp=<sha256_hex>)
    encode_dns_name(&mut buf, &fq_instance)?;
    buf.extend_from_slice(&16u16.to_be_bytes()); // TYPE TXT
    buf.extend_from_slice(&0x8001u16.to_be_bytes()); // cache-flush + IN
    buf.extend_from_slice(&ttl_secs.to_be_bytes());
    let txt_kv = format!("fp={}", peer.fingerprint_hex);
    if txt_kv.len() > 255 {
        return Err(FdError::Protocol("TXT 记录超过 255 字节".to_string()));
    }
    buf.extend_from_slice(&((1 + txt_kv.len()) as u16).to_be_bytes());
    buf.push(txt_kv.len() as u8);
    buf.extend_from_slice(txt_kv.as_bytes());

    // 4. A
    encode_dns_name(&mut buf, &fq_host)?;
    buf.extend_from_slice(&1u16.to_be_bytes()); // TYPE A
    buf.extend_from_slice(&0x8001u16.to_be_bytes()); // cache-flush + IN
    buf.extend_from_slice(&ttl_secs.to_be_bytes());
    buf.extend_from_slice(&4u16.to_be_bytes());
    buf.extend_from_slice(&peer.ip.octets());

    Ok(buf)
}

/// 从 mDNS 响应包中解析 `_fuckdrop._tcp.local` 对端信息。
pub fn parse_announce_packet(pkt: &[u8]) -> FdResult<Option<DiscoveredPeer>> {
    if pkt.len() < 12 {
        return Ok(None);
    }
    let flags = u16::from_be_bytes([pkt[2], pkt[3]]);
    if flags & 0x8000 == 0 {
        return Ok(None);
    }
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
    let ancount = u16::from_be_bytes([pkt[6], pkt[7]]) as usize;
    let nscount = u16::from_be_bytes([pkt[8], pkt[9]]) as usize;
    let arcount = u16::from_be_bytes([pkt[10], pkt[11]]) as usize;

    let mut off = 12;
    for _ in 0..qdcount {
        let (_, next) = decode_dns_name(pkt, off)?;
        off = next + 4;
        if off > pkt.len() {
            return Ok(None);
        }
    }

    let mut matched_ptr = false;
    let mut instance_name = None;
    let mut host = None;
    let mut port = None;
    let mut ip = None;
    let mut fingerprint_hex = String::new();

    for _ in 0..(ancount + nscount + arcount) {
        if off >= pkt.len() {
            break;
        }
        let (name, next) = decode_dns_name(pkt, off)?;
        if next + 10 > pkt.len() {
            break;
        }
        let rtype = u16::from_be_bytes([pkt[next], pkt[next + 1]]);
        let rdlen = u16::from_be_bytes([pkt[next + 8], pkt[next + 9]]) as usize;
        let rdata_start = next + 10;
        let rdata_end = rdata_start + rdlen;
        if rdata_end > pkt.len() {
            break;
        }
        let rdata = &pkt[rdata_start..rdata_end];

        match rtype {
            12 if name.eq_ignore_ascii_case(SERVICE_TYPE) => {
                if let Ok((target, _)) = decode_dns_name(pkt, rdata_start) {
                    if let Some(inst) = target.strip_suffix(&format!(".{SERVICE_TYPE}")) {
                        matched_ptr = true;
                        instance_name = Some(inst.to_string());
                    }
                }
            }
            33 if rdata.len() >= 6 => {
                port = Some(u16::from_be_bytes([rdata[4], rdata[5]]));
                if let Ok((target, _)) = decode_dns_name(pkt, rdata_start + 6) {
                    host = Some(target);
                }
            }
            16 => {
                let mut i = 0;
                while i < rdata.len() {
                    let l = rdata[i] as usize;
                    i += 1;
                    if i + l > rdata.len() {
                        break;
                    }
                    if let Ok(s) = std::str::from_utf8(&rdata[i..i + l]) {
                        if let Some(fp) = s.strip_prefix("fp=") {
                            fingerprint_hex = fp.to_string();
                        }
                    }
                    i += l;
                }
            }
            1 if rdata.len() == 4 => {
                ip = Some(Ipv4Addr::new(rdata[0], rdata[1], rdata[2], rdata[3]));
            }
            _ => {}
        }

        off = rdata_end;
    }

    if matched_ptr {
        if let (Some(instance_name), Some(host), Some(port), Some(ip)) =
            (instance_name, host, port, ip)
        {
            return Ok(Some(DiscoveredPeer {
                instance_name,
                host,
                ip,
                port,
                fingerprint_hex,
            }));
        }
    }
    Ok(None)
}

/// 绑定支持 `SO_REUSEADDR` 并加入 `224.0.0.251:5353` 组播组的 mDNS UDP Socket。
pub fn bind_mdns_socket(read_timeout: Duration) -> FdResult<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    let addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MDNS_PORT);
    socket.bind(&SocketAddr::V4(addr).into())?;
    socket.join_multicast_v4(&MDNS_GROUP, &Ipv4Addr::UNSPECIFIED)?;
    socket.set_multicast_loop_v4(true)?;
    socket.set_read_timeout(Some(read_timeout))?;
    Ok(socket.into())
}

/// 在局域网中发送一次 mDNS 广播公告。
pub fn announce_once(peer: &DiscoveredPeer) -> FdResult<()> {
    let pkt = build_announce_packet(peer, 120)?;
    let sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))?;
    sock.set_multicast_ttl_v4(255)?;
    sock.send_to(&pkt, SocketAddrV4::new(MDNS_GROUP, MDNS_PORT))?;
    Ok(())
}

/// 在局域网中发送 mDNS 查询并在超时窗口内收集对端响应。
pub fn discover_peers(timeout: Duration) -> FdResult<Vec<DiscoveredPeer>> {
    let sock = bind_mdns_socket(Duration::from_millis(200))?;
    let query = build_query_packet()?;
    let _ = sock.send_to(&query, SocketAddrV4::new(MDNS_GROUP, MDNS_PORT));

    let deadline = Instant::now() + timeout;
    let mut buf = [0u8; 2048];
    let mut peers = Vec::new();
    while Instant::now() < deadline {
        match sock.recv_from(&mut buf) {
            Ok((n, _)) => {
                if let Ok(Some(peer)) = parse_announce_packet(&buf[..n]) {
                    if !peers.iter().any(|p: &DiscoveredPeer| {
                        p.ip == peer.ip && p.port == peer.port && p.instance_name == peer.instance_name
                    }) {
                        peers.push(peer);
                    }
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(peers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mdns_announce_roundtrip() {
        let peer = DiscoveredPeer {
            instance_name: "laptop-win".to_string(),
            host: "laptop-win.local".to_string(),
            ip: Ipv4Addr::new(192, 168, 1, 42),
            port: 53318,
            fingerprint_hex: "0123456789abcdef".to_string(),
        };
        let pkt = build_announce_packet(&peer, 120).unwrap();
        let parsed = parse_announce_packet(&pkt).unwrap().expect("应解析出对端");
        assert_eq!(parsed, peer);
    }

    #[test]
    fn query_packet_has_expected_header() {
        let q = build_query_packet().unwrap();
        assert!(q.len() > 12);
        assert_eq!(&q[4..6], &[0, 1]); // QDCOUNT = 1
    }
}
