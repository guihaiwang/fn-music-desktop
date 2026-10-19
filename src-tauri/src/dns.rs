//! NAS / 中继域名的解析缓存、重试与「钉 IP」。
//!
//! 背景（实测）：本机常同时配置公共 DNS（8.8.8.8）与内网 DNS（如 10.0.30.245），
//! 内网 DNS 对 FN Connect 域名（`*.fnos.net`）会**间歇性返回 NXDOMAIN**，Windows
//! DNS 客户端还会对其做短暂负缓存 → 现象是「登录后正常一会儿，随后所有请求都报
//! `dns error / os error 11001（不知道这样的主机）`」。而 `tauri-plugin-http` 每次
//! fetch 都新建 reqwest Client（无连接池、无 DNS 缓存），会把该问题进一步放大。
//!
//! 这里的对策：
//! 1. 进程内缓存解析结果（TTL 内不再问系统解析器）；
//! 2. 失败按固定间隔重试若干次（跨过负缓存窗口）；
//! 3. 全部失败时回退到过期缓存（stale），保证连接不中断；
//! 4. 把解析结果用 `ClientBuilder::resolve(host, addr)` 钉到自有 reqwest 客户端上，
//!    后续请求完全绕开系统 DNS。

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// 解析结果缓存有效期
const CACHE_TTL: Duration = Duration::from_secs(300);
/// 系统解析器的重试次数
const RETRY_TIMES: u32 = 4;
/// 系统解析器的重试间隔
const RETRY_GAP: Duration = Duration::from_millis(400);
/// 公共 DNS 服务器（UDP/53）兜底列表
const FALLBACK_DNS_SERVERS: &[&str] = &["223.5.5.5", "8.8.8.8", "1.1.1.1"];

/// 缓存条目
struct Entry {
    addr: SocketAddr,
    at: Instant,
}

/// 解析结果缓存：key = 主机名（小写）
fn cache() -> &'static Mutex<HashMap<String, Entry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Entry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn read_cache(key: &str) -> Option<(SocketAddr, bool)> {
    let map = cache().lock().ok()?;
    let e = map.get(key)?;
    Some((e.addr, e.at.elapsed() < CACHE_TTL))
}

fn write_cache(key: &str, addr: SocketAddr) {
    if let Ok(mut map) = cache().lock() {
        map.insert(
            key.to_string(),
            Entry {
                addr,
                at: Instant::now(),
            },
        );
    }
}

/// 主机名是否为 IP 字面量（局域网直连场景，无需解析）
pub fn is_ip_literal(host: &str) -> bool {
    host.parse::<IpAddr>().is_ok()
}

/// 解析主机名为 SocketAddr：命中未过期缓存直接返回；否则带重试调用系统解析器
/// （阻塞式 getaddrinfo）；全部失败时回退到过期缓存（若有），否则返回 None。
pub fn resolve_addr(host: &str, port: u16) -> Option<SocketAddr> {
    let key = host.trim().to_ascii_lowercase();
    if is_ip_literal(&key) {
        return Some(SocketAddr::new(key.parse::<IpAddr>().ok()?, port));
    }
    if let Some((addr, fresh)) = read_cache(&key) {
        if fresh {
            return Some(addr);
        }
    }
    for attempt in 0..RETRY_TIMES {
        if let Ok(mut iter) = (host, port).to_socket_addrs() {
            if let Some(mut addr) = iter.next() {
                addr.set_port(port);
                write_cache(&key, addr);
                return Some(addr);
            }
        }
        if attempt + 1 < RETRY_TIMES {
            std::thread::sleep(RETRY_GAP);
        }
    }
    // 系统解析器持续失败（内网 DNS 间歇 NXDOMAIN）→ 直连公共 DNS 兜底
    if let Some(ip) = resolve_via_public_dns(host) {
        let addr = SocketAddr::new(ip, port);
        write_cache(&key, addr);
        return Some(addr);
    }
    // 仍失败 → 用过期缓存兜底（stale-while-error）
    read_cache(&key).map(|(addr, _)| addr)
}

/// 直连公共 DNS（原始 UDP 查询）：完全绕开系统解析器，也不依赖任何异步运行时，
/// 因此在 async 命令与普通线程里调用都安全。
fn resolve_via_public_dns(host: &str) -> Option<IpAddr> {
    FALLBACK_DNS_SERVERS
        .iter()
        .find_map(|server| query_a_record(host, server))
}

