//! 服务器任务列表（`/music/api/v1/task/list`）轮询骨架。
//!
//! 为什么放 Rust 端：WebView 隐藏 / 最小化时 Chromium 会把前端定时器节流到分钟级，
//! 常驻主进程的 tokio 循环不受影响，因此轮询与结果推送都在后端完成。
//!
//! 现状（骨架）：该接口的响应结构尚未确认（疑似服务器刮削相关事件），
//! 因此**不做结构化解析**——用 `serde_json::Value` 原样透传，通过
//! `task-list-update` 事件推给前端，前端只存不渲染。
//!
//! 鉴权：请求复用 `nas_http::shared_client`（连接池 + 主机解析钉住 + 中继 mode cookie）
//! 与 `relay::nas_cookie`（music-token），并按 web 端 `authx` 规则补签名头；
//! 命中 HTTP 401 或返回体 code=120001（未登录）时**自行停止轮询**，
//! 交给前端既有的全局 401 登出流程处理。

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::Emitter;

/// 轮询间隔（唯一常量，便于调整）
const TASK_POLL_INTERVAL: Duration = Duration::from_secs(10);

/// 推送前端的事件名
const TASK_LIST_EVENT: &str = "task-list-update";

/// 服务端「未登录 / 登录失效」错误码（对齐前端 resCode.ts 的 ResCode.Unauthorized）
const UNAUTHORIZED_CODE: i64 = 120001;

/// 请求路径（相对 `/music/api/v1` 前缀）
const TASK_LIST_PATH: &str = "/music/api/v1/task/list";

/// authx 签名密钥（与前端 src/api/authx.ts 的 SIGN_SECRET 一致）
const SIGN_SECRET: &str = "NDzZTVxnRKP8Z0jXg1VAMonaG8akvh";

/// 任务列表轮询的宿主状态：保存当前运行中轮询任务的取消信号。
/// `None` 表示未运行；重复 start 时先取出旧的并置取消位。
#[derive(Default)]
pub struct TaskPollHost(pub Mutex<Option<Arc<AtomicBool>>>);

/// 一次请求的结果：鉴权失效 → 停止轮询；其它错误 → 记日志继续
enum FetchError {
    /// HTTP 401 或返回体表示未登录
    Unauthorized,
    /// 网络 / 解析类错误（不致命）
    Other(String),
}

/* ==================== 命令 ==================== */

/// 启动任务列表轮询（重复调用会先停掉旧轮询再起新的）。
#[tauri::command]
pub fn task_watch_start(
    app: tauri::AppHandle,
    state: tauri::State<'_, TaskPollHost>,
    server_url: String,
    token: String,
) -> Result<(), String> {
    if server_url.trim().is_empty() || token.is_empty() {
        return Err("缺少服务器地址或登录令牌".into());
    }
    // 先停旧的（置取消位并清空句柄），确保不泄漏
    stop_current(&state);

    let cancel = Arc::new(AtomicBool::new(false));
    *state.0.lock().unwrap() = Some(cancel.clone());

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        poll_loop(app, server_url, token, cancel).await;
    });
    Ok(())
}

/// 停止任务列表轮询
#[tauri::command]
pub fn task_watch_stop(state: tauri::State<'_, TaskPollHost>) -> Result<(), String> {
    stop_current(&state);
    Ok(())
}

/// 停止当前轮询（若有）：置取消位，旧循环会在下个检查点自行退出
fn stop_current(state: &tauri::State<'_, TaskPollHost>) {
    if let Some(flag) = state.0.lock().unwrap().take() {
        flag.store(true, Ordering::SeqCst);
    }
}

/* ==================== 轮询循环 ==================== */

/// 轮询主循环：每 `TASK_POLL_INTERVAL` 请求一次 task/list 并推送前端。
/// 请求失败只记日志、下个周期继续；鉴权失效则立即返回（停止轮询）。
async fn poll_loop(
    app: tauri::AppHandle,
    server_url: String,
    token: String,
    cancel: Arc<AtomicBool>,
) {
    let url = format!("{}{TASK_LIST_PATH}", server_url.trim_end_matches('/'));
    loop {
        if cancel.load(Ordering::SeqCst) {
            return;
        }
        // TODO: 窗口隐藏 / 最小化时可暂停轮询以省电（WebView 隐藏时任务列表无需刷新）
        match fetch_once(&url, &server_url, &token).await {
            Ok(body) => {
                if cancel.load(Ordering::SeqCst) {
                    return;
                }
                // 响应结构未知：原样透传（JSON 解析失败时按字符串透传，便于后续确认结构）
                let payload = serde_json::from_str::<serde_json::Value>(&body)
                    .unwrap_or(serde_json::Value::String(body));
                let _ = app.emit(TASK_LIST_EVENT, payload);
            }
            Err(FetchError::Unauthorized) => {
                eprintln!("[task-poll] 鉴权失效（HTTP 401 / 未登录），停止轮询");
                return; // 交给前端全局 401 登出流程
            }
            Err(FetchError::Other(msg)) => {
                eprintln!("[task-poll] 本轮请求失败，下个周期重试: {msg}");
            }
        }
        // 可中断的周期等待：阻塞 sleep 放到 blocking 线程池，避免占用 async 执行器线程
        let flag = cancel.clone();
        let cancelled =
            tauri::async_runtime::spawn_blocking(move || wait_or_cancel(&flag, TASK_POLL_INTERVAL))
                .await
                .unwrap_or(true);
        if cancelled {
            return;
        }
    }
}

