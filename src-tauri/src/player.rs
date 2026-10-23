//! 原生音频播放引擎（方案 A）：
//! - 音频完全在主进程解码/输出（symphonia 解码 + rodio 输出），窗口隐藏/最小化不影响播放
//! - 数据：reqwest blocking 携带 music-token 从 NAS 拉流（webview 无 NAS cookie，不能直连），
//!   seek 通过 HTTP Range 任意跳取
//! - 冷门格式（ape/wv/tak/tta/dsf/dff/cue/aiff）本地解不了 → 走服务端转码会话
//!   （POST /track/transcode 起 flac 转码任务 + 10s 心跳保活 + 退出时 quit，随后仍从
//!   /track/stream?guid= 取流）——与原版 web 的三接口协议一致
//! - 事件：`player-state`（loading/playing/paused/stopped/ended/error）+
//!   `player-progress`（约 400ms 一帧，仅播放中）
//!
//! 生命周期：每首歌一组「取流线程 + 解码线程 + 转码心跳线程」，由 SourceShared.cancel
//! 终止；rodio Player（播放队列）全局唯一，切歌时 clear() 重建队列；generation 防止旧线程把残余
//! 样本写进新队列。
//!
//! 缓冲模型：窗口式缓冲 `data` 覆盖文件字节区间 [base, base+len)。
//! seek 跳到未下载位置时，取流线程以目标为新的 base 重发 Range 请求并清空缓冲。

use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use symphonia::core::codecs::audio::{AudioDecoderOptions, CODEC_ID_NULL_AUDIO};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSource;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, Timestamp};
use tauri::{Emitter, Manager};

/// 本地（symphonia）解不了的格式 → 服务端转码成 flac。
/// 与原版 web 的 cm 集合一致（ape/cue/dff/dsd/dsf/tak/tta/wv），另补 aiff。
const NEEDS_TRANSCODE: &[&str] = &[
    "ape", "wv", "tak", "tta", "dff", "dsf", "dsd", "cue", "aiff", "aif",
];

/// 转码输出参数（原版 eh(quality)：flac 320kbps 双声道）
fn transcode_output() -> serde_json::Value {
    serde_json::json!({ "codec": "flac", "bitrate": 320, "channel": 2, "start": 0 })
}
/// 原版心跳间隔 10s
const TRANSCODE_HEARTBEAT_SECS: u64 = 10;

/* ==================== 请求参数 / 事件载荷 ==================== */

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadTrackRequest {
    /// NAS 源站（如 http://192.168.1.125:5666）
    pub server_url: String,
    pub token: String,
    pub guid: String,
    /// audioSpec.format（小写扩展名，如 mp3/flac/ape），用于判定是否需要转码
    #[serde(default)]
    pub format: String,
    /// 展示信息（转码后 symphonia 读不到原标签，以这里传的为准）
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    /// 专辑封面标识（用于系统媒体会话封面；空表示无封面）
    #[serde(default)]
    pub cover_id: String,
    /// 毫秒；转码流 n_frames 可能不准，前端已知时长时传
    #[serde(default)]
    pub duration_ms: Option<f64>,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum PlayState {
    Loading,
    Playing,
    Paused,
    Stopped,
    Ended,
    Error,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StatePayload {
    pub state: PlayState,
    pub guid: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// 秒
    pub position: f64,
    /// 秒（未知为 0）
    pub duration: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProgressPayload {
    pub guid: String,
    pub position: f64,
    pub duration: f64,
    /// 已缓冲（已下载）到的时间点，秒；总字节未知时退化为 position（近似值）
    pub buffered: f64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StatusPayload {
    pub state: PlayState,
    pub guid: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub position: f64,
    pub duration: f64,
    pub volume: f32,
}

/* ==================== 网络字节源（窗口缓冲 + Range 随机访问） ==================== */

#[derive(Default)]
struct BufState {
    /// 当前缓冲覆盖的文件起始偏移
    base: u64,
    data: Vec<u8>,
    /// 本次响应体已读完（即数据到文件尾）
    eof: bool,
    err: Option<String>,
    /// 文件总长（Content-Range/Content-Length；未知 None）
    total: Option<u64>,
    /// 服务器是否支持 Range（206 探测结果；true 时可跳转/续传）
    range_ok: bool,
    /// 已下载字节高水位（窗口末端偏移的最大值）。seek 回跳会重置窗口起点，
    /// 用高水位估算「已缓存」时长，避免进度条缓存段在回跳时倒退。
    high: u64,
}

/// 取流线程与解码线程之间的共享缓冲。
/// - 解码线程 `read()`：缓冲区没数据就阻塞等（200ms 步进检查 cancel）
/// - 解码线程 `seek()`：目标不在缓冲内时把 `required` 置为目标并等待
/// - 取流线程：从 `required` 发起请求（>0 带 Range），写满缓冲；发现 `required`
///   超出当前响应覆盖位置时清空缓冲、以 required 为新 base 重发
struct SourceShared {
    buf: Mutex<BufState>,
    cv: Condvar,
    required: AtomicU64,
    cancel: AtomicBool,
}

impl SourceShared {
    fn new() -> Self {
        Self {
            buf: Mutex::new(BufState::default()),
            cv: Condvar::new(),
            required: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
        }
    }

    fn set_err(&self, msg: String) {
        let mut st = self.buf.lock().unwrap();
        if st.err.is_none() {
            st.err = Some(msg);
        }
        self.cv.notify_all();
    }

    fn cancel(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

/// symphonia MediaSource 实现（Read + Seek，阻塞式）
struct NetSource {
    shared: Arc<SourceShared>,
    pos: u64,
}

impl NetSource {
    /// 等待 pos 起至少 n 字节可用；返回可用字节数（0 = EOF）
    fn wait_available(&self, n: usize) -> std::io::Result<usize> {
        loop {
            if self.shared.cancel() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    "playback cancelled",
                ));
            }
            let st = self.shared.buf.lock().unwrap();
            let have = st.base + st.data.len() as u64;
            if self.pos >= st.base && self.pos < have {
                return Ok(((have - self.pos) as usize).min(n));
            }
            if st.eof {
                return Ok(0);
            }
            if let Some(e) = st.err.clone() {
                return Err(std::io::Error::other(e));
            }
            let (guard, _t) = self
                .shared
                .cv
                .wait_timeout(st, Duration::from_millis(200))
                .unwrap();
            drop(guard);
        }
    }

    /// 等待 seek 目标的数据可用（目标已在缓冲 → 立即；否则取流线程 Range 跳取）
    fn wait_seek_target(&self, target: u64) -> std::io::Result<()> {
        {
            let st = self.shared.buf.lock().unwrap();
            let end = st.base + st.data.len() as u64;
            // 已下载完（eof）时允许定位到文件末尾（读到这里即自然结束）
            let reachable = target < end || (st.eof && target <= end);
            if target >= st.base && reachable {
                return Ok(());
            }
        }
        self.shared.required.store(target, Ordering::SeqCst);
        self.shared.cv.notify_all();
        loop {
            if self.shared.cancel() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    "playback cancelled",
                ));
            }
            let st = self.shared.buf.lock().unwrap();
            let end = st.base + st.data.len() as u64;
            if target >= st.base && target < end {
                return Ok(());
            }
            if let Some(e) = st.err.clone() {
                return Err(std::io::Error::other(e));
            }
            if st.eof {
                // 响应读完仍没到目标：若目标在 base 之前（向后 seek 且缓冲已被
                // 前一次跳转清掉），取流线程还会以 required 重发；这里继续等
                if target >= st.base {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "seek 超出文件范围",
                    ));
                }
            }
            drop(st);
            std::thread::sleep(Duration::from_millis(30));
        }
    }
}

