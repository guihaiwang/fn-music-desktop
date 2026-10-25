<script setup lang="ts">
/**
 * 「歌曲信息」弹窗（公共组件，任何页面一行即可复用）。
 *
 * 用法：`<TrackInfoDialog v-model:open="visible" :guid="track.guid" :track="track" />`
 * - 显隐由 `v-model:open` 控制（defineModel），组件内部自管加载/错误态
 * - 打开时自动请求 `GET /track/metadata?guid=`；可选 `track` 用于封面/标题即时展示
 * - 关闭时重置内部状态（并丢弃在途响应，避免旧数据回填）
 */
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue"
import { artistApi, genreApi, trackApi, fetchCoverUrl, COVER_SIZE } from "../api/music"
import { ApiError } from "../api/http"
import type { AudioSpec, Track, TrackMetadata } from "../api/models"
import { useAuthStore } from "../stores/auth"
import { emitDataRefresh } from "../utils/dataRefresh"
import { message } from "./message/message"
import MetadataSelect from "./metadataSelect.vue"
import Close from "../assets/iconfont/close.svg?raw"
import DefaultSongIcon from "../assets/iconfont/defaultSong.svg?raw"
import DeleteIcon from "../assets/iconfont/delete.svg?raw"
import EditIcon from "../assets/iconfont/edit.svg?raw"

/** 显隐（v-model:open） */
const open = defineModel<boolean>("open", { required: true })

const props = defineProps<{
  /** 曲目 guid（必需） */
  guid: string
  /** 可选：已加载的曲目对象（传入则封面/标题/歌手等无需等待接口返回） */
  track?: Track | null
}>()

/** 保存成功（页面据此刷新列表数据） */
const emit = defineEmits<{ saved: [] }>()

const auth = useAuthStore()
/** 元数据编辑仅管理员可用（对齐原版 canEdit = isAdmin && !unavailable） */
const canEdit = computed(() => auth.isAdmin)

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
  coverOverride.value = null
  coverBusy.value = false
  artistOptions.value = []
  genreOptions.value = []
  selectedArtistIds.value = []
  selectedGenreIds.value = []
  form.title = ""
  form.album = ""
  form.year = ""
  form.trackNo = ""
  form.discNo = ""
  saving.value = false
}

/* ==================== 可编辑表单（右侧） ==================== */

interface SelectOption {
  guid: string
  name: string
  avatarUrl?: string | null
}

const form = reactive({ title: "", album: "", year: "", trackNo: "", discNo: "" })
const selectedArtistIds = ref<string[]>([])
const selectedGenreIds = ref<string[]>([])

const artistOptions = ref<SelectOption[]>([])
const genreOptions = ref<SelectOption[]>([])
const artistOptionsLoading = ref(false)
const genreOptionsLoading = ref(false)

const artistSelectRef = ref<InstanceType<typeof MetadataSelect> | null>(null)
const genreSelectRef = ref<InstanceType<typeof MetadataSelect> | null>(null)

const saving = ref(false)

/** 拉取歌手/风格选项（每次打开都刷新，保证新建后的列表最新） */
async function loadOptions(): Promise<void> {
  artistOptionsLoading.value = true
  genreOptionsLoading.value = true
  try {
    // 歌手全量：GET /artist/list-all?lang=zh-CN；风格：GET /genre/list?page=1&size=200&sort=name,asc
    const [artistResp, genreResp] = await Promise.all([
      artistApi.listAll({ lang: "zh-CN" }),
      genreApi.list({ page: 1, size: 200, sort: { field: "name", order: "asc" } }),
    ])
    artistOptions.value = artistResp.list.map((a) => ({ guid: a.guid, name: a.name, avatarUrl: null }))
    genreOptions.value = genreResp.list.map((g) => ({ guid: g.guid, name: g.name }))
    artistOptionsLoading.value = false
    genreOptionsLoading.value = false
    // 歌手头像按需加载（无封面回退占位图标）
    for (const a of artistResp.list) {
      if (!a.coverId) continue
      void fetchCoverUrl(a.coverId, COVER_SIZE.Small).then((url) => {
        if (!url) return
        const opt = artistOptions.value.find((o) => o.guid === a.guid)
        if (opt) opt.avatarUrl = url
      })
    }
  } catch (e) {
    artistOptionsLoading.value = false
    genreOptionsLoading.value = false
    throw e
  }
}

