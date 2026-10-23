<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue"
import { invoke } from "@tauri-apps/api/core"
import { listen, type UnlistenFn } from "@tauri-apps/api/event"
import { useRouter } from "vue-router"
import { useAuthStore } from "../stores/auth"
import { authLogin, buildNasOauthUrl, getCurrentUser, getSysConfig, passwordLogin } from "../api/auth"
import { ApiError } from "../api/http"
import type { LoginResult } from "../api/types"
import { getDeviceId } from "../utils/device"
import {
  buildDirectUrl,
  isFnId,
  makeServerConfig,
  normalizeServerInput,
  readServerConfig,
  resolveFnIdCandidates,
  saveServerConfig,
  type ServerConfigSource,
} from "../utils/serverAddress"
import { message } from "../components/message/message"
import AuthBackground from "../components/AuthBackground.vue"
import ServerDiscoveryDialog from "../components/serverDiscoveryDialog.vue"
import appIconUrl from "../assets/logo.png"
import introDiscUrl from "../assets/intro-disc.png"

/* ============ 原版常量（bdf49 chunk 的 de hook） ============ */
const GENRES = ["Pop", "Rock", "Electronic", "Hip-Hop", "R&B", "Jazz", "Folk", "Country", "Classical"]
const PREFIX = "Music     =     "
const FRAME_COUNT = 8
const FRAME_INTERVAL = 150 // ce：图标帧速
const WORD_HOLD = 1400 // le：整词停留
const TYPE_INTERVAL = 60 // ue：打字速度
const INITIAL_DELAY = 900 // k：启动延迟
const ICON_SHOW = 2400 // 图标动画展示时长
const WORD_SWITCH_GAP = 200 // 轮换间隔
const INTRO_EXIT_AT = 850
const INTRO_DONE_AT = 1850

const scanFrames = import.meta.glob("../assets/scan-frames/*.svg", {
  eager: true,
  query: "?url",
  import: "default",
}) as Record<string, string>
const frameUrls = Array.from({ length: FRAME_COUNT }, (_, i) => scanFrames[`../assets/scan-frames/${i + 1}.svg`])

/* ============ 原版 fe：开屏相位 entering → exiting(850ms) → done(1850ms) ============ */
const introPhase = ref<"entering" | "exiting" | "done">("entering")
let introTimers: number[] = []

/* ============ 原版 de：打字机状态机 ============ */
const tw = ref({ pre: `${PREFIX}${GENRES[0]}`, post: "", showCursor: false, iconFrame: 1 })
let frameTimer: number | null = null

function startTypewriter() {
  let word = 0
  let frame = 1
  const stopFrames = () => {
    if (frameTimer !== null) {
      window.clearInterval(frameTimer)
      frameTimer = null
    }
    frame = 1
    tw.value = { ...tw.value, iconFrame: 1 }
  }
  const startFrames = () => {
    if (frameTimer === null) {
      frameTimer = window.setInterval(() => {
        frame = (frame % FRAME_COUNT) + 1
        tw.value = { ...tw.value, iconFrame: frame }
      }, FRAME_INTERVAL)
    }
  }
  const sleep = (ms: number) => new Promise((r) => window.setTimeout(r, ms))

    ; (async () => {
      await sleep(INITIAL_DELAY)
      for (; ;) {
        const cur = `${PREFIX}${GENRES[word]}`
        const next = `${PREFIX}${GENRES[(word + 1) % GENRES.length]}`
        tw.value = { pre: cur, post: "", showCursor: false, iconFrame: frame }
        await sleep(WORD_HOLD)
        startFrames()
        await sleep(ICON_SHOW)
        stopFrames()
        const max = Math.max(cur.length, next.length)
        for (let i = 0; i <= max; i++) {
          tw.value = { pre: next.slice(0, i), post: cur.slice(i + 1), showCursor: i < max, iconFrame: frame }
          await sleep(TYPE_INTERVAL)
        }
        stopFrames()
        word = (word + 1) % GENRES.length
        tw.value = { pre: next, post: "", showCursor: false, iconFrame: 1 }
        await sleep(WORD_SWITCH_GAP)
      }
    })()
}

/* ============ 登录状态 ============ */
const router = useRouter()
const auth = useAuthStore()