impl Read for NetSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let avail = self.wait_available(buf.len())?;
        if avail == 0 {
            return Ok(0);
        }
        let st = self.shared.buf.lock().unwrap();
        let start = (self.pos - st.base) as usize;
        let n = (st.data.len() - start).min(buf.len());
        buf[..n].copy_from_slice(&st.data[start..start + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for NetSource {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let target = match pos {
            SeekFrom::Start(n) => n,
            SeekFrom::Current(n) => {
                if n >= 0 {
                    self.pos.saturating_add(n as u64)
                } else {
                    self.pos.saturating_sub((-n) as u64)
                }
            }
            SeekFrom::End(n) => {
                let base = self.shared.buf.lock().unwrap().total.ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::Unsupported,
                        "流长度未知，无法从尾部定位",
                    )
                })?;
                if n >= 0 {
                    base.saturating_add(n as u64)
                } else {
                    base.saturating_sub((-n) as u64)
                }
            }
        };
        self.wait_seek_target(target)?;
        self.pos = target;
        Ok(target)
    }
}

impl MediaSource for NetSource {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        self.shared.buf.lock().unwrap().total
    }
}

/// 转码会话一次性客户端（NAS 自签/私有 CA 证书，https 下跳过 TLS 校验；
/// 并把主机解析结果钉住，规避系统 DNS 间歇失败）
fn transcode_client(url: &str) -> reqwest::blocking::Client {
    let builder = reqwest::blocking::Client::builder()
        .user_agent(crate::BROWSER_UA)
        .connect_timeout(Duration::from_secs(10))
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true);
    let builder = match crate::dns::host_port_of(url) {
        Some((host, port)) => crate::dns::pin_builder_blocking(builder, &host, port),
        None => builder,
    };
    builder.build().expect("构建 HTTP 客户端失败")
}

/// 本地缓存文件的 symphonia MediaSource（命中缓存时使用：无网络、seek 即时）
struct FileSource {
    file: std::fs::File,
    len: u64,
}

impl FileSource {
    fn open(path: &std::path::Path) -> std::io::Result<FileSource> {
        let file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        Ok(FileSource { file, len })
    }
}

impl Read for FileSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(buf)
    }
}

impl Seek for FileSource {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(pos)
    }
}

impl MediaSource for FileSource {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

/// 取流线程：流式拉取写缓冲（不缓存整首，边下边播）。
/// - 消费者 seek 超出缓冲窗口 → 清空缓冲、以目标为起点发 Range 请求（跳转）
/// - 网络中断 → 从缓冲末端 Range 续传（最多连续失败 5 次才报错）
/// - 服务器不支持 Range（200）→ 重下并丢弃前缀
/// - EOF 后线程保活（睡眠等待），供之后的 seek 跳回已过区域重取
fn fetch_loop(
    url: String,
    token: String,
    shared: Arc<SourceShared>,
    mut cache: Option<crate::audio_cache::CacheWriter>,
) {
    let builder = reqwest::blocking::Client::builder()
        .user_agent(crate::BROWSER_UA)
        .connect_timeout(Duration::from_secs(10))
        .tcp_keepalive(Duration::from_secs(15))
        // NAS 自签/私有 CA 证书（https），跳过证书与主机名校验
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true);
    // 钉住主机解析结果，规避系统 DNS 间歇失败（外网中继域名尤甚）
    let builder = match crate::dns::host_port_of(&url) {
        Some((host, port)) => crate::dns::pin_builder_blocking(builder, &host, port),
        None => builder,
    };
    let client = match builder.build() {
        Ok(c) => c,
        Err(e) => {
            shared.set_err(format!("HTTP 客户端创建失败: {e}"));
            return;
        }
    };

    'outer: loop {
        if shared.cancel() {
            return;
        }

        // 决策：跳转（required 出窗）还是续传（窗口末端）
        let (from, jump, target_start, skip_on_200) = {
            let st = shared.buf.lock().unwrap();
            let want = shared.required.load(Ordering::SeqCst);
            let end = st.base + st.data.len() as u64;
            if want < st.base || want > end {
                // 跳转：窗口重置到目标；服务器不支持 Range 时整段重下再丢弃前缀
                (if st.range_ok { want } else { 0 }, true, want, want)
            } else if st.eof {
                // 全部就绪，无事可做；线程保活等新的 seek
                drop(st);
                std::thread::sleep(Duration::from_millis(200));
                continue 'outer;
            } else if st.range_ok {
                (end, false, st.base, end) // 续传
            } else {
                (0, false, st.base, end) // 不支持 Range：整段重下丢弃到窗口末端
            }
        };

        // 发请求（网络错误重试，最多连续 5 次）。始终带 Range 头以探测服务器能力。
        let mut resp = None;
        let mut failures = 0u32;
        while resp.is_none() {
            let request = client
                .get(&url)
                .header("Cookie", crate::relay::nas_cookie(&token, &url))
                .header("Range", format!("bytes={from}-"));
            match request.send() {
                Ok(r) => resp = Some(r),
                Err(e) => {
                    failures += 1;
                    if failures >= 5 {
                        shared.set_err(format!("音频流请求失败: {e}"));
                        return;
                    }
                    eprintln!("[player][fetch] 请求失败（第 {failures} 次），重试: {e}");
                    std::thread::sleep(Duration::from_millis(500 * failures as u64));
                    if shared.cancel() {
                        return;
                    }
                }
            }
        }
        let resp = resp.unwrap();
        let status = resp.status();

