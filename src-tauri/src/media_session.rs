//! 系统媒体会话（Windows SMTC / macOS Now Playing / Linux MPRIS）。
//!
//! 音频由 Rust 侧的 rodio 播放，WebView 中没有 `<audio>` 元素，
//! 因此不能依赖 `navigator.mediaSession`；这里用 souvlaki 直接对接系统。
//!
//! - 元数据/播放状态：`player.rs` 在状态变化时调用 [`update`]
//! - 进度：`player.rs` 的 400ms ticker 调用 [`update_progress`]（内部节流到约 1s）
//! - 系统事件：播放/暂停/停止/上一首/下一首/拖动进度/音量
use crate::player::{PlayState, PlayerHost};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

/// 挂在 Tauri State 上的媒体会话宿主
pub struct MediaHost(pub Mutex<Option<MediaControls>>);

/// 进度回写的最小间隔（系统媒体面板不需要 400ms 这么高的频率）
const PROGRESS_INTERVAL_MS: u64 = 900;

/// 上次进度回写时间（Unix 毫秒）
static LAST_PROGRESS_MS: AtomicU64 = AtomicU64::new(0);

/// 主线程 ID（setup 阶段记录）：SMTC 会话必须与窗口所属的 UI 线程绑定
static MAIN_THREAD_ID: OnceLock<std::thread::ThreadId> = OnceLock::new();

/// 记录应用主线程（在 setup 阶段调用一次）
pub fn mark_main_thread() {
    let _ = MAIN_THREAD_ID.set(std::thread::current().id());
}

/// 当前线程是否为主线程（setup 阶段记录的线程）
fn is_main_thread() -> bool {
    MAIN_THREAD_ID
        .get()
        .is_some_and(|id| *id == std::thread::current().id())
}

/// 把系统媒体会话操作调度到主线程执行（已在主线程则同步执行）。
///
/// SMTC 由主窗口所属的 UI 线程持有：在解码线程 / 封面下载线程直接写入元数据，
/// WinRT 可能静默丢弃更新（面板停留在上一次的曲目）。这里统一排队到主线程，
/// 保证初始化与后续更新都发生在同一个线程上。
fn on_main_thread<F>(app: &AppHandle, f: F)
where
    F: FnOnce(&AppHandle) + Send + 'static,
{
    if is_main_thread() {
        f(app);
        return;
    }
    let handle = app.clone();
    if let Err(e) = app.run_on_main_thread(move || f(&handle)) {
        eprintln!("[media] 媒体会话操作调度到主线程失败: {e}");
    }
}

/// 懒初始化系统媒体会话。
///
/// 不能在应用启动时就创建：SMTC 会话一旦登记，即使没有任何曲目，
/// Windows 媒体面板也会出现一张以 exe 路径为标题的空卡片。
/// 因此等到首次真正开始播放（`update` 被调用）时再登记。
pub fn ensure_init(app: &AppHandle) {
    if app.try_state::<MediaHost>().is_some() {
        return;
    }
    // 调用方通常已由 on_main_thread 调度；兜底再排队一次，避免在非 UI 线程创建
    if !is_main_thread() {
        on_main_thread(app, |app| ensure_init(app));
        return;
    }
    if let Err(e) = init(app) {
        eprintln!("[media] 系统媒体会话初始化失败: {e}");
    }
}

/// 初始化系统媒体会话；失败只记录，不影响应用启动。
fn init(app: &AppHandle) -> Result<(), String> {
    if app.try_state::<MediaHost>().is_some() {
        return Ok(());
    }

    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不存在，无法初始化系统媒体会话".to_string())?;

    #[cfg(target_os = "windows")]
    let hwnd = {
        // Tauri 的 HWND 与 souvlaki 的 *mut c_void 来自不同版本的 windows crate，
        let handle = window
            .hwnd()
            .map_err(|e| format!("获取主窗口 HWND 失败: {e}"))?;
        Some(handle.0 as *mut std::ffi::c_void)
    };
    #[cfg(not(target_os = "windows"))]
    let hwnd: Option<*mut std::ffi::c_void> = {
        let _ = &window;
        None
    };

    let mut controls = MediaControls::new(PlatformConfig {
        display_name: "飞牛音乐",
        dbus_name: "com.fnnas.music",
        hwnd,
    })
    .map_err(|e| format!("创建系统媒体会话失败: {e:?}"))?;

    let handle = app.clone();
    controls
        .attach(move |event| on_event(&handle, event))
        .map_err(|e| format!("绑定系统媒体事件失败: {e:?}"))?;

    app.manage(MediaHost(Mutex::new(Some(controls))));
    eprintln!(
        "[media] 系统媒体会话已登记（thread={:?}）",
        std::thread::current().id()
    );
    Ok(())
}

