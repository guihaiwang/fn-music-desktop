//! 原生音频播放引擎（方案 A）：
//! - 音频完全在主进程解码/输出（symphonia 解码 + rodio 输出），窗口隐藏/最小化不影响播放
//! - 数据：reqwest blocking 携带 music-token 从 NAS 拉流（webview 无 NAS cookie，不能直连），
//!   seek 通过 HTTP Range 任意跳取
//! - 冷门格式（ape/wv/tak/tta/dsf/dff/cue/aiff）本地解不了 → 走服务端转码会话；
//!   CUE 虚拟曲目（isCue=true，如整轨 WAV/FLAC + cue 表）无论容器格式都必须转码，
//!   否则 /track/stream 返回整轨文件，会把整张专辑当成一首播放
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
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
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
/// 对齐原版 web（fd1fcd chunk）的三组判定：
/// - wv 集合 `[iso, sacd]`：无条件转码
/// - Cv 集合 `[dff, dsf, dts, tak, tta]`：客户端解码不了 → 转码
/// - Av 集合 `[ape, au, dff, dsd, dsf, mmf, ra, tak, tta, voc, wv]`：不能直接播放
/// 本机没有浏览器的 wasm 解码兜底，上述格式统一走服务端转码；
/// 另补 symphonia 未启用的 aiff/aif、wma、opus（原版 web 走 wasm 兜底，桌面端只能转码）。
const NEEDS_TRANSCODE: &[&str] = &[
    "ape", "wv", "tak", "tta", "dts", "dff", "dsf", "dsd", "sacd", "iso", "cue", "aiff", "aif",
    "au", "mmf", "ra", "voc", "wma", "opus",
];

/// 是否需要服务端转码：
/// - CUE 虚拟曲目：容器本身可能可解（wav/flac），但整轨文件必须由服务端按 cue 切段，
///   否则会播放整张专辑；
/// - 冷门容器格式：本地解码器不支持。
fn track_needs_transcode(is_cue: bool, format: &str) -> bool {
    is_cue || NEEDS_TRANSCODE.contains(&format.to_lowercase().as_str())
}

/// 转码输出参数（原版 eh(quality)：flac 320kbps 双声道）
fn transcode_output() -> serde_json::Value {
    serde_json::json!({ "codec": "flac", "bitrate": 320, "channel": 2, "start": 0 })
}
/// 原版心跳间隔 10s
const TRANSCODE_HEARTBEAT_SECS: u64 = 10;

/* ==================== 请求参数 / 事件载荷 ==================== */

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LoadTrackRequest {
    /// NAS 源站（如 http://192.168.1.125:5666）
    pub server_url: String,
    pub token: String,
    pub guid: String,
    /// audioSpec.format（小写扩展名，如 mp3/flac/ape），用于判定是否需要转码
    #[serde(default)]
    pub format: String,
    /// 是否 CUE 虚拟曲目：整轨文件切分出的单曲，必须走服务端转码，否则会播放整轨
    #[serde(default)]
    pub is_cue: bool,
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
    /// 起播位置（秒）：HLS 曲目 seek 时由引擎内部设置，前端无需传
    #[serde(default)]
    pub start_time: Option<f64>,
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
    /// 解码线程已消费到的字节偏移：HLS 取流据此做滑动窗口限速
    consumed: u64,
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
    /// 追加型字节源（HLS 重组）：数据只从 0 顺序增长，seek 只能等待下载推进
    append_only: AtomicBool,
    /// 播放器已暂停：HLS 取流线程据此解除预读窗口限速，
    /// 让后台继续把剩余分片全部缓冲下来（解码线程此时也会停止消费）
    paused: AtomicBool,
}

impl SourceShared {
    fn new() -> Self {
        Self {
            buf: Mutex::new(BufState::default()),
            cv: Condvar::new(),
            required: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            append_only: AtomicBool::new(false),
            paused: AtomicBool::new(false),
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
        // 追加型源（HLS 重组）：字节只能顺序增长，向前 seek 需要等待下载推进
        if self.shared.append_only.load(Ordering::SeqCst) {
            loop {
                if self.shared.cancel() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        "playback cancelled",
                    ));
                }
                {
                    let st = self.shared.buf.lock().unwrap();
                    let end = st.base + st.data.len() as u64;
                    if target < end || (st.eof && target <= end) {
                        return Ok(());
                    }
                    if let Some(e) = st.err.clone() {
                        return Err(std::io::Error::other(e));
                    }
                    if st.eof {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::UnexpectedEof,
                            "seek 超出文件范围",
                        ));
                    }
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        }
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
        drop(st);
        // 记录消费位置，供取流线程做滑动窗口限速（只在 HLS 追加源场景使用）
        self.shared.buf.lock().unwrap().consumed = self.pos;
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

/* ==================== HLS 转码流（fMP4：init + .m4s） ==================== */

/// 字节子串查找
fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle)
}

/// 相对 URI 解析为绝对地址（HLS 分片通常是同级文件名或绝对路径）
fn join_url(base: &str, rel: &str) -> String {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    if rel.starts_with('/') {
        if let Some(scheme_end) = base.find("://") {
            let after = &base[scheme_end + 3..];
            if let Some(slash) = after.find('/') {
                return format!("{}{}", &base[..scheme_end + 3 + slash], rel);
            }
        }
        return rel.to_string();
    }
    match base.rfind('/') {
        Some(i) => format!("{}/{}", &base[..i], rel),
        None => rel.to_string(),
    }
}

/// 带鉴权拉取 HLS 资源（4xx 直接失败，网络错误重试 3 次）
fn hls_get_bytes(
    client: &reqwest::blocking::Client,
    url: &str,
    token: &str,
    shared: &Arc<SourceShared>,
) -> Result<Vec<u8>, String> {
    let mut last = String::new();
    for attempt in 0..3u32 {
        if shared.cancel() {
            return Err("已取消".into());
        }
        match client
            .get(url)
            .header("Cookie", crate::relay::nas_cookie(token, url))
            .send()
        {
            Ok(resp) => {
                if resp.status().is_success() {
                    return resp.bytes().map(|b| b.to_vec()).map_err(|e| e.to_string());
                }
                last = format!("HTTP {}", resp.status().as_u16());
                if resp.status().is_client_error() {
                    break;
                }
            }
            Err(e) => last = e.to_string(),
        }
        std::thread::sleep(Duration::from_millis(300 * (attempt as u64 + 1)));
    }
    Err(last)
}