/// 分段等待至多 `duration`，期间检测取消位；返回 true 表示被取消（调用方应退出）
fn wait_or_cancel(cancel: &AtomicBool, duration: Duration) -> bool {
    const STEP: Duration = Duration::from_millis(200);
    let start = Instant::now();
    while start.elapsed() < duration {
        if cancel.load(Ordering::SeqCst) {
            return true;
        }
        let remaining = duration.saturating_sub(start.elapsed());
        std::thread::sleep(STEP.min(remaining));
    }
    cancel.load(Ordering::SeqCst)
}

/* ==================== 单次请求 ==================== */

/// 单次请求 task/list，返回原始响应体文本。
/// 复用共享客户端（连接池 + 主机解析钉住 + 中继 mode cookie），携带 authx 签名与 music-token。
async fn fetch_once(url: &str, server_url: &str, token: &str) -> Result<String, FetchError> {
    let client = crate::nas_http::shared_client(url);
    let resp = client
        .get(url)
        .header("authx", build_authx(url))
        .header("Accept", "*/*")
        .header("Accept-Language", "zh-CN")
        .header(
            "Referer",
            format!("{}/music/login", server_url.trim_end_matches('/')),
        )
        .header("Cookie", crate::relay::nas_cookie(token, url))
        .send()
        .await
        .map_err(|e| FetchError::Other(format!("请求失败: {e}")))?;

    let status = resp.status().as_u16();
    let body = resp
        .text()
        .await
        .map_err(|e| FetchError::Other(format!("读取响应失败: {e}")))?;

    if status == 401 {
        return Err(FetchError::Unauthorized);
    }
    // 返回体形如 { code, msg, data }：code=120001 即登录失效
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&body) {
        if value.get("code").and_then(|c| c.as_i64()) == Some(UNAUTHORIZED_CODE) {
            return Err(FetchError::Unauthorized);
        }
    }
    Ok(body)
}

/// 构建 authx 签名头（复刻前端 src/api/authx.ts）。
/// GET 无查询参数时 bodyHash = md5(decodeURIComponent("")) = md5("")。
fn build_authx(url: &str) -> String {
    let pathname = tauri::Url::parse(url)
        .map(|u| u.path().to_string())
        .unwrap_or_else(|_| TASK_LIST_PATH.to_string());
    let timestamp = now_ms();
    let nonce = 100_000 + (next_nonce() % 900_000);
    let body_hash = md5::hex("");
    // 与 web 端 [SECRET, pathname, nonce, timestamp, bodyHash, apiKey=""].join("_") 等价
    let sign_str = format!("{SIGN_SECRET}_{pathname}_{nonce}_{timestamp}_{body_hash}_");
    format!(
        "nonce={nonce}&timestamp={timestamp}&sign={}",
        md5::hex(&sign_str)
    )
}

/// 当前毫秒时间戳（Unix epoch）
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 6 位随机数取值（nonce）：无 rand 依赖，用进程内计数器扰动毫秒
fn next_nonce() -> u64 {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    now_ms().wrapping_add((n as u64).wrapping_mul(2_654_435_761))
}

/* ==================== md5（内联实现，避免改动 Cargo.toml） ==================== */

/// 极简 MD5（RFC 1321）：仅用于 authx 签名串摘要
mod md5 {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    /// 计算 MD5 并返回 32 位小写十六进制串
    pub fn hex(input: &str) -> String {
        let msg = input.as_bytes();
        let mut a0: u32 = 0x67452301;
        let mut b0: u32 = 0xefcdab89;
        let mut c0: u32 = 0x98badcfe;
        let mut d0: u32 = 0x10325476;

        // padding：0x80 + 0x00 使长度 ≡ 56 (mod 64)，末尾 8 字节为原始 bit 长度（小端）
        let mut padded = msg.to_vec();
        let bit_len = (msg.len() as u64).wrapping_mul(8);
        padded.push(0x80);
        while padded.len() % 64 != 56 {
            padded.push(0);
        }
        padded.extend_from_slice(&bit_len.to_le_bytes());

        for chunk in padded.chunks(64) {
            let mut m = [0u32; 16];
            for (i, w) in m.iter_mut().enumerate() {
                let b = &chunk[i * 4..i * 4 + 4];
                *w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            }
            let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
            for i in 0..64 {
                let (f, g) = match i {
                    0..=15 => ((b & c) | ((!b) & d), i),
                    16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                    32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                    _ => (c ^ (b | (!d)), (7 * i) % 16),
                };
                let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
                let tmp = d;
                d = c;
                c = b;
                b = b.wrapping_add(sum.rotate_left(S[i]));
                a = tmp;
            }
            a0 = a0.wrapping_add(a);
            b0 = b0.wrapping_add(b);
            c0 = c0.wrapping_add(c);
            d0 = d0.wrapping_add(d);
        }

        let mut out = String::with_capacity(32);
        for v in [a0, b0, c0, d0] {
            for byte in v.to_le_bytes() {
                out.push_str(&format!("{byte:02x}"));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::md5;

    /// MD5 标准测试向量（校验内联实现正确性）
    #[test]
    fn md5_known_vectors() {
        assert_eq!(md5::hex(""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5::hex("abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5::hex("The quick brown fox jumps over the lazy dog"),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }
}
