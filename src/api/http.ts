/**
 * HTTP 请求封装。
 * - 通过 @tauri-apps/plugin-http 发起（Rust 端代理，无浏览器 CORS 限制）
 * - 自动附加 authx 签名头
 * - 已登录时附加 Cookie: music-token=<token>（与 web 端一致）
 * - 统一解包 {code,msg,data}
 */
import { fetch } from "@tauri-apps/plugin-http"
import { invoke } from "@tauri-apps/api/core"
import { buildAuthx } from "./authx"
import type { ApiResponse } from "./types"
import { useAuthStore } from "../stores/auth"
import { GATEWAY_INVALID_TOKEN_CODE, isSuccessCode, ResCode, resolveResCodeMessage } from "./resCode"

export class ApiError extends Error {
  constructor(
    public code: number,
    message: string,
    /** 是否为登录态失效（HTTP 401 / 120001 / 网关 INVALID TOKEN） */
    public unauthorized = false,
  ) {
    super(message)
    this.name = "ApiError"
  }
}

export interface RequestOptions {
  query?: Record<string, string | number | boolean | undefined>
  apiKey?: string
  timeoutMs?: number
  /**
   * 不携带 music-token。用于登录、初始化、/sys/config 等未认证接口：
   * 本地残留的过期 token 若被带到登录请求，服务端会先校验 Cookie 并直接返回 120001。
   */
  skipAuth?: boolean
  /**
   * 传输失败时不退避重试。
   * 登录页探测服务器需要快速失败并切换下一个候选，重试会把一次探测放大成多个请求。
   */
  noRetry?: boolean
}

function normalizeServer(url: string): string {
  return url.trim().replace(/\/+$/, "")
}

export function buildApiBase(serverUrl: string): string {
  return `${normalizeServer(serverUrl)}/music/api/v1`
}

/** FN Connect 中继域名家族（外网远程访问入口，需携带 mode=relay 准入 cookie） */
const RELAY_DOMAIN_SUFFIXES = ["fnos.net", "5ddd.com", "trzznas.com"]

/**
 * 判断服务器地址是否经 FN Connect 中继域名访问。
 * 外网走中继时必须携带 mode=relay，局域网直连（IP/DDNS）不需要。
 */
function isRelayHost(serverUrl: string): boolean {
  try {
    const host = new URL(serverUrl).hostname.toLowerCase()
    return RELAY_DOMAIN_SUFFIXES.some((suffix) => host === suffix || host.endsWith(`.${suffix}`))
  } catch {
    return false
  }
}

/** 组装请求 URL 与 headers（authx 签名 + Cookie 令牌），apiRequest / apiRawResponse 共用 */
function prepareRequest(
  method: "GET" | "POST",
  path: string,
  body: unknown,
  opts: RequestOptions = {},
): { url: string; headers: Record<string, string> } {
  const auth = useAuthStore()
  const base = buildApiBase(auth.serverUrl)
  const url = new URL(base + path)
  if (opts.query) {
    for (const [k, v] of Object.entries(opts.query)) {
      if (v !== undefined) url.searchParams.set(k, String(v))
    }
  }

  const headers: Record<string, string> = {
    authx: buildAuthx(method, url.toString(), method === "GET" ? undefined : body, opts.apiKey),
    // 请求伪装对齐 web 原版（UA/Referer 属 fetch 禁改头，unsafe-headers feature 已放行）
    Accept: "*/*",
    "Accept-Language": "zh-CN",
    "User-Agent":
      "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/155.0.0.0 Safari/537.36 Edg/155.0.0.0",
    Referer: `${auth.serverUrl}/music/login`,
  }
  // 外网经 FN Connect 中继域名访问时，中继边缘网关要求请求携带 mode=relay 准入
  // cookie（HttpOnly，由网关以 Set-Cookie 下发，页面 JS 无权写入），否则一律 302
  // 到门户落地页；局域网直连（IP/DDNS）不需要该项。登录后追加 music-token。
  const cookies = isRelayHost(auth.serverUrl)
    ? ["mode=relay", "language=zh-CN"]
    : ["language=zh-CN"]
  if (auth.token && !opts.skipAuth) {
    cookies.push(`music-token=${auth.token}`)
  }
  headers["Cookie"] = cookies.join("; ")
  // FormData（封面上传等）：交给 fetch 自动生成 multipart boundary，不手动设 Content-Type
  if (method === "POST" && body != null && !(body instanceof FormData)) {
    headers["Content-Type"] = "application/json"
  }
  return { url: url.toString(), headers }
}

