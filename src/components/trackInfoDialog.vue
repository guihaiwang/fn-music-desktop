<script setup lang="ts">
/**
 * 「歌曲信息」弹窗（公共组件，任何页面一行即可复用）。
 *
 * 用法：`<TrackInfoDialog v-model:open="visible" :guid="track.guid" :track="track" />`
 * - 显隐由 `v-model:open` 控制（defineModel），组件内部自管加载/错误态
 * - 打开时自动请求 `GET /track/metadata?guid=`；可选 `track` 用于封面/标题即时展示
 * - 关闭时重置内部状态（并丢弃在途响应，避免旧数据回填）
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { trackApi, fetchCoverUrl, COVER_SIZE } from "../api/music"
import { ApiError } from "../api/http"
import type { AudioSpec, EntityRef, Track, TrackMetadata } from "../api/models"
import Close from "../assets/iconfont/close.svg?raw"
import DefaultSongIcon from "../assets/iconfont/defaultSong.svg?raw"

/** 显隐（v-model:open） */
const open = defineModel<boolean>("open", { required: true })

const props = defineProps<{
  /** 曲目 guid（必需） */
  guid: string
  /** 可选：已加载的曲目对象（传入则封面/标题/歌手等无需等待接口返回） */
  track?: Track | null
}>()

const loading = ref(false)
const error = ref("")
const metadata = ref<TrackMetadata | null>(null)
const coverUrl = ref<string | null>(null)

/** 请求令牌：guid/显隐变化后旧响应作废（竞态保护） */
let reqToken = 0

/** 重置内部状态（关闭时调用，并让在途请求作废） */
function reset() {
  reqToken++
  loading.value = false
  error.value = ""
  metadata.value = null
  coverUrl.value = null
}

/** 拉取歌曲元数据（open 打开时触发；自管 loading/error 态） */
async function load() {
  const guid = props.guid
  if (!guid) return
  const token = ++reqToken
  loading.value = true
  error.value = ""
  metadata.value = null
  try {
    const data = await trackApi.metadata({ guid })
    if (token !== reqToken) return
    metadata.value = data
  } catch (e) {
    if (token !== reqToken) return
    error.value = e instanceof ApiError ? e.message : "加载歌曲信息失败"
  } finally {
    if (token === reqToken) loading.value = false
  }
}

watch(
  () => [open.value, props.guid] as const,
  ([isOpen]) => {
    if (isOpen) void load()
    else reset()
  },
  { immediate: true },
)

/* ==================== 展示数据 ==================== */

/** 元数据 track 段（简化引用） */
const metaTrack = computed(() => metadata.value?.track)

/** 音频规格（优先元数据，其次传入的曲目） */
const audio = computed<(AudioSpec & { container?: string }) | undefined>(
  () => (metadata.value?.audioSpec ?? props.track?.audioSpec) as (AudioSpec & { container?: string }) | undefined,
)

/** 封面 coverId（元数据 > 传入曲目 > 曲目专辑） */
const coverId = computed(
  () => metaTrack.value?.coverId || props.track?.coverId || props.track?.album?.coverId || undefined,
)

watch(coverId, (id) => {
  if (!id) {
    coverUrl.value = null
    return
  }
  void fetchCoverUrl(id, COVER_SIZE.Medium).then((url) => {
    if (url) coverUrl.value = url
  })
})

/** 标题 */
const title = computed(() => metaTrack.value?.title || props.track?.title || "未知歌曲")

/** 歌手名拼接 */
const artistsText = computed(() => {
  const list = (metaTrack.value?.artists as EntityRef[] | undefined) ?? props.track?.artists
  const names = (list ?? []).map((a) => a.name).filter(Boolean)
  return names.length ? names.join(" / ") : "未知歌手"
})

/** 专辑名（元数据 album 可能是对象或字符串） */
const albumName = computed(() => {
  const album = metaTrack.value?.album
  if (typeof album === "string") return album
  if (album && typeof album === "object") return album.name ?? ""
  return props.track?.album?.name ?? ""
})

/** 流派名拼接 */
const genresText = computed(() => {
  const list = (metaTrack.value?.genres as (EntityRef | string)[] | undefined) ?? []
  const names = list.map((g) => (typeof g === "string" ? g : g.name)).filter(Boolean)
  return names.join(" / ")
})

