//! FN Connect 中继准入 cookie（`mode=relay`）的探测、缓存与自动写入。
//!
//! 外网经 FN Connect 域名（`*.fnos.net` 等）访问时，中继边缘网关要求请求携带
//! `mode=relay`（HttpOnly）才把请求转发进 NAS 隧道，否则一律 302 到门户落地页
//! （外网 SSO 弹窗白屏即由此而来）；局域网直连（IP/自建域名）不需要它。
//!
//! 该 cookie 不经任何页面 JS 写入——三套前端包（fn Connect 门户 / fnOS 桌面 /
//! 飞牛音乐 web）中都不存在 `mode=relay` 字面量，且响应头带 `HttpOnly`；
//! 它由网关在请求的 `Referer` 不落在中继域名家族时，用 `Set-Cookie` 下发
//! （实测：`Referer: https://fnos.net/` → `Set-Cookie: mode=relay; Path=/; HttpOnly`）。
//! 因此桌面端需主动向网关探测获取，再自动写入 Rust 侧 API 请求与 SSO 登录窗口。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// FN Connect 中继域名家族（fnOS 官方远程访问域名）
const RELAY_SUFFIXES: &[&str] = &["fnos.net", "5ddd.com", "trzznas.com"];

/// 网关实测下发的准入取值；探测失败时作为兜底值
const FALLBACK_RELAY_VALUE: &str = "relay";

/// 触发网关下发准入 cookie 的门户来源（Referer 只要不落在中继域名家族即可）
const PORTAL_REFERER: &str = "https://fnos.net/";

/// 中继准入取值缓存：key = 主机名（小写），value = `mode` 的取值
fn cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 取 URL 的主机名（小写归一）；非完整 URL 或缺少主机名时返回 None
pub fn host_of(url: &str) -> Option<String> {
    tauri::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
}

/// 主机名是否属于 FN Connect 中继域名家族
pub fn is_relay_host(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    RELAY_SUFFIXES
        .iter()
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

/// URL 是否经 FN Connect 中继访问
pub fn is_relay_url(url: &str) -> bool {
    host_of(url).is_some_and(|h| is_relay_host(&h))
}

/// 读取已缓存的中继准入取值；未探测过时返回兜底值
pub fn relay_value(host: &str) -> String {
    cache()
        .lock()
        .ok()
        .and_then(|m| m.get(&host.to_ascii_lowercase()).cloned())
        .unwrap_or_else(|| FALLBACK_RELAY_VALUE.to_string())
}

/// 从 `Set-Cookie` 头中解析 `mode=<value>`
fn parse_mode_cookie(raw: &str) -> Option<String> {
    let kv = raw.split(';').next()?.trim();
    let (name, value) = kv.split_once('=')?;
    let value = value.trim();
    if name.trim().eq_ignore_ascii_case("mode") && !value.is_empty() {
        Some(value.to_string())
    } else {
        None
    }
}

/// 向中继网关探测准入 cookie：携带门户 Referer、禁用重定向后读取 `Set-Cookie`。
/// 成功则写入缓存并返回；失败回退到（并返回）兜底值 `relay`。
pub async fn fetch_relay_cookie(url: &str) -> String {
    let Some(parsed) = tauri::Url::parse(url).ok() else {
        return FALLBACK_RELAY_VALUE.to_string();
    };
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return FALLBACK_RELAY_VALUE.to_string();
    };
    // 探测站点根路径即可（网关按 Referer 判定是否下发，与具体路径无关）
    let mut origin = parsed.clone();
    origin.set_path("/");
    origin.set_query(None);
    origin.set_fragment(None);

    if let Some(value) = probe_gateway(origin.as_str()).await {
        if let Ok(mut map) = cache().lock() {
            map.insert(host, value.clone());
        }
        return value;
    }
    relay_value(&host)
}

/// 单次探测：带门户 Referer 请求网关，读取 `Set-Cookie: mode=...`；失败返回 None
async fn probe_gateway(url: &str) -> Option<String> {
    let client = reqwest::Client::builder()
        .user_agent(crate::BROWSER_UA)
        // fn Connect 的 *.fnos.net 证书由飞牛私有 CA 签发，需放开校验
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(10))
        .build()
        .ok()?;
    let resp = client
        .get(url)
        .header("Referer", PORTAL_REFERER)
        .send()
        .await
        .ok()?;
    resp.headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(parse_mode_cookie)
}

/// 组装 NAS 请求的基础 Cookie。
/// 中继域名自动追加 `mode=relay` 准入项；局域网直连（IP/DDNS）不含该项。
pub fn base_cookie(url: &str) -> String {
    match host_of(url) {
        Some(host) if is_relay_host(&host) => {
            format!("mode={}; language=zh-CN", relay_value(&host))
        }
        _ => "language=zh-CN".to_string(),
    }
}

/// 组装完整的 NAS 请求 Cookie（基础 Cookie + 登录令牌 music-token）
pub fn nas_cookie(token: &str, url: &str) -> String {
    format!("{}; music-token={token}", base_cookie(url))
}
