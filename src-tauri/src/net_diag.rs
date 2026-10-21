//! 网络诊断命令：登录失败（"error sending request" 类传输层错误）时，从应用进程内
//! 对目标 URL 做一次完整探测——DNS 解析、严格/跳过证书校验两次请求、重定向链记录。
//! 在应用进程内执行，DNS/系统代理/证书信任都与用户真实环境一致，便于精确定位。

use std::net::ToSocketAddrs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;

/// 单次请求尝试结果
#[derive(Serialize)]
pub struct ProbeAttempt {
    /// 最终响应状态码（跟随重定向后）
    pub status: Option<u16>,
    /// 最终落地的 URL（重定向链终点）
    pub final_url: Option<String>,
    /// 重定向跳数记录，每跳 "状态码 目标URL"
    pub hops: Vec<String>,
    /// 失败时的错误链（reqwest → hyper → 底层原因，如证书/代理/DNS）
    pub errors: Vec<String>,
}

/// 探测结果
#[derive(Serialize)]
pub struct NetProbe {
    pub host: String,
    pub port: u16,
    /// 系统解析到的 IP 列表
    pub ips: Vec<String>,
    pub resolve_error: Option<String>,
    /// 严格证书校验（与默认请求行为一致）
    pub strict: ProbeAttempt,
    /// 跳过证书/主机名校验
    pub lax: ProbeAttempt,
}

fn build_client(danger: bool, hops: Arc<Mutex<Vec<String>>>) -> reqwest::Client {
    let builder = reqwest::Client::builder()
        .user_agent(crate::BROWSER_UA)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() > 10 {
                attempt.error("重定向超过 10 次")
            } else {
                hops.lock().unwrap().push(format!(
                    "{} {}",
                    attempt.status().as_u16(),
                    attempt.url()
                ));
                attempt.follow()
            }
        }));
    let builder = if danger {
        builder
            .danger_accept_invalid_certs(true)
            .danger_accept_invalid_hostnames(true)
    } else {
        builder
    };
    builder.build().expect("构建 HTTP 客户端失败")
}

async fn attempt(url: String, danger: bool) -> ProbeAttempt {
    let hops: Arc<Mutex<Vec<String>>> = Arc::default();
    let client = build_client(danger, hops.clone());
    let result = client
        .get(&url)
        .header("Cookie", crate::relay::base_cookie(&url))
        .send()
        .await;
    match result {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let final_url = resp.url().to_string();
            // 读走 body 释放连接（诊断不关心内容）
            let _ = resp.text().await;
            ProbeAttempt {
                status: Some(status),
                final_url: Some(final_url),
                hops: hops.lock().unwrap().clone(),
                errors: vec![],
            }
        }
        Err(e) => {
            let mut errors = vec![e.to_string()];
            let mut src = std::error::Error::source(&e);
            while let Some(s) = src {
                errors.push(s.to_string());
                src = s.source();
            }
            ProbeAttempt {
                status: None,
                final_url: None,
                hops: hops.lock().unwrap().clone(),
                errors,
            }
        }
    }
}

/// 对指定 URL 做连通性探测。
#[tauri::command]
pub async fn net_probe(url: String) -> Result<NetProbe, String> {
    let parsed = reqwest::Url::parse(&url).map_err(|e| format!("URL 无效: {e}"))?;
    let host = parsed.host_str().ok_or("URL 缺少主机名")?.to_string();
    let port = parsed.port_or_known_default().ok_or("无法确定端口")?;

    // 阻塞式系统解析（诊断命令，毫秒级可接受）
    let (ips, resolve_error) = match (host.as_str(), port).to_socket_addrs() {
        Ok(iter) => (iter.map(|a| a.ip().to_string()).collect(), None),
        Err(e) => (vec![], Some(e.to_string())),
    };

    let strict = attempt(url.clone(), false).await;
    let lax = attempt(url, true).await;

    Ok(NetProbe {
        host,
        port,
        ips,
        resolve_error,
        strict,
        lax,
    })
}