interface InfoRow {
  label: string
  value: string
}

/** 时长（毫秒 → m:ss） */
function fmtDuration(ms?: number): string {
  if (ms == null || ms <= 0) return ""
  const total = Math.round(ms / 1000)
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`
}

/** 文件大小（字节 → MB） */
function fmtSize(bytes?: number): string {
  if (bytes == null || bytes <= 0) return ""
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`
}

/** 比特率（bps → kbps） */
function fmtBitrate(bps?: number): string {
  if (bps == null || bps <= 0) return ""
  return `${Math.round(bps / 1000)} kbps`
}

/** 采样率（Hz → kHz） */
function fmtSampleRate(hz?: number): string {
  if (hz == null || hz <= 0) return ""
  return `${(hz / 1000).toFixed(hz % 1000 === 0 ? 0 : 1)} kHz`
}

/** 声道数 → 文案 */
function fmtChannel(channel?: number): string {
  if (channel == null || channel <= 0) return ""
  return channel === 1 ? "单声道" : channel === 2 ? "立体声" : `${channel} 声道`
}

/** 组成「歌曲信息」明细行（空值自动省略） */
const rows = computed<InfoRow[]>(() => {
  const out: InfoRow[] = []
  const push = (label: string, value?: string | number | null) => {
    if (value == null || value === "") return
    out.push({ label, value: String(value) })
  }
  const t = metaTrack.value
  const a = audio.value
  push("专辑", albumName.value)
  push("流派", genresText.value)
  push("年份", t?.year ?? props.track?.year)
  push("音轨号", t?.trackNo ?? props.track?.trackNo)
  push("碟号", t?.discNo ?? props.track?.discNo)
  push("时长", fmtDuration(props.track?.duration))
  push("格式", a?.format ? a.format.toUpperCase() : a?.container?.toUpperCase())
  push("编码", a?.codec)
  push("比特率", fmtBitrate(a?.bitrate))
  push("采样率", fmtSampleRate(a?.sampleRate))
  push("位深", a?.bitDepth ? `${a.bitDepth} bit` : "")
  push("声道", fmtChannel(a?.channel))
  push("大小", fmtSize(a?.size))
  push("文件路径", a?.path)
  return out
})

/** Esc 关闭 */
function onKeydown(e: KeyboardEvent) {
  if (open.value && e.key === "Escape") open.value = false
}

onMounted(() => window.addEventListener("keydown", onKeydown))
onBeforeUnmount(() => window.removeEventListener("keydown", onKeydown))
</script>