/** 上次成功保存的服务器连接信息（表单显示值与实际连接信息分离存储） */
const savedConfig = readServerConfig()
const serverInput = ref(savedConfig?.display || normalizeServerInput(auth.serverUrl))
const username = ref(localStorage.getItem("fnm.username") ?? "")
const password = ref("")
/** 「使用https安全登录」：优先取已保存连接信息的协议，其次记忆值，旧配置按地址前缀推断 */
const useHttps = ref(
  savedConfig
    ? savedConfig.scheme === "https"
    : localStorage.getItem("fnm.useHttps") !== null
      ? localStorage.getItem("fnm.useHttps") === "1"
      : /^https:\/\//i.test(auth.serverUrl),
)
const showPassword = ref(false)

const submitting = ref(false)
const ssoWaiting = ref(false)
/** 正在解析/探测服务器地址（含 FN ID 查询多个候选） */
const resolving = ref(false)
const showForgot = ref(false)
/** 局域网服务器发现弹窗显隐 */
const showDiscover = ref(false)

let unlistenSso: UnlistenFn | null = null
let unlistenSsoClosed: UnlistenFn | null = null
/** 进行中的服务器解析任务：失焦校验与登录提交并发时复用同一次探测 */
let resolveTask: Promise<boolean> | null = null

/**
 * 「使用https安全登录」切换：记忆选择，地址框只保留去协议的纯文本。
 * 实际连接协议在失焦/提交时按开关重新拼接；FN ID 与发现设备名称显示不变。
 */
function onUseHttpsChange() {
  localStorage.setItem("fnm.useHttps", useHttps.value ? "1" : "0")
  const normalized = normalizeServerInput(serverInput.value)
  if (normalized) serverInput.value = normalized
}

/**
 * 地址框失焦时归一化显示并落盘：
 * - 去掉用户手输的 http:// / https:// 前缀（协议只由开关决定）；
 * - 输入带协议时同步开关并记忆；
 * - 直连 IP/域名立即保存一份连接信息，探测成功后补名称。
 * FN ID 与局域网设备名称保持原样，等解析/探测成功后由 prepareServer 保存。
 */
function normalizeServerDisplay() {
  const raw = serverInput.value.trim()
  if (!raw) return
  const hasScheme = /^https?:\/\//i.test(raw)
  const normalized = normalizeServerInput(raw)
  if (!normalized) return
  if (hasScheme) {
    useHttps.value = /^https:\/\//i.test(raw)
    localStorage.setItem("fnm.useHttps", useHttps.value ? "1" : "0")
  }
  serverInput.value = normalized

  const saved = readServerConfig()
  // 已保存的 FN ID / 发现设备名称：不要当成直连地址覆盖
  if (saved && saved.display === normalized) return
  if (isFnId(normalized)) return
  try {
    saveServerConfig(makeServerConfig(normalized, buildDirectUrl(normalized, useHttps.value), "input"))
  } catch {
    // 非法地址交给 prepareServer 统一提示
  }
}

/**
 * 解析服务器输入并按优先级探测候选地址，成功后把可用地址写入 auth store。
 * 表单显示值（display）与请求地址分离：
 * - 用户输入 IP/域名：显示去协议文本，请求按 https 开关拼接；
 * - FN ID：显示保持 FN ID，请求使用解析出的公网候选；
 * - 局域网发现：显示设备名称，请求使用发现到的 IP/端口。
 */
function prepareServer(): Promise<boolean> {
  if (resolveTask) return resolveTask
  resolveTask = doPrepareServer().finally(() => {
    resolveTask = null
  })
  return resolveTask
}

