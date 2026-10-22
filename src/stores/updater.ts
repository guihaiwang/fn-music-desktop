/**
 * 应用更新状态（Tauri updater 插件）。
 *
 * - 启动后由 App.vue 延迟 1 分钟静默检查一次
 * - 用户可通过托盘/菜单「检查更新」手动触发
 * - 发现新版本后由 UpdateDialog 询问；确认后下载并安装
 * - 不做定时轮询
 */
import { defineStore } from "pinia"
import { computed, ref } from "vue"
import { check, type Update } from "@tauri-apps/plugin-updater"
import { message } from "../components/message/message"

/** 更新流程阶段 */
export type UpdatePhase = "idle" | "available" | "downloading" | "installing" | "error"

export const useUpdaterStore = defineStore("updater", () => {
  /** 当前阶段；idle 表示没有待处理的更新 */
  const phase = ref<UpdatePhase>("idle")
  /** 当前运行版本 */
  const currentVersion = ref("")
  /** 服务端最新版本 */
  const version = ref("")
  /** 更新说明（latest.json 的 notes/body） */
  const notes = ref("")
  /** 发布时间（RFC 3339） */
  const publishedAt = ref("")
  /** 已下载字节数 */
  const downloaded = ref(0)
  /** 总字节数（0 表示服务端未提供） */
  const totalBytes = ref(0)
  /** 错误信息 */
  const error = ref("")

  /** 待安装的更新资源（非响应式，避免 Proxy 包裹原生资源） */
  let pending: Update | null = null
  /** 是否有检查请求在途 */
  let checkInFlight = false

  /** 下载进度（0-100） */
  const progress = computed(() => {
    if (phase.value === "installing") return 100
    if (!totalBytes.value || downloaded.value <= 0) return 0
    return Math.min(100, Math.round((downloaded.value / totalBytes.value) * 100))
  })

  /** 是否展示更新弹窗（静默检查阶段不展示） */
  const dialogVisible = computed(
    () =>
      phase.value === "available" ||
      phase.value === "downloading" ||
      phase.value === "installing" ||
      phase.value === "error",
  )

  /** 纯浏览器预览（无 Tauri runtime）时 updater 不可用 */
  function hasTauri(): boolean {
    return (
      typeof window !== "undefined" &&
      Boolean((window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__)
    )
  }

  /** 释放当前更新资源（未安装时调用，避免后台资源泄漏） */
  async function releasePending(): Promise<void> {
    const update = pending
    pending = null
    if (!update) return
    try {
      await update.close()
    } catch {
      /* 资源已释放或应用即将退出时忽略 */
    }
  }

  /**
   * 检查更新。
   * @param manual 是否由用户手动触发：手动检查会给成功/失败反馈，自动检查保持静默
   */
  async function checkForUpdates(manual = false): Promise<void> {
    if (!hasTauri()) {
      if (manual) message.warning("请在桌面客户端内检查更新")
      return
    }
    if (checkInFlight || phase.value === "downloading" || phase.value === "installing") return

    checkInFlight = true
    error.value = ""
    try {
      const update = await check({
        timeout: 30_000,
      })
      if (update) {
        // 重复检查时先释放上一次的更新资源
        await releasePending()
        pending = update
        currentVersion.value = update.currentVersion
        version.value = update.version
        notes.value = update.body?.trim() || ""
        publishedAt.value = update.date || ""
        downloaded.value = 0
        totalBytes.value = 0
        phase.value = "available"
      } else {
        phase.value = "idle"
        if (manual) message.success("当前已是最新版本")
      }
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e)
      if (manual) {
        error.value = msg
        phase.value = "error"
      } else {
        // 自动检查失败不打扰用户
        console.warn("[updater] 自动检查更新失败:", msg)
      }
    } finally {
      checkInFlight = false
    }
  }

  /** 用户确认更新：下载完成后立即安装 */
  async function startUpdate(): Promise<void> {
    const update = pending
    if (!update) return

    phase.value = "downloading"
    downloaded.value = 0
    totalBytes.value = 0
    error.value = ""

    try {
      await update.download((event) => {
        if (event.event === "Started") {
          totalBytes.value = event.data.contentLength ?? 0
        } else if (event.event === "Progress") {
          downloaded.value += event.data.chunkLength
        } else if (event.event === "Finished") {
          if (totalBytes.value > 0) downloaded.value = totalBytes.value
        }
      })

      phase.value = "installing"
      // Windows：安装器启动后应用会退出并自动重启（restartAfterInstall 默认 true）
      // macOS / Linux：安装完成后需用户重新打开应用（未引入 plugin-process）
      await update.install({ restartAfterInstall: true })
      pending = null
      phase.value = "idle"
      message.success("更新已安装，请重新启动应用")
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e)
      phase.value = "error"
    }
  }

  /** 关闭弹窗；下载/安装中不允许关闭 */
  async function dismiss(): Promise<void> {
    if (phase.value === "downloading" || phase.value === "installing") return
    await releasePending()
    error.value = ""
    phase.value = "idle"
  }

  /** 失败后重试：下载失败则重新下载，检查失败则重新检查 */
  async function retry(): Promise<void> {
    if (pending) {
      await startUpdate()
    } else {
      await checkForUpdates(true)
    }
  }

  return {
    phase,
    currentVersion,
    version,
    notes,
    publishedAt,
    downloaded,
    totalBytes,
    error,
    progress,
    dialogVisible,
    checkForUpdates,
    startUpdate,
    dismiss,
    retry,
  }
})