/// 处理系统媒体面板/媒体键事件
fn on_event(app: &AppHandle, event: MediaControlEvent) {
    match event {
        MediaControlEvent::Play => {
            // 有音源才直接操作引擎；启动预览态（仅登记了队列曲目）交给前端加载
            if with_player_value(app, |p| p.has_source()).unwrap_or(false) {
                with_player(app, |p| {
                    let _ = p.play();
                });
            } else {
                let _ = app.emit("media-play", ());
            }
        }
        MediaControlEvent::Pause => with_player(app, |p| {
            let _ = p.pause();
        }),
        MediaControlEvent::Toggle => {
            if with_player_value(app, |p| p.has_source()).unwrap_or(false) {
                with_player(app, |p| {
                    let _ = p.toggle();
                });
            } else {
                let _ = app.emit("media-play", ());
            }
        }
        MediaControlEvent::Stop => with_player(app, |p| {
            let _ = p.stop();
        }),
        // 播放队列在 Pinia 中维护，上一首/下一首交给前端处理
        MediaControlEvent::Next => {
            let _ = app.emit("media-next", ());
        }
        MediaControlEvent::Previous => {
            let _ = app.emit("media-previous", ());
        }
        MediaControlEvent::Seek(direction) => with_player(app, |p| {
            let position = p.status().position;
            let target = if matches!(direction, SeekDirection::Forward) {
                position + 10.0
            } else {
                (position - 10.0).max(0.0)
            };
            let _ = p.seek(target);
        }),
        MediaControlEvent::SetPosition(position) => with_player(app, |p| {
            let _ = p.seek(position.0.as_secs_f64());
        }),
        MediaControlEvent::SetVolume(volume) => with_player(app, |p| {
            let _ = p.set_volume(volume as f32);
        }),
        MediaControlEvent::Raise => {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
        _ => {}
    }
}

/// 同步当前曲目的元数据与播放状态（在状态变化时调用）
pub fn update(
    app: &AppHandle,
    title: &str,
    artist: &str,
    album: &str,
    duration_secs: f64,
    state: &PlayState,
    position_secs: f64,
    cover_url: Option<&str>,
) {
    // 先整理成 owned 数据，再整体调度到主线程写入（调用方可能持有播放器锁，
    // 主线程闭包只访问媒体会话，不会反向加锁）
    let title = title.to_string();
    let artist = artist.to_string();
    let album = album.to_string();
    let state = state.clone();
    let cover_url = cover_url.map(str::to_string);
    let position = position_secs.max(0.0);

    on_main_thread(app, move |app| {
        // WinRT 需要线程级初始化（主线程通常已是 STA，重复初始化返回错误可忽略）
        ensure_winrt();
        // 首次播放时才登记系统媒体会话，避免启动后出现空的媒体卡片
        ensure_init(app);
        eprintln!(
            "[media] update title={title:?} state={state:?} pos={position:.1}s cover={}",
            cover_url.is_some()
        );

        let progress = Some(MediaPosition(Duration::from_secs_f64(position)));
        let playback = match state {
            PlayState::Playing | PlayState::Loading => MediaPlayback::Playing { progress },
            PlayState::Paused => MediaPlayback::Paused { progress },
            _ => MediaPlayback::Stopped,
        };

        let metadata = MediaMetadata {
            title: (!title.is_empty()).then_some(title.as_str()),
            artist: (!artist.is_empty()).then_some(artist.as_str()),
            album: (!album.is_empty()).then_some(album.as_str()),
            cover_url: cover_url.as_deref(),
            duration: (duration_secs > 0.0).then(|| Duration::from_secs_f64(duration_secs)),
        };

        with_controls(app, |controls| {
            if let Err(e) = controls.set_metadata(metadata.clone()) {
                eprintln!("[media] 更新媒体元数据失败（含封面）: {e:?}");
                // 封面读取失败不应阻断标题/歌手：去掉封面重试一次
                let text_only = MediaMetadata {
                    cover_url: None,
                    ..metadata
                };
                if let Err(e) = controls.set_metadata(text_only) {
                    eprintln!("[media] 更新媒体元数据失败: {e:?}");
                }
            }
            if let Err(e) = controls.set_playback(playback) {
                eprintln!("[media] 更新播放状态失败: {e:?}");
            }
        });
    });
}

/// 播放中定期回写进度（内部节流；只在播放态由 ticker 调用）
pub fn update_progress(app: &AppHandle, position_secs: f64) {
    let now = now_ms();
    let last = LAST_PROGRESS_MS.load(Ordering::Relaxed);
    if now.saturating_sub(last) < PROGRESS_INTERVAL_MS {
        return;
    }
    LAST_PROGRESS_MS.store(now, Ordering::Relaxed);

    let position = position_secs.max(0.0);
    on_main_thread(app, move |app| {
        ensure_winrt();
        with_controls(app, |controls| {
            let progress = Some(MediaPosition(Duration::from_secs_f64(position)));
            let _ = controls.set_playback(MediaPlayback::Playing { progress });
        });
    });
}

/// 内置默认封面（与前端 defaultSong.svg 同款音符，预渲染为 600x600 PNG）
const DEFAULT_COVER: &[u8] = include_bytes!("../assets/default-cover.png");

/// 内置默认封面的文件名（常驻，不参与淘汰）
const DEFAULT_COVER_NAME: &str = "_default.png";

/// 封面缓存上限：16 MiB。600px 封面约 50~150 KiB/张，可覆盖上百张，
/// 超出后按最近使用时间淘汰；封面属于可随时重新下载的弱数据，无需无限保留。
const COVER_LIMIT_BYTES: u64 = 16 * 1024 * 1024;

/// 封面缓存目录（应用缓存目录下 `covers/`）
fn cover_dir(app: &AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_cache_dir().ok()?.join("covers");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// 收集封面缓存文件（路径, 大小, mtime）；排除内置默认封面
fn cover_entries(dir: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        if path.file_name().and_then(|n| n.to_str()) == Some(DEFAULT_COVER_NAME) {
            continue;
        }
        if !matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("jpg" | "png" | "webp")
        ) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        out.push((path, meta.len(), mtime));
    }
    out
}