/** prepareServer 的实际执行体；异常统一转成用户提示 */
async function doPrepareServer(): Promise<boolean> {
  const raw = serverInput.value.trim()
  if (!raw) {
    message.warning("请输入 NAS 服务器地址")
    return false
  }
  resolving.value = true
  // 未经失焦直接提交时，同样按输入里带的协议同步开关
  if (/^https?:\/\//i.test(raw)) {
    useHttps.value = /^https:\/\//i.test(raw)
    localStorage.setItem("fnm.useHttps", useHttps.value ? "1" : "0")
  }
  const previous = auth.serverUrl
  const normalized = normalizeServerInput(raw)
  const saved = readServerConfig()
  const savedDisplay = saved && saved.display === normalized ? saved : null
  try {
    let candidates: string[]
    let source: ServerConfigSource
    let display = normalized
    let fnId: string | undefined

    if (savedDisplay?.source === "discovery") {
      // 发现设备：显示保持设备名称，请求用保存的 IP/端口，协议跟随开关
      source = "discovery"
      display = savedDisplay.display
      const scheme = useHttps.value ? "https" : "http"
      const address = savedDisplay.host.includes(":")
        ? `[${savedDisplay.host}]`
        : savedDisplay.host
      candidates = [`${scheme}://${address}${savedDisplay.port ? `:${savedDisplay.port}` : ""}`]
    } else if (savedDisplay?.source === "fnid" && savedDisplay.fnId) {
      // FN ID：每次重新解析公网地址（IP 可能变化），表单仍显示 FN ID
      source = "fnid"
      fnId = savedDisplay.fnId
      candidates = await resolveFnIdCandidates(savedDisplay.fnId, useHttps.value)
    } else if (isFnId(normalized)) {
      source = "fnid"
      fnId = normalized
      candidates = await resolveFnIdCandidates(normalized, useHttps.value)
    } else {
      // 用户输入的 IP/域名：直接按开关拼接
      source = "input"
      candidates = [buildDirectUrl(normalized, useHttps.value)]
    }

    // FN ID：解析出候选后先落盘，保证即使全部候选暂时不可达也保留解析结果
    if (source === "fnid" && fnId && candidates.length > 0) {
      const draft = makeServerConfig(fnId, candidates[0], "fnid", savedDisplay?.name)
      draft.fnId = fnId
      draft.candidates = candidates
      saveServerConfig(draft)
    }

    let lastError: unknown = null
    for (const url of candidates) {
      auth.setServer(url)
      try {
        // 单个候选只等 4s：IPv6 不可达时不能长时间卡住后续候选
        const cfg = await getSysConfig(4000)
        auth.setServerName(cfg.serverName || "")
        // 表单显示值保持不变：去协议文本 / FN ID / 发现设备名称
        serverInput.value = display
        const config = makeServerConfig(
          display,
          url,
          source,
          source === "discovery" ? (savedDisplay?.name || cfg.serverName) : cfg.serverName,
        )
        if (source === "fnid") {
          // FN ID 额外保存解析结果（host/port 已在 config 中，candidates 保留全部公网候选）
          config.fnId = fnId
          config.candidates = candidates
        }
        saveServerConfig(config)
        return true
      } catch (e) {
        lastError = e
      }
    }
    // 全部候选不可用：恢复原地址，避免把连不上的地址留在本地配置里
    auth.setServer(previous)
    throw lastError ?? new Error("无法连接到服务器")
  } catch (e) {
    message.error(e instanceof Error ? e.message : String(e))
    return false
  } finally {
    resolving.value = false
  }
}

/** 地址输入框失焦：归一化显示并探测服务器可用性 */
async function checkServer() {
  normalizeServerDisplay()
  await prepareServer()
}

/**
 * 发现弹窗选中服务器：
 * - 表单显示设备名称（无名称时退回 IP:端口）；
 * - 同步「使用https安全登录」开关；
 * - 把名称、协议、IP、端口持久化，后续请求按保存的信息拼接。
 * 仅回填，不自动发起登录（登录仍由用户主动提交）。
 */
function onServerSelected(url: string, name: string): void {
  try {
    const displayName = name.trim()
    const config = makeServerConfig(displayName, url, "discovery", displayName || undefined)
    if (!config.display) {
      const address = config.host.includes(":") ? `[${config.host}]` : config.host
      config.display = config.port ? `${address}:${config.port}` : address
    }
    useHttps.value = config.scheme === "https"
    localStorage.setItem("fnm.useHttps", useHttps.value ? "1" : "0")
    serverInput.value = config.display
    saveServerConfig(config)
  } catch {
    // 地址格式异常时原样回填，交给后续解析流程兜底
    serverInput.value = url
  }
  showDiscover.value = false
}

/**
 * 登录成功后的统一收尾：
 * 1. 写入会话（token + 登录接口返回的 user）
 * 2. 缓存服务器信息到 localStorage（serverName）：不依赖输入框 change 事件，
 *    回车提交 / SSO 登录等场景也能拿到最新值；失败不阻塞进入主页
 * 3. 再拉一次 /user/me 补全用户信息（登录接口返回的 user 可能缺字段）
 */