        // 416 Range 越界：视为已到文件尾
        if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
            let mut st = shared.buf.lock().unwrap();
            st.eof = true;
            shared.cv.notify_all();
            continue 'outer;
        }
        if !status.is_success() {
            shared.set_err(format!("音频流请求失败 (HTTP {})", status.as_u16()));
            return;
        }

        let is_206 = status == reqwest::StatusCode::PARTIAL_CONTENT;
        // 总长：优先 Content-Range 的 total；其次 Content-Length（206 时加回 from）
        let headers_total = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| {
                v.rsplit('/')
                    .next()
                    .and_then(|t| t.trim().parse::<u64>().ok())
            })
            .or_else(|| {
                resp.headers()
                    .get(reqwest::header::CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .map(|l| if is_206 { l + from } else { l })
            });

        // 窗口重置（跳转）：base=目标并清空；续传：base 不动接着追加
        {
            let mut st = shared.buf.lock().unwrap();
            st.range_ok = is_206;
            if jump {
                st.base = target_start;
                st.data.clear();
            }
            st.eof = false;
            st.err = None;
            if st.total.is_none() {
                st.total = headers_total;
            }
        }
        shared.cv.notify_all();
        if jump {
            eprintln!("[player][fetch] seek 跳转 → bytes={from}（206={is_206}）");
        }

        // 服务器不支持 Range（200）：响应体从 0 开始，丢弃到窗口起点
        let mut skip = if is_206 { 0u64 } else { skip_on_200 };
        // 缓存写入用的「文件绝对偏移」游标：206 从 from 起；200 的响应体从 0 起
        let mut abs = if is_206 { from } else { 0 };
        let mut body = resp;
        let mut chunk = [0u8; 64 * 1024];
        let mut io_failures = 0u32;

        loop {
            if shared.cancel() {
                return;
            }
            // 消费者 seek 出了当前窗口 → 回到外层做跳转
            {
                let st = shared.buf.lock().unwrap();
                let want = shared.required.load(Ordering::SeqCst);
                let end = st.base + st.data.len() as u64;
                if want < st.base || want > end {
                    break; // → 'outer
                }
            }
            let n = match body.read(&mut chunk) {
                Ok(n) => n,
                Err(e) => {
                    io_failures += 1;
                    if io_failures >= 5 {
                        shared.set_err(format!("音频流读取中断: {e}"));
                        return;
                    }
                    eprintln!("[player][fetch] 读取中断（第 {io_failures} 次），续传重试: {e}");
                    std::thread::sleep(Duration::from_millis(500 * io_failures as u64));
                    if shared.cancel() {
                        return;
                    }
                    continue 'outer; // 从缓冲末端续传
                }
            };
            if n == 0 {
                // 已读到文件尾：把本轮顺序下载的字节提交为缓存
                if let Some(writer) = cache.as_mut() {
                    writer.commit();
                }
                let mut st = shared.buf.lock().unwrap();
                st.eof = true;
                shared.cv.notify_all();
                eprintln!(
                    "[player][fetch] 到文件尾（已缓冲 {} 字节，base={}）",
                    st.data.len(),
                    st.base
                );
                break 'outer; // 线程保活，等后续 seek
            }
            let mut data_to_append: &[u8] = &chunk[..n];
            let mut cache_off = abs;
            abs += n as u64;
            if skip > 0 {
                let s = skip.min(n as u64) as usize;
                skip -= s as u64;
                data_to_append = &chunk[s..n];
                cache_off += s as u64;
            }
            // 顺带写缓存：偏移必须严格连续，出现缺口（seek 重取）则放弃本次缓存
            if let Some(writer) = cache.as_mut() {
                writer.write_at(cache_off, data_to_append);
            }
            {
                let mut st = shared.buf.lock().unwrap();
                st.data.extend_from_slice(data_to_append);
                // 记录已下载字节高水位（窗口末端偏移的最大值），供「已缓存」进度估算
                st.high = st.high.max(st.base + st.data.len() as u64);
            }
            shared.cv.notify_all();
        }
    }
}

/* ==================== 播放时钟 / 引擎状态 ==================== */

#[derive(Clone, Default)]
struct TrackMeta {
    guid: String,
    title: String,
    artist: String,
    album: String,
}

enum Cmd {
    /// resume：seek 前是否处于播放态（rodio 0.23 的 Player::clear() 内部仍会 pause()，需要补 play()）
    Seek {
        position: f64,
        resume: bool,
    },
    Abort,
}

/// 播放时钟：position = base + (playing ? started_at.elapsed() : 0)
#[derive(Default)]
struct Clock {
    base: f64,
    started_at: Option<Instant>,
}

impl Clock {
    fn position(&self) -> f64 {
        self.base
            + self
                .started_at
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(0.0)
    }
    fn start_at(&mut self, base: f64) {
        self.base = base;
        self.started_at = Some(Instant::now());
    }
    fn freeze(&mut self) {
        if let Some(t) = self.started_at.take() {
            self.base += t.elapsed().as_secs_f64();
        }
    }
}

struct EngineShared {
    meta: Mutex<TrackMeta>,
    cmd_tx: Mutex<Option<std::sync::mpsc::Sender<Cmd>>>,
    generation: AtomicU64,
    clock: Mutex<Clock>,
    duration: Mutex<f64>,
    /// 解码线程把所有样本入队后置位；队列放空即 ended
    finished: Mutex<bool>,
    /// 进行中的转码会话 guid（切歌/停止时 quit）
    transcode_guid: Mutex<Option<String>>,
    creds: Mutex<(String, String)>, // (api_base, token)
    /// 当前加载的共享缓冲（teardown 时置 cancel 终止取流/解码/心跳线程）
    source: Mutex<Option<Arc<SourceShared>>>,
}

/// 挂在 tauri State 上的宿主；音频输出初始化失败时不致命，命令层报错
pub struct PlayerHost(pub Mutex<Option<Arc<Player>>>);

pub struct Player {
    /// rodio 播放队列（全局唯一；设备混音器会话由 init 里 leak 的 MixerDeviceSink 保活）
    player: Arc<rodio::Player>,
    shared: Arc<EngineShared>,
    state: Mutex<PlayState>,
    volume: Mutex<f32>,
    /// 当前曲目的系统媒体会话封面（本地 `file://` URL，异步下载）
    cover: Mutex<Option<String>>,
    /// 启动预览态：仅把恢复的队列曲目登记到系统媒体面板，尚未加载音源
    previewing: AtomicBool,
    app: tauri::AppHandle,
}

fn api_base_of(server_url: &str) -> String {
    format!("{}/music/api/v1", server_url.trim_end_matches('/'))
}

fn stream_url(server_url: &str, guid: &str) -> String {
    format!(
        "{}/music/api/v1/track/stream?guid={}",
        server_url.trim_end_matches('/'),
        encode_uri_component(guid)
    )
}

fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// rodio 0.23 的声道数为 NonZero 包装；音频参数恒非零，兜底取 1 避免 panic
fn channel_count(n: usize) -> rodio::ChannelCount {
    rodio::ChannelCount::new(n as u16).unwrap_or(rodio::ChannelCount::MIN)
}

/// rodio 0.23 的采样率为 NonZero 包装；音频参数恒非零，兜底取 1 避免 panic
fn sample_rate(n: u32) -> rodio::SampleRate {
    rodio::SampleRate::new(n).unwrap_or(rodio::SampleRate::MIN)
}

impl Player {
    pub fn new(
        app: tauri::AppHandle,
        mixer: &rodio::mixer::Mixer,
        volume: f32,
    ) -> Result<Self, String> {
        // rodio 0.23：Sink 已移除，改用 Player::connect_new 把播放队列挂到设备混音器上
        let player = rodio::Player::connect_new(mixer);
        player.set_volume(volume.clamp(0.0, 1.0));
        player.pause(); // 无内容时先暂停
        Ok(Self {
            player: Arc::new(player),
            shared: Arc::new(EngineShared {
                meta: Mutex::new(TrackMeta::default()),
                cmd_tx: Mutex::new(None),
                generation: AtomicU64::new(0),
                clock: Mutex::new(Clock::default()),
                duration: Mutex::new(0.0),
                finished: Mutex::new(false),
                transcode_guid: Mutex::new(None),
                creds: Mutex::new((String::new(), String::new())),
                source: Mutex::new(None),
            }),
            state: Mutex::new(PlayState::Stopped),
            volume: Mutex::new(volume.clamp(0.0, 1.0)),
            cover: Mutex::new(None),
            previewing: AtomicBool::new(false),
            app,
        })
    }

    /* ---------- 内部工具 ---------- */

    fn emit(&self, payload: StatePayload) {
        *self.state.lock().unwrap() = payload.state.clone();
        // 同步系统媒体会话：曲目信息、封面、播放状态与当前进度
        let cover = self.cover.lock().unwrap().clone();
        crate::media_session::update(
            &self.app,
            &payload.title,
            &payload.artist,
            &payload.album,
            payload.duration,
            &payload.state,
            payload.position,
            cover.as_deref(),
        );
        let _ = self.app.emit("player-state", payload);
    }

    /// 封面异步下载完成后刷新系统媒体会话（不向前端重发 player-state）
    pub fn set_cover(&self, cover_url: Option<String>) {
        {
            *self.cover.lock().unwrap() = cover_url;
        }
        self.refresh_media();
    }

    /// 异步下载封面并刷新系统媒体会话。
    /// generation 用于丢弃旧曲目的回写（切歌/停止后 generation 会变化）。
    fn spawn_cover_fetch(
        &self,
        server_url: String,
        token: String,
        cover_id: String,
        generation: u64,
    ) {
        let app = self.app.clone();
        std::thread::spawn(move || {
            let Some(url) = crate::media_session::cache_cover(&app, &server_url, &token, &cover_id)
            else {
                eprintln!("[media] 封面缓存失败，跳过: coverId={cover_id}");
                return;
            };
            eprintln!("[media] 封面已就绪: {url}");
            let Some(host) = app.try_state::<PlayerHost>() else {
                return;
            };
            let guard = host.0.lock().unwrap();
            let Some(player) = guard.as_ref() else {
                return;
            };
            if player.shared.generation.load(Ordering::SeqCst) != generation {
                return;
            }
            player.set_cover(Some(url));
        });
    }

    /// 按当前曲目/状态单独刷新媒体会话
    fn refresh_media(&self) {
        let mut state = self.state.lock().unwrap().clone();
        // 启动预览态：引擎还没加载，面板按「暂停」登记以保证可见；
        // 真正 load 时 previewing 会复位，之后按引擎实际状态同步。
        if self.previewing.load(Ordering::SeqCst) {
            state = PlayState::Paused;
        }
        let payload = self.state_payload(state, None);
        let cover = self.cover.lock().unwrap().clone();
        crate::media_session::update(
            &self.app,
            &payload.title,
            &payload.artist,
            &payload.album,
            payload.duration,
            &payload.state,
            payload.position,
            cover.as_deref(),
        );
    }

    fn state_payload(&self, state: PlayState, message: Option<String>) -> StatePayload {
        let meta = self.shared.meta.lock().unwrap().clone();
        StatePayload {
            state,
            guid: meta.guid,
            title: meta.title,
            artist: meta.artist,
            album: meta.album,
            position: self.shared.clock.lock().unwrap().position(),
            duration: *self.shared.duration.lock().unwrap(),
            message,
        }
    }

    /// 取消旧任务：cancel 置位、Abort、清队列、退出转码会话
    fn teardown(&self) {
        self.previewing.store(false, Ordering::SeqCst);
        // 换曲/停止时先丢弃上一首封面，避免系统面板短暂显示旧图
        *self.cover.lock().unwrap() = None;
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        if let Some(tx) = self.shared.cmd_tx.lock().unwrap().take() {
            let _ = tx.send(Cmd::Abort);
        }
        if let Some(src) = self.shared.source.lock().unwrap().take() {
            src.cancel.store(true, Ordering::SeqCst);
            src.cv.notify_all();
        }
        self.player.clear();
        self.shared.clock.lock().unwrap().started_at = None;
        // 退出转码会话（有则发）
        if let Some(guid) = self.shared.transcode_guid.lock().unwrap().take() {
            let (api, token) = self.shared.creds.lock().unwrap().clone();
            std::thread::spawn(move || {
                let _ = transcode_client(&api)
                    .post(format!("{api}/track/transcode/quit"))
                    .header("Cookie", crate::relay::nas_cookie(&token, &api))
                    .json(&serde_json::json!({ "guid": guid }))
                    .send();
            });
        }
    }

