//! 局域网服务器发现（mDNS / DNS-SD）。
//!
//! 对齐官方飞牛音乐 App 的实现：浏览 `_trim_music._tcp` 服务，
//! 由 mDNS 的 SRV/A 记录解析出设备主机地址与端口，仅做本地发现，不涉及登录。
//! 发现结果返回给前端展示，用户选中后回填服务器地址。

use std::collections::HashSet;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use serde::Serialize;

/// 飞牛音乐服务的 mDNS 服务类型（与官方 App 一致）
const MUSIC_SERVICE_TYPE: &str = "_trim_music._tcp.local.";

/// 默认发现时长：覆盖一次 mDNS 查询与设备应答
const DEFAULT_TIMEOUT_MS: u64 = 4000;

/// 一个已发现的飞牛音乐服务器
#[derive(Debug, Clone, Serialize)]
pub struct DiscoveredServer {
    /// 设备/服务名（取自 mDNS 服务实例名）
    pub name: String,
    /// 主机名（如 nas.local）
    pub host: String,
    /// 建议回填的服务器地址（http(s)://ip:port）
    pub url: String,
    /// 服务端口
    pub port: u16,
}

/// 浏览局域网内的飞牛音乐服务器。
///
/// 前端通过 `invoke("discover_servers", { timeoutMs })` 调用；
/// 内部把阻塞式 mDNS 浏览放到阻塞线程池，避免占用 async 运行时线程。
#[tauri::command]
pub async fn discover_servers(timeout_ms: Option<u64>) -> Result<Vec<DiscoveredServer>, String> {
    let timeout = Duration::from_millis(timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS).clamp(500, 15000));
    tauri::async_runtime::spawn_blocking(move || discover_blocking(timeout))
        .await
        .map_err(|e| format!("发现任务执行失败: {e}"))?
}

/// 同步执行一次 mDNS 浏览，收集 `ServiceResolved` 事件直到超时。
fn discover_blocking(timeout: Duration) -> Result<Vec<DiscoveredServer>, String> {
    let daemon = ServiceDaemon::new().map_err(|e| format!("mDNS 初始化失败: {e}"))?;
    let receiver = daemon
        .browse(MUSIC_SERVICE_TYPE)
        .map_err(|e| format!("mDNS 浏览失败: {e}"))?;

    let deadline = Instant::now() + timeout;
    let mut servers: Vec<DiscoveredServer> = Vec::new();
    // 同一设备可能重复上报（多网卡/多次应答），按 IP + 端口去重
    let mut seen: HashSet<(Ipv4Addr, u16)> = HashSet::new();

    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match receiver.recv_timeout(left) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let port = info.get_port();
                let Some(ip) = pick_ipv4(info.get_addresses_v4()) else {
                    continue;
                };
                if !seen.insert((ip, port)) {
                    continue;
                }
                servers.push(DiscoveredServer {
                    name: display_name(info.get_fullname()),
                    host: info.get_hostname().trim_end_matches('.').to_string(),
                    url: format!("{}://{}:{}", scheme_for_port(port), ip, port),
                    port,
                });
            }
            Ok(_) => {}
            Err(_) => break, // 超时或通道关闭
        }
    }

    let _ = daemon.stop_browse(MUSIC_SERVICE_TYPE);
    let _ = daemon.shutdown();
    servers.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(servers)
}

/// 从解析出的地址集合中挑选一个 IPv4：优先内网地址，其次任意地址。
fn pick_ipv4(ips: HashSet<Ipv4Addr>) -> Option<Ipv4Addr> {
    let mut ips: Vec<Ipv4Addr> = ips.into_iter().collect();
    ips.sort();
    ips.iter()
        .copied()
        .find(|ip| ip.is_private())
        .or_else(|| ips.first().copied())
}

/// 根据端口推断访问协议：HTTPS 默认端口用 https，其余按 http 处理。
fn scheme_for_port(port: u16) -> &'static str {
    match port {
        443 | 5667 | 8001 => "https",
        _ => "http",
    }
}

/// 从 mDNS 全名中提取设备名：
/// `客厅._trim_music._tcp.local.` → `客厅`（并还原转义空格）。
fn display_name(fullname: &str) -> String {
    let name = fullname
        .split("._trim_music")
        .next()
        .unwrap_or(fullname)
        .trim_end_matches('.');
    name.replace("\\032", " ")
}