/**
 * 传输层失败判定：DNS/连接/超时类错误多为环境 DNS 间歇性失败
 * （本机同时配置公共 DNS 与内网 DNS，内网 DNS 对 FN Connect 域名会间歇返回
 * NXDOMAIN，Windows 还会短暂负缓存），这类错误可重试恢复。
 */
function isTransportError(msg: string): boolean {
  return /error sending request|dns|resolve|timed out|timeout|connection|connect|os error 11001|不知道这样的主机/i.test(
    msg,
  )
}

/**
 * 走 Rust 侧共享客户端（`nas_http` 命令）发起请求。
 * 该客户端常驻且按主机缓存（连接池复用 + 主机解析已钉住），而 `tauri-plugin-http`
 * 每次 fetch 都新建一个 reqwest Client（无连接池、无 DNS 缓存），每次都要重做
 * DNS + TCP + TLS 握手，实测比 web 端慢 1~2s。
 */
async function rustRequest(url: string, init: RequestInit, timeoutMs: number): Promise<Response> {
  const headers = Object.entries((init.headers ?? {}) as Record<string, string>)
  const res = await invoke<{ status: number; body: string }>("nas_http", {
    method: (init.method ?? "GET") as string,
    url,
    headers,
    body: typeof init.body === "string" ? init.body : null,
    timeoutMs,
  })
  // 204/205/304 这类无内容状态不能带 body 构造 Response
  const empty = res.status === 204 || res.status === 205 || res.status === 304
  return new Response(empty ? null : res.body, { status: res.status })
}

/**
 * 发送请求：
 * 1) 非 FormData 走 Rust 共享客户端（连接复用，最快路径）；
 * 2) 失败或 FormData 时退回 plugin-http（带退避重试 + Rust 侧解析预热）。
 * 非传输层错误（如 HTTP 状态异常）不重试，直接抛出。
 */
async function sendWithRetry(
  url: string,
  init: RequestInit,
  timeoutMs: number,
  noRetry = false,
): Promise<Response> {
  let lastErr: unknown
  let lastMsg = ""
  if (!(init.body instanceof FormData)) {
    try {
      return await rustRequest(url, init, timeoutMs)
    } catch (e) {
      lastErr = e
      lastMsg = e instanceof Error ? e.message : String(e)
    }
  }
  // 快速失败模式：只补一次 plugin-http 尝试（保留自签证书兜底），不做退避重试
  if (noRetry) {
    try {
      return await fetch(url, {
        ...init,
        connectTimeout: timeoutMs,
        danger: { acceptInvalidCerts: true, acceptInvalidHostnames: true },
      })
    } catch (e) {
      throw (e ?? lastErr)
    }
  }
  const backoff = [800, 2000]
  for (let attempt = 0; attempt <= backoff.length; attempt++) {
    if (attempt > 0) await new Promise((r) => setTimeout(r, backoff[attempt - 1]))
    try {
      return await fetch(url, {
        ...init,
        connectTimeout: timeoutMs,
        // NAS 证书多为自签/私有 CA 签发（如 fn Connect 的 *.fnos.net），浏览器点过
        // "继续前往"即可访问，但 Rust 侧 rustls（webpki 根证书包）会直接握手失败，
        // 报 "error sending request for url (...)"。这里放开证书/主机名校验。
        danger: { acceptInvalidCerts: true, acceptInvalidHostnames: true },
      })
    } catch (e) {
      lastErr = e
      lastMsg = e instanceof Error ? e.message : String(e)
      if (!isTransportError(lastMsg)) break
      try {
        await invoke<string>("nas_resolve", { url })
      } catch {
        /* 解析仍失败则继续退避重试 */
      }
    }
  }
  throw lastErr
}

/**
 * 运行中遇到鉴权失败（HTTP 401 / 服务端 120001 Unauthorized）时通知全局登出。
 * 走 auth store 注册的回调，避免 http.ts 直接依赖 router 造成循环引用。
 * 注意：这里只处理「明确的鉴权失败」，网络类错误绝不当成 token 失效。
 */
function notifyUnauthorized(): void {
  try {
    useAuthStore().notifyUnauthorized()
  } catch {
    /* 纯浏览器预览等异常场景忽略 */
  }
}