    /// 起服务端转码会话；心跳线程随 source.cancel 退出
    fn start_transcode_session(
        &self,
        guid: &str,
        api: &str,
        token: &str,
        source_shared: Arc<SourceShared>,
    ) -> Result<(), String> {
        let resp: serde_json::Value = transcode_client(api)
            .post(format!("{api}/track/transcode"))
            .header("Cookie", crate::relay::nas_cookie(token, api))
            .json(&serde_json::json!({ "guid": guid, "output": transcode_output() }))
            .send()
            .map_err(|e| format!("请求转码失败: {e}"))?
            .json()
            .map_err(|e| format!("转码响应解析失败: {e}"))?;

        let status = resp.get("status").and_then(|v| v.as_str()).unwrap_or("");
        if status != "success" && status != "ready" {
            let msg = resp
                .get("errmsg")
                .and_then(|v| v.as_str())
                .unwrap_or("转码任务启动失败");
            return Err(format!("转码失败: {msg}"));
        }

        *self.shared.transcode_guid.lock().unwrap() = Some(guid.to_string());

        let api_hb = api.to_string();
        let token_hb = token.to_string();
        let guid_hb = guid.to_string();
        std::thread::spawn(move || {
            let mut timestamp;
            loop {
                std::thread::sleep(Duration::from_secs(TRANSCODE_HEARTBEAT_SECS));
                if source_shared.cancel() {
                    return;
                }
                timestamp = now_ms();
                let result = transcode_client(&api_hb)
                    .post(format!("{api_hb}/track/transcode/heartbeat"))
                    .header("Cookie", crate::relay::nas_cookie(&token_hb, &api_hb))
                    .json(&serde_json::json!({ "guid": guid_hb, "timestamp": timestamp }))
                    .send();
                if let Ok(resp) = result {
                    if resp.status().as_u16() == 401 {
                        return; // 登录失效，由上层 API 层处理重新登录
                    }
                }
            }
        });
        Ok(())
    }

    /* ---------- 对外操作 ---------- */

    /// 是否已有加载的音源（播放/暂停/Ended 都算；停止或未加载时为 false）
    pub fn has_source(&self) -> bool {
        self.shared.source.lock().unwrap().is_some()
    }

    /// 仅把当前曲目登记到系统媒体面板（不加载音频）。
    ///
    /// 启动时恢复了播放队列后调用：面板直接显示上次的曲目与封面，
    /// 用户从面板点播放时，由前端收到 `media-play` 后按队列加载。
    /// 已有音源时忽略，避免旧队列覆盖正在播放的曲目。
    pub fn preview(&self, req: LoadTrackRequest) -> Result<(), String> {
        if req.guid.is_empty() {
            return Err("缺少曲目 guid".into());
        }
        if self.has_source() {
            return Ok(());
        }

        let generation = self.shared.generation.load(Ordering::SeqCst);
        *self.shared.meta.lock().unwrap() = TrackMeta {
            guid: req.guid.clone(),
            title: if req.title.is_empty() {
                req.guid.clone()
            } else {
                req.title.clone()
            },
            artist: req.artist.clone(),
            album: req.album.clone(),
        };
        *self.shared.duration.lock().unwrap() = req.duration_ms.unwrap_or(0.0) / 1000.0;
        *self.cover.lock().unwrap() = crate::media_session::default_cover_url(&self.app);
        self.previewing.store(true, Ordering::SeqCst);
        self.refresh_media();

        if !req.cover_id.is_empty() {
            self.spawn_cover_fetch(req.server_url, req.token, req.cover_id, generation);
        }
        Ok(())
    }

    pub fn load(&self, req: LoadTrackRequest) -> Result<(), String> {
        if req.guid.is_empty() {
            return Err("缺少曲目 guid".into());
        }
        self.teardown();

        let generation = self.shared.generation.load(Ordering::SeqCst);
        *self.shared.meta.lock().unwrap() = TrackMeta {
            guid: req.guid.clone(),
            title: if req.title.is_empty() {
                req.guid.clone()
            } else {
                req.title.clone()
            },
            artist: req.artist.clone(),
            album: req.album.clone(),
        };
        *self.shared.duration.lock().unwrap() = req.duration_ms.unwrap_or(0.0) / 1000.0;
        *self.shared.finished.lock().unwrap() = false;

        let source_shared = Arc::new(SourceShared::new());
        *self.shared.source.lock().unwrap() = Some(source_shared.clone());
        *self.shared.creds.lock().unwrap() = (api_base_of(&req.server_url), req.token.clone());

        let needs_transcode = NEEDS_TRANSCODE.contains(&req.format.to_lowercase().as_str());
        if needs_transcode {
            let api = api_base_of(&req.server_url);
            self.start_transcode_session(&req.guid, &api, &req.token, source_shared.clone())?;
        }

        // 播放缓存：命中则直接以本地文件为音源；未命中则边下边播并顺带写入缓存
        let cache_dir = crate::audio_cache::dir_of(&self.app);
        let cache_key = crate::audio_cache::cache_key(&req.guid, &req.format, needs_transcode);
        let cached_file = cache_dir
            .as_deref()
            .and_then(|dir| crate::audio_cache::lookup(dir, &cache_key))
            .filter(|path| std::fs::File::open(path).is_ok());
        if let Some(path) = cached_file.as_deref() {
            eprintln!("[player][cache] 命中缓存: {}", path.display());
            // 整首已在本地：总字节 = 文件长度、高水位打满，进度条「已缓存」段直接铺满
            // （该分支不启动取流线程，这里的数据仅用于 buffered 估算，不影响音源读取）
            if let Ok(len) = std::fs::metadata(path).map(|m| m.len()) {
                let mut st = source_shared.buf.lock().unwrap();
                st.total = Some(len);
                st.high = len;
                st.eof = true;
            }
        }

        // 先挂内置默认封面：无 coverId 或封面下载失败时，系统媒体会话仍显示兜底封面
        *self.cover.lock().unwrap() = crate::media_session::default_cover_url(&self.app);
        self.emit(self.state_payload(PlayState::Loading, None));

        // 封面异步下载：不阻塞起播；下载完成后刷新系统媒体会话。
        // generation 用于避免旧曲目的封面回写到新曲目。
        if !req.cover_id.is_empty() {
            self.spawn_cover_fetch(
                req.server_url.clone(),
                req.token.clone(),
                req.cover_id.clone(),
                generation,
            );
        }

        // 取流线程（仅在未命中缓存时启动；命中时纯本地读取，无需网络）
        if cached_file.is_none() {
            let writer = cache_dir
                .as_deref()
                .and_then(|dir| crate::audio_cache::CacheWriter::begin(dir, &cache_key));
            let url = stream_url(&req.server_url, &req.guid);
            let token = req.token.clone();
            let sh = source_shared.clone();
            std::thread::spawn(move || fetch_loop(url, token, sh, writer));
        }

        // 解码线程
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<Cmd>();
        *self.shared.cmd_tx.lock().unwrap() = Some(cmd_tx);
        let (probe_tx, probe_rx) = std::sync::mpsc::channel::<Result<f64, String>>();
        {
            let queue = self.player.clone();
            let sh = source_shared.clone();
            let shared = self.shared.clone();
            let app = self.app.clone();
            let cached_file = cached_file.clone();
            std::thread::spawn(move || {
                decode_loop(
                    queue,
                    sh,
                    shared,
                    app,
                    req,
                    cmd_rx,
                    probe_tx,
                    generation,
                    cached_file,
                );
            });
        }

        // 等探针结果（读头部 + 识别格式）
        match probe_rx.recv_timeout(Duration::from_secs(20)) {
            Ok(Ok(duration)) => {
                if duration > 0.0 {
                    *self.shared.duration.lock().unwrap() = duration;
                }
                self.shared.clock.lock().unwrap().start_at(0.0);
                self.player.play();
                self.emit(self.state_payload(PlayState::Playing, None));
                Ok(())
            }
            Ok(Err(e)) => {
                self.emit(self.state_payload(PlayState::Error, Some(e.clone())));
                Err(e)
            }
            Err(_) => {
                let msg = "加载音频超时".to_string();
                self.emit(self.state_payload(PlayState::Error, Some(msg.clone())));
                Err(msg)
            }
        }
    }

