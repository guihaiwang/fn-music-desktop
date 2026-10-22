/**
 * 认证状态：服务器地址、登录令牌、用户信息（localStorage 持久化）。
 * 仅做状态管理，登录动作在视图层组合 api/auth 完成。
 */
import { defineStore } from "pinia"
import { computed, ref } from "vue"
import type { FnUser } from "../api/types"

const LS_SERVER = "fnm.serverUrl"
const LS_SERVER_NAME = "fnm.serverName"
const LS_TOKEN = "fnm.token"
const LS_USER = "fnm.user"

function readLS(key: string): string {
  try {
    return localStorage.getItem(key) ?? ""
  } catch {
    return ""
  }
}

export const useAuthStore = defineStore("auth", () => {
  const serverUrl = ref(readLS(LS_SERVER) || "")
  const serverName = ref(readLS(LS_SERVER_NAME))
  const token = ref(readLS(LS_TOKEN))
  const user = ref<FnUser | null>(safeParse(readLS(LS_USER)))

  const isLoggedIn = computed(() => token.value.length > 0)

  const isAdmin = computed(() => user.value?.role === "admin")

  function safeParse(raw: string): FnUser | null {
    try {
      return raw ? (JSON.parse(raw) as FnUser) : null
    } catch {
      return null
    }
  }

  /**
   * 设置服务器地址。
   * 地址发生变化时清除旧会话：旧 token 只对原 NAS 有效，带到新地址会被判 120001。
   */
  function setServer(url: string) {
    const next = url.trim().replace(/\/+$/, "")
    if (serverUrl.value && serverUrl.value !== next && token.value) {
      clearSession()
    }
    serverUrl.value = next
    localStorage.setItem(LS_SERVER, next)
  }

  /** 记录 /sys/config 返回的登录服务器信息（登出不清除，回到登录页仍可展示） */
  function setServerName(name: string) {
    serverName.value = name.trim()
    localStorage.setItem(LS_SERVER_NAME, serverName.value)
  }

  function setSession(newToken: string, newUser: FnUser) {
    token.value = newToken
    user.value = newUser
    localStorage.setItem(LS_TOKEN, newToken)
    localStorage.setItem(LS_USER, JSON.stringify(newUser))
  }

  function clearSession() {
    token.value = ""
    user.value = null
    localStorage.removeItem(LS_TOKEN)
    localStorage.removeItem(LS_USER)
  }

  /** 运行中遇到鉴权失败（HTTP 401 / 服务端 120001）时的全局处理器，由 router 注册 */
  let unauthorizedHandler: (() => void) | null = null

  /** 注册全局「鉴权失效」处理器 */
  function setUnauthorizedHandler(handler: () => void) {
    unauthorizedHandler = handler
  }

  /**
   * 收到鉴权失败：清掉登录态并通知全局处理器（跳登录页）。
   * 仅在有登录态时触发，避免登录页自身的失败请求反复触发。
   */
  function notifyUnauthorized(): void {
    if (!isLoggedIn.value) return
    clearSession()
    unauthorizedHandler?.()
  }

  return {
    serverUrl,
    serverName,
    token,
    user,
    isLoggedIn,
    isAdmin,
    setServer,
    setServerName,
    setSession,
    clearSession,
    setUnauthorizedHandler,
    notifyUnauthorized,
  }
})