/**
 * 判断一次响应是否属于登录态失效。
 * - HTTP 401：无论响应体是什么（含网关返回的 code=99999 INVALID TOKEN）
 * - 服务端 120001：应用层未登录
 * - 99999 且 msg 为 INVALID TOKEN：网关以 200 透传时的兜底识别
 */
function isUnauthorizedResponse(status: number, code?: number | string, msg?: string): boolean {
  if (status === 401) return true
  if (Number(code) === ResCode.Unauthorized) return true
  return Number(code) === GATEWAY_INVALID_TOKEN_CODE && /invalid\s*token/i.test(msg ?? "")
}

export async function apiRequest<T>(
  method: "GET" | "POST",
  path: string,
  body?: unknown,
  opts: RequestOptions = {},
): Promise<T> {
  const { url, headers } = prepareRequest(method, path, body, opts)

  let resp: Response
  try {
    resp = await sendWithRetry(
      url,
      {
        method,
        headers,
        body:
          method === "GET" || body == null
            ? undefined
            : body instanceof FormData
              ? body
              : JSON.stringify(body),
      },
      opts.timeoutMs ?? 8000,
      opts.noRetry ?? false,
    )
  } catch (e) {
    // 纯浏览器预览（无 Tauri runtime）时 plugin-http 不可用
    if (typeof window !== "undefined" && !(window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__) {
      throw new ApiError(-1, "请在飞牛音乐桌面应用内使用（浏览器预览无法访问 NAS 接口）")
    }
    const raw = e instanceof Error ? e.message : String(e)
    throw new ApiError(-1, `网络请求失败：${raw}${await probeDetail(url, raw)}`)
  }

  let json: ApiResponse<T>
  try {
    json = (await resp.json()) as ApiResponse<T>
  } catch {
    // 响应体不是 JSON 时的 HTTP 401：同样视为登录态失效
    const unauthorized = resp.status === 401
    if (unauthorized) notifyUnauthorized()
    throw new ApiError(resp.status, `服务器响应异常 (HTTP ${resp.status})`, unauthorized)
  }
  if (!isSuccessCode(json.code)) {
    // 服务端/网关明确的鉴权失败（token 过期、被登出、INVALID TOKEN）→ 清会话并回登录页
    const unauthorized = isUnauthorizedResponse(resp.status, json.code, json.msg)
    if (unauthorized) {
      // 保留请求路径便于定位：登录接口不应出现 120001，出现即说明旧 token 被携带
      console.warn(`[api] 鉴权失败 ${method} ${path} code=${json.code} msg=${json.msg}`)
      notifyUnauthorized()
    }
    // 文案解析对齐原版：错误码映射表 → 后端 msg 兜底 → "操作失败"
    throw new ApiError(json.code, resolveResCodeMessage(json.code, json.msg), unauthorized)
  }
  return json.data
}

/* ---------- 网络诊断：传输层失败时探测 DNS/证书/代理/重定向链 ---------- */

interface ProbeAttempt {
  status: number | null
  final_url: string | null
  hops: string[]
  errors: string[]
}

interface NetProbe {
  host: string
  port: number
  ips: string[]
  resolve_error: string | null
  strict: ProbeAttempt
  lax: ProbeAttempt
}

function fmtAttempt(a: ProbeAttempt): string {
  if (a.status != null) {
    const chain = a.hops.length ? `（重定向 ${a.hops.join(" → ")}）` : ""
    return `HTTP ${a.status} → ${a.final_url ?? ""}${chain}`
  }
  // 错误链首条是 reqwest 概述，后面的才是底层原因（证书/DNS/代理）
  return `失败[${a.errors.slice(0, 3).join(" | ")}]`
}

/** 传输层失败时做一次应用内探测，把结论追加到错误信息（诊断命令失败则静默跳过） */
async function probeDetail(url: string, rawMsg: string): Promise<string> {
  if (!/error sending request|timed out|timeout|connection|connect|proxy|dns|resolve/i.test(rawMsg)) {
    return ""
  }
  try {
    const p = await invoke<NetProbe>("net_probe", { url })
    const dns = p.ips.length ? `DNS=${p.ips.join(",")}` : `DNS 解析失败(${p.resolve_error ?? "?"})`
    return `｜诊断：${dns}；严格证书校验=${fmtAttempt(p.strict)}；跳过校验=${fmtAttempt(p.lax)}`
  } catch {
    return ""
  }
}