async function completeLogin(result: LoginResult) {
  if (!result?.userToken) {
    throw new Error("登录响应异常：未返回 userToken")
  }
  auth.setSession(result.userToken, result.user)
  void (async () => {
    try {
      const cfg = await getSysConfig()
      auth.setServerName(cfg.serverName || "")
    } catch {
      /* 拉取失败保留既有缓存，不影响登录 */
    }
  })()
  try {
    const me = await getCurrentUser()
    if (me) auth.setSession(result.userToken, me)
  } catch (e) {
    // token 无效时不能带着坏会话进主页，否则后续请求会反复触发 120001
    if (e instanceof ApiError && e.unauthorized) {
      auth.clearSession()
      throw e
    }
    /* 网络类失败不阻塞进入主页，保留登录接口返回的用户信息 */
  }
  router.replace({ name: "home" })
}

/** 用户名密码登录 */
async function submitPasswordLogin() {
  if (submitting.value) return
  if (!username.value.trim() || !password.value) {
    message.warning("请输入用户名和密码")
    return
  }
  submitting.value = true
  try {
    // IP/域名直接按 https 开关拼接；FN ID 先解析并探测出可用地址
    if (!(await prepareServer())) return
    const result = await passwordLogin(username.value.trim(), password.value, getDeviceId())
    // 用户名始终记住（不再依赖勾选项）
    localStorage.setItem("fnm.username", username.value.trim())
    await completeLogin(result)
  } catch (e) {
    message.error(e instanceof Error ? e.message : String(e))
  } finally {
    submitting.value = false
  }
}

/** 使用 NAS 账号登录（SSO，应用内授权窗口） */
async function startNasLogin() {
  if (ssoWaiting.value || submitting.value) return
  submitting.value = true
  try {
    if (!(await prepareServer())) return
    const url = await buildNasOauthUrl()
    await invoke("open_sso_login", { url })
    ssoWaiting.value = true
  } catch (e) {
    message.error(e instanceof Error ? e.message : String(e))
  } finally {
    submitting.value = false
  }
}

function cancelNasLogin() {
  ssoWaiting.value = false
  void invoke("close_sso_login").catch(() => { })
}

/** 处理 Rust 端拦截到的 SSO 授权码 */
async function handleSsoCode(code: string) {
  ssoWaiting.value = false
  try {
    const result = await authLogin(code, getDeviceId())
    // 用户名始终记住：优先输入框内容；NAS 授权登录未填用户名时用登录返回的用户名
    const name = username.value.trim() || result.user?.name?.trim() || ""
    if (name) {
      username.value = name
      localStorage.setItem("fnm.username", name)
    }
    await completeLogin(result)
  } catch (e) {
    message.error(e instanceof Error ? e.message : String(e))
  }
}

onMounted(async () => {
  // 首次使用没有历史地址时不探测，避免误弹「请输入服务器地址」
  if (serverInput.value.trim()) void checkServer()
  // SSO 事件仅在 Tauri 环境可用；纯浏览器预览（vite dev 直开）时忽略
  try {
    unlistenSso = await listen<string>("sso:code", (event) => {
      void handleSsoCode(event.payload)
    })
    // SSO 窗口被关闭（含未登录成功的手动关闭）时取消等待态
    unlistenSsoClosed = await listen("sso:closed", () => {
      ssoWaiting.value = false
    })
  } catch {
    unlistenSso = null
    unlistenSsoClosed = null
  }

  // 开屏相位（原版 fe）
  introTimers = [
    window.setTimeout(() => (introPhase.value = "exiting"), INTRO_EXIT_AT),
    window.setTimeout(() => (introPhase.value = "done"), INTRO_DONE_AT),
  ]
  // 打字机（原版 de：isPageReady 后启动）
  const readyTimer = window.setTimeout(() => startTypewriter(), INTRO_DONE_AT)
  introTimers.push(readyTimer)
})

onUnmounted(() => {
  unlistenSso?.()
  unlistenSsoClosed?.()
  introTimers.forEach((t) => window.clearTimeout(t))
  if (frameTimer !== null) window.clearInterval(frameTimer)
})
</script>