/// 刷新封面的 mtime（LRU 的「最近使用」标记）
fn touch(path: &Path) {
    if let Ok(file) = OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// 按上限淘汰最久未使用的封面（每次写入新封面后调用）
fn evict_covers(app: &AppHandle) {
    // 默认封面常驻：清理前确保它存在，且不参与淘汰
    let _ = default_cover_url(app);

    let Some(dir) = cover_dir(app) else {
        return;
    };
    let mut files = cover_entries(&dir);
    let mut total: u64 = files.iter().map(|(_, size, _)| *size).sum();
    if total <= COVER_LIMIT_BYTES {
        return;
    }
    files.sort_by_key(|(_, _, mtime)| *mtime);
    for (path, size, _) in files {
        if total <= COVER_LIMIT_BYTES {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

/// 无封面曲目的兜底封面：把内置 PNG 写入缓存并返回 `file://` URL。
pub fn default_cover_url(app: &AppHandle) -> Option<String> {
    let dir = cover_dir(app)?;
    let path = dir.join(DEFAULT_COVER_NAME);
    if !path.is_file() {
        std::fs::write(&path, DEFAULT_COVER).ok()?;
    }
    Some(file_url(&path))
}

/// 下载专辑封面到应用缓存并返回系统媒体会话可用的 `file://` URL。
///
/// 系统组件不会携带 NAS 的 `music-token`，因此不能把封面 HTTP 地址直接交给
/// Windows SMTC / macOS / MPRIS；这里在后端带鉴权下载一次，按 coverId 缓存。
pub fn cache_cover(
    app: &AppHandle,
    server_url: &str,
    token: &str,
    cover_id: &str,
) -> Option<String> {
    if cover_id.is_empty() || server_url.is_empty() || token.is_empty() {
        return None;
    }

    let dir = cover_dir(app)?;

    // coverId 是服务端生成的标识；仍做字符白名单，避免路径穿越
    let safe_id: String = cover_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();

    // 已缓存过则直接复用（扩展名按响应类型确定）；命中时刷新 mtime 供 LRU 淘汰
    for ext in ["jpg", "png", "webp"] {
        let path = dir.join(format!("{safe_id}.{ext}"));
        if path.is_file() {
            touch(&path);
            return Some(file_url(&path));
        }
    }

    let mut url = reqwest::Url::parse(&format!(
        "{}/music/api/v1/static/cover",
        server_url.trim_end_matches('/')
    ))
    .ok()?;
    url.query_pairs_mut()
        .append_pair("coverId", cover_id)
        .append_pair("size", "600");

    let builder = reqwest::blocking::Client::builder()
        .user_agent(crate::BROWSER_UA)
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(5))
        // NAS 多为自签/私有 CA 证书
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true);
    // 与音频/转码请求一致：钉住本次 DNS 结果，规避系统 DNS 间歇失败
    let builder = match crate::dns::host_port_of(url.as_str()) {
        Some((host, port)) => crate::dns::pin_builder_blocking(builder, &host, port),
        None => builder,
    };
    let client = builder.build().ok()?;

    let resp = client
        .get(url.clone())
        .header("Cookie", crate::relay::nas_cookie(token, url.as_str()))
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let ext = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.split(';').next().unwrap_or("").trim())
        .map(|ct| match ct {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        })
        .unwrap_or("jpg");

    let bytes = resp.bytes().ok()?;
    if bytes.is_empty() {
        return None;
    }

    let path = dir.join(format!("{safe_id}.{ext}"));
    std::fs::write(&path, &bytes).ok()?;
    evict_covers(app);
    Some(file_url(&path))
}

/// 本地路径转 `file://` URL。
/// Windows 必须保留反斜杠：souvlaki 去掉 `file://` 后会把剩余字符串直接交给
/// `StorageFile::GetFileFromPathAsync`，而 WinRT 不接受正斜杠路径。
/// macOS/Linux 走标准 URL 编码，得到 `file:///...`。
#[cfg(target_os = "windows")]
fn file_url(path: &std::path::Path) -> String {
    format!("file://{}", path.to_string_lossy())
}

#[cfg(not(target_os = "windows"))]
fn file_url(path: &std::path::Path) -> String {
    reqwest::Url::from_file_path(path)
        .map(|url| url.to_string())
        .unwrap_or_else(|_| format!("file://{}", path.to_string_lossy()))
}

/// 对当前媒体会话执行操作
fn with_controls(app: &AppHandle, f: impl FnOnce(&mut MediaControls)) {
    if let Some(host) = app.try_state::<MediaHost>() {
        if let Ok(mut guard) = host.0.lock() {
            if let Some(controls) = guard.as_mut() {
                f(controls);
            }
        }
    }
}

/// 对当前播放器执行操作（播放器未就绪时忽略）
fn with_player(app: &AppHandle, f: impl FnOnce(&crate::player::Player)) {
    let _ = with_player_value(app, f);
}

/// 对当前播放器执行操作并取回结果（播放器未就绪时返回 None）
fn with_player_value<T>(app: &AppHandle, f: impl FnOnce(&crate::player::Player) -> T) -> Option<T> {
    let host = app.try_state::<PlayerHost>()?;
    let guard = host.0.lock().ok()?;
    guard.as_ref().map(|player| f(player))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 确保当前线程已初始化 WinRT/COM。
/// 主线程通常已由 WebView2 初始化为 STA；解码/封面下载线程是普通线程，
/// 需要初始化为 MTA 才能调用 `StorageFile::GetFileFromPathAsync` 等 WinRT API。
/// 已初始化（S_FALSE）或模式冲突（RPC_E_CHANGED_MODE）都无需处理。
#[cfg(target_os = "windows")]
fn ensure_winrt() {
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
}

#[cfg(not(target_os = "windows"))]
fn ensure_winrt() {}