<template>
  <Teleport to="body">
    <Transition name="track-info-modal" appear>
      <div v-if="open" class="track-info-layer" @click.self="open = false">
        <div class="track-info" role="dialog" aria-label="歌曲信息">
          <button type="button" class="track-info__close" aria-label="关闭" @click="open = false">
            <span v-html="Close"></span>
          </button>

          <h2 class="track-info__title">歌曲信息</h2>

          <div class="track-info__body">
            <!-- 封面（带 defaultSong 占位） -->
            <div class="track-info__cover">
              <img v-if="coverUrl" :src="coverUrl" alt="" draggable="false" />
              <span v-else class="track-info__cover-fallback" v-html="DefaultSongIcon"></span>
            </div>

            <div class="track-info__main">
              <div class="track-info__head">
                <div class="track-info__name">{{ title }}</div>
                <div class="track-info__artists">{{ artistsText }}</div>
              </div>

              <div v-if="loading" class="track-info__state">
                <span class="spinner" aria-hidden="true" />加载中...
              </div>
              <div v-else-if="error" class="track-info__state is-error">
                <span>{{ error }}</span>
                <button type="button" class="track-info__retry" @click="load">重试</button>
              </div>
              <dl v-else class="track-info__rows">
                <div v-for="r in rows" :key="r.label" class="track-info__row">
                  <dt>{{ r.label }}</dt>
                  <dd>{{ r.value }}</dd>
                </div>
                <div v-if="!rows.length" class="track-info__empty">暂无更多信息</div>
              </dl>
            </div>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.track-info-layer {
  position: fixed;
  inset: 0;
  z-index: 2600;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: color-mix(in srgb, #000000b3 42%, transparent);
  -webkit-backdrop-filter: blur(10px);
  backdrop-filter: blur(10px);
}

/* 出入场动画（与新建歌单弹窗同款） */
.track-info-modal-enter-active {
  transition: opacity 0.26s ease-out;
}

.track-info-modal-leave-active {
  transition: opacity 0.2s ease-in;
}

.track-info-modal-enter-from,
.track-info-modal-leave-to {
  opacity: 0;
}

.track-info-modal-enter-active .track-info {
  transition: transform 0.34s cubic-bezier(0.34, 1.56, 0.64, 1), opacity 0.26s ease-out;
}

.track-info-modal-leave-active .track-info {
  transition: transform 0.18s ease-in, opacity 0.2s ease-in;
}

.track-info-modal-enter-from .track-info {
  transform: scale(0.9) translateY(24px);
}

.track-info-modal-leave-to .track-info {
  transform: scale(0.95) translateY(10px);
  opacity: 0;
}

.track-info {
  position: relative;
  width: 640px;
  max-width: 100%;
  max-height: calc(100vh - 48px);
  overflow-y: auto;
  padding: 24px 26px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 20px;
  background: #141416;
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
}

.track-info__close {
  position: absolute;
  top: 18px;
  right: 18px;
  z-index: 10;
  width: 32px;
  height: 32px;
  padding: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: rgba(255, 255, 255, 0.6);
  cursor: pointer;
  transition: background-color 0.18s, color 0.18s;
}

.track-info__close :deep(svg) {
  width: 18px;
  height: 18px;
}

.track-info__close:hover {
  background: rgba(255, 255, 255, 0.08);
  color: rgba(255, 255, 255, 0.92);
}

.track-info__title {
  margin: 0 0 20px;
  font-size: 18px;
  font-weight: 600;
  color: rgba(255, 255, 255, 0.92);
}

.track-info__body {
  display: flex;
  gap: 24px;
}

.track-info__cover {
  display: flex;
  width: 180px;
  height: 180px;
  flex-shrink: 0;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.07);
}

.track-info__cover img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.track-info__cover-fallback {
  display: inline-flex;
  font-size: 56px;
  color: rgba(255, 255, 255, 0.3);
}

.track-info__cover-fallback :deep(svg) {
  width: 56px;
  height: 56px;
}

.track-info__main {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
}

.track-info__head {
  padding-bottom: 14px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
}

.track-info__name {
  overflow: hidden;
  text-overflow: ellipsis;
  font-size: 17px;
  font-weight: 600;
  line-height: 24px;
  color: rgba(255, 255, 255, 0.95);
}

.track-info__artists {
  margin-top: 4px;
  overflow: hidden;
  text-overflow: ellipsis;
  font-size: 13px;
  color: rgba(255, 255, 255, 0.55);
}

.track-info__rows {
  margin: 0;
  padding: 14px 0 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.track-info__row {
  display: flex;
  gap: 16px;
  font-size: 13px;
  line-height: 20px;
}

.track-info__row dt {
  flex: none;
  width: 72px;
  color: rgba(255, 255, 255, 0.45);
}

.track-info__row dd {
  margin: 0;
  min-width: 0;
  flex: 1;
  word-break: break-all;
  color: rgba(255, 255, 255, 0.9);
}

.track-info__empty {
  font-size: 13px;
  color: rgba(255, 255, 255, 0.4);
}

.track-info__state {
  display: flex;
  align-items: center;
  gap: 10px;
  padding-top: 16px;
  font-size: 13px;
  color: rgba(255, 255, 255, 0.6);
}

.track-info__state.is-error {
  flex-wrap: wrap;
  color: var(--ds-danger);
}

.track-info__retry {
  padding: 4px 14px;
  border: 1px solid rgba(255, 255, 255, 0.18);
  border-radius: 999px;
  background: transparent;
  font-size: 12px;
  color: rgba(255, 255, 255, 0.9);
  cursor: pointer;
  transition: background-color 0.18s;
}

.track-info__retry:hover {
  background: rgba(255, 255, 255, 0.08);
}

.spinner {
  width: 16px;
  height: 16px;
  border: 2px solid rgba(255, 255, 255, 0.25);
  border-top-color: #fff;
  border-radius: 50%;
  animation: track-info-spin 0.8s linear infinite;
}

@keyframes track-info-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
