/**
 * 播放器 store：播放队列 + 引擎状态镜像。
 *
 * - 引擎在 Rust 主进程（symphonia + rodio），这里只发命令、收事件
 * - 队列：playAll(list, start) 整表入队，next/prev 顺序切换；ended 自动下一首
 * - 凭据：从 auth store 取 serverUrl/token，每次 load 携带
 * - 系统媒体会话（SMTC/Now Playing/MPRIS）由 Rust 侧 souvlaki 同步，
 *   这里只接收上一首/下一首事件
 * - 浏览器预览（无 Tauri）下 invoke 会失败，静默降级为仅记录
 */
import { defineStore } from "pinia"
import { computed, ref, watch } from "vue"
import type { RoamState, Track } from "../api/models"
import {
  onMediaNext,
  onMediaPlay,
  onMediaPrevious,
  onPlayerProgress,
  onPlayerState,
  playerLoad,
  playerPause,
  playerPlay,
  playerPreview,
  playerSeek,
  playerSetVolume,
  playerStop,
  type PlayerStateEvent,
} from "../api/player"
import { useAuthStore } from "./auth"
import { message } from "../components/message/message"
import { eventApi, roamApi } from "../api/music"

const LS_VOLUME = "fnm.volume"
const LS_PLAY_MODE = "fnm.playMode"

/** 播放模式：顺序 / 列表循环 / 单曲循环 / 随机 */
export type PlayMode = "order" | "loop" | "single" | "random"

/** 模式按钮的轮转顺序：顺序播放 → 列表循环 → 单曲循环 → 随机播放 */
export const PLAY_MODE_CYCLE: PlayMode[] = ["order", "loop", "single", "random"]

function readVolume(): number {
  try {
    const raw = localStorage.getItem(LS_VOLUME)
    if (raw == null) return 0.7 // 首次启动无存储值：Number(null) 是 0，不能走通用解析
    const v = Number(raw)
    return Number.isFinite(v) && v >= 0 && v <= 1 ? v : 0.7
  } catch {
    return 0.7
  }
}

function readPlayMode(): PlayMode {
  try {
    const m = localStorage.getItem(LS_PLAY_MODE)
    if (m === "order" || m === "loop" || m === "single" || m === "random") return m
  } catch {
    /* ignore */
  }
  return "order"
}

const LS_QUEUE = "fnm.queue"

/** 恢复上次退出时的播放队列（不自动播放，当前曲目显示在播放栏，按播放键即续播） */
function readQueue(): { queue: Track[]; index: number } | null {
  try {
    const raw = localStorage.getItem(LS_QUEUE)
    if (!raw) return null
    const saved = JSON.parse(raw) as { queue?: Track[]; index?: number }
    if (!Array.isArray(saved.queue) || saved.queue.length === 0) return null
    const index =
      typeof saved.index === "number" && saved.index >= 0 && saved.index < saved.queue.length
        ? saved.index
        : 0
    return { queue: saved.queue, index }
  } catch {
    return null
  }
}

function saveQueue(queue: Track[], index: number): void {
  try {
    localStorage.setItem(LS_QUEUE, JSON.stringify({ queue, index }))
  } catch {
    /* 容量超限等静默忽略 */
  }
}

/** 无 Tauri 环境（浏览器预览）下 invoke 抛错，静默降级 */
function invokeSafe(p: Promise<unknown>): void {
  p.catch((e) => console.info("[player] invoke unavailable:", e))
}