/** 用元数据初始化表单（风格字符串条目按名称匹配选项换 guid） */
function initForm(): void {
  const t = metadata.value?.track
  form.title = t?.title ?? props.track?.title ?? ""
  const album = t?.album
  form.album = typeof album === "string" ? album : (album?.name ?? props.track?.album?.name ?? "")
  form.year = t?.year != null ? String(t.year) : props.track?.year != null ? String(props.track.year) : ""
  form.trackNo = t?.trackNo != null ? String(t.trackNo) : ""
  form.discNo = t?.discNo != null ? String(t.discNo) : ""
  selectedArtistIds.value = (t?.artists ?? [])
    .map((a) => a.guid)
    .filter((guid): guid is string => !!guid && artistOptions.value.some((o) => o.guid === guid))
  selectedGenreIds.value = (t?.genres ?? [])
    .map((g) => {
      if (typeof g === "string") {
        const opt = genreOptions.value.find((o) => o.name.toLowerCase() === g.toLowerCase())
        return opt?.guid ?? ""
      }
      return g.guid ?? ""
    })
    .filter((guid): guid is string => !!guid && genreOptions.value.some((o) => o.guid === guid))
}

/** 拉取歌曲元数据（open 打开时触发；自管 loading/error 态；选项并行加载） */
async function load() {
  const guid = props.guid
  if (!guid) return
  const token = ++reqToken
  loading.value = true
  error.value = ""
  metadata.value = null
  try {
    const [data] = await Promise.all([trackApi.metadata({ guid }), loadOptions()])
    if (token !== reqToken) return
    metadata.value = data
    initForm()
  } catch (e) {
    if (token !== reqToken) return
    error.value = e instanceof ApiError ? e.message : "加载歌曲信息失败"
  } finally {
    if (token === reqToken) loading.value = false
  }
}

/* ==================== 选中/新建操作 ==================== */

function toggleArtist(guid: string): void {
  selectedArtistIds.value = selectedArtistIds.value.includes(guid)
    ? selectedArtistIds.value.filter((g) => g !== guid)
    : [...selectedArtistIds.value, guid]
}

function toggleGenre(guid: string): void {
  selectedGenreIds.value = selectedGenreIds.value.includes(guid)
    ? selectedGenreIds.value.filter((g) => g !== guid)
    : [...selectedGenreIds.value, guid]
}

/** 新建歌手：成功后追加选项并选中（失败保持行内输入便于重试） */
async function onCreateArtist(name: string): Promise<void> {
  try {
    const created = await artistApi.create({ name })
    artistOptions.value = [...artistOptions.value, { guid: created.guid, name: created.name, avatarUrl: null }]
    if (!selectedArtistIds.value.includes(created.guid)) {
      selectedArtistIds.value = [...selectedArtistIds.value, created.guid]
    }
    artistSelectRef.value?.closeCreate()
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : "新建歌手失败")
  }
}

/** 新建风格：同上 */
async function onCreateGenre(name: string): Promise<void> {
  try {
    const created = await genreApi.create({ name })
    genreOptions.value = [...genreOptions.value, { guid: created.guid, name: created.name }]
    if (!selectedGenreIds.value.includes(created.guid)) {
      selectedGenreIds.value = [...selectedGenreIds.value, created.guid]
    }
    genreSelectRef.value?.closeCreate()
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : "新建风格失败")
  }
}

/* ==================== 保存 ==================== */

function numOrNull(raw: string): number | null {
  const s = raw.trim()
  if (!s) return null
  const n = Number(s)
  return Number.isFinite(n) && n >= 0 ? n : null
}

/** 保存元数据（空值传 null，对齐原版 O_ 请求体） */
async function save(): Promise<void> {
  if (saving.value || !canEdit.value) return
  saving.value = true
  try {
    const year = form.year.trim()
    await trackApi.updateMetadata({
      guid: props.guid,
      title: form.title.trim() || null,
      album: form.album.trim() || null,
      artistGUIDs: selectedArtistIds.value,
      genreGUIDs: selectedGenreIds.value,
      year: /^\d{1,4}$/.test(year) ? Number(year) : null,
      trackNo: numOrNull(form.trackNo),
      discNo: numOrNull(form.discNo),
    })
    message.success("歌曲信息已保存")
    emit("saved")
    emitDataRefresh()
    open.value = false
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : "保存歌曲信息失败")
  } finally {
    saving.value = false
  }
}

/* ==================== 展示数据 ==================== */

/** 元数据 track 段（简化引用） */
const metaTrack = computed(() => metadata.value?.track)

/** 音频规格（优先元数据，其次传入的曲目） */
const audio = computed<(AudioSpec & { container?: string }) | undefined>(
  () => (metadata.value?.audioSpec ?? props.track?.audioSpec) as (AudioSpec & { container?: string }) | undefined,
)

