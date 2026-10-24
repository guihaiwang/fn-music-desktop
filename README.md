# 飞牛音乐桌面版

飞牛音乐（fnOS Music）Web 端的**桌面客户端**（Tauri v2 + Vue 3），把 NAS 上的音乐库搬到桌面：
原生音频引擎、无边框沉浸式界面、系统媒体键与托盘集成，局域网直连与 FN Connect 外网中继双通道可用。

> ⚠️ 本项目为**第三方非官方客户端**，仅供个人学习与自用，需自备飞牛 NAS 及其音乐服务账号。

![登录页](doc/images/ScreenShot_2026-10-23_203554_565@2x.png)
![首页](doc/images/ScreenShot_2026-10-20_095534_595.png)

## 功能特点

### 账号与网络

- **两种登录方式**：飞牛 NAS SSO 授权登录，或「服务器地址 + 账号密码」；用户名默认记住
- **服务器地址全类型支持**：IPv4 / IPv6 / 域名 / FN ID；地址可带或不带 `http(s)://`，协议由「使用https安全登录」开关决定并记忆
- **FN ID 一键解析**：通过飞牛门户接口解析公网地址，按公网 IPv6 → 公网 IPv4 → FN Connect 中继域名的顺序自动探测并选中首个可用地址
- **局域网服务器发现**：mDNS 自动发现同网段设备，选中后按设备协议与 IP 自动同步 https 开关并回填表单
- **局域网 / 外网双通道**：识别 FN Connect 中继域名（`*.fnos.net` 等）后自动获取并注入 `mode=relay` 准入 Cookie，SSO 授权窗口同样注入，外网不再白屏
- **请求全部经 Rust 侧转发**：无浏览器 CORS 限制；常驻共享 HTTP 客户端复用连接、启用 HTTP/2，可跳过自签证书校验
- **登录态自愈**：启动进入主界面前校验 token，运行中遇到鉴权失败（HTTP 401 / 未登录码）也全局拦截 → 清会话回登录页；网络抖动不会误踢下线
- **内置网络诊断**：传输失败时自动探测 DNS、证书、代理与重定向链，并把结论附在错误信息里

### 浏览与检索

- **首页**：漫游 / 收藏 / 最近播放 / 最近添加 四张入口卡，以及最近播放、最近添加专辑、最近添加歌曲、歌单区块；**停留在首页时切歌会自动刷新首页数据**
- 音乐库、专辑、专辑详情、歌手、歌手详情、风格（流派）、歌单、收藏、最近播放、搜索
- 歌曲表格支持多选批量操作、行内收藏、触底分页加载与**虚拟滚动**（大列表不卡）

### 播放

- **原生播放引擎**：解码与音频输出都在 Rust 主进程（symphonia + rodio），**窗口隐藏 / 最小化不影响播放**
- 播放模式：顺序 / 列表循环 / 单曲循环 / 随机
- **播放队列**：虚拟滚动、展开时自动定位当前播放行；「下一首播放」插入到当前曲目之后，「加入播放列表」追加到队尾
- **漫游播放**：由服务端序列驱动（`roam-start` / `roam-next` / `roam-previous`），播放栏图标切换为漫游标识
- **播放缓存**：未命中时边下边播并落盘，命中则直接读本地文件；默认上限 1 GiB，按 LRU 自动淘汰
- 播放历史上报（`track_play` 事件）

### 歌词与歌曲信息

- **歌词页**：封面展示，**无封面时用随机黑胶 + 圆片组合占位并带转动效果**；含进度、音量与播放控制
- **歌曲信息弹窗**（公共组件，任意页面可复用）：左栏封面与音频参数（码率 / 采样率 / 声道数 / 文件大小 / 添加日期 / 文件路径，路径可一键复制），右栏名称 / 专辑 / 歌手 / 年份 / 曲目序号 / 光盘序号 / 风格
- **更多菜单**：播放、下一首播放、加入播放列表、添加到歌单（含新建歌单）、查看专辑、查看歌手（多歌手时展开子菜单）、歌曲信息

### 桌面集成

- **无边框自绘标题栏**（Windows：拖拽区 + 最小化 / 最大化 / 关闭，最大化对齐系统 Snap Layout）
- **系统托盘**：关闭窗口隐藏到托盘而非退出
- **系统媒体会话与媒体键**：Windows SMTC / macOS Now Playing 展示曲目、封面与播放状态（souvlaki）
- **播放期间阻止系统睡眠 / 休眠**（Windows `SetThreadExecutionState`、macOS IOKit 电源断言）
- **自动更新**：应用启动后静默检查一次，托盘 / 设置页可手动检查；发现新版本经确认后下载、确认后安装
- 自绘滚动条、沉浸式暗色界面

## 技术栈

| 层 | 选型 |
| --- | --- |
| 前端 | Vue 3 + TypeScript + Vite + Pinia + vue-router |
| 桌面容器 | Tauri v2 |
| 音频 | Rust：symphonia（解码）+ rodio（输出） |
| 网络 | Rust：reqwest（native-tls / HTTP/2）+ `tauri-plugin-http` |
| 构建 | pnpm + Cargo |

## 目录结构

```
src/                     前端（Vue 3 + TS）
  api/                   接口层（endpoints / models / http / music / authx 签名）
  components/            通用组件（播放栏、播放队列、歌曲表、歌词层、歌曲信息弹窗…）
  views/                 页面（登录、首页、音乐库、专辑、歌手、风格、歌单、收藏、最近、搜索）
  stores/                Pinia（auth / player / taskPoll）
  utils/                 工具（服务器地址解析、分页、菜单动作、歌单弹窗…）
  assets/                图标与静态素材
src-tauri/               桌面端与原生能力（Rust）
  src/player.rs          原生播放引擎与缓冲
  src/audio_cache.rs     播放缓存（LRU / 原子提交）
  src/nas_http.rs        NAS 请求转发与共享 HTTP 客户端
  src/relay.rs           FN Connect 中继判定与准入 Cookie
  src/sso_win.rs         登录授权窗口（WebView）
  src/discovery.rs       局域网服务器发现（mDNS）
  src/media_session.rs   系统媒体会话（Windows SMTC / macOS Now Playing）
  src/power.rs           播放期间阻止系统睡眠
  src/task_poll.rs       服务端任务（刮削等）轮询与事件推送
  src/dns.rs             网络诊断用的 DNS 兜底解析
doc/images/              界面截图
```

## 开发与构建

前置环境：

- Node ≥ 18 + pnpm（项目使用 pnpm 作为包管理器）
- Rust 工具链
- Tauri 平台依赖：Windows 需 WebView2 与 MSVC 生成工具；macOS 需 Xcode 命令行工具

```bash
pnpm install                 # 安装前端依赖
pnpm tauri dev               # 开发运行（含 Rust 侧）
pnpm tauri build             # 打包安装包
pnpm exec vue-tsc --noEmit   # 前端类型检查
```

## 平台支持

- Windows
- macOS 12+
两端均已适配无边框标题栏、系统托盘、媒体键与播放期间阻止睡眠等能力。
- Linux (未测试)

## 说明

- 本项目与飞牛（fnOS）官方无关联，界面与交互参考其 Web 端实现，相关素材版权归原方所有。
- 使用前请确认你拥有所连接 NAS 与音乐服务的合法访问权限。
