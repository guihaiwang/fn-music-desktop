use tauri::{
    Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

pub mod audio_cache;
/// 局域网服务器发现（mDNS `_trim_music._tcp`）
pub mod discovery;
pub mod dns;
/// 系统媒体会话（Windows SMTC / macOS Now Playing / Linux MPRIS）
pub mod media_session;
pub mod nas_http;
pub mod nas_image;
pub mod net_diag;
pub mod player;
/// 播放期间阻止系统睡眠/休眠（桌面平台适配）
pub mod power;
/// FN Connect 中继准入 cookie（mode=relay）的探测、缓存与自动写入
pub mod relay;
pub mod sso_win;
/// 服务器任务列表（/task/list）每 10s 轮询，结果推给前端（骨架，响应结构待确认）
pub mod task_poll;

/// 浏览器 UA 伪装（fn Connect 入口/nginx 对无 UA 客户端可能拒绝）
pub const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/155.0.0.0 Safari/537.36 Edg/155.0.0.0";

/// 兼容渲染模式标记文件名（位于应用配置目录，Windows 即 %APPDATA%/<identifier>/，
/// identifier 见 tauri.conf.json，与 Tauri app_config_dir 的路径规则保持一致）
const COMPAT_RENDERER_FLAG: &str = "compat-renderer";

/// Windows 兼容渲染模式：启动最早期读取标记文件，存在则禁用 GPU 加速
/// （WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--disable-gpu，WebView2 走软件渲染）。
/// 用于个别显卡驱动异常的 Win10 系统修复 backdrop-filter 等合成渲染失效问题，
/// 重启应用生效。必须在任何 webview 创建之前调用（WebView2 Environment
/// 创建时读取该环境变量，晚于窗口创建设置无效）。
#[cfg(target_os = "windows")]
fn apply_compat_renderer_mode() {
    let Ok(appdata) = std::env::var("APPDATA") else {
        return;
    };
    let flag = std::path::Path::new(&appdata)
        .join("com.foolin.fn-music")
        .join(COMPAT_RENDERER_FLAG);
    if flag.is_file() {
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--disable-gpu");
        eprintln!("[compat] 兼容渲染模式已开启：WebView2 禁用 GPU 加速（软件渲染）");
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_compat_renderer_mode() {}

/// 读取兼容渲染模式开关状态
#[tauri::command]
fn compat_renderer_get(app: tauri::AppHandle) -> Result<bool, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("无法获取配置目录: {e}"))?;
    Ok(dir.join(COMPAT_RENDERER_FLAG).is_file())
}

/// 设置兼容渲染模式开关（写/删标记文件，重启应用后生效）
#[tauri::command]
fn compat_renderer_set(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("无法获取配置目录: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
    let flag = dir.join(COMPAT_RENDERER_FLAG);
    if enabled {
        std::fs::write(&flag, b"1").map_err(|e| format!("写入标记失败: {e}"))?;
    } else if let Err(e) = std::fs::remove_file(&flag) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(format!("删除标记失败: {e}"));
        }
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 兼容渲染模式（Windows）：必须在 Builder / webview 创建之前应用环境变量
    #[cfg(target_os = "windows")]
    apply_compat_renderer_mode();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        // 禁用 WebView 默认快捷键与右键菜单（v6 拦截清单：F5/Ctrl+R/F12/Ctrl+P/Ctrl+J/
        // Ctrl+U/Ctrl+O/F3/Ctrl+F/F7/Shift+Tab/右键）——不含复制/粘贴，输入框内
        // Ctrl+C/V/A/X/Z 不受本插件影响（文本选择由前端 user-select 样式控制）
        // release 全部禁用（F5/Ctrl+R/F12/右键菜单等），debug 保留刷新与开发者工具便于调试
        .plugin(
            tauri_plugin_prevent_default::init(), // tauri_plugin_prevent_default::Builder::new()
                                                  //     .with_flags(tauri_plugin_prevent_default::Flags::debug())
                                                  //     .build(),
        );
    #[cfg(target_os = "windows")]
    let builder = builder.plugin(
        tauri_plugin_snap_layout::init()
            .button_id("snap-btn")
            .build(),
    );
    builder
        .plugin(tauri_plugin_os::init())
        // .plugin(tauri_plugin_media::init())
        .plugin(tauri_plugin_http::init())
        // 窗口位置/尺寸记忆：必须在 setup 创建主窗口之前注册。
        // 插件只在「窗口就绪」回调里恢复状态并开始跟踪移动/缩放，
        // 晚于窗口创建注册会导致既不恢复也不记录（退出时写回的是空缓存）。
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = app
                .get_webview_window("main")
                .expect("no main window")
                .set_focus();
        }))
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // 记录主线程：系统媒体会话必须在主线程创建（见 media_session::ensure_init）
            media_session::mark_main_thread();
            // 音频引擎（symphonia + rodio）：初始化失败不中断启动，命令层会报错
            app.manage(player::PlayerHost(std::sync::Mutex::new(None)));
            // 任务列表轮询宿主（保存当前轮询任务的取消信号）
            app.manage(task_poll::TaskPollHost::default());

            // 构建主窗口（优先创建窗口，让界面尽快出现）
            let mut win_builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("飞牛音乐")
                .disable_drag_drop_handler()
                // 深色窗口背景：WebView 加载首屏资源前避免白色闪烁
                .background_color(tauri::window::Color(15, 15, 15, 255))
                .center()
                .min_inner_size(900.0, 680.0)
                .inner_size(1100.0, 730.0);

            // Windows
            #[cfg(target_os = "windows")]
            {
                win_builder = win_builder.decorations(false);
            }

            // macOS
            #[cfg(target_os = "macos")]
            {
                win_builder = win_builder
                    .hidden_title(true)
                    .title_bar_style(tauri::TitleBarStyle::Overlay);
            }
            let window = win_builder.build()?;

            // 音频引擎初始化较重（打开系统音频设备），放到窗口创建后的后台线程，
            // 避免阻塞首屏显示；失败不中断启动，播放命令会返回「音频输出不可用」
            let player_handle = app.handle().clone();
            std::thread::spawn(move || {
                if let Err(e) = player::init(&player_handle) {
                    eprintln!("[player] 音频引擎初始化失败: {e}");
                }
            });

            #[cfg(target_os = "macos")]
            {
                let quit = tauri::menu::PredefinedMenuItem::quit(app, Some("退出"))?;
                let about =
                    tauri::menu::PredefinedMenuItem::about(app, Some("关于飞牛音乐"), None)?;
                let updater = MenuItem::with_id(app, "updater", "检查更新", true, None::<&str>)?;
                let setting = MenuItem::with_id(app, "setting", "设置", true, None::<&str>)?;
                let menu = tauri::menu::Submenu::with_items(
                    app,
                    "飞牛音乐",
                    true,
                    &[&updater, &setting, &about, &quit],
                )?;
                // 「编辑」子菜单（撤销/剪切/复制/粘贴/全选角色项）必须保留：
                // macOS 的 Cmd+C/V/X/A/Z 文本快捷键完全依赖菜单系统的编辑角色派发
                // （performKeyEquivalent → 菜单 → copy:/paste: 等选择器），
                // set_menu 顶掉默认菜单后若不补回，输入框复制/粘贴快捷键会全部失效
                let edit = tauri::menu::SubmenuBuilder::new(app, "编辑")
                    .undo()
                    .redo()
                    .separator()
                    .cut()
                    .copy()
                    .paste()
                    .select_all()
                    .build()?;
                let menus = tauri::menu::MenuBuilder::new(app)
                    .items(&[&menu, &edit])
                    .build()?;
                app.set_menu(menus)?;

                app.on_menu_event(move |app, event| match event.id().0.as_str() {
                    // 菜单「检查更新」→ 通知前端执行更新检查
                    "updater" => {
                        let _ = app.emit("check_update", ());
                    }
                    "setting" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.unminimize();
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                        let _ = app.emit("open_setting", ());
                    }
                    _ => {}
                });
            }

            let Some(main_window) = app.get_webview_window("main") else {
                return Err("没有主窗口".into());
            };

            #[cfg(debug_assertions)] // 仅在调试构建时包含此代码
            main_window.open_devtools();

            let quit_i = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let setting = MenuItem::with_id(app, "setting", "设置", true, None::<&str>)?;
            let updater = MenuItem::with_id(app, "updater", "检查更新", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&updater, &setting, &quit_i])?;

            // 托盘图标复用编译期嵌入的默认窗口图标：不能按相对路径读 icons/，
            // 安装后或双击 exe 时工作目录不是 src-tauri，会导致 setup 失败直接退出
            let tray_icon = app
                .default_window_icon()
                .cloned()
                .ok_or("缺少默认窗口图标")?;
            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("飞牛音乐")
                // .title("飞牛音乐")
                .icon(tray_icon)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "quit" => {
                        app.exit(0);
                    }
                    "setting" => {
                        // 托盘菜单可能在窗口被隐藏/最小化时点击：先把主窗口唤回前台，
                        // 再让前端跳到设置页（前端监听 open_setting → router.push home-settings）
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.unminimize();
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                        let _ = app.emit("open_setting", ());
                    }
                    "updater" => {
                        let _ = app.emit("check_update", ());
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| match event {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } => {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.unminimize();
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    _ => {}
                })
                .build(app)?;

            main_window.on_window_event(move |event| match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    // 关闭按钮只隐藏到托盘，不会触发 RunEvent::Exit
                    let _ = &window.hide();
                }
                WindowEvent::Resized(_) => {
                    let _ = window.app_handle().save_window_state(StateFlags::all());
                }
                _ => {}
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            sso_win::open_sso_login,
            sso_win::close_sso_login,
            dns::nas_resolve,
            nas_http::nas_http,
            discovery::discover_servers,
            audio_cache::cache_stats,
            audio_cache::cache_set_limit,
            audio_cache::cache_clear,
            nas_image::fetch_nas_image,
            net_diag::net_probe,
            player::player_load,
            player::player_preview,
            player::player_play,
            player::player_pause,
            player::player_toggle,
            player::player_stop,
            player::player_seek,
            player::player_set_volume,
            player::player_status,
            task_poll::task_watch_start,
            task_poll::task_watch_stop,
            compat_renderer_get,
            compat_renderer_set
        ])
        .run(tauri::generate_context!())
        .expect("运行tauri应用失败");
}