/** 封面 coverId（元数据 > 传入曲目 > 曲目专辑；上传/删除后以本地覆盖为准） */
const coverOverride = ref<{ id?: string | null } | null>(null)
const coverId = computed(() => {
  if (coverOverride.value) return coverOverride.value.id ?? undefined
  return metaTrack.value?.coverId || props.track?.coverId || props.track?.album?.coverId || undefined
})

/** 按当前 coverId 拉取封面 URL（无 id 时置空）。
 *  注意必须由「打开弹窗」主动调用一次：第二次打开时 coverId 与上次相同、
 *  watch 不会触发，而关闭时的 reset 已清空 coverUrl，否则封面会一直空白 */
async function loadCover(): Promise<void> {
  const id = coverId.value
  if (!id) {
    coverUrl.value = null
    return
  }
  const url = await fetchCoverUrl(id, COVER_SIZE.Medium)
  coverUrl.value = url || null
}

watch(coverId, () => void loadCover())

/* ==================== 封面操作（hover 删除/修改，立即生效） ==================== */

const coverBusy = ref(false)
const coverFileInput = ref<HTMLInputElement | null>(null)

const MAX_COVER_MB = 10

/** 修改封面：打开系统文件选择窗口（隐藏 input[type=file] 触发原生对话框） */
function pickCover(): void {
  if (coverBusy.value) return
  coverFileInput.value?.click()
}

async function onCoverFileChange(e: Event): Promise<void> {
  const input = e.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ""
  if (!file) return
  if (!file.type.startsWith("image/")) {
    message.error("请选择图片文件")
    return
  }
  if (file.size > MAX_COVER_MB * 1024 * 1024) {
    message.error(`封面文件大小不能超过 ${MAX_COVER_MB}MB`)
    return
  }
  if (coverBusy.value) return
  coverBusy.value = true
  try {
    // 上传换 coverId（POST /static/cover/track），再绑定到曲目（POST /track/metadata）
    const form = new FormData()
    form.append("file", file)
    const res = await trackApi.uploadCover(form)
    const newCoverId = res.coverId
    if (!newCoverId) throw new Error("上传成功但服务端未返回封面标识")
    await trackApi.updateMetadata({ guid: props.guid, coverId: newCoverId })
    // 本地覆盖立即生效（props.track 可能仍是旧数据）
    coverOverride.value = { id: newCoverId }
    if (metadata.value) metadata.value.track.coverId = newCoverId
    message.success("封面已更新")
    emitDataRefresh()
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : "更新封面失败")
  } finally {
    coverBusy.value = false
  }
}

/** 删除封面：coverId/coverGUID 置空提交（对齐原版 remove 语义） */
async function removeCover(): Promise<void> {
  if (coverBusy.value) return
  coverBusy.value = true
  try {
    await trackApi.updateMetadata({ guid: props.guid, coverId: null, coverGUID: null })
    coverOverride.value = { id: null }
    if (metadata.value) {
      metadata.value.track.coverId = undefined
      metadata.value.track.coverGUID = undefined
    }
    message.success("封面已删除")
    emitDataRefresh()
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : "删除封面失败")
  } finally {
    coverBusy.value = false
  }
}