<template>
  <!-- DOM 结构对齐原版 /login（1bc04 chunk 的 sL 组件树） -->
  <div class="auth-page semi-always-dark" :class="{ 'auth-page--ready': introPhase === 'done' }">
    <!-- 开屏动画（原版 rI）：ripple + 唱片 -->
    <div v-if="introPhase !== 'done'" class="auth-intro" :class="`auth-intro--${introPhase}`" aria-hidden="true">
      <div class="auth-intro__ripple">
        <span />
        <span />
        <span />
      </div>
      <div class="auth-intro__content" :class="introPhase === 'entering' ? 'is-in' : 'is-out'">
        <div class="auth-intro__disc-wrap">
          <span class="auth-intro__disc-frame">
            <img class="auth-intro__disc" :src="introDiscUrl" alt="" />
          </span>
        </div>
      </div>
    </div>

    <!-- WebGL 背景（原版 _I） -->
    <AuthBackground />

    <!-- 技术装饰标签 + 打字机（原版 PI/NI） -->
    <div class="auth-tech-label auth-tech-label--top-left auth-reveal" data-reveal-order="1">
      PERSONAL MUSIC ARCHIVE
    </div>
    <div class="auth-tech-label auth-tech-label--bottom-left auth-reveal" data-reveal-order="2">
      TRACKS // ALBUMS // ARTISTS
    </div>
    <div class="auth-tech-label auth-tech-label--vertical-right auth-reveal" data-reveal-order="3">
      <span class="auth-genre-slot">
        <img :src="frameUrls[(tw.iconFrame || 1) - 1]" class="auth-genre-icon" alt="" />
        <span class="auth-genre-text-fixed">
          <span>{{ tw.pre }}</span>
          <span class="auth-genre-cursor" :style="{ display: tw.showCursor ? 'inline' : 'none' }">▊</span>
          <span>{{ tw.post }}</span>
        </span>
      </span>
    </div>

    <!-- 登录面板（原版 rL） -->
    <div class="auth-layout">
      <div class="auth-wrapper">
        <main class="auth-panel auth-reveal" data-reveal-order="4">
          <div class="auth-flow-card flex flex-col gap-6">
            <!-- 面板头部（原版 tL）：App 图标 + 飞牛音乐 -->
            <header class="auth-panel-header">
              <img :src="appIconUrl" class="auth-panel-logo" alt="" />
              <div class="auth-panel-heading">
                <h1 class="auth-panel-title">飞牛音乐</h1>
              </div>
            </header>

            <form class="auth-login-form auth-form-stack" @submit.prevent="submitPasswordLogin">
              <div class="auth-form-group auth-reveal">
                <div class="auth-input-wrapper auth-input-wrapper--server">
                  <div class="auth-label-row">
                    <label for="server">NAS服务器地址</label>
                    <button type="button" class="auth-discover-link" @click="showDiscover = true">发现局域网服务器</button>
                  </div>
                  <input id="server" v-model="serverInput" type="text" placeholder="IP地址、域名或FN ID" spellcheck="false"
                    autocomplete="url" @change="checkServer" />
                </div>
                <div class="auth-input-wrapper">
                  <label for="username">用户名</label>
                  <input id="username" v-model="username" type="text" placeholder="请输入用户名" autocomplete="username" />
                </div>
                <div class="auth-input-wrapper auth-input-wrapper--password">
                  <label for="password">密码</label>
                  <input id="password" v-model="password" :type="showPassword ? 'text' : 'password'" placeholder="请输入密码"
                    autocomplete="current-password" aria-required="false" aria-labelledby="password-label" />
                  <button class="password-toggle" type="button" tabindex="-1"
                    :aria-label="showPassword ? '隐藏密码' : '显示密码'" @click="showPassword = !showPassword">
                    <svg viewBox="0 0 24 24" width="18" height="18" fill="none" aria-hidden="true">
                      <path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12Z"
                        stroke="currentColor" stroke-width="1.7" />
                      <circle v-if="!showPassword" cx="12" cy="12" r="3" stroke="currentColor" stroke-width="1.7" />
                      <path v-if="!showPassword" d="M14.8 9.2a3 3 0 0 1-3.6 3.6" stroke="currentColor"
                        stroke-width="1.7" />
                      <circle v-else cx="12" cy="12" r="3" stroke="currentColor" stroke-width="1.7" />
                      <path v-if="showPassword" d="M4 20 20 4" stroke="currentColor" stroke-width="1.7"
                        stroke-linecap="round" />
                    </svg>
                  </button>
                </div>

                <div class="auth-form-extras">
                  <label class="auth-remember-me">
                    <input v-model="useHttps" type="checkbox" @change="onUseHttpsChange" />
                    <span class="auth-checkbox-box" :class="{ checked: useHttps }">
                      <svg class="auth-checkbox-icon auth-checkbox-icon--checked" viewBox="0 0 18 18" width="18"
                        height="18" aria-hidden="true">
                        <rect x="0.5" y="0.5" width="17" height="17" rx="5" fill="#fff" />
                        <path d="M5 9.2 8 12 13 6" fill="none" stroke="#0f0f0f" stroke-width="2" stroke-linecap="round"
                          stroke-linejoin="round" />
                      </svg>
                      <svg class="auth-checkbox-icon auth-checkbox-icon--unchecked" viewBox="0 0 18 18" width="18"
                        height="18" aria-hidden="true">
                        <rect x="1.25" y="1.25" width="15.5" height="15.5" rx="4.5" fill="none" stroke="currentColor"
                          stroke-width="1.5" />
                      </svg>
                    </span>
                    <span class="auth-remember-text">使用https安全登录</span>
                  </label>
                  <span class="auth-forgot-link" @click="showForgot = true">忘记密码？</span>
                </div>
              </div>

              <!-- 底部双按钮并排（原版 auth-bottom-actions 两列 grid） -->
              <div class="auth-bottom-actions auth-reveal">
                <button class="auth-button auth-button--secondary" type="button" :disabled="ssoWaiting || submitting"
                  @click="startNasLogin">
                  使用 NAS 登录
                </button>
                <button class="auth-button auth-button--primary" type="submit" :disabled="submitting || resolving">
                  {{ submitting ? "登录中..." : "登录" }}
                </button>
              </div>
            </form>
          </div>
        </main>
      </div>
    </div>

    <!-- 忘记密码弹窗（原版 auth-forgot-dialog） -->
    <transition name="fade">
      <div v-if="showForgot" class="auth-forgot-dialog-layer" @click.self="showForgot = false">
        <div class="auth-forgot-dialog">
          <div class="auth-forgot-dialog-icon">
            <!-- 锁体（原版 lock-body 50.3×53.5） -->
            <svg class="auth-forgot-dialog-lock-body" viewBox="0 0 51 54" fill="none" aria-hidden="true">
              <path d="M14 22v-6a11.5 11.5 0 0 1 23 0v6" stroke="currentColor" stroke-width="4"
                stroke-linecap="round" />
              <rect x="4" y="21" width="43" height="33" rx="9" fill="currentColor" />
            </svg>
            <!-- 锁点（原版 lock-dots 28×28） -->
            <svg class="auth-forgot-dialog-lock-dots" viewBox="0 0 28 28" fill="none" aria-hidden="true">
              <circle cx="6" cy="14" r="4" fill="currentColor" />
              <circle cx="14" cy="14" r="4" fill="currentColor" />
              <circle cx="22" cy="14" r="4" fill="currentColor" />
            </svg>
          </div>
          <div class="auth-forgot-dialog-copy">
            <h2>忘记密码？</h2>
            <p>如果您是 NAS 用户，请尝试 NAS 帐号登录；</p>
            <p>请联系管理员修改密码。</p>
          </div>
          <button class="auth-forgot-dialog-button" type="button" @click="showForgot = false">确认</button>
        </div>
      </div>
    </transition>

    <transition name="fade">
      <div v-if="ssoWaiting" class="sso-overlay">
        <span class="spinner" aria-hidden="true" />
        <p>已打开 NAS 登录窗口</p>
        <p class="sub">请在授权窗口中完成登录，成功后自动返回</p>
        <button class="auth-button auth-button--secondary sso-cancel" type="button" @click="cancelNasLogin">
          取消
        </button>
      </div>
    </transition>

    <!-- 局域网服务器发现弹窗：选中后回填地址栏 -->
    <ServerDiscoveryDialog :open="showDiscover" @close="showDiscover = false" @select="onServerSelected" />
  </div>