    pub fn play(&self) -> Result<(), String> {
        let state = self.state.lock().unwrap().clone();
        match state {
            PlayState::Paused => {
                self.shared.clock.lock().unwrap().started_at = Some(Instant::now());
                self.player.play();
                self.emit(self.state_payload(PlayState::Playing, None));
            }
            // 播放完（Ended）再按播放：回到开头重播（解码线程保活，seek(0) 走重播语义）
            PlayState::Ended => self.seek(0.0)?,
            _ => {}
        }
        Ok(())
    }

    pub fn pause(&self) -> Result<(), String> {
        if *self.state.lock().unwrap() == PlayState::Playing {
            self.player.pause();
            self.shared.clock.lock().unwrap().freeze();
            self.emit(self.state_payload(PlayState::Paused, None));
        }
        Ok(())
    }

    pub fn toggle(&self) -> Result<(), String> {
        if *self.state.lock().unwrap() == PlayState::Playing {
            self.pause()
        } else {
            self.play()
        }
    }

    pub fn stop(&self) -> Result<(), String> {
        self.teardown();
        *self.shared.duration.lock().unwrap() = 0.0;
        self.emit(self.state_payload(PlayState::Stopped, None));
        Ok(())
    }

    pub fn seek(&self, secs: f64) -> Result<(), String> {
        let secs = secs.max(0.0);
        let tx = self.shared.cmd_tx.lock().unwrap().clone();
        let Some(tx) = tx else {
            return Err("当前没有播放任务".into());
        };
        let state = self.state.lock().unwrap().clone();
        // rodio 的 clear() 内部会 pause()：播放中 seek 后必须补 play()。
        // Ended（播放完）后 seek = 从目标位置重新开播（解码线程 EOF 后保活可响应）
        let restart = state == PlayState::Ended;
        let resume = restart || state == PlayState::Playing;
        tx.send(Cmd::Seek {
            position: secs,
            resume,
        })
        .map_err(|_| "播放器已停止".to_string())?;
        // 时钟对齐：播放中重新起表；暂停中停在目标；Ended 重播从目标起表
        let mut clock = self.shared.clock.lock().unwrap();
        let playing = clock.started_at.is_some() || restart;
        clock.base = secs;
        clock.started_at = if playing { Some(Instant::now()) } else { None };
        drop(clock);
        if restart {
            self.emit(self.state_payload(PlayState::Playing, None));
        }
        Ok(())
    }

    pub fn set_volume(&self, volume: f32) -> Result<(), String> {
        let v = volume.clamp(0.0, 1.0);
        self.player.set_volume(v);
        *self.volume.lock().unwrap() = v;
        Ok(())
    }

    pub fn status(&self) -> StatusPayload {
        let meta = self.shared.meta.lock().unwrap().clone();
        let duration = *self.shared.duration.lock().unwrap();
        StatusPayload {
            state: self.state.lock().unwrap().clone(),
            guid: meta.guid,
            title: meta.title,
            artist: meta.artist,
            album: meta.album,
            position: self.shared.clock.lock().unwrap().position().min(duration),
            duration,
            volume: *self.volume.lock().unwrap(),
        }
    }

    /// 已缓冲（已下载）到的时间点（秒）：
    /// 近似取「已下载字节 / 总字节 × 时长」；总字节（Content-Length）未知时保守取当前播放位置。
    /// 结果不小于已播放位置、不大于时长（缓存不会少于已播放）。
    fn buffered_secs(&self, position: f64, duration: f64) -> f64 {
        if duration <= 0.0 {
            return 0.0;
        }
        let Some(src) = self.shared.source.lock().unwrap().clone() else {
            return position.clamp(0.0, duration);
        };
        let st = src.buf.lock().unwrap();
        let buffered = match st.total.filter(|t| *t > 0) {
            Some(total) => {
                // 已下载字节：读完（eof）即全长；否则取窗口末端与高水位的较大者
                let downloaded = if st.eof {
                    total
                } else {
                    (st.base + st.data.len() as u64).max(st.high).min(total)
                };
                duration * (downloaded as f64 / total as f64)
            }
            None => position,
        };
        buffered.max(position).clamp(0.0, duration)
    }

    /// 进度帧（ticker 每 400ms 调用；返回 None 表示无需发）
    fn progress_tick(&self) -> Option<ProgressPayload> {
        if *self.state.lock().unwrap() != PlayState::Playing {
            return None;
        }
        // 解码完 + 队列放空 → ended
        if *self.shared.finished.lock().unwrap() && self.player.empty() {
            self.shared.clock.lock().unwrap().freeze();
            let payload = self.state_payload(PlayState::Ended, None);
            self.emit(payload);
            return None;
        }
        let meta = self.shared.meta.lock().unwrap().clone();
        let duration = *self.shared.duration.lock().unwrap();
        let position = self.shared.clock.lock().unwrap().position().min(duration);
        Some(ProgressPayload {
            guid: meta.guid,
            position,
            duration,
            buffered: self.buffered_secs(position, duration),
        })
    }
}

/* ==================== 解码线程 ==================== */