/// 向指定 DNS 服务器做一次 A 记录查询（UDP/53）
fn query_a_record(host: &str, server: &str) -> Option<IpAddr> {
    use std::net::UdpSocket;

    let mut packet = Vec::with_capacity(64);
    packet.extend_from_slice(&[0x12, 0x34]); // 事务 ID
    packet.extend_from_slice(&[0x01, 0x00]); // 标志：期望递归
    packet.extend_from_slice(&[0x00, 0x01]); // QDCOUNT
    packet.extend_from_slice(&[0x00, 0x00]); // ANCOUNT
    packet.extend_from_slice(&[0x00, 0x00]); // NSCOUNT
    packet.extend_from_slice(&[0x00, 0x00]); // ARCOUNT
    for label in host.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return None;
        }
        packet.push(bytes.len() as u8);
        packet.extend_from_slice(bytes);
    }
    packet.push(0); // 名称结束
    packet.extend_from_slice(&[0x00, 0x01]); // QTYPE = A
    packet.extend_from_slice(&[0x00, 0x01]); // QCLASS = IN

    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.set_read_timeout(Some(Duration::from_secs(4))).ok()?;
    socket.send_to(&packet, (server, 53)).ok()?;
    let mut buf = [0u8; 1500];
    let len = socket.recv(&mut buf).ok()?;
    parse_first_a_record(&buf[..len])
}

/// 从 DNS 响应报文中解析第一条 A 记录
fn parse_first_a_record(msg: &[u8]) -> Option<IpAddr> {
    if msg.len() < 12 {
        return None;
    }
    let questions = u16::from_be_bytes([msg[4], msg[5]]) as usize;
    let answers = u16::from_be_bytes([msg[6], msg[7]]) as usize;
    if answers == 0 {
        return None;
    }
    let mut pos = 12;
    for _ in 0..questions {
        pos = skip_dns_name(msg, pos)? + 4; // 跳过 QTYPE + QCLASS
        if pos > msg.len() {
            return None;
        }
    }
    for _ in 0..answers {
        pos = skip_dns_name(msg, pos)?;
        if pos + 10 > msg.len() {
            return None;
        }
        let rtype = u16::from_be_bytes([msg[pos], msg[pos + 1]]);
        let rdlen = u16::from_be_bytes([msg[pos + 8], msg[pos + 9]]) as usize;
        let rdata = pos + 10;
        if rdata + rdlen > msg.len() {
            return None;
        }
        if rtype == 1 && rdlen == 4 {
            return Some(IpAddr::from([
                msg[rdata],
                msg[rdata + 1],
                msg[rdata + 2],
                msg[rdata + 3],
            ]));
        }
        pos = rdata + rdlen;
    }
    None
}

/// 跳过 DNS 名称字段（含 0xC0 压缩指针），返回下一个字段的偏移
fn skip_dns_name(msg: &[u8], mut pos: usize) -> Option<usize> {
    loop {
        let len = *msg.get(pos)? as usize;
        if len == 0 {
            return Some(pos + 1);
        }
        if len & 0xC0 == 0xC0 {
            return Some(pos + 2); // 压缩指针占 2 字节
        }
        pos += 1 + len;
        if pos > msg.len() {
            return None;
        }
    }
}

/// 从 URL 中取 (主机, 端口)，缺省端口按 https/http 推断
pub fn host_port_of(url: &str) -> Option<(String, u16)> {
    let parsed = tauri::Url::parse(url).ok()?;
    let host = parsed.host_str()?.to_string();
    let port = parsed.port_or_known_default()?;
    Some((host, port))
}

/// 若主机名可解析（带缓存/重试），把解析结果钉到 reqwest 客户端上，
/// 使该客户端的请求完全绕开系统 DNS；局域网 IP / 解析失败时原样返回。
pub fn pin_builder(
    builder: reqwest::ClientBuilder,
    host: &str,
    port: u16,
) -> reqwest::ClientBuilder {
    if is_ip_literal(host) {
        return builder;
    }
    match resolve_addr(host, port) {
        Some(addr) => builder.resolve(host, addr),
        None => builder,
    }
}

/// 阻塞版客户端构建器同样钉 IP（供 reqwest::blocking 客户端使用）
pub fn pin_builder_blocking(
    builder: reqwest::blocking::ClientBuilder,
    host: &str,
    port: u16,
) -> reqwest::blocking::ClientBuilder {
    if is_ip_literal(host) {
        return builder;
    }
    match resolve_addr(host, port) {
        Some(addr) => builder.resolve(host, addr),
        None => builder,
    }
}

/// 预热/校验某个地址的主机解析（供前端在传输层失败时调用）。
/// 解析成功即会刷新系统 DNS 缓存为正向，随后由 plugin-http 发起的请求可命中缓存。
/// 返回解析到的 IP。
#[tauri::command]
pub async fn nas_resolve(url: String) -> Result<String, String> {
    let (host, port) = host_port_of(&url).ok_or_else(|| format!("地址无效: {url}"))?;
    let task_host = host.clone();
    let resolved = tauri::async_runtime::spawn_blocking(move || resolve_addr(&task_host, port))
        .await
        .map_err(|e| format!("解析任务失败: {e}"))?;
    resolved
        .map(|a| a.ip().to_string())
        .ok_or_else(|| format!("DNS 解析失败: 无法解析 {host}"))
}