</template>

<style scoped>
/* auth 主体样式全部由原版 CSS 提供；此处仅补充原版 CSS 未覆盖的桌面端实现细节 */

/* 面板头部（原版 tL：header h-[90px] flex items-start gap-4 + 44px 标题 + 20px serverName） */
.auth-panel-header {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 16px;
  height: 90px;
}

.auth-panel-logo {
  width: 64px;
  height: 64px;
  object-fit: contain;
  flex: none;
  border-radius: 14px;
}

.auth-panel-heading {
  display: flex;
  min-width: 0;
  flex: 1;
  height: 100%;
  flex-direction: column;
  justify-content: center;
}

/* 服务器地址 label 行：左侧 label，右侧「发现局域网服务器」入口 */
.auth-label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.auth-discover-link {
  flex: none;
  padding: 0 4px 0 0;
  border: 0;
  background: transparent;
  font-family: inherit;
  font-size: 13px;
  font-weight: 500;
  color: var(--auth-text-secondary);
  cursor: pointer;
  transition: color 0.18s;
}

.auth-discover-link:hover {
  color: var(--auth-text-primary);
  text-decoration: underline;
  text-underline-offset: 3px;
}

.auth-panel-title {
  margin: 0;
  font-size: 40px;
  line-height: 54px;
  font-weight: 700;
  letter-spacing: -1.76px;
  color: var(--auth-text-primary, rgba(255, 255, 255, 0.92));
}