#[allow(clippy::too_many_arguments)]
fn decode_loop(
    queue: Arc<rodio::Player>,
    source_shared: Arc<SourceShared>,
    shared: Arc<EngineShared>,
    app: tauri::AppHandle,
    req: LoadTrackRequest,
    cmd_rx: std::sync::mpsc::Receiver<Cmd>,
    probe_tx: std::sync::mpsc::Sender<Result<f64, String>>,
    generation: u64,
    // 命中缓存时的本地文件（为 None 时从网络窗口缓冲源读取）
    cached_file: Option<std::path::PathBuf>,
) {
    let alive = |generation: u64| shared.generation.load(Ordering::SeqCst) == generation;
    let emit_err = |msg: String| {
        let _ = app.emit(
            "player-state",
            StatePayload {
                state: PlayState::Error,
                guid: req.guid.clone(),
                title: req.title.clone(),
                artist: req.artist.clone(),
                album: req.album.clone(),
                position: 0.0,
                duration: 0.0,
                message: Some(msg),
            },
        );
    };

    let mut hint = Hint::new();
    if !req.format.is_empty() {
        hint.with_extension(&req.format);
    }
    // 命中缓存 → 直接读本地文件（不再走网络）；否则读网络窗口缓冲源
    let media_source: Box<dyn MediaSource> = match cached_file.as_deref() {
        Some(path) => match FileSource::open(path) {
            Ok(source) => Box::new(source),
            Err(e) => {
                let msg = format!("读取缓存文件失败: {e}");
                let _ = probe_tx.send(Err(msg.clone()));
                emit_err(msg);
                return;
            }
        },
        None => Box::new(NetSource {
            shared: source_shared.clone(),
            pos: 0,
        }),
    };
    let mss = MediaSourceStream::new(media_source, Default::default());

    // symphonia 0.6：Probe::probe 直接返回 format reader（不再返回带 .format 字段的结构体）；
    // FormatOptions 为 non_exhaustive，只能用 Default 构造（原 enable_gapless 已迁到
    // AudioDecoderOptions::gapless，其默认值为 true，行为等价）
    let mut format = match symphonia::default::get_probe().probe(
        &hint,
        mss,
        FormatOptions::default(),
        MetadataOptions::default(),
    ) {
        Ok(f) => f,
        Err(e) => {
            let msg = format!("解析音频失败: {e}");
            let _ = probe_tx.send(Err(msg.clone()));
            emit_err(msg);
            return;
        }
    };

    // 音频文件一般只有一条轨；取第一条有音频编码参数的轨
    let Some(track) = format
        .tracks()
        .iter()
        .find(|t| {
            t.codec_params
                .as_ref()
                .and_then(|p| p.audio())
                .is_some_and(|a| a.codec != CODEC_ID_NULL_AUDIO)
        })
        .cloned()
    else {
        let msg = "文件中没有音频轨".to_string();
        let _ = probe_tx.send(Err(msg.clone()));
        emit_err(msg);
        return;
    };
    let track_id = track.id;
    let audio_params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .expect("已确认为音频轨");
    let mut decoder = match symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
    {
        Ok(d) => d,
        Err(e) => {
            let msg = format!("不支持的音频编码: {e}");
            let _ = probe_tx.send(Err(msg.clone()));
            emit_err(msg);
            return;
        }
    };

    // 时长：num_frames × time_base（0.6 里 num_frames/time_base 由 Track 直接提供）
    let duration = track
        .num_frames
        .zip(track.time_base)
        .and_then(|(n, tb)| {
            Timestamp::try_from(n)
                .ok()
                .map(|ts| tb.calc_time_saturating(ts).as_secs_f64())
        })
        .unwrap_or(0.0);
    let _ = probe_tx.send(Ok(duration));

    let mut samples: Vec<f32> = Vec::with_capacity(64 * 1024);
    let mut last_spec = None;

    /// 在解码线程内执行 seek：symphonia 跳转 + 复位解码器 + 清空播放队列。
    /// rodio 0.23 的 Player::clear() 内部会 pause()：resume=true 时必须补 play()，
    /// 否则清队列后新样本排队不出声（时间照走）。返回是否成功。
    fn seek_format(
        format: &mut dyn symphonia::core::formats::FormatReader,
        decoder: &mut dyn symphonia::core::codecs::audio::AudioDecoder,
        queue: &rodio::Player,
        samples: &mut Vec<f32>,
        track_id: u32,
        t: f64,
        resume: bool,
        report_err: &dyn Fn(String),
    ) -> bool {
        match format.seek(
            // Coarse：直接跳到目标附近的帧，避免 Accurate 的多次探测式
            // seek 在网络源上反复触发 Range 重取
            SeekMode::Coarse,
            SeekTo::Time {
                // 秒 → symphonia Time（0.6 用 try_from_secs_f64 取代 Time::new）
                time: Time::try_from_secs_f64(t).unwrap_or(Time::ZERO),
                track_id: Some(track_id),
            },
        ) {
            Ok(_) => {
                let _ = decoder.reset();
                queue.clear();
                samples.clear();
                if resume {
                    queue.play();
                }
                true
            }
            Err(e) => {
                report_err(format!("seek 失败: {e}"));
                false
            }
        }
    }

    // 会话循环：流播完（EOF）后线程不再退出，阻塞等待 seek 回跳重播
    // （单曲循环 / 播完后点播放 / Ended 后拖进度）；Abort 或发送端关闭（teardown）才退出。
    // 此前播完线程即退出，Ended 后 seek 报「播放器已停止」、play 无效，引擎成死壳。
    loop {
        // ---- 解码循环：读包 → 解码 → 分批入队；流结束（EOF）后落到下方保活段 ----
        loop {
            // 命令处理
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    Cmd::Abort => return,
                    Cmd::Seek {
                        position: t,
                        resume,
                    } => {
                        seek_format(
                            &mut *format,
                            &mut *decoder,
                            &queue,
                            &mut samples,
                            track_id,
                            t,
                            resume,
                            &emit_err,
                        );
                    }
                }
            }

            if source_shared.cancel() || !alive(generation) {
                return;
            }

            // symphonia 0.6：next_packet 返回 Result<Option<Packet>>，None 即流正常结束
            let packet = match format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => break, // 正常播完
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    break; // 正常播完
                }
                Err(e) => {
                    emit_err(format!("音频流读取错误: {e}"));
                    return;
                }
            };
            if packet.track_id != track_id {
                continue;
            }

            match decoder.decode(&packet) {
                Ok(decoded) => {
                    // symphonia 0.6 返回 GenericAudioBufferRef：直接转成 f32 交错样本追加
                    let spec = decoded.spec().clone();
                    let start = samples.len();
                    samples.resize(start + decoded.samples_interleaved(), 0.0);
                    decoded.copy_to_slice_interleaved(&mut samples[start..]);
                    last_spec = Some(spec.clone());

                    // 每 ~200ms 入队一批；积压 >8 批（约 1.6s）时等待，防内存暴涨
                    let target = (spec.rate() as usize * spec.channels().count() / 5).max(1);
                    if samples.len() >= target {
                        if source_shared.cancel() || !alive(generation) {
                            return;
                        }
                        queue.append(rodio::buffer::SamplesBuffer::new(
                            channel_count(spec.channels().count()),
                            sample_rate(spec.rate()),
                            std::mem::take(&mut samples),
                        ));
                        while queue.len() > 8 {
                            if source_shared.cancel() || !alive(generation) {
                                return;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                }
                Err(SymError::DecodeError(_)) => continue, // 坏包跳过
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    break;
                }
                Err(e) => {
                    emit_err(format!("解码错误: {e}"));
                    return;
                }
            }
        }

        // 不足一批的尾巴
        if !samples.is_empty() && alive(generation) {
            if let Some(spec) = &last_spec {
                queue.append(rodio::buffer::SamplesBuffer::new(
                    channel_count(spec.channels().count()),
                    sample_rate(spec.rate()),
                    // take 而非 move：会话循环可能多次走到这里（seek 回跳后再次播完）
                    std::mem::take(&mut samples),
                ));
            }
        }
        *shared.finished.lock().unwrap() = true;

        // ---- 播完保活：阻塞等命令；seek 回跳成功则清 finished、回到解码循环重播 ----
        match cmd_rx.recv() {
            Ok(Cmd::Abort) => return,
            Ok(Cmd::Seek {
                position: t,
                resume,
            }) => {
                if seek_format(
                    &mut *format,
                    &mut *decoder,
                    &queue,
                    &mut samples,
                    track_id,
                    t,
                    resume,
                    &emit_err,
                ) {
                    // 流「复活」：重新进入上方解码循环，next_packet 从 seek 目标继续出包
                    *shared.finished.lock().unwrap() = false;
                }
                // seek 失败则维持 ended：外层循环重进解码循环后 next_packet 仍为 None，
                // 会再次落到这里继续等待
            }
            Err(_) => return, // 发送端已关闭（teardown 换曲/停止）
        }
    }
}