export const usePlayerStore = defineStore("player", () => {
  const auth = useAuthStore()

  /* ==================== 状态 ==================== */

  const restored = readQueue()
  const queue = ref<Track[]>(restored?.queue ?? [])
  const index = ref(restored ? restored.index : -1)
  const playing = ref(false)
  const loading = ref(false)
  const position = ref(0)
  const duration = ref(0)
  const volume = ref(readVolume())
  const error = ref<string | null>(null)
  /** 已缓冲（已下载）到的时间点，秒；进度事件里更新，切歌/停止清零（未知时为 0） */
  const buffered = ref(0)

  const current = computed<Track | null>(() => queue.value[index.value] ?? null)

  /** 播放模式（播放栏模式按钮循环切换）：顺序 / 列表循环 / 单曲循环 / 随机 */
  const playMode = ref<PlayMode>(readPlayMode())

  /** 漫游播放模式：播放序列由服务端按 deviceId 驱动，本地队列只保留当前一首 */
  const roamMode = ref(false)
  /** 漫游模式当前曲目的 roamId（next/previous 请求的 relativeRoamId） */
  const roamCurrentId = ref("")

  /** 引擎当前加载的曲目 guid（未加载 / 已换歌时 play/seek 需要先 load） */
  const engineGuid = ref("")

  /** 用户正在拖进度条：期间丢弃引擎的进度/状态位置回写，防止滑块被拽回旧值 */
  const uiDragging = ref(false)

  function setUiDragging(v: boolean): void {
    uiDragging.value = v
  }

  /** 退出漫游模式：任何正常播放入口（整表/单曲/点队列行等）都会调用，恢复本地队列调度 */
  function exitRoam(): void {
    roamMode.value = false
    roamCurrentId.value = ""
  }

  /* 队列/当前曲目变化 → 持久化（removeAt 的 splice 属于原地变更，需 deep） */
  watch(
    [queue, index],
    () => saveQueue(queue.value, index.value),
    { deep: true },
  )

  /* 恢复的队列：播放栏先显示上次曲目的时长（引擎未加载，进度从 0 开始） */
  if (restored) {
    duration.value = (queue.value[index.value]?.duration ?? 0) / 1000
  }

  /** 直接设置播放模式并持久化（随机播放等需要显式切模式的入口用，避免外部改内部 ref） */
  function setPlayMode(mode: PlayMode): void {
    playMode.value = mode
    try {
      localStorage.setItem(LS_PLAY_MODE, mode)
    } catch {
      /* ignore */
    }
  }

  /** 播放模式按钮：按 PLAY_MODE_CYCLE 轮转并持久化 */
  function cyclePlayMode(): void {
    const i = PLAY_MODE_CYCLE.indexOf(playMode.value)
    setPlayMode(PLAY_MODE_CYCLE[(i + 1) % PLAY_MODE_CYCLE.length])
  }

  /** 从文件路径取扩展名（audioSpec.format 缺省时兜底，与原版 web 行为一致） */
  function formatOfAudioSpec(t: Track): string {
    const explicit = t.audioSpec?.format?.trim()
    if (explicit) return explicit.toLowerCase()
    const path = t.audioSpec?.path?.trim() ?? ""
    const dot = path.lastIndexOf(".")
    return dot > 0 ? path.slice(dot + 1).toLowerCase() : ""
  }

  function trackMeta(t: Track) {
    return {
      guid: t.guid,
      title: t.title,
      artist: (t.artists ?? []).map((a) => a.name).join(" / "),
      album: t.album?.name ?? "",
      coverId: t.coverId || t.album?.coverId || undefined,
      format: formatOfAudioSpec(t),
      // CUE 虚拟曲目：Rust 侧据此强制走服务端转码（整轨文件按 cue 切段）
      isCue: t.isCue === true,
      durationMs: t.duration > 0 ? t.duration : undefined,
    }
  }

  /* ==================== 引擎命令 ==================== */

  async function loadCurrent(): Promise<void> {
    const t = current.value
    if (!t) return
    loading.value = true
    error.value = null
    position.value = 0
    buffered.value = 0 // 换曲：旧的已缓冲进度作废
    duration.value = (t.duration ?? 0) / 1000
    try {
      await playerLoad(auth.serverUrl, auth.token, trackMeta(t))
    } catch (e) {
      loading.value = false
      error.value = e instanceof Error ? e.message : String(e)
      console.error("[player] load failed:", e)
    }
  }

  /* ==================== 播放历史（上一曲 / 下一曲双向导航） ====================
   * - history：已播放栈（栈顶 = 最近一首），prev 时弹出
   * - future：prev 之后暂存的「来时路」，next 优先从这里恢复 —— 这样
   *   「上一曲 → 下一曲」能精确回到之前的曲目，而不是跳到队列下一条
   * - 主动切新歌（playTrack/playAll/playAt/队列前进）会清空 future
   * - 队列本身只维护 index（当前曲目），不额外存「正在播放」字段
   */
  const history = ref<Track[]>([])
  const future = ref<Track[]>([])
  const HISTORY_MAX = 200

  /** 离开当前曲目：压入已播放栈并作废回退路径 */
  function recordLeaving(): void {
    const cur = current.value
    if (!cur) return
    if (history.value[history.value.length - 1]?.guid !== cur.guid) {
      history.value.push(cur)
      if (history.value.length > HISTORY_MAX) history.value.shift()
    }
    future.value = []
  }

  /** 播放指定曲目：优先定位在队列中，不在则插到当前曲目之前（保持队列有序） */
  async function playResolved(t: Track): Promise<void> {
    const idx = queue.value.findIndex((x) => x.guid === t.guid)
    if (idx >= 0) {
      index.value = idx
    } else if (index.value >= 0 && index.value < queue.value.length) {
      queue.value.splice(index.value, 0, t)
    } else {
      queue.value.push(t)
      index.value = queue.value.length - 1
    }
    await loadCurrent()
  }

  /** 单曲播放（无队列上下文时队列只有这一首） */
  async function playTrack(track: Track, list?: Track[]): Promise<void> {
    exitRoam()
    recordLeaving()
    if (list && list.length) {
      const idx = list.findIndex((t) => t.guid === track.guid)
      queue.value = list
      index.value = idx >= 0 ? idx : 0
    } else {
      const idx = queue.value.findIndex((t) => t.guid === track.guid)
      if (idx >= 0) {
        index.value = idx
      } else {
        queue.value = [track]
        index.value = 0
      }
    }
    await loadCurrent()
  }

  /** 整表入队并从 start 开始播 */
  async function playAll(list: Track[], start = 0): Promise<void> {
    if (!list.length) return
    exitRoam()
    recordLeaving()
    queue.value = list
    index.value = Math.max(0, Math.min(start, list.length - 1))
    await loadCurrent()
  }

  /**
   * 「加入播放列表」：把曲目追加到队列**末尾**，不打断当前播放（不改 index）。
   * 队列原本为空时，该曲目成为当前曲目（仅填到播放栏，不自动播放）。
   * 漫游模式下本地队列只保留漫游当前曲目，语义不清，故先退出漫游再按上述语义追加。
   */
  function addToQueue(track: Track): void {
    exitRoam()
    queue.value.push(track)
    if (index.value < 0) index.value = queue.value.length - 1
    // queue/index 的 deep watch 会调用 saveQueue，无需在此重复持久化
  }

  /**
   * 「批量加入播放列表」：把多首曲目一次性追加到队列**末尾**，不打断当前播放（不改 index）。
   * 与 addToQueue 语义一致，仅队列原本为空时把追加的**第一首**设为当前曲目（填播放栏，不自动播放）。
   * 一次 push 完成，队列的 deep watch 只持久化一次（避免逐首调用多次落盘/多次 toast）。
   */
  function addManyToQueue(list: Track[]): void {
    if (!list.length) return
    exitRoam()
    const wasEmpty = index.value < 0
    queue.value.push(...list)
    if (wasEmpty) index.value = queue.value.length - list.length
  }

  /**
   * 「下一首播放」：把曲目插入到**当前曲目的下一个位置**（插队），不打断当前播放。
   * 插入点在当前之后，index 不变；当前无曲目时按追加处理并选为当前曲目。
   * 漫游模式下同上（先退出漫游），保证插入位置可预期。
   */
  function playNext(track: Track): void {
    exitRoam()
    const i = index.value
    if (i >= 0 && i < queue.value.length) {
      queue.value.splice(i + 1, 0, track)
      return
    }
    queue.value.push(track)
    index.value = queue.value.length - 1
  }

  async function toggle(): Promise<void> {
    if (!current.value) return
    // 引擎还没加载这首（如上次退出时恢复的队列）：先加载（加载即自动播放）
    if (!playing.value && engineGuid.value !== current.value.guid) {
      await loadCurrent()
      return
    }
    if (playing.value) invokeSafe(playerPause())
    else invokeSafe(playerPlay())
  }

  /* ==================== 漫游播放 ==================== */

  /** 应用漫游返回状态：记录 roamId，把队列重置为仅当前一首并加载播放 */
  async function applyRoamState(state: RoamState): Promise<void> {
    roamCurrentId.value = state.current.roamId
    history.value = []
    future.value = []
    queue.value = [state.current.track]
    index.value = 0
    await loadCurrent()
  }

  /**
   * 进入漫游模式：向服务端申请起点（序列由服务端按 deviceId 驱动）。
   * API 失败时抛出，不改变现有播放状态，由调用方提示。
   */
  async function startRoam(): Promise<void> {
    const state = await roamApi.start()
    roamMode.value = true
    await applyRoamState(state)
  }

  /** 随机模式选下一首的索引：排除当前曲目（队列只有一首时原地重播） */
  function pickRandomIndex(): number {
    const n = queue.value.length
    if (n <= 1) return Math.max(index.value, 0)
    let i = index.value
    while (i === index.value) i = Math.floor(Math.random() * n)
    return i
  }

  async function next(auto = false): Promise<void> {
    if (!queue.value.length) return
    // 漫游模式：调度由服务端序列决定，忽略本地播放模式
    if (roamMode.value) {
      try {
        await applyRoamState(await roamApi.next(roamCurrentId.value))
      } catch (e) {
        message.error(e instanceof Error ? e.message : "漫游下一首失败")
      }
      return
    }
    // 单曲循环：自然播完原地重播；手动点下一首仍切歌。
    // seekTo 已向引擎发 playerSeek；引擎对 Ended 态的 seek 按「从目标重播」处理
    if (auto && playMode.value === "single") {
      await seekTo(0)
      if (!playing.value) invokeSafe(playerPlay())
      return
    }
    const cur = current.value
    // 先走回退栈：上一曲之后点下一曲 → 精确回到之前的曲目
    const forward = future.value.pop()
    if (forward) {
      if (cur) history.value.push(cur)
      await playResolved(forward)
      return
    }
    // 随机模式：队列内随机跳一首（排除当前曲目），手动/自动下一曲同规则
    if (playMode.value === "random") {
      recordLeaving()
      index.value = pickRandomIndex()
      await loadCurrent()
      return
    }
    if (index.value < queue.value.length - 1) {
      recordLeaving()
      index.value += 1
      await loadCurrent()
    } else if (playMode.value === "loop") {
      recordLeaving()
      index.value = 0
      await loadCurrent()
    } else if (auto) {
      // 队尾：停在此处但不 teardown 引擎（保持 Ended 态）——
      // 再点播放可重播当前曲目、拖进度也能恢复出声；
      // playerStop() 会拆掉整个播放任务，之后 play/seek 都无法唤回
      playing.value = false
      position.value = 0
      buffered.value = 0
    } else {
      // 手动点到队尾：回到第一首
      recordLeaving()
      index.value = 0
      await loadCurrent()
    }
  }

  async function prev(): Promise<void> {
    // 漫游模式：上一首完全由服务端序列决定，**不走**「>3s 先回开头」与本地队列/历史逻辑，
    // 也不能退出漫游模式（放最前面，否则播放中途点击会先被下面的 seek 分支拦截）
    if (roamMode.value) {
      try {
        await applyRoamState(await roamApi.previous(roamCurrentId.value))
      } catch (e) {
        message.error(e instanceof Error ? e.message : "漫游上一首失败")
      }
      return
    }
    // 上一曲始终走切歌逻辑（与漫游模式行为一致），不再「播过 3s 就回到开头」；
    // 仅在没有可回退的历史曲目时退化为回到当前曲目开头
    const prevTrack = history.value.pop()
    if (!prevTrack) {
      await seekTo(0)
      return
    }
    const cur = current.value
    if (cur) future.value.push(cur)
    await playResolved(prevTrack)
  }

  /** 播放队列中的第 i 首（播放列表抽屉点击行） */
  async function playAt(i: number): Promise<void> {
    if (i < 0 || i >= queue.value.length) return
    exitRoam()
    if (i === index.value) {
      // 点的是当前曲目：引擎没加载就加载，已加载则从头重播
      if (engineGuid.value !== current.value?.guid) {
        await loadCurrent()
        return
      }
      await seekTo(0)
      if (!playing.value) invokeSafe(playerPlay())
      return
    }
    recordLeaving()
    index.value = i
    await loadCurrent()
  }

  /** 从队列移除第 i 首（右键菜单「从播放列表移除」） */
  async function removeAt(i: number): Promise<void> {
    if (i < 0 || i >= queue.value.length) return
    exitRoam()
    queue.value.splice(i, 1)
    if (queue.value.length === 0) {
      index.value = -1
      invokeSafe(playerStop())
      playing.value = false
      position.value = 0
      buffered.value = 0
      return
    }
    if (i < index.value) {
      index.value -= 1
    } else if (i === index.value) {
      // 移除的是当前曲目：继续播队列里同一位置的下一首
      index.value = Math.min(index.value, queue.value.length - 1)
      await loadCurrent()
    }
  }

  /** 清空播放列表（抽屉头部垃圾桶） */
  function clearQueue(): void {
    exitRoam()
    queue.value = []
    index.value = -1
    history.value = []
    future.value = []
    invokeSafe(playerStop())
    playing.value = false
    position.value = 0
    buffered.value = 0
    duration.value = 0
  }

  /* 登出（手动退出 / 401 鉴权失效 notifyUnauthorized）→ 停止播放并清空队列。
     未登录启动时不会触发（非 immediate），即使触发也是空队列的无害 no-op。 */
  watch(
    () => auth.isLoggedIn,
    (loggedIn) => {
      if (!loggedIn) clearQueue()
    },
  )

  async function seekTo(secs: number): Promise<void> {
    position.value = secs
    invokeSafe(playerSeek(secs))
  }

  function setVolume(v: number): void {
    volume.value = Math.max(0, Math.min(1, v))
    try {
      localStorage.setItem(LS_VOLUME, String(volume.value))
    } catch {
      /* ignore */
    }
    invokeSafe(playerSetVolume(volume.value))
  }

  /* ---- 静音切换（播放栏/歌词弹窗共用）----
   * 音量 0 即视为静音态（拖滑块拉到 0 图标同样变 mute）；
   * 恢复时回到静音前的音量，之前就是 0 则回落到默认 70%。 */
  const isMuted = computed(() => volume.value <= 0)
  let lastAudibleVolume = 0
  watch(
    volume,
    (v) => {
      if (v > 0) lastAudibleVolume = v
    },
    { immediate: true },
  )

  function toggleMute(): void {
    setVolume(isMuted.value ? (lastAudibleVolume > 0 ? lastAudibleVolume : 0.7) : 0)
  }

  /* ==================== 引擎事件 ==================== */

  /** 已上报过 track_play 的曲目 guid（同一首在同一次会话内只上报一次） */
  let lastReportedGuid = ""

  /**
   * 上报 track_play 事件（服务端「最近播放」由该埋点驱动）。
   * 埋点失败不影响播放，静默忽略。
   */
  async function reportTrackPlay(guid: string): Promise<void> {
    try {
      await eventApi.report({
        events: [
          {
            eventType: "track_play",
            occurredAt: Date.now(),
            payload: { trackGUID: guid },
          },
        ],
      })
    } catch {
      /* 埋点失败不阻塞播放 */
    }
  }

  function onState(e: PlayerStateEvent): void {
    // 过期事件（guid 对不上当前队列项）直接丢弃
    if (e.guid && current.value && e.guid !== current.value.guid) return
    engineGuid.value = e.guid
    playing.value = e.state === "playing"
    loading.value = e.state === "loading"
    // 真正开始播放时上报 track_play（换曲才上报；暂停后续播不重复上报）
    if (e.state === "playing" && e.guid && e.guid !== lastReportedGuid) {
      lastReportedGuid = e.guid
      void reportTrackPlay(e.guid)
    }
    // 拖动进度条期间不回写位置（引擎事件是旧值，会把滑块拽回去）
    if (!uiDragging.value) position.value = e.position
    duration.value = e.duration > 0 ? e.duration : duration.value
    if (e.state === "error") {
      error.value = e.message ?? "播放失败"
      // 播放失败要停掉 UI 的「播放中」假象（进度在走但没有声音）
      message.error(error.value)
    }
    if (e.state === "ended") {
      playing.value = false
      void next(true)
    }
  }

  let started = false

  /** 在 App 挂载后调用一次（注册事件监听 + 恢复音量） */
  async function init(): Promise<void> {
    if (started) return
    started = true
    await onPlayerState(onState)
    // 系统媒体面板的上一首/下一首：Rust 侧只负责转发事件，队列逻辑仍在这里
    await onMediaNext(() => void next())
    await onMediaPrevious(() => void prev())
    // 系统媒体面板的「播放」：启动预览态下 Rust 没有音源，这里按队列加载当前曲目
    await onMediaPlay(() => {
      if (!playing.value) void toggle()
    })
    await onPlayerProgress((p) => {
      if (p.guid && current.value && p.guid !== current.value.guid) return
      if (uiDragging.value) return // 拖动中不回写
      position.value = p.position
      duration.value = p.duration > 0 ? p.duration : duration.value
      // 已缓冲时长：服务端未知时给 0（组件按「无缓存段」渲染）
      const b = Number.isFinite(p.buffered) ? p.buffered : 0
      buffered.value = Math.max(0, Math.min(b, p.duration > 0 ? p.duration : b))
    })
    invokeSafe(playerSetVolume(volume.value))
    // 启动时恢复了队列：先把当前曲目登记到系统媒体面板（不加载音频，
    // 从面板点播放时由 media-play 事件走正常加载流程）
    const cur = current.value
    if (cur) invokeSafe(playerPreview(auth.serverUrl, auth.token, trackMeta(cur)))
  }

  return {
    queue,
    index,
    current,
    playing,
    loading,
    position,
    duration,
    buffered,
    volume,
    error,
    playMode,
    setPlayMode,
    cyclePlayMode,
    roamMode,
    roamCurrentId,
    startRoam,
    playTrack,
    playAll,
    addToQueue,
    addManyToQueue,
    playNext,
    toggle,
    next,
    prev,
    playAt,
    removeAt,
    clearQueue,
    seekTo,
    setVolume,
    isMuted,
    toggleMute,
    setUiDragging,
    init,
  }
})