/** 文件大小（字节 → MB） */
function fmtSize(bytes?: number): string {
  if (bytes == null || bytes <= 0) return ""
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`
}
function fmtDate(date?: number | undefined): string {
  if (!date) return ""
  return new Date(date * 1000).toLocaleString("zh-CN", { timeZone: "Asia/Shanghai" })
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

/** Esc 关闭 */
function onKeydown(e: KeyboardEvent) {
  if (open.value && e.key === "Escape") open.value = false
}

/* 显隐/guid 联动：打开时加载元数据+选项，关闭时重置。
   必须放在所有状态声明之后（immediate 回调同步执行 reset/load，引用需已初始化） */
watch(
  () => [open.value, props.guid] as const,
  ([isOpen]) => {
    if (isOpen) {
      // 打开即拉一次封面：metadata 尚未返回时先用传入曲目的 coverId，
      // 返回后 coverId 变化会再由 watch(coverId) 刷新（第二次打开也不会空白）
      void loadCover()
      void load()
    } else reset()
  },
  { immediate: true },
)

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
            <div class="track-info__left">
              <div class="track-info__cover">
                <img v-if="coverUrl" :src="coverUrl" alt="" draggable="false" />
                <span v-else class="track-info__cover-fallback" v-html="DefaultSongIcon"></span>

                <!-- hover 操作：删除 / 修改（修改弹出系统文件选择窗口，均立即调接口） -->
                <div v-if="canEdit" class="track-info__cover-actions">
                  <button type="button" class="cover-btn" title="删除封面" :disabled="coverBusy" @click="removeCover">
                    <span v-html="DeleteIcon"></span>
                  </button>
                  <button type="button" class="cover-btn" title="修改封面" :disabled="coverBusy" @click="pickCover">
                    <span v-html="EditIcon"></span>
                  </button>
                </div>

                <div v-if="coverBusy" class="track-info__cover-mask">
                  <span class="spinner" />
                </div>

                <input ref="coverFileInput" class="track-info__cover-file" type="file"
                  accept="image/jpeg,image/png,image/webp" @change="onCoverFileChange" />
              </div>
              <div class="track-info__info-container">
                <section><span>码率: </span><span>{{ fmtBitrate(audio?.bitrate) }}</span></section>
                <section><span>采样率: </span><span>{{ fmtSampleRate(audio?.sampleRate) }}</span></section>
                <section><span>声道数: </span><span>{{ audio?.channel }}</span></section>
                <section><span>文件大小: </span><span>{{ fmtSize(audio?.size) }}</span></section>
                <section><span>添加日期: </span><span>{{ fmtDate(props.track?.createdAt) }}</span></section>
                <section><span>文件位置: </span><span>{{ audio?.path }}</span></section>
              </div>
            </div>

            <div class="track-info__main">
              <div v-if="loading" class="track-info__state">
                <span class="spinner" aria-hidden="true" />加载中...
              </div>
              <div v-else-if="error" class="track-info__state is-error">
                <span>{{ error }}</span>
                <button type="button" class="track-info__retry" @click="load">重试</button>
              </div>
              <template v-else>
                <div class="mi-group">
                  <div class="mi-row">
                    <span class="mi-label">名称</span>
                    <div class="mi-control">
                      <input v-model="form.title" class="mi-input" maxlength="100" spellcheck="false"
                        :disabled="!canEdit" placeholder="未知歌曲" />
                    </div>
                  </div>
                  <div class="mi-row">
                    <span class="mi-label">专辑</span>
                    <div class="mi-control">
                      <input v-model="form.album" class="mi-input" maxlength="100" spellcheck="false"
                        :disabled="!canEdit" placeholder="未知专辑" />
                    </div>
                  </div>
                </div>

                <div class="mi-group">
                  <div class="mi-row">
                    <span class="mi-label">歌手</span>
                    <div class="mi-control">
                      <MetadataSelect ref="artistSelectRef" :options="artistOptions" :selected="selectedArtistIds"
                        :loading="artistOptionsLoading" :disabled="!canEdit" with-avatar search-placeholder="搜索歌手"
                        create-label="新建歌手" create-placeholder="输入歌手名称" :max-create-length="30" :can-create="canEdit"
                        @toggle="toggleArtist" @remove="toggleArtist" @create="onCreateArtist" />
                    </div>
                  </div>
                </div>

                <div class="mi-group">
                  <div class="mi-row">
                    <span class="mi-label">年份</span>
                    <div class="mi-control">
                      <input v-model="form.year" class="mi-input" inputmode="numeric" maxlength="4" :disabled="!canEdit"
                        placeholder="----" />
                    </div>
                  </div>
                </div>

                <div class="mi-group">
                  <div class="mi-row">
                    <span class="mi-label">歌曲序号</span>
                    <div class="mi-control">
                      <input v-model="form.trackNo" class="mi-input" inputmode="numeric" maxlength="4"
                        :disabled="!canEdit" />
                    </div>
                  </div>
                  <div class="mi-row">
                    <span class="mi-label">光盘序号</span>
                    <div class="mi-control">
                      <input v-model="form.discNo" class="mi-input" inputmode="numeric" maxlength="3"
                        :disabled="!canEdit" />
                    </div>
                  </div>
                </div>

                <div class="mi-group">
                  <div class="mi-row">
                    <span class="mi-label">风格</span>
                    <div class="mi-control">
                      <MetadataSelect ref="genreSelectRef" :options="genreOptions" :selected="selectedGenreIds"
                        :loading="genreOptionsLoading" :disabled="!canEdit" search-placeholder="搜索风格"
                        create-label="新建风格" create-placeholder="输入标签名称.." :max-create-length="30" :can-create="canEdit"
                        @toggle="toggleGenre" @remove="toggleGenre" @create="onCreateGenre" />
                    </div>
                  </div>
                </div>
              </template>

              <div class="track-info__footer">
                <button type="button" class="fbtn fbtn--secondary" @click="open = false">取消</button>
                <button type="button" class="fbtn fbtn--primary" :disabled="saving || !canEdit" @click="save">
                  {{ saving ? "保存中..." : "保存" }}
                </button>
              </div>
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
  width: 700px;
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
  gap: 20px;

  .track-info__left {
    display: flex;
    flex-direction: column;
    width: 220px;

    .track-info__info-container {
      font-size: 12px;
      margin-top: 10px;

      >section {
        margin: 4px 0;
        display: grid;
        grid-template-columns: 70px 1fr;
        align-items: grid-start;

        >span {
          user-select: auto;
          -webkit-user-select: auto;
        }
      }
    }
  }
}

.track-info__cover {
  position: relative;
  display: flex;
  width: 220px;
  height: 180px;
  margin: 0 auto;
  flex-shrink: 0;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.07);
}

/* hover 操作层：底部居中 删除/修改 两个圆形按钮（对齐截图） */
.track-info__cover-actions {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 12px;
  z-index: 2;
  display: flex;
  justify-content: center;
  gap: 14px;
  opacity: 0;
  transition: opacity 0.18s;

  .cover-btn {
    width: 24px;
    height: 24px;
  }
}

.track-info__cover:hover .track-info__cover-actions {
  opacity: 1;
}

.cover-btn {
  width: 40px;
  height: 40px;
  padding: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 50%;
  background: rgba(20, 20, 22, 0.78);
  -webkit-backdrop-filter: blur(6px);
  backdrop-filter: blur(6px);
  color: rgba(255, 255, 255, 0.9);
  cursor: pointer;
  transition: background-color 0.15s, transform 0.15s;
}

.cover-btn:hover:not(:disabled) {
  background: rgba(20, 20, 22, 0.95);
}

.cover-btn:active:not(:disabled) {
  transform: scale(0.94);
}

.cover-btn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.cover-btn :deep(svg) {
  width: 18px;
  height: 18px;
}

/* 封面上传/删除中：遮罩 + 转圈 */
.track-info__cover-mask {
  position: absolute;
  inset: 0;
  z-index: 3;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.35);
}

/* 系统文件选择窗口的隐藏触发器 */
.track-info__cover-file {
  display: none;
}

.track-info__cover img {
  width: 180px;
  height: 180px;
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
  /* 右侧表单固定 400px（左列 220 + 间距 20 + 内边距 52 ≈ 弹窗 700） */
  flex: none;
  width: 400px;
  flex-direction: column;
}

/* ==================== 右侧可编辑表单（分组面板，对齐原版截图） ==================== */
.mi-group {
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 12px;
  padding: 0 14px;
}

.mi-group+.mi-group {
  margin-top: 12px;
}

.mi-row {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 46px;
}

.mi-row+.mi-row {
  border-top: 1px solid rgba(255, 255, 255, 0.06);
}

.mi-label {
  flex: none;
  width: 64px;
  font-size: 13px;
  color: rgba(255, 255, 255, 0.5);
}

.mi-control {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  justify-content: flex-end;
}

/* 值右对齐的无边框输入（对齐截图：黄昏 / Transfer / 2000 靠右） */
.mi-input {
  width: 100%;
  border: 0;
  outline: none;
  background: transparent;
  text-align: right;
  color: rgba(255, 255, 255, 0.92);
  font-size: 13px;
  font-family: inherit;
}

.mi-input::placeholder {
  color: rgba(255, 255, 255, 0.3);
}

.mi-input:disabled {
  color: rgba(255, 255, 255, 0.75);
  cursor: default;
}

/* 底部按钮（右对齐双胶囊，对齐截图 取消/保存） */
.track-info__footer {
  display: flex;
  justify-content: flex-end;
  gap: 14px;
  margin-top: 22px;
}

.fbtn {
  min-width: 160px;
  height: 42px;
  padding: 0 24px;
  border: 0;
  border-radius: 999px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 14px;
  font-weight: 600;
  transition: background-color 0.18s, transform 0.16s, opacity 0.18s;
}

.fbtn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.fbtn:not(:disabled):active {
  transform: scale(0.98);
}

.fbtn--secondary {
  background: rgba(255, 255, 255, 0.08);
  color: rgba(255, 255, 255, 0.92);
}

.fbtn--secondary:hover:not(:disabled) {
  background: rgba(255, 255, 255, 0.14);
}

.fbtn--primary {
  background: var(--ds-accent-red);
  color: #fff;
}

.fbtn--primary:hover:not(:disabled) {
  background: var(--ds-accent-red-hover);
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
