/**
 * 飞牛音乐认证相关 API（对应原版 web 客户端的 auth 接口组）。
 *
 *   GET  /sys/config
 *   POST /user/auth-login           {code, deviceId}      — SSO code 换 token
 *   POST /user/password-login       {username, password(sha256 hex), deviceId}
 *   GET  /user/me
 *   POST /user/logout
 */
import { apiRequest } from "./http"
import { API_ROUTES as R } from "./endpoints"
import { useAuthStore } from "../stores/auth"
import type { FnUser, LoginResult, SysConfig } from "./models"

/**
 * 获取系统配置（含 nasOAuth.clientId / serverName）；登录前接口，不携带旧 token。
 * timeoutMs 用于登录页探测候选服务器：单个候选超时后要尽快尝试下一个。
 * noRetry 用于探测场景：失败立即返回，避免传输层重试放大请求。
 */
export function getSysConfig(timeoutMs?: number, noRetry = false): Promise<SysConfig> {
  return apiRequest<SysConfig>("GET", R.sys.config, undefined, {
    skipAuth: true,
    timeoutMs,
    noRetry,
  })
}

/** SSO 授权码换取登录态（登录接口，不携带旧 token） */
export function authLogin(code: string, deviceId: string): Promise<LoginResult> {
  return apiRequest<LoginResult>(
    "POST",
    R.user.authLogin,
    { code, deviceId },
    { skipAuth: true },
  )
}

/** SHA-256 hex（Web Crypto） */
export async function sha256Hex(input: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(input))
  return Array.from(new Uint8Array(digest))
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("")
}

/** 用户名密码登录（password 为 sha256 hex，与 web 端一致；不携带旧 token） */
export function passwordLogin(
  username: string,
  password: string,
  deviceId: string,
): Promise<LoginResult> {
  return sha256Hex(password).then((hashed) =>
    apiRequest<LoginResult>(
      "POST",
      R.user.passwordLogin,
      {
        username,
        password: hashed,
        deviceId,
      },
      { skipAuth: true },
    ),
  )
}

/** 当前登录用户 */
export function getCurrentUser(): Promise<FnUser> {
  return apiRequest<FnUser>("GET", R.user.me)
}

/** 登出 */
export function logout(): Promise<unknown> {
  return apiRequest("POST", R.user.logout)
}

/* ==================== SSO 登录 ==================== */

/**
 * 构造 fnOS SSO 登录 URL（对应 web 端 getNasOauthUrl）：
 *   {origin}/signin?client_id={clientId}&redirect_uri={/music/oauth/result}&app_name=飞牛音乐
 * 登录成功后 fnOS 会重定向到 redirect_uri 并附带 ?code=xxx，
 * 桌面端在 Rust 侧通过 on_navigation 拦截该跳转提取 code。
 *
 * 登录页已在探测阶段拿到 SysConfig 时直接传入，避免再请求一次 /sys/config。
 */
export async function buildNasOauthUrl(cfg?: SysConfig): Promise<string> {
  const auth = useAuthStore()
  const config = cfg ?? (await getSysConfig())
  const clientId = config.nasOAuth?.clientId
  if (!clientId) {
    throw new Error("NAS 未返回 OAuth clientId，无法使用 NAS 登录")
  }
  const origin = config.nasOAuth?.url || new URL(auth.serverUrl).origin
  const redirectUri = encodeURIComponent(`${origin}/music/oauth/result`)
  const appName = encodeURIComponent("飞牛音乐")
  return `${origin.replace(/\/+$/, "")}/signin?client_id=${encodeURIComponent(clientId)}&redirect_uri=${redirectUri}&app_name=${appName}`
}