/// 解析媒体播放列表：返回 (EXT-X-MAP 初始化段 URI, 分片 URI 与时长列表)
fn parse_media_playlist(text: &str) -> (Option<String>, Vec<(String, f64)>) {
    let mut init = None;
    let mut segs: Vec<(String, f64)> = Vec::new();
    let mut pending_dur = 0.0f64;
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            if let Some(rest) = l.strip_prefix("#EXT-X-MAP:") {
                if let Some(i) = rest.find("URI=\"") {
                    let tail = &rest[i + 5..];
                    if let Some(end) = tail.find('"') {
                        init = Some(tail[..end].to_string());
                    }
                }
            } else if let Some(rest) = l.strip_prefix("#EXTINF:") {
                let v = rest.split(',').next().unwrap_or("").trim();
                pending_dur = v.parse::<f64>().unwrap_or(0.0);
            }
            continue;
        }
        segs.push((l.to_string(), pending_dur));
        pending_dur = 0.0;
    }
    (init, segs)
}

/// HLS 播放计划：初始化段 + 分片（地址与时长）
#[derive(Clone)]
struct HlsPlan {
    init_url: String,
    segments: Vec<(String, f64)>,
}

impl HlsPlan {
    /// 按目标秒定位分片：返回 (分片下标, 该分片起始秒)
    fn locate(&self, target: f64) -> (usize, f64) {
        let mut acc = 0.0;
        for (i, (_, dur)) in self.segments.iter().enumerate() {
            if acc + dur > target {
                return (i, acc);
            }
            acc += *dur;
        }
        let last = self.segments.len().saturating_sub(1);
        let last_start = (acc - self.segments.last().map(|s| s.1).unwrap_or(0.0)).max(0.0);
        (last, last_start)
    }
}

/// 拉取并解析 HLS 播放计划（主列表自动跟随第一个变体）
fn fetch_hls_plan(
    client: &reqwest::blocking::Client,
    playlist_url: &str,
    token: &str,
    shared: &Arc<SourceShared>,
) -> Result<HlsPlan, String> {
    let mut pl_url = playlist_url.to_string();
    let mut text =
        String::from_utf8_lossy(&hls_get_bytes(client, &pl_url, token, shared)?).to_string();
    if text.contains("#EXT-X-STREAM-INF") {
        let Some(variant) = text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with('#'))
        else {
            return Err("HLS 主列表缺少变体地址".into());
        };
        pl_url = join_url(&pl_url, variant);
        text = String::from_utf8_lossy(&hls_get_bytes(client, &pl_url, token, shared)?).to_string();
    }
    let (init_rel, segments) = parse_media_playlist(&text);
    if segments.is_empty() {
        return Err("HLS 播放列表为空".into());
    }
    let Some(init_rel) = init_rel else {
        return Err("HLS 播放列表缺少 EXT-X-MAP".into());
    };
    Ok(HlsPlan {
        init_url: join_url(&pl_url, &init_rel),
        segments: segments
            .into_iter()
            .map(|(rel, dur)| (join_url(&pl_url, &rel), dur))
            .collect(),
    })
}

