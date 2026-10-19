//! 应用内 NAS 请求代理：共享「按主机钉 IP」的 reqwest 客户端。
//!
//! 为什么需要它：`tauri-plugin-http` 每次 fetch 都新建一个 reqwest Client（无连接池、
//! 无 DNS 缓存），且完全依赖系统解析器；而本环境里系统解析器对 FN Connect 域名会
//! **间歇性返回 NXDOMAIN**（内网 DNS 与公共 DNS 混配所致），浏览器则因为复用长连接 /
//! 自有 DNS 路径而不受影响 —— 这就是「应用报错、原版网页同时正常」的原因。
//!
//! 本模块把解题搬到可控的客户端上：解析结果钉进客户端（`ClientBuilder::resolve`），
//! 系统解析失败时走 DoH（IP 字面量端点）兜底，前端在 plugin-http 传输层失败时用它重试。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

/// 共享客户端重建间隔（与 DNS 缓存 TTL 对齐：中继域名 IP 会轮换，需定期重钉）
const CLIENT_TTL: Duration = Duration::from_secs(300);

/// 取（按主机缓存的）共享 HTTP 客户端：把该主机解析结果钉住，绕开系统 DNS。
/// 每主机缓存、超期重建以适配中继 IP 轮换。
pub fn shared_client(url: &str) -> reqwest::Client {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, reqwest::Client)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let host_port = crate::dns::host_port_of(url);
    let key = host_port
        .as_ref()
        .map(|(h, p)| format!("{h}:{p}"))
        .unwrap_or_default();

    if let Ok(map) = cache.lock() {
        if let Some((at, client)) = map.get(&key) {
            if at.elapsed() < CLIENT_TTL {
                return client.clone();
            }
        }
    }

    let builder = reqwest::Client::builder()
        .user_agent(crate::BROWSER_UA)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        // NAS 自签/私有 CA 证书（如 fn Connect 的 *.fnos.net），放开证书与主机名校验
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true);
    let builder = match host_port {
        Some((host, port)) => crate::dns::pin_builder(builder, &host, port),
        None => builder,
    };
    let client = builder.build().expect("构建 HTTP 客户端失败");
    if let Ok(mut map) = cache.lock() {
        map.insert(key, (Instant::now(), client.clone()));
    }
    client
}

/// 单次请求的响应：状态码 + 文本响应体（前端据此还原 Response）
#[derive(serde::Serialize)]
pub struct NasHttpResponse {
    pub status: u16,
    pub body: String,
}

/// 用共享客户端转发一次 HTTP 请求。
/// 由前端在 `plugin-http` 传输层失败（DNS/连接类错误）时调用兜底：
/// 该客户端已把主机解析结果钉住，不依赖系统解析器，因此不受 DNS 抖动影响。
#[tauri::command]
pub async fn nas_http(
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
    timeout_ms: Option<u64>,
) -> Result<NasHttpResponse, String> {
    let parsed_method = reqwest::Method::from_bytes(method.to_uppercase().as_bytes())
        .map_err(|_| format!("非法请求方法: {method}"))?;

    let mut header_map = HeaderMap::new();
    for (k, v) in headers {
        let name = HeaderName::from_bytes(k.as_bytes()).map_err(|_| format!("非法请求头: {k}"))?;
        let value = HeaderValue::from_str(&v).map_err(|_| format!("非法请求头值: {k}"))?;
        header_map.append(name, value);
    }

    let mut request = shared_client(&url)
        .request(parsed_method, &url)
        .headers(header_map)
        // 请求总时长上限（连接超时由共享客户端的 connect_timeout 控制）
        .timeout(Duration::from_millis(timeout_ms.unwrap_or(8000)));
    if let Some(body) = body {
        request = request.body(body);
    }

    let resp = request.send().await.map_err(|e| format!("请求失败: {e}"))?;
    let status = resp.status().as_u16();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("读取响应失败: {e}"))?;
    Ok(NasHttpResponse { status, body })
}
