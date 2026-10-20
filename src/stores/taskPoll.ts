/**
 * 任务列表轮询（前端侧）。
 *
 * 轮询由 Rust 端常驻执行（WebView 隐藏 / 最小化时 Chromium 会把前端定时器节流到分钟级，
 * 故不放前端 setInterval）：每 10s 请求 `/music/api/v1/task/list` 并通过
 * `task-list-update` 事件把原始响应推给前端。这里只负责：监听事件、缓存 payload、
 * 按登录态联动启停轮询命令。
 *
 * 注意：该接口响应结构尚未确认（疑似服务器刮削相关事件），payload 暂存 taskList
 * 而不渲染，待结构确认后再接入 UI。
 */
import { defineStore } from "pinia"
import { ref, watch } from "vue"
import { invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import { useAuthStore } from "./auth"

export const useTaskPollStore = defineStore("taskPoll", () => {
  const auth = useAuthStore()

  /** 最近一次 /task/list 原始响应（结构未确认，暂只存不渲染） */
  const taskList = ref<unknown>(null)

  // 监听 Rust 推送的任务列表更新（浏览器预览下 listen 不可用，静默降级）
  void listen<unknown>("task-list-update", (e) => {
    taskList.value = e.payload
    // TODO: 待 /task/list 响应结构确认后接入 UI（如服务器刮削进度 / 事件展示）
  }).catch((e) => console.info("[task-poll] listen unavailable:", e))

  /** 按登录态启停 Rust 端轮询：登录 / 恢复会话后启动，登出（含 401 自动登出）后停止 */
  async function syncPolling(loggedIn: boolean): Promise<void> {
    try {
      if (loggedIn) {
        await invoke("task_watch_start", { serverUrl: auth.serverUrl, token: auth.token })
      } else {
        await invoke("task_watch_stop")
      }
    } catch (e) {
      console.info("[task-poll] sync unavailable:", e)
    }
  }

  /* 登录态变化即联动（immediate：应用启动时若已恢复会话，立即起轮询） */
  watch(() => auth.isLoggedIn, (loggedIn) => void syncPolling(loggedIn), { immediate: true })

  return { taskList }
})