/// 从 init.mp4 的 `dfLa` 盒提取 FLAC 元数据，拼出原生 FLAC 流头（"fLaC" + STREAMINFO 等）。
/// 找不到 `dfLa` 说明不是 FLAC（如 AAC），调用方走 fMP4 透传。
fn flac_header_from_init(init: &[u8]) -> Option<Vec<u8>> {
    let pos = find_subslice(init, b"dfLa")?;
    let size_off = pos.checked_sub(4)?;
    let size = be32(init.get(size_off..size_off + 4)?) as usize;
    let payload_start = pos + 4;
    let end = (size_off + size).min(init.len());
    if end <= payload_start {
        return None;
    }
    let payload = &init[payload_start..end];
    // dfLa 可能带 4 字节 version/flags，也可能直接是元数据块；
    // STREAMINFO 块头为 [last|type=0][len 0x00][0x00][0x22]（长度 34 字节），
    // 按该 4 字节序列定位，避免错位。
    let mut meta_start = None;
    for i in 0..payload.len().saturating_sub(4) {
        if payload[i] & 0x7f == 0
            && payload[i + 1] == 0x00
            && payload[i + 2] == 0x00
            && payload[i + 3] == 0x22
        {
            meta_start = Some(i);
            break;
        }
    }
    let start = meta_start.unwrap_or(4);
    if end <= payload_start + start {
        return None;
    }
    let meta = &payload[start..];
    let mut header = Vec::with_capacity(meta.len() + 4);
    if meta.starts_with(b"fLaC") {
        header.extend_from_slice(meta);
    } else {
        header.extend_from_slice(b"fLaC");
        header.extend_from_slice(meta);
    }
    Some(header)
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn be64(b: &[u8]) -> u64 {
    u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

/// 从 fMP4 分片（moof + mdat）中提取各样本（FLAC 帧）在分片内的字节区间
fn parse_sample_ranges(seg: &[u8]) -> Result<Vec<(usize, usize)>, String> {
    // 顶层扫描：定位 moof
    let mut i = 0usize;
    let mut moof_off = None;
    let mut moof_len = 0usize;
    while i + 8 <= seg.len() {
        let size = be32(&seg[i..]) as usize;
        if size < 8 || i + size > seg.len() {
            break;
        }
        if &seg[i + 4..i + 8] == b"moof" {
            moof_off = Some(i);
            moof_len = size;
        }
        i += size;
    }
    let moof_off = moof_off.ok_or("分片缺少 moof")?;
    let moof_end = moof_off + moof_len;

    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut cursor: Option<usize> = None;
    let mut p = moof_off + 8;
    while p + 8 <= moof_end {
        let size = be32(&seg[p..]) as usize;
        if size < 8 || p + size > moof_end {
            break;
        }
        if &seg[p + 4..p + 8] == b"traf" {
            let traf_end = p + size;
            let mut base_data: Option<usize> = None;
            let mut default_size: Option<usize> = None;
            let mut q = p + 8;
            while q + 8 <= traf_end {
                let bsize = be32(&seg[q..]) as usize;
                if bsize < 8 || q + bsize > traf_end {
                    break;
                }
                match &seg[q + 4..q + 8] {
                    b"tfhd" => {
                        let d = &seg[q + 8..q + bsize];
                        if d.len() >= 8 {
                            let flags = be32(d) & 0x00ff_ffff;
                            let mut r = 8usize;
                            if flags & 0x000001 != 0 && d.len() >= r + 8 {
                                base_data = Some(be64(&d[r..]) as usize);
                                r += 8;
                            }
                            if flags & 0x000002 != 0 {
                                r += 4;
                            }
                            if flags & 0x000008 != 0 {
                                r += 4;
                            }
                            if flags & 0x000010 != 0 && d.len() >= r + 4 {
                                default_size = Some(be32(&d[r..]) as usize);
                            }
                        }
                    }
                    b"trun" => {
                        let d = &seg[q + 8..q + bsize];
                        if d.len() < 8 {
                            q += bsize;
                            continue;
                        }
                        let flags = be32(d) & 0x00ff_ffff;
                        let count = be32(&d[4..]) as usize;
                        let mut r = 8usize;
                        let mut off: Option<i64> = None;
                        if flags & 0x000001 != 0 {
                            if d.len() < r + 4 {
                                return Err("trun data_offset 越界".into());
                            }
                            off = Some(
                                i32::from_be_bytes([d[r], d[r + 1], d[r + 2], d[r + 3]]) as i64
                            );
                            r += 4;
                        }
                        if flags & 0x000004 != 0 {
                            r += 4;
                        }
                        let mut total = 0usize;
                        for _ in 0..count {
                            if flags & 0x000100 != 0 {
                                r += 4; // sample_duration
                            }
                            let sz = if flags & 0x000200 != 0 {
                                if d.len() < r + 4 {
                                    return Err("trun 样本表越界".into());
                                }
                                let v = be32(&d[r..]) as usize;
                                r += 4;
                                v
                            } else {
                                default_size.ok_or("trun 缺少样本大小")?
                            };
                            if flags & 0x000400 != 0 {
                                r += 4; // sample_flags
                            }
                            if flags & 0x000800 != 0 {
                                r += 4; // sample_composition_time_offset
                            }
                            total += sz;
                        }
                        let start = match off {
                            Some(o) => (base_data.unwrap_or(moof_off) as i64 + o) as usize,
                            None => cursor.unwrap_or(moof_end),
                        };
                        if start + total > seg.len() {
                            return Err("样本数据越界".into());
                        }
                        if total > 0 {
                            ranges.push((start, total));
                            cursor = Some(start + total);
                        }
                    }
                    _ => {}
                }
                q += bsize;
            }
        }
        p += size;
    }
    Ok(ranges)
}

/// 从重组出的原生 FLAC 头读取采样率（STREAMINFO 必须是首个元数据块）
fn streaminfo_rate(header: &[u8]) -> Option<u32> {
    // 布局：fLaC(4B) + 块头(4B，type=0、长度 0x22) + STREAMINFO(34B)
    if header.len() < 8 + 13 || header[4] & 0x7f != 0 || &header[5..8] != b"\x00\x00\x22" {
        return None;
    }
    let b = &header[8..];
    // STREAMINFO 字节 10..12 的高 20bit 为采样率（byte10 全 8bit + byte11 全 8bit + byte12 高 4bit）
    Some((((b[10] as u32) << 12) | ((b[11] as u32) << 4) | ((b[12] as u32) >> 4)) & 0x0F_FFFF)
}

/// 回填 STREAMINFO 的 total_samples（36bit）：服务端写 0 表示未知长度，
/// symphonia 据此得出 num_frames=None —— 时长未知、seek 时长校验失效
/// （缓存命中后 seek 报 requested seek timestamp is out-of-range）
fn patch_streaminfo_samples(header: &mut [u8], total: u64) {
    if header.len() < 8 + 18 || header[4] & 0x7f != 0 || &header[5..8] != b"\x00\x00\x22" {
        return;
    }
    let total = total.min((1u64 << 36) - 1);
    let s = 8; // STREAMINFO 起始
    // 36bit 位于字节 13 低 4bit（高 4 位）+ 字节 14..18（低 32 位）
    header[s + 13] = (header[s + 13] & 0xF0) | (((total >> 32) & 0x0F) as u8);
    header[s + 14..s + 18].copy_from_slice(&(total as u32).to_be_bytes());
}

/// 校验 trun 给出的每个样本（FLAC 帧）起始处是否落在合法帧同步码上；
/// 任一帧失步说明该分片解析错位或数据损坏，整片不可用
fn validate_flac_samples(seg: &[u8], ranges: &[(usize, usize)]) -> bool {
    ranges
        .iter()
        .all(|&(start, len)| len >= 2 && seg[start] == 0xFF && (seg[start + 1] & 0xFE) == 0xF8)
}

/// 分片 → 重组后的原生 FLAC 帧字节；解析失败或帧校验失败返回 None（坏片）
fn flac_samples_of(seg: &[u8]) -> Option<Vec<u8>> {
    let ranges = parse_sample_ranges(seg).ok()?;
    if !validate_flac_samples(seg, &ranges) {
        return None;
    }
    let mut out = Vec::new();
    for (start, len) in ranges {
        out.extend_from_slice(&seg[start..start + len]);
    }
    Some(out)
}

/// 单个分片的拉取结果：坏片重试后仍不可用则跳过（丢约 2s 音频但不中断播放）
enum SegOutcome {
    Ok(Arc<Vec<u8>>),
    Skip(String),
    Err(String),
}

/// 同一首曲目的 HLS 分片复用缓存。
/// seek 目前是「重建播放管线」：旧的 SourceShared 缓冲会被丢弃，
/// 若没有这层缓存，每次拖动进度条都要把目标之后的分片重新下载一遍。
/// 键为分片下标，值为组装后（已剥离 fMP4 外壳）的字节。
struct HlsSegStore {
    segs: Mutex<Vec<Option<Arc<Vec<u8>>>>>,
}

impl HlsSegStore {
    fn new(count: usize) -> Self {
        Self {
            segs: Mutex::new((0..count).map(|_| None).collect()),
        }
    }

    fn len(&self) -> usize {
        self.segs.lock().unwrap().len()
    }

    /// 读取已缓存的分片（无则 None）
    fn get(&self, index: usize) -> Option<Arc<Vec<u8>>> {
        self.segs.lock().unwrap().get(index).cloned().flatten()
    }

    /// 回填一个已校验通过的分片
    fn put(&self, index: usize, bytes: Arc<Vec<u8>>) {
        if let Some(slot) = self.segs.lock().unwrap().get_mut(index) {
            *slot = Some(bytes);
        }
    }

    /// 统计 [from, to) 区间内已缓存的分片数（启动日志用）
    fn count_filled(&self, from: usize, to: usize) -> usize {
        let segs = self.segs.lock().unwrap();
        segs.iter()
            .enumerate()
            .filter(|(i, s)| *i >= from && *i < to && s.is_some())
            .count()
    }
}

/// 取一个分片：优先命中复用缓存；未命中则下载 → 重组 → 帧校验，
/// 坏片自动重下（最多 3 次），通过后回填缓存。index 为分片全量下标（0 基）。
fn fetch_segment(
    client: &reqwest::blocking::Client,
    url: &str,
    token: &str,
    shared: &Arc<SourceShared>,
    passthrough: bool,
    store: Option<&Arc<HlsSegStore>>,
    index: usize,
) -> SegOutcome {
    if let Some(hit) = store.and_then(|s| s.get(index)) {
        return SegOutcome::Ok(hit);
    }
    for attempt in 0..3u32 {
        if shared.cancel() {
            return SegOutcome::Err("已取消".into());
        }
        let bytes = match hls_get_bytes(client, url, token, shared) {
            Ok(b) => b,
            Err(e) => return SegOutcome::Err(e),
        };
        let assembled = if passthrough {
            Some(bytes)
        } else {
            flac_samples_of(&bytes)
        };
        match assembled {
            Some(out) => {
                let arc = Arc::new(out);
                if let Some(s) = store {
                    s.put(index, arc.clone());
                }
                return SegOutcome::Ok(arc);
            }
            None => {
                eprintln!(
                    "[player][hls] 分片 {} 帧校验失败（第 {} 次），重下",
                    index + 1,
                    attempt + 1
                );
                std::thread::sleep(Duration::from_millis(300 * (attempt + 1) as u64));
            }
        }
    }
    SegOutcome::Skip(format!(
        "分片 {} 帧校验连续失败，已跳过（丢约 2s 音频）",
        index + 1
    ))
}

/// 追加一批重组后的字节（同时写缓存，偏移严格连续）
fn hls_push(
    shared: &Arc<SourceShared>,
    cache: &mut Option<crate::audio_cache::CacheWriter>,
    data: &[u8],
) {
    if data.is_empty() {
        return;
    }
    let mut st = shared.buf.lock().unwrap();
    let off = st.data.len() as u64;
    if let Some(w) = cache.as_mut() {
        w.write_at(off, data);
    }
    st.data.extend_from_slice(data);
    st.high = st.data.len() as u64;
    drop(st);
    shared.cv.notify_all();
}

/// HLS 取流线程：拉取 init 段 → 从 start_index 起的分片，
/// FLAC 分片按样本重组为原生 FLAC 流；其他编码透传 fMP4 交给 symphonia。
fn hls_fetch_loop(
    plan: HlsPlan,
    start_index: usize,
    token: &str,
    shared: Arc<SourceShared>,
    mut cache: Option<crate::audio_cache::CacheWriter>,
    // seek 起播场景：补全 start_index 之前的分片后，把整首写入缓存（目录, key）
    full_cache: Option<(std::path::PathBuf, String)>,
    // 同曲目分片复用缓存：seek 重建管线时避免重复下载
    store: Option<Arc<HlsSegStore>>,
) {
    let client = transcode_client(&plan.init_url);
    let start_index = start_index.min(plan.segments.len().saturating_sub(1));

    // 1) init 与首个分片并发拉取：探测需要两者都到位，重叠下载省一个 RTT；
    //    分片缓存已命中时无需再发请求
    let first_cached = store.as_ref().and_then(|s| s.get(start_index));
    let init_url = plan.init_url.clone();
    let first_seg = if first_cached.is_none() && start_index < plan.segments.len() {
        let seg_url = plan.segments[start_index].0.clone();
        let cl = client.clone();
        let sh = shared.clone();
        let tok = token.to_string();
        Some(std::thread::spawn(move || {
            hls_get_bytes(&cl, &seg_url, &tok, &sh)
        }))
    } else {
        None
    };
    let init = match hls_get_bytes(&client, &init_url, token, &shared) {
        Ok(b) => b,
        Err(e) => {
            shared.set_err(format!("HLS 初始化段获取失败: {e}"));
            return;
        }
    };
    // init 必须是 fMP4（第 4..8 字节为 ftyp）；拿到 JSON/错误页说明转码会话已失效，
    // 提前报清晰错误，避免探测阶段出现「no suitable format reader found」
    if init.len() < 12 || &init[4..8] != b"ftyp" {
        shared.set_err(format!(
            "HLS 初始化段内容异常（{} 字节），转码会话可能已失效",
            init.len()
        ));
        return;
    }
    let flac_header = flac_header_from_init(&init);
    let passthrough = flac_header.is_none();
    // 流头字节保留：seek 起播时补全缓存要用它拼整首
    let header_bytes: Vec<u8> = match flac_header {
        Some(mut h) => {
            // 服务端 STREAMINFO 的 total_samples 写 0（未知长度）：按 m3u8 分片时长
            // 总和 × 采样率回填真实总样本数，让 symphonia 的时长与 seek 校验生效
            if let Some(rate) = streaminfo_rate(&h) {
                let total_secs: f64 = plan.segments.iter().map(|(_, d)| *d).sum();
                patch_streaminfo_samples(&mut h, (total_secs * rate as f64).ceil() as u64);
            }
            eprintln!(
                "[player][hls] FLAC 头 {} 字节，前缀 {:02x?}",
                h.len(),
                &h[..h.len().min(16)]
            );
            h
        }
        None => {
            eprintln!(
                "[player][hls] init.mp4 {} 字节，未找到 dfLa（透传）",
                init.len()
            );
            init
        }
    };
    hls_push(&shared, &mut cache, &header_bytes);
    if let Some(s) = store.as_ref() {
        eprintln!(
            "[player][hls] 分片缓存已就绪 {}/{}（本次剩余 {} 个可直接复用）",
            s.count_filled(0, plan.segments.len()),
            plan.segments.len(),
            s.count_filled(start_index, plan.segments.len())
        );
    }
    eprintln!(
        "[player][hls] 初始化完成：{}，从分片 {}/{} 开始",
        if passthrough {
            "fMP4 透传"
        } else {
            "FLAC 重组"
        },
        start_index,
        plan.segments.len()
    );

    // 与 init 并发下载的首片先写出，保证探测能尽快拿到帧数据
    if let Some(arc) = first_cached {
        hls_push(&shared, &mut cache, &arc);
    } else if let Some(handle) = first_seg {
        let bytes = match handle
            .join()
            .unwrap_or_else(|_| Err("分片下载线程异常".into()))
        {
            Ok(b) => b,
            Err(e) => {
                shared.set_err(format!("HLS 分片 {} 获取失败: {e}", start_index));
                return;
            }
        };
        // 就地重组+校验；不合格再走 fetch_segment 重下（含缓存回填）
        let first = if passthrough {
            Some(Arc::new(bytes))
        } else {
            flac_samples_of(&bytes).map(Arc::new)
        };
        let outcome = match first {
            Some(arc) => SegOutcome::Ok(arc),
            None => {
                eprintln!(
                    "[player][hls] 首分片 {} 帧校验失败，重下",
                    start_index + 1
                );
                fetch_segment(
                    &client,
                    &plan.segments[start_index].0,
                    token,
                    &shared,
                    passthrough,
                    store.as_ref(),
                    start_index,
                )
            }
        };
        match outcome {
            SegOutcome::Ok(arc) => {
                if let Some(s) = store.as_ref() {
                    s.put(start_index, arc.clone());
                }
                hls_push(&shared, &mut cache, &arc);
            }
            // 首片不可用 = 没有任何可播放数据，只能报错
            SegOutcome::Skip(msg) => {
                shared.set_err(format!("{msg}（首分片）"));
                return;
            }
            SegOutcome::Err(e) => {
                shared.set_err(format!("HLS 分片 {} 获取失败: {e}", start_index));
                return;
            }
        }
    }

    // 3) 并行拉取剩余分片（按序重组）
    let seg_urls: Vec<String> = plan.segments[(start_index + 1).min(plan.segments.len())..]
        .iter()
        .map(|(url, _)| url.clone())
        .collect();
    let total_segs = seg_urls.len();
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let results: Mutex<Vec<Option<SegOutcome>>> =
        Mutex::new((0..total_segs).map(|_| None).collect());
    let done = Condvar::new();
    /// HLS 分片并发下载数（单个分片约 130KB）
    const HLS_WORKERS: usize = 4;
    /// 预读窗口：最多领先解码位置约 8MB（≈ 120 个分片 / 4 分钟音频），
    /// 让 4 路并发的吞吐真正用起来；播放器暂停时解除限速整首缓冲
    const HLS_READAHEAD_BYTES: u64 = 8 * 1024 * 1024;
    let workers = total_segs.min(HLS_WORKERS).max(1);
    let mut aborted = false;

    std::thread::scope(|scope| {
        for _ in 0..workers {
            let client = client.clone();
            let seg_urls = &seg_urls;
            let shared_ref: &Arc<SourceShared> = &shared;
            let next = &next;
            let stop = &stop;
            let results = &results;
            let done = &done;
            let store = store.clone();
            scope.spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= total_segs || stop.load(Ordering::SeqCst) || shared_ref.cancel() {
                        break;
                    }
                    // 滑动窗口限速：领先解码位置过多时暂停拉取，避免 seek 后把剩余
                    // 分片一次性全部下载；播放器暂停时不限速，后台把整首缓冲完。
                    // 命中复用缓存的分片不占网络，无需限速（读取即完成）
                    if store.as_ref().and_then(|s| s.get(i + start_index)).is_none() {
                        loop {
                            if stop.load(Ordering::SeqCst) || shared_ref.cancel() {
                                return;
                            }
                            if shared_ref.paused.load(Ordering::SeqCst) {
                                break;
                            }
                            let ahead = {
                                let st = shared_ref.buf.lock().unwrap();
                                st.high.saturating_sub(st.consumed)
                            };
                            if ahead < HLS_READAHEAD_BYTES {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                    // 优先命中复用缓存；未命中则下载 + 帧校验，坏片自动重下
                    let r = fetch_segment(
                        &client,
                        &seg_urls[i],
                        token,
                        shared_ref,
                        passthrough,
                        store.as_ref(),
                        i + start_index,
                    );
                    let mut g = results.lock().unwrap();
                    g[i] = Some(r);
                    done.notify_all();
                }
            });
        }

        // 主线程按序写出（保证 FLAC 帧顺序与缓存偏移连续）
        for i in 0..total_segs {
            let r = {
                let mut g = results.lock().unwrap();
                loop {
                    if let Some(r) = g[i].take() {
                        break r;
                    }
                    if shared.cancel() || stop.load(Ordering::SeqCst) {
                        break SegOutcome::Err("已取消".to_string());
                    }
                    g = done.wait(g).unwrap();
                }
            };
            match r {
                SegOutcome::Ok(bytes) => hls_push(&shared, &mut cache, &bytes),
                SegOutcome::Skip(msg) => eprintln!("[player][hls] {msg}"),
                SegOutcome::Err(e) => {
                    stop.store(true, Ordering::SeqCst);
                    shared.set_err(format!("HLS 分片 {} 处理失败: {e}", i));
                    aborted = true;
                    break;
                }
            }
            if i % 30 == 0 {
                eprintln!("[player][hls] 已下载分片 {}/{}", i + 1, total_segs);
            }
        }
    });

    if aborted {
        return;
    }

    if let Some(w) = cache.as_mut() {
        w.commit();
    }
    {
        let mut st = shared.buf.lock().unwrap();
        let len = st.data.len() as u64;
        st.total = Some(len);
        st.high = len;
        st.eof = true;
    }
    shared.cv.notify_all();

    // 4) seek 起播场景：补全 start_index 之前的分片，把整首写入缓存
    //    （播放流只能从头往后追加，缓存文件则独立按 0..end 顺序组装）
    if start_index > 0 && !shared.cancel() {
        if let Some((dir, key)) = full_cache {
            let prefix_urls: Vec<String> = plan.segments[..start_index]
                .iter()
                .map(|(u, _)| u.clone())
                .collect();
            match download_segments_concat(
                &client,
                &prefix_urls,
                passthrough,
                token,
                &shared,
                store.as_ref(),
            ) {
                Ok(prefix) => {
                    let suffix = {
                        let st = shared.buf.lock().unwrap();
                        st.data[header_bytes.len()..].to_vec()
                    };
                    let mut full =
                        Vec::with_capacity(header_bytes.len() + prefix.len() + suffix.len());
                    full.extend_from_slice(&header_bytes);
                    full.extend_from_slice(&prefix);
                    full.extend_from_slice(&suffix);
                    if let Some(mut w) = crate::audio_cache::CacheWriter::begin(&dir, &key) {
                        w.write_at(0, &full);
                        w.commit();
                        eprintln!(
                            "[player][hls] 缓存补全完成：{} 字节（含前 {} 个分片）",
                            full.len(),
                            start_index
                        );
                    }
                }
                Err(e) => eprintln!("[player][hls] 缓存补全失败: {e}"),
            }
        }
    }

    eprintln!("[player][hls] 全部完成");
}

/// 并行下载并按序拼接一组分片（不写播放缓冲；用于 seek 后补全缓存的前半段）。
/// 命中复用缓存的分片直接取用；任一坏片则放弃本次补全（不写残缺缓存）
fn download_segments_concat(
    client: &reqwest::blocking::Client,
    seg_urls: &[String],
    passthrough: bool,
    token: &str,
    shared: &Arc<SourceShared>,
    store: Option<&Arc<HlsSegStore>>,
) -> Result<Vec<u8>, String> {
    let total = seg_urls.len();
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<SegOutcome>>> =
        Mutex::new((0..total).map(|_| None).collect());
    let done = Condvar::new();
    let stop = AtomicBool::new(false);
    let workers = total.min(4).max(1);
    let mut out: Option<Result<Vec<u8>, String>> = None;

    std::thread::scope(|scope| {
        for _ in 0..workers {
            let client = client.clone();
            let seg_urls = seg_urls;
            let next = &next;
            let stop = &stop;
            let results = &results;
            let done = &done;
            let store = store.cloned();
            scope.spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= total || stop.load(Ordering::SeqCst) || shared.cancel() {
                        break;
                    }
                    // 前缀分片下标即 i（从 0 编号）
                    let r = fetch_segment(
                        &client,
                        &seg_urls[i],
                        token,
                        shared,
                        passthrough,
                        store.as_ref(),
                        i,
                    );
                    let mut g = results.lock().unwrap();
                    g[i] = Some(r);
                    done.notify_all();
                }
            });
        }

        let mut acc = Vec::new();
        for i in 0..total {
            let r = {
                let mut g = results.lock().unwrap();
                loop {
                    if let Some(r) = g[i].take() {
                        break r;
                    }
                    if shared.cancel() || stop.load(Ordering::SeqCst) {
                        break SegOutcome::Err("已取消".to_string());
                    }
                    g = done.wait(g).unwrap();
                }
            };
            match r {
                SegOutcome::Ok(bytes) => acc.extend_from_slice(&bytes),
                SegOutcome::Skip(msg) => {
                    stop.store(true, Ordering::SeqCst);
                    out = Some(Err(msg));
                    break;
                }
                SegOutcome::Err(e) => {
                    stop.store(true, Ordering::SeqCst);
                    out = Some(Err(format!("分片 {} 获取失败: {e}", i)));
                    break;
                }
            }
        }
        if out.is_none() {
            out = Some(if shared.cancel() {
                Err("已取消".into())
            } else {
                Ok(acc)
            });
        }
    });
    out.unwrap_or_else(|| Err("已取消".into()))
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
    /// 最近一次 load 的请求：HLS 曲目 seek 时据此按目标分片重新加载
    last_req: Mutex<Option<LoadTrackRequest>>,
    /// 当前音源是否为 HLS 分片流（false 表示缓存文件或直连流，可直接 seek）
    hls_active: AtomicBool,
    /// HLS 播放计划缓存（同一首 seek 重载时避免重复拉取 playlist）
    hls_plan_cache: Mutex<Option<(String, HlsPlan)>>,
    /// 同一首 HLS 分片的复用缓存：seek 走「重建播放管线」路径，
    /// 若不保留已下载分片，每次拖动都要把剩余整首重新拉一遍网络
    hls_seg_store: Mutex<Option<(String, Arc<HlsSegStore>)>>,
    /// 加载/seek 重载串行化：避免前端连续拖动导致多个 load 交叉执行
    seek_lock: Mutex<()>,
    /// 拖动期间的最新目标位置：加载完成后若有更新的目标则再重载一次
    pending_seek: Mutex<Option<f64>>,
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
            last_req: Mutex::new(None),
            hls_active: AtomicBool::new(false),
            hls_plan_cache: Mutex::new(None),
            hls_seg_store: Mutex::new(None),
            seek_lock: Mutex::new(()),
            pending_seek: Mutex::new(None),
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
        let http = transcode_client(api)
            .post(format!("{api}/track/transcode"))
            .header("Cookie", crate::relay::nas_cookie(token, api))
            .json(&serde_json::json!({ "guid": guid, "output": transcode_output() }))
            .send()
            .map_err(|e| format!("请求转码失败: {e}"))?;
        let http_status = http.status();
        let raw = http.text().unwrap_or_default();
        eprintln!("[player][transcode] HTTP {http_status} {raw}");

        let resp: serde_json::Value =
            serde_json::from_str(&raw).map_err(|e| format!("转码响应解析失败: {e}"))?;
        // 接口统一包裹 {code, msg, data}：状态在 data 内，兼容直接返回 status 的实现
        let data = resp.get("data").filter(|v| v.is_object()).unwrap_or(&resp);
        let status = data.get("status").and_then(|v| v.as_str()).unwrap_or("");
        if status != "success" && status != "ready" {
            let msg = data
                .get("errmsg")
                .or_else(|| data.get("msg"))
                .or_else(|| resp.get("msg"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            return Err(match msg {
                Some(m) => format!("转码失败: {m}"),
                None => {
                    format!("转码失败: 转码任务启动失败（status={status:?}, HTTP {http_status}）")
                }
            });
        }

        *self.shared.transcode_guid.lock().unwrap() = Some(guid.to_string());
        self.spawn_transcode_heartbeat(api, token, guid, source_shared);
        Ok(())
    }

    /// 转码会话心跳：随 source.cancel 退出。
    /// seek 重载复用会话时旧 source 已取消，必须用新 source 重新拉起，否则服务端会话被回收
    fn spawn_transcode_heartbeat(
        &self,
        api: &str,
        token: &str,
        guid: &str,
        source_shared: Arc<SourceShared>,
    ) {
        let api_hb = api.to_string();
        let token_hb = token.to_string();
        let guid_hb = guid.to_string();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(TRANSCODE_HEARTBEAT_SECS));
                if source_shared.cancel() {
                    return;
                }
                let timestamp = now_ms();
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
        // 与 seek 重载串行，避免切歌与拖动交叉执行
        let _guard = self.seek_lock.lock().unwrap();
        self.load_inner(req, false)
    }

    /// 加载曲目。reuse_transcode=true 表示同曲 seek 重载：保留转码会话，避免重复建会话
    fn load_inner(&self, req: LoadTrackRequest, reuse_transcode: bool) -> Result<(), String> {
        if req.guid.is_empty() {
            return Err("缺少曲目 guid".into());
        }
        // seek 重载：先摘出当前转码会话，teardown 就不会向服务端发 quit
        let kept_transcode = if reuse_transcode {
            self.shared.transcode_guid.lock().unwrap().take()
        } else {
            None
        };
        self.teardown();
        if let Some(g) = kept_transcode {
            *self.shared.transcode_guid.lock().unwrap() = Some(g);
        }
        *self.last_req.lock().unwrap() = Some(req.clone());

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

        let needs_transcode = track_needs_transcode(req.is_cue, &req.format);
        let seek_target = req.start_time.unwrap_or(0.0).max(0.0);
        // seek 重载只拿到后半段分片，不能复用/写入整首缓存
        let allow_cache = seek_target <= 0.0;
        // 播放缓存：命中则直接以本地文件为音源（无需起转码会话）；未命中再起 HLS 取流
        let cache_dir = crate::audio_cache::dir_of(&self.app);
        let cache_key = crate::audio_cache::cache_key(&req.guid, &req.format, needs_transcode);
        let cached_file = if allow_cache {
            cache_dir
                .as_deref()
                .and_then(|dir| crate::audio_cache::lookup(dir, &cache_key))
                .filter(|path| std::fs::File::open(path).is_ok())
        } else {
            None
        };

        // 转码曲目走 HLS（与原版 web 一致）：/track/hls/{guid}/preset.m3u8
        let mut hls_plan: Option<HlsPlan> = None;
        let mut hls_start_index = 0usize;
        let mut skip_secs = 0.0f64;
        if cached_file.is_none() && needs_transcode {
            let api = api_base_of(&req.server_url);
            let has_session =
                self.shared.transcode_guid.lock().unwrap().as_deref() == Some(req.guid.as_str());
            if !has_session {
                self.start_transcode_session(&req.guid, &api, &req.token, source_shared.clone())?;
            } else {
                // 复用会话：旧心跳已随旧 source.cancel 退出，这里用新 source 重新拉起
                self.spawn_transcode_heartbeat(&api, &req.token, &req.guid, source_shared.clone());
            }
            // 播放计划缓存：同一首 seek 重载不重复拉 playlist
            let cached_plan = {
                let cache = self.hls_plan_cache.lock().unwrap();
                cache
                    .as_ref()
                    .filter(|(g, _)| g == &req.guid)
                    .map(|(_, p)| p.clone())
            };
            let plan = match cached_plan {
                Some(p) => p,
                None => {
                    let pl = format!(
                        "{api}/track/hls/{}/preset.m3u8",
                        encode_uri_component(&req.guid)
                    );
                    let p = fetch_hls_plan(&transcode_client(&pl), &pl, &req.token, &source_shared)
                        .map_err(|e| format!("HLS 播放列表获取失败: {e}"))?;
                    *self.hls_plan_cache.lock().unwrap() = Some((req.guid.clone(), p.clone()));
                    p
                }
            };
            // 按 EXTINF 分片时长定位目标分片，直接从该分片开始下载
            if seek_target > 0.0 {
                let (idx, seg_start) = plan.locate(seek_target);
                hls_start_index = idx;
                skip_secs = (seek_target - seg_start).max(0.0);
                eprintln!(
                    "[player][hls] seek {seek_target:.1}s → 分片 {idx}（起始 {seg_start:.1}s），跳过 {skip_secs:.2}s"
                );
            }
            // 分片复用缓存：同曲目且分片数一致时沿用（seek 重建管线不再重复下载）；
            // 换曲目则整体替换，顺手释放上一首占用的内存
            {
                let mut g = self.hls_seg_store.lock().unwrap();
                let reusable = matches!(
                    g.as_ref(),
                    Some((guid, s)) if guid == &req.guid && s.len() == plan.segments.len()
                );
                if !reusable {
                    *g = Some((
                        req.guid.clone(),
                        Arc::new(HlsSegStore::new(plan.segments.len())),
                    ));
                }
            }
            hls_plan = Some(plan);
            // HLS 为顺序追加型字节源，不做 Range 跳取
            source_shared.append_only.store(true, Ordering::SeqCst);
        }
        self.hls_active.store(hls_plan.is_some(), Ordering::SeqCst);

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
        if seek_target > 0.0 {
            // seek 重载：保持当前状态不发 Loading，进度/图标不抖动；
            // 时钟立即对齐目标位置，避免进度条回跳到旧位置
            {
                let mut clock = self.shared.clock.lock().unwrap();
                clock.base = seek_target;
                clock.started_at = None;
            }
            let current = self.state.lock().unwrap().clone();
            self.emit(self.state_payload(current, None));
        } else {
            self.emit(self.state_payload(PlayState::Loading, None));
        }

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
            // seek 重载只拿到后半段，不写入整首缓存
            let writer = if allow_cache {
                cache_dir
                    .as_deref()
                    .and_then(|dir| crate::audio_cache::CacheWriter::begin(dir, &cache_key))
            } else {
                None
            };
            let token = req.token.clone();
            let sh = source_shared.clone();
            if let Some(plan) = hls_plan {
                // seek 起播：播放流不写缓存，改为后台补全 0..start 后写整首
                let full_cache = if !allow_cache {
                    cache_dir
                        .as_deref()
                        .map(|d| (d.to_path_buf(), cache_key.clone()))
                } else {
                    None
                };
                // 分片复用缓存（上一步已确保为当前曲目）
                let store = self.hls_seg_store.lock().unwrap().as_ref().map(|(_, s)| s.clone());
                std::thread::spawn(move || {
                    hls_fetch_loop(plan, hls_start_index, &token, sh, writer, full_cache, store)
                });
            } else {
                let url = stream_url(&req.server_url, &req.guid);
                std::thread::spawn(move || fetch_loop(url, token, sh, writer));
            }
        }

        // 解码线程
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<Cmd>();
        *self.shared.cmd_tx.lock().unwrap() = Some(cmd_tx);
        let (probe_tx, probe_rx) = std::sync::mpsc::channel::<Result<f64, String>>();
        // 首批样本入队信号：等真正可出声后再把状态置为 Playing，避免「进度走但无声」
        let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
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
                    skip_secs,
                    started_tx,
                );
            });
        }

        // 等探针结果（读头部 + 识别格式）
        match probe_rx.recv_timeout(Duration::from_secs(20)) {
            Ok(Ok(duration)) => {
                if duration > 0.0 {
                    *self.shared.duration.lock().unwrap() = duration;
                }
                // 等首批样本真正入队再起播：进度与出声对齐，避免「进度走但无声」
                if started_rx.recv_timeout(Duration::from_secs(10)).is_err() {
                    eprintln!("[player] 首批音频入队超时，直接起播");
                }
                self.shared.clock.lock().unwrap().start_at(0.0);
                // 从目标分片起播：时钟基准对齐到精确 seek 目标（解码侧会跳过段内前导样本）
                if seek_target > 0.0 {
                    self.shared.clock.lock().unwrap().base = seek_target;
                }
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
                // 恢复播放：取流线程重新启用预读窗口限速
                if let Some(src) = self.shared.source.lock().unwrap().clone() {
                    src.paused.store(false, Ordering::SeqCst);
                }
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
            // 通知取流线程解除预读窗口限速：暂停期间后台继续下载整首
            if let Some(src) = self.shared.source.lock().unwrap().clone() {
                src.paused.store(true, Ordering::SeqCst);
            }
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
        // HLS 曲目：按 EXTINF 时长定位目标分片，从该分片重新组装播放；
        // 复用转码会话与播放计划，只重新拉取 init + 目标分片
        if self.hls_active.load(Ordering::SeqCst) {
            let req = self.last_req.lock().unwrap().clone();
            if let Some(mut r) = req {
                // 先登记目标再抢锁：连续拖动时中间目标会被最新目标覆盖，
                // 持锁者加载完成后只追一次最新位置
                *self.pending_seek.lock().unwrap() = Some(secs);
                let _guard = self.seek_lock.lock().unwrap();
                if *self.pending_seek.lock().unwrap() != Some(secs) {
                    // 等待期间已被更新的拖动覆盖，交给持锁的调用处理
                    return Ok(());
                }
                loop {
                    let target = self.pending_seek.lock().unwrap().take().unwrap_or(secs);
                    let paused = *self.state.lock().unwrap() == PlayState::Paused;
                    r.start_time = Some(target);
                    self.load_inner(r.clone(), true)?;
                    if paused {
                        self.pause()?;
                    }
                    // 加载期间用户又拖到新位置：用最新目标再加载一次
                    if self.pending_seek.lock().unwrap().is_none() {
                        break;
                    }
                }
                return Ok(());
            }
        }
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
    // seek 落点相对分片起点的偏移：解码时丢弃该时长的前导样本
    skip_secs: f64,
    // 首批样本入队信号（发送一次）：调用方据此把状态切到 Playing
    started_tx: std::sync::mpsc::Sender<()>,
) {
    let mut started_tx = Some(started_tx);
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

    // 转码流可能是重组后的原生 FLAC，也可能是透传的 fMP4：不设扩展名提示，按内容探测
    let hint_ext = if track_needs_transcode(req.is_cue, &req.format) {
        ""
    } else {
        req.format.as_str()
    };
    let mut hint = Hint::new();
    if !hint_ext.is_empty() {
        hint.with_extension(hint_ext);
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
    // seek 落点偏移换算成待丢弃样本帧数；u64::MAX 表示尚未按采样率换算
    let mut skip_frames: u64 = u64::MAX;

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
                            // seek 是尽力而为：HLS 追加源在下载完成前可能暂不可 seek，
                            // 只记录日志，不把播放器置为 error 状态
                            &|msg| {
                                let eof = source_shared.buf.lock().map(|st| st.eof).unwrap_or(true);
                                if eof {
                                    eprintln!("[player] {msg}");
                                } else {
                                    eprintln!("[player] {msg}（音频仍在缓冲，完成后可拖动进度）");
                                }
                            },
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

                    // seek 落点在分片内部：丢弃目标点之前的样本，使起播位置与进度条一致
                    if skip_frames == u64::MAX {
                        skip_frames = if skip_secs > 0.0 {
                            (skip_secs * spec.rate() as f64) as u64
                        } else {
                            0
                        };
                    }
                    if skip_frames > 0 {
                        let ch = spec.channels().count().max(1);
                        let frames = (decoded.samples_interleaved() / ch) as u64;
                        let drop = frames.min(skip_frames);
                        if drop > 0 {
                            samples.drain(start..start + drop as usize * ch);
                            skip_frames -= drop;
                        }
                    }

                    // 每 ~200ms 入队一批；积压 >8 批（约 1.6s）时等待，防内存暴涨。
                    // 尚未起播（队列为空）时阈值降到 ~50ms：尽快出声，避免「进度走但无声」
                    let per_sec = spec.rate() as usize * spec.channels().count();
                    let threshold = if queue.len() == 0 {
                        (per_sec / 20).max(1)
                    } else {
                        (per_sec / 5).max(1)
                    };
                    if samples.len() >= threshold {
                        if source_shared.cancel() || !alive(generation) {
                            return;
                        }
                        queue.append(rodio::buffer::SamplesBuffer::new(
                            channel_count(spec.channels().count()),
                            sample_rate(spec.rate()),
                            std::mem::take(&mut samples),
                        ));
                        // 首批音频已可出声：通知 load() 把状态切到 Playing
                        if let Some(tx) = started_tx.take() {
                            let _ = tx.send(());
                        }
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