/* ==================== tauri 命令 ==================== */

#[tauri::command]
pub fn player_load(
    state: tauri::State<'_, PlayerHost>,
    req: LoadTrackRequest,
) -> Result<(), String> {
    with_player(&state, |p| p.load(req))
}

/// 启动时恢复队列后，仅登记当前曲目到系统媒体面板（不加载音频）
#[tauri::command]
pub fn player_preview(
    state: tauri::State<'_, PlayerHost>,
    req: LoadTrackRequest,
) -> Result<(), String> {
    with_player(&state, |p| p.preview(req))
}

#[tauri::command]
pub fn player_play(state: tauri::State<'_, PlayerHost>) -> Result<(), String> {
    with_player(&state, |p| p.play())
}

#[tauri::command]
pub fn player_pause(state: tauri::State<'_, PlayerHost>) -> Result<(), String> {
    with_player(&state, |p| p.pause())
}

#[tauri::command]
pub fn player_toggle(state: tauri::State<'_, PlayerHost>) -> Result<(), String> {
    with_player(&state, |p| p.toggle())
}

#[tauri::command]
pub fn player_stop(state: tauri::State<'_, PlayerHost>) -> Result<(), String> {
    with_player(&state, |p| p.stop())
}

#[tauri::command]
pub fn player_seek(state: tauri::State<'_, PlayerHost>, position: f64) -> Result<(), String> {
    with_player(&state, |p| p.seek(position))
}

#[tauri::command]
pub fn player_set_volume(state: tauri::State<'_, PlayerHost>, volume: f32) -> Result<(), String> {
    with_player(&state, |p| p.set_volume(volume))
}

#[tauri::command]
pub fn player_status(state: tauri::State<'_, PlayerHost>) -> Result<StatusPayload, String> {
    with_player(&state, |p| Ok(p.status()))
}

fn with_player<T>(
    state: &tauri::State<'_, PlayerHost>,
    f: impl FnOnce(&Player) -> Result<T, String>,
) -> Result<T, String> {
    let guard = state.0.lock().unwrap();
    match guard.as_ref() {
        Some(p) => f(p),
        None => Err("音频输出不可用".into()),
    }
}

/* ==================== 音频输出 ==================== */

/// 打开系统默认音频输出设备（与 macOS 行为一致：跟随系统「默认播放设备」设置）。
/// 仅打印实际打开的设备名，便于排查「进度在走但没声音」时确认落到了哪个设备。
/// 返回设备混音器供播放队列挂载；`MixerDeviceSink` 本体就地 leak 保活（见下）。
fn open_output_stream() -> Result<rodio::mixer::Mixer, String> {
    use rodio::DeviceTrait as _;
    use rodio::cpal::traits::HostTrait as _;

    // rodio 0.23：OutputStream/OutputStreamHandle 已移除，改为 DeviceSinkBuilder 打开设备，
    // 再取 MixerDeviceSink::mixer() 作为播放挂载点
    let sink = rodio::DeviceSinkBuilder::open_default_sink()
        .map_err(|e| format!("初始化音频输出失败: {e}"))?;
    let mixer = sink.mixer().clone();

    // cpal 0.18 起 DeviceTrait::name() 被 description().name() 取代
    let name = rodio::cpal::default_host()
        .default_output_device()
        .and_then(|device| device.description().ok())
        .map(|desc| desc.name().to_string())
        .unwrap_or_else(|| "未知设备".to_string());
    eprintln!("[player][audio] 使用系统默认输出设备: {name}");

    // MixerDeviceSink 含 cpal 裸指针（!Send），无法放进 tauri State；
    // 应用生命周期内常驻输出流，直接 leak 保活（进程退出即回收）
    std::mem::forget(sink);
    Ok(mixer)
}

/// 初始化引擎并启动进度推送 ticker；失败返回 Err（setup 里记录但不中断启动）
pub fn init(app: &tauri::AppHandle) -> Result<(), String> {
    let mixer = open_output_stream()?;
    let player = Arc::new(Player::new(app.clone(), &mixer, 0.7)?);
    *app.state::<PlayerHost>().0.lock().unwrap() = Some(player.clone());

    let ticker_app = app.clone();
    std::thread::spawn(move || {
        // 休眠抑制由本线程托管：Windows 的 SetThreadExecutionState 是线程级状态，
        // 必须在同一条长生命周期线程上开关
        let mut keep_awake = false;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            let Some(player) = ticker_app
                .try_state::<PlayerHost>()
                .and_then(|h| h.0.lock().unwrap().clone())
            else {
                continue;
            };
            let playing = *player.state.lock().unwrap() == PlayState::Playing;
            if playing != keep_awake {
                crate::power::set_keep_awake(playing);
                keep_awake = playing;
            }
            if let Some(progress) = player.progress_tick() {
                // 系统媒体面板的进度条单独节流回写（状态变化走 Player::emit）
                crate::media_session::update_progress(&ticker_app, progress.position);
                let _ = ticker_app.emit("player-progress", progress);
            }
        }
    });
    Ok(())
}