/* 忘记密码弹窗（原版 auth-forgot-dialog 类；图标颜色继承自 dialog 文本色） */
.auth-forgot-dialog-icon {
  color: var(--auth-text-primary, rgba(255, 255, 255, 0.92));
}

/* 密码可见切换（原版为 semi Input modebtn） */
.auth-input-wrapper--password {
  position: relative;
}

.auth-input-wrapper--password input {
  padding-right: 56px;
}

.password-toggle {
  position: absolute;
  right: 16px;
  bottom: 19px;
  width: 26px;
  height: 26px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  background: transparent;
  color: var(--ds-text-secondary, rgba(255, 255, 255, 0.62));
  transition: color 0.2s;
}

.password-toggle:hover {
  color: var(--ds-text-primary, rgba(255, 255, 255, 0.92));
}

/* 忘记密码（原版 auth-forgot-link） */
.auth-forgot-link {
  font-size: 13px;
  color: var(--ds-text-secondary, rgba(255, 255, 255, 0.62));
  cursor: pointer;
}

.auth-forgot-link:hover {
  color: var(--ds-text-primary, rgba(255, 255, 255, 0.92));
}

/* 原生 checkbox 隐藏（原版以图标切换呈现状态） */
.auth-remember-me {
  position: relative;
  cursor: pointer;
  align-items: center;
  gap: 8px;
  display: inline-flex;
  -webkit-user-select: none;
  user-select: none;
}

.auth-remember-me input {
  position: absolute;
  opacity: 0;
  pointer-events: none;
}

.auth-checkbox-box {
  position: relative;
}

.auth-checkbox-icon--checked {
  display: none;
}

.auth-remember-me input:checked+.auth-checkbox-box .auth-checkbox-icon--checked {
  display: block;
}

.auth-remember-me input:checked+.auth-checkbox-box .auth-checkbox-icon--unchecked {
  display: none;
}

.auth-remember-text {
  font-size: 14px;
  color: var(--ds-text-secondary, rgba(255, 255, 255, 0.62));
}

/* SSO 等待遮罩（桌面端交互，原版无对应元素） */
.sso-overlay {
  position: absolute;
  inset: 0;
  z-index: 30;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 40px;
  text-align: center;
  background: rgba(15, 15, 15, 0.82);
  -webkit-backdrop-filter: blur(14px);
  backdrop-filter: blur(14px);
}

.sso-overlay p {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
  letter-spacing: -0.3px;
  color: rgba(255, 255, 255, 0.92);
}

.sso-overlay .sub {
  font-size: 13px;
  font-weight: 400;
  color: rgba(255, 255, 255, 0.62);
}

.sso-cancel {
  width: auto;
  min-width: 180px;
  margin-top: 20px;
}

.spinner {
  width: 30px;
  height: 30px;
  margin-bottom: 12px;
  border-radius: 50%;
  border: 3px solid rgba(255, 255, 255, 0.15);
  border-top-color: #fff;
  animation: spin 0.8s linear infinite;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.25s;
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
