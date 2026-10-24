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
import { emitDataRefresh } from "../utils/dataRefresh"
import { message } from "../components/message/message"

/** /task/list 中扫描任务用到的字段 */
interface ScanTask {
  id: string
  type: string
  failCount?: number
  done?: boolean
  /** Unix 秒 */
  createdAt?: number
  ext?: { libraryGUID?: string }
}

/** 一次手动扫描的监听状态 */
interface ScanWatch {
  /** 单库扫描时只统计该库；全量扫描为空 */
  libraryGuid?: string
  /** 点击扫描的时间（Unix 秒），用于排除更早的自动刮削任务 */
  startedAt: number
  /** 点击前已存在的任务 ID（自动刮削任务通常已在这里） */
  baseline: Set<string>
  /** 本批扫描任务的 createdAt，用于锁定批次，排除之后新增的自动刮削任务 */
  batchCreatedAt?: number
  taskIds: Set<string>
  doneIds: Set<string>
  failed: number
}

/** 同一批扫描任务的 createdAt 允许的误差（秒） */
const BATCH_WINDOW_SECS = 5

export const useTaskPollStore = defineStore("taskPoll", () => {
  const auth = useAuthStore()

  /** 最近一次 /task/list 原始响应（结构未确认，暂只存不渲染） */
  const taskList = ref<unknown>(null)

  /** 当前是否有进行中的任务（list 中存在未完成任务） */
  const hasActiveTasks = ref(false)

  /** 当前手动扫描的监听状态（非响应式，只用于事件回调内部） */
  let scanWatch: ScanWatch | null = null

  /**
   * 从 /task/list 原始响应中提取任务数组。
   * 兼容 { data: { list } }、{ list } 与裸数组三种形态。
   */
  function scanTasksOf(payload: unknown): ScanTask[] {
    if (!payload || typeof payload !== "object") return []
    if (Array.isArray(payload)) return payload as ScanTask[]
    const root = payload as { data?: unknown; list?: unknown }
    const data = root.data ?? payload
    if (Array.isArray(data)) return data as ScanTask[]
    const list = (data as { list?: unknown })?.list
    return Array.isArray(list) ? (list as ScanTask[]) : []
  }

  /**
   * 开始监听一次手动触发的音乐库扫描。
   * 必须在调用 scan / scan-all 之前调用，以便把旧任务记入 baseline。
   * @param libraryGuid 单库扫描的 guid；全量扫描不传
   * @returns cancel：请求失败时用于撤销监听
   */
  function beginScanWatch(libraryGuid?: string): { cancel: () => void } {
    const watchState: ScanWatch = {
      libraryGuid,
      startedAt: Math.floor(Date.now() / 1000),
      baseline: new Set(scanTasksOf(taskList.value).map((task) => task.id)),
      taskIds: new Set(),
      doneIds: new Set(),
      failed: 0,
    }
    scanWatch = watchState
    return {
      cancel: () => {
        if (scanWatch === watchState) scanWatch = null
      },
    }
  }

  /**
   * 处理任务列表更新：只统计本次手动扫描新建的 fileScan 任务。
   * - baseline：排除点击前已存在的自动刮削任务
   * - startedAt：排除更早的历史任务
   * - batchCreatedAt：锁定本次批次，忽略之后新增的自动刮削任务
   * 全部任务 done 后汇总 failCount 并提示。
   */
  function handleScanTasks(payload: unknown): void {
    const watchState = scanWatch
    if (!watchState) return

    const candidates = scanTasksOf(payload).filter(
      (task) =>
        task.type === "fileScan" &&
        !watchState.baseline.has(task.id) &&
        (!watchState.libraryGuid || task.ext?.libraryGUID === watchState.libraryGuid) &&
        (typeof task.createdAt !== "number" || task.createdAt >= watchState.startedAt - 10),
    )
    if (!candidates.length) return

    if (watchState.batchCreatedAt === undefined) {
      const stamps = candidates
        .map((task) => task.createdAt)
        .filter((v): v is number => typeof v === "number")
      if (stamps.length) watchState.batchCreatedAt = Math.min(...stamps)
    }

    const batchAt = watchState.batchCreatedAt
    const batch = candidates.filter(
      (task) =>
        batchAt === undefined ||
        task.createdAt === undefined ||
        Math.abs(task.createdAt - batchAt) <= BATCH_WINDOW_SECS,
    )

    for (const task of batch) {
      watchState.taskIds.add(task.id)
      if (task.done && !watchState.doneIds.has(task.id)) {
        watchState.doneIds.add(task.id)
        watchState.failed += task.failCount ?? 0
      }
    }
    if (!watchState.taskIds.size) return
    if (![...watchState.taskIds].every((id) => watchState.doneIds.has(id))) return

    scanWatch = null
    if (watchState.failed > 0) {
      message.warning(`音乐库扫描完成，失败${watchState.failed}项`)
    } else {
      message.success("音乐库扫描完成")
    }
  }

  // 监听 Rust 推送的任务列表更新（浏览器预览下 listen 不可用，静默降级）
  void listen<unknown>("task-list-update", (e) => {
    taskList.value = e.payload
    handleScanTasks(e.payload)
    // 任务出现 / 全部结束时刷新当前页数据：扫描任务会改动音乐库数据（曲目数、更新时间等）。
    // 进行中不反复触发（轮询 10s 一次），只在空↔非空跳变的两个时机各触发一次；
    // 已挂载视图原地重新请求 API 并渲染（无组件重建、无闪烁）
    const active = scanTasksOf(e.payload).some((task) => !task.done)
    if (active !== hasActiveTasks.value) {
      hasActiveTasks.value = active
      emitDataRefresh()
    }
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

  return { taskList, hasActiveTasks, beginScanWatch }
})
