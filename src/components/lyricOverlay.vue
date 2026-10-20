<template>
    <Teleport to="body">
        <Transition name="lyric-slide">
            <div v-if="open" class="lyric-overlay" @click.self="close()">
                <!-- 顶部窗口拖动区（40px，z-index 900） -->
                <div class="lyric-drag" data-tauri-drag-region></div>
                <!-- 左上角关闭 -->
                <button type="button" class="lyric-close" aria-label="关闭歌词" title="关闭" tabindex="-1" @click="close()">
                    <span class="icon-slot" v-html="DownIcon"></span>
                </button>

                <div class="lyric-body">
                    <!-- 左：封面 + 曲目信息 + 控制 -->
                    <div class="lyric-side">
                        <span class="lyric-cover">
                            <img v-if="cover" :src="cover" alt="" draggable="false" />
                            <!-- 无封面：风格页黑胶组合（黑胶底图 + 随机四色圆片），播放时持续旋转 -->
                            <span v-else class="lyric-vinyl" :class="{ 'is-spinning': player.playing }"
                                aria-hidden="true">
                                <img class="lyric-vinyl-img" :src="VinylImg" alt="" draggable="false" />
                                <img class="lyric-vinyl-label" :src="discSrc" alt="" draggable="false" />
                            </span>
                        </span>
                        <div class="lyric-info">
                            <span class="lyric-title" :title="title">{{ title }}</span>
                            <!-- 音量：与播放栏一致的滑块组（图标点击静音，滚轮/拖动调节） -->
                            <span class="volume" :aria-label="`音量 ${Math.round(player.volume * 100)}%`">
                                <span class="volume-value" :class="{ 'is-visible': volumeVisible }">{{
                                    Math.round(player.volume * 100)
                                }}%</span>
                                <span class="volume-icon" :title="player.isMuted ? '取消静音' : '静音'"
                                    :aria-label="player.isMuted ? '取消静音' : '静音'" @click="onMuteToggle"
                                    v-html="player.isMuted ? MuteIcon : SoundIcon"></span>
                                <input class="volume-bar" type="range" min="0" max="1" step="0.01"
                                    :value="player.volume" :style="{ '--value': volumePct + '%' }"
                                    @wheel="onVolumeWheel" aria-label="音量" @input="onVolumeInput" />
                            </span>
                        </div>
                        <div class="lyric-artist" :title="artist">{{ artist }}</div>

                        <div class="lyric-progress">
                            <div class="pro-row">
                                <span class="time">{{ fmtTime(player.position) }}</span>
                                <input class="progress-bar" type="range" min="0" :max="maxPosition" step="0.1"
                                    :value="Math.min(player.position, maxPosition)" :disabled="!player.current"
                                    aria-label="播放进度"
                                    :style="{ '--played': playedPct + '%', '--buffered': bufferedPct + '%' }"
                                    @input="onSeekInput" @change="onSeekCommit" />
                                <span class="time">{{ fmtTime(player.duration) }}</span>
                            </div>
                            <span v-if="format" class="format-badge">{{ format }}</span>
                        </div>

                        <div class="lyric-ctrls">
                            <button type="button" class="ctrl-btn"
                                :aria-label="`播放模式：${playModeMeta[player.playMode].label}`"
                                :title="playModeMeta[player.playMode].label" tabindex="-1"
                                @click="player.cyclePlayMode()">
                                <span class="icon-slot" v-html="playModeMeta[player.playMode].icon"></span>
                            </button>
                            <button type="button" class="ctrl-btn" aria-label="上一曲" tabindex="-1"
                                @click="player.prev()">
                                <span class="icon-slot" v-html="PrevIcon"></span>
                            </button>
                            <button type="button" class="ctrl-btn ctrl-btn--main"
                                :aria-label="player.playing ? '暂停' : '播放'" tabindex="-1" @click="player.toggle()">
                                <span class="icon-slot" v-html="player.playing ? PauseIcon : PlayIcon"></span>
                            </button>
                            <button type="button" class="ctrl-btn" aria-label="下一曲" tabindex="-1"
                                @click="player.next()">
                                <span class="icon-slot" v-html="NextIcon"></span>
                            </button>
                            <button type="button" class="ctrl-btn lyric-fav"
                                :class="{ 'is-fav': player.current?.isFavorite }" aria-label="收藏" tabindex="-1"
                                @click="toggleFavorite(player.current)">
                                <span class="icon-slot"
                                    v-html="player.current?.isFavorite ? FavoriteIcon : UnFavoriteIcon"></span>
                            </button>
                        </div>
                    </div>

                    <!-- 右：歌词（滚动定位到当前行，点击行跳转；右上角歌词延迟 ±0.5s 微调） -->
                    <div class="lyric-panel">
                        <div class="lyric-tools">
                            <button type="button" class="tool-btn" aria-label="歌词提前 0.5 秒" title="歌词提前 0.5s"
                                tabindex="-1" :disabled="!hasTimeline" @click="nudgeOffset(-500)">
                                <span class="icon-slot" v-html="Left1Icon"></span>
                            </button>
                            <button type="button" class="tool-btn" aria-label="歌词延后 0.5 秒" title="歌词延后 0.5s"
                                tabindex="-1" :disabled="!hasTimeline" @click="nudgeOffset(500)">
                                <span class="icon-slot" v-html="Right1Icon"></span>
                            </button>
                        </div>
                        <!-- 仅滚动时显示：固定于面板垂直居中，值为中线句子的播放时间 -->
                        <span v-if="midTime !== null" class="line-time" :class="{ 'is-visible': timeVisible }">
                            <svg width="8" height="8" viewBox="0 0 8 8" aria-hidden="true">
                                <path d="M1.5 0.5 L6.8 4 L1.5 7.5 Z" fill="currentColor"></path>
                            </svg>
                            {{ fmtTime(midTime) }}
                        </span>
                        <div class="lyric-lyrics" ref="lyricsBox" @wheel.passive="onUserScroll"
                            @scroll.passive="onLyricsScroll">
                            <p v-if="!lines.length" class="lyric-line lyric-empty">
                                {{ loading ? '歌词加载中…' : '暂无歌词' }}
                            </p>
                            <template v-else>
                                <p v-for="(line, i) in lines" :key="i" class="lyric-line" :data-idx="i"
                                    :class="{ 'is-active': i === activeIndex }" @click="onLineClick(line)">
                                    {{ line.text || '···' }}
                                </p>
                            </template>
                        </div>
                    </div>
                </div>
            </div>
        </Transition>
    </Teleport>
</template>

<script setup lang="ts">
/**
 * 全屏歌词弹窗：左侧大封面 + 曲目信息 + 播放控制，右侧逐行歌词。
 * - 歌词经 GET /lyric/list（lyricApi.list）获取，取 preferred（无则首条）解析
 * - 支持 LRC 时间轴（高亮当前行 + 自动居中滚动 + 点击行 seek）与纯文本歌词
 * - 关闭：左上角 down.svg 按钮 / Esc / 点击遮罩空白
 */
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { usePlayerStore } from '../stores/player'
import { lyricApi, eventApi, fetchCoverUrl, COVER_SIZE } from '../api/music'
import { message } from './message/message'
import { toggleTrackFavorite } from '../utils/trackMenu.ts'
import { playModeMeta, PauseIcon } from '../utils/playerUi.ts'
import { parseLyric, type LyricLine } from '../utils/lyric.ts'
import type { Track } from '../api/models.ts'

import DownIcon from '../assets/iconfont/down.svg?raw'
import Left1Icon from '../assets/iconfont/left1.svg?raw'
import Right1Icon from '../assets/iconfont/right1.svg?raw'
import PlayIcon from '../assets/iconfont/play.svg?raw'
import PrevIcon from '../assets/iconfont/prev.svg?raw'
import NextIcon from '../assets/iconfont/next.svg?raw'
import SoundIcon from '../assets/iconfont/sound.svg?raw'
import MuteIcon from '../assets/iconfont/mute.svg?raw'
import FavoriteIcon from '../assets/iconfont/favorite.svg?raw'
import UnFavoriteIcon from '../assets/iconfont/unfavorite.svg?raw'

/* 无封面占位：复用风格页的黑胶素材（黑胶底图 + 四色圆片） */
import VinylImg from '../assets/img/e3ba714b9dea4d46515e0d34d1308a90-DQVsBSpq.png'
import DiscRed from '../assets/img/7188f0e79ea10876037c79c6f87299a9-Cgw5lzRX.png'
import DiscYellow from '../assets/img/8fd296947e4ebe29c5de73e228014328-2Lf-pfop.png'
import DiscBlue from '../assets/img/fe6b399e8b335321f01045478088622f-B5vQbi9w.png'
import DiscPurple from '../assets/img/30feaf73b7affe92b1ad89163ee3c61e-B771vOZJ.png'

const DISCS = [DiscRed, DiscYellow, DiscBlue, DiscPurple]

/** 用 guid 做稳定 hash：同一首歌在播放期间圆片颜色不变（切歌才重新随机） */
function hashGuid(guid: string): number {
    let h = 0
    for (let i = 0; i < guid.length; i++) h = (h * 31 + guid.charCodeAt(i)) | 0
    return Math.abs(h)
}

const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ (e: 'update:open', v: boolean): void }>()

const player = usePlayerStore()

function close(): void {
    emit('update:open', false)
}

const title = computed(() => player.current?.title ?? '未在播放')
const artist = computed(() => {
    if (!player.current) return ''
    return (player.current.artists ?? []).map((a) => a.name).join(' / ')
})
const format = computed(() => (player.current?.audioSpec?.format || '').toUpperCase())

/* 封面：曲目自身 coverId 优先，其次专辑； Medium(600) 足够 350px 展示 */
const cover = ref<string | null>(null)

async function loadCover(): Promise<void> {
    const t = player.current
    const coverId = t?.coverId || t?.album?.coverId
    cover.value = null
    if (!coverId) return
    const url = await fetchCoverUrl(coverId, COVER_SIZE.Medium)
    if (t && player.current && t.guid === player.current.guid) {
        cover.value = url
    }
}

/** 无封面时随机（按 guid 稳定）选取的圆片：同一首歌播放期间不变 */
const discSrc = computed(() => DISCS[hashGuid(player.current?.guid ?? '') % DISCS.length])

function toggleFavorite(track: Track | null): void {
    if (!track) return
    void toggleTrackFavorite(track)
}

/* 进度拖拽：input 更新显示，change 才真正 seek（与播放栏同逻辑） */
const maxPosition = computed(() => (player.duration > 0 ? player.duration : 1))

/* 进度条三段式的两个百分比（0~100），经 CSS 变量 --played / --buffered 传给渐变背景 */
/** 已播放百分比 */
const playedPct = computed(() => {
    const d = player.duration
    if (d <= 0) return 0
    return Math.min(100, Math.max(0, (Math.min(player.position, d) / d) * 100))
})
/** 已缓存百分比：不小于已播放、不超总时长（0/未知时该段退化为零长度） */
const bufferedPct = computed(() => {
    const d = player.duration
    if (d <= 0) return 0
    const played = Math.min(player.position, d)
    const b = Math.min(Math.max(player.buffered, played), d)
    return Math.min(100, Math.max(playedPct.value, (b / d) * 100))
})

/** 音量百分比（0~100），经 CSS 变量 --value 传给音量条渐变背景 */
const volumePct = computed(() => Math.round(player.volume * 100))

function onSeekInput(e: Event): void {
    player.setUiDragging(true)
    player.position = Number((e.target as HTMLInputElement).value)
}

function onSeekCommit(e: Event): void {
    player.setUiDragging(false)
    void player.seekTo(Number((e.target as HTMLInputElement).value))
}

function fmtTime(secs: number): string {
    const s = Math.max(0, Math.round(secs))
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}

/* ==================== 音量（与播放栏一致：图标静音 / 滑块 / 滚轮） ==================== */

const volumeVisible = ref(false)
let volumeHideTimer: number | undefined = undefined
const VOLUME_HIDE_DELAY = 1000

function showVolumeValue(): void {
    volumeVisible.value = true
    clearTimeout(volumeHideTimer)
    volumeHideTimer = setTimeout(() => {
        volumeVisible.value = false
    }, VOLUME_HIDE_DELAY)
}

function onVolumeInput(e: Event): void {
    player.setVolume(Number((e.target as HTMLInputElement).value))
    showVolumeValue()
}

function onMuteToggle(): void {
    player.toggleMute()
    showVolumeValue()
}

let wheelAcc = 0
let wheelResetTimer: number | undefined = undefined
const WHEEL_UNIT = 15 // 标准一格总增量（deltaY 累计）
const WHEEL_RESET = 400 // 400ms 无滚轮清空累加

function onVolumeWheel(e: WheelEvent): void {
    e.preventDefault()
    wheelAcc += e.deltaY
    clearTimeout(wheelResetTimer)
    wheelResetTimer = setTimeout(() => {
        wheelAcc = 0
    }, WHEEL_RESET)
    if (wheelAcc >= WHEEL_UNIT) {
        player.setVolume(player.volume - 0.01)
        wheelAcc = 0
        clearTimeout(wheelResetTimer)
        showVolumeValue()
    } else if (wheelAcc <= -WHEEL_UNIT) {
        player.setVolume(player.volume + 0.01)
        wheelAcc = 0
        clearTimeout(wheelResetTimer)
        showVolumeValue()
    }
}

/* ==================== 歌词获取 ==================== */

const lines = ref<LyricLine[]>([])
const loading = ref(false)
/** 本地歌词偏移微调（毫秒，正值=延后）；切歌/重载时清零 */
const offsetDelta = ref(0)
/** 当前采用的歌词记录 guid（lyric_offset_change 上报用） */
const activeLyricGuid = ref('')

/** 行的有效时间：解析时间（已含服务端 offset）+ 本地微调 */
function effTime(line: LyricLine): number | null {
    return line.time == null ? null : Math.max(0, line.time + offsetDelta.value / 1000)
}

/** 是否为带时间轴的歌词（纯文本不可微调/不可 seek） */
const hasTimeline = computed(() => lines.value.length > 0 && lines.value[0].time != null)

let loadSeq = 0

async function loadLyrics(): Promise<void> {
    const t = player.current
    const seq = ++loadSeq
    lines.value = []
    offsetDelta.value = 0
    activeLyricGuid.value = ''
    midTime.value = null
    timeVisible.value = false
    if (!t) return
    loading.value = true
    try {
        const resp = await lyricApi.list({ trackGUID: t.guid })
        if (seq !== loadSeq) return
        const picked = resp.list.find((l) => l.guid && l.guid === resp.preferred) ?? resp.list[0]
        activeLyricGuid.value = picked?.guid ?? ''
        lines.value = parseLyric(picked?.content ?? '', picked?.offset ?? 0)
        // 打开/切歌后歌词就绪：无过渡直接定位到当前行（歌曲中段打开的场景）
        if (lines.value.length) {
            nextTick(() => {
                const i = activeIndex.value
                if (i >= 0) scrollToActive(i, 'auto')
            })
        }
    } catch {
        // 歌词获取失败不阻塞播放，展示「暂无歌词」
        if (seq === loadSeq) lines.value = []
    } finally {
        if (seq === loadSeq) loading.value = false
    }
}

/* ==================== 当前行高亮 + 自动滚动 ==================== */

const lyricsBox = ref<HTMLElement | null>(null)
/** 用户手动滚动歌词期间暂停自动定位（3s） */
let userScrollUntil = 0

function onUserScroll(): void {
    userScrollUntil = Date.now() + 3000
}

/* 滚动时在面板垂直居中显示「中线句子」的播放时间，停止滚动约 0.8s 后隐藏 */
const timeVisible = ref(false)
const midTime = ref<number | null>(null)
let timeHideTimer: number | undefined = undefined

function onLyricsScroll(): void {
    const box = lyricsBox.value
    if (!box || !hasTimeline.value) {
        midTime.value = null
        timeVisible.value = false
        return
    }
    const mid = box.scrollTop + box.clientHeight / 2
    const els = box.querySelectorAll<HTMLElement>('[data-idx]')
    let best = -1
    let bestDist = Infinity
    els.forEach((el) => {
        const c = el.offsetTop + el.offsetHeight / 2
        const d = Math.abs(c - mid)
        if (d < bestDist) {
            bestDist = d
            best = Number(el.dataset.idx)
        }
    })
    const line = best >= 0 ? lines.value[best] : undefined
    midTime.value = line ? effTime(line) : null
    timeVisible.value = midTime.value !== null
    clearTimeout(timeHideTimer)
    timeHideTimer = setTimeout(() => {
        timeVisible.value = false
    }, 800)
}

const activeIndex = computed(() => {
    if (!hasTimeline.value) return -1
    const pos = player.position + 0.2
    let idx = -1
    for (let i = 0; i < lines.value.length; i++) {
        const t = lines.value[i].time
        if (t != null && t + offsetDelta.value / 1000 <= pos) idx = i
        else if (t != null) break
    }
    return idx
})

/** 歌词延迟微调：每次 ±500ms，本地立即生效并上报 lyric_offset_change（埋点失败不影响本地） */
let offsetMsgId: number | null = null

function showOffsetMessage(delta: number): void {
    // 连续点击时刷新同一条消息，避免提示堆叠
    const text = delta < 0 ? '歌词已提前 0.5s' : '歌词已延后 0.5s'
    if (offsetMsgId !== null) message.close(offsetMsgId)
    offsetMsgId = message.info(text)
}

function nudgeOffset(delta: number): void {
    offsetDelta.value += delta
    showOffsetMessage(delta)
    const track = player.current
    if (!activeLyricGuid.value || !track) return
    eventApi
        .report({
            events: [
                {
                    eventType: "lyric_offset_change",
                    occurredAt: Date.now(),
                    payload: {
                        trackGUID: track.guid,
                        lyricGUID: activeLyricGuid.value,
                        offset: delta,
                    },
                },
            ],
        })
        .catch(() => {
            /* 埋点失败静默 */
        })
}

function scrollToActive(i: number, behavior: ScrollBehavior = 'smooth'): void {
    const box = lyricsBox.value
    const el = box?.querySelector<HTMLElement>(`[data-idx="${i}"]`)
    if (!box || !el) return
    const top = el.offsetTop - box.clientHeight / 2 + el.clientHeight / 2
    box.scrollTo({ top: Math.max(0, top), behavior })
}

watch(activeIndex, (i) => {
    if (i >= 0 && Date.now() > userScrollUntil) scrollToActive(i)
})

function onLineClick(line: LyricLine): void {
    const t = effTime(line)
    if (t == null) return
    userScrollUntil = 0
    void player.seekTo(t)
}

/* ==================== 开关行为 ==================== */

function onKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') close()
}

watch(
    [() => props.open, () => player.current?.guid],
    ([o]) => {
        if (o) {
            window.addEventListener('keydown', onKeydown)
            void loadCover()
            void loadLyrics()
            nextTick(() => lyricsBox.value?.scrollTo({ top: 0 }))
        } else {
            window.removeEventListener('keydown', onKeydown)
        }
    },
)

onBeforeUnmount(() => {
    window.removeEventListener('keydown', onKeydown)
})
</script>

<style scoped>
.lyric-overlay {
    position: fixed;
    inset: 0;
    z-index: 899;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(8, 9, 12, 0.55);
    backdrop-filter: blur(30px);
    -webkit-backdrop-filter: blur(30px);
    color: #fff;
    user-select: none;
    -webkit-user-select: none;
}

/* 顶部窗口拖动区（data-tauri-drag-region） */
.lyric-drag {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 35px;
    z-index: 900;
}

/* 左上角关闭按钮（down.svg），位于拖动区之下 */
.lyric-close {
    position: absolute;
    top: 35px;
    left: 24px;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.8);
    cursor: pointer;
    transition: background-color 0.15s, color 0.15s;
}

.lyric-close:hover {
    background: rgba(255, 255, 255, 0.16);
    color: #fff;
}

.lyric-close svg {
    width: 20px;
    height: 20px;
    display: block;
}

.lyric-body {
    display: flex;
    align-items: center;
    gap: 40px;
    width: 100%;
    height: 100%;
    /* 留白随窗口在 80px ~ 150px 间自适应 */
    padding: clamp(100px, 8vh, 180px) clamp(100px, 7vw, 180px) clamp(100px, 10vh, 180px) clamp(100px, 7vw, 180px);
}

/* ==================== 左列 ==================== */
.lyric-side {
    display: flex;
    width: clamp(300px, 31vw, 480px);
    flex: none;
    flex-direction: column;
    gap: 12px;
}

.lyric-cover {
    position: relative;
    display: flex;
    width: 100%;
    aspect-ratio: 1;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.07);
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.45);
}

.lyric-cover img:not(.lyric-vinyl-label, .lyric-vinyl-img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

/* 无封面占位：黑胶底图 + 居中圆片，播放时持续旋转（暂停时停下） */
.lyric-vinyl {
    position: absolute;
    inset: 0;
    animation: lyric-vinyl-spin 12s linear infinite;
    animation-play-state: paused;
}

.lyric-vinyl.is-spinning {
    animation-play-state: running;
}

.lyric-vinyl-img {
    position: absolute;
    inset: 0;
    width: 80%;
    height: 80%;
    object-fit: contain;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
}

.lyric-vinyl-label {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 40%;
    height: 40%;
    border-radius: 999px;
    object-fit: cover;
    transform: translate(-50%, -50%);
}

@keyframes lyric-vinyl-spin {
    from {
        transform: rotate(0deg);
    }

    to {
        transform: rotate(360deg);
    }
}

.lyric-info {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 4px;
}

.lyric-title {
    overflow: hidden;
    min-width: 0;
    flex: 1;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 22px;
    font-weight: 700;
}

.lyric-fav.is-fav {
    color: var(--ds-accent-red);
}

/* 音量组（与播放栏一致：数值占位 + 图标 + 滑块） */
.volume {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
}

.volume-value {
    width: 30px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.8);
    opacity: 0;
    transition: opacity 0.2s ease;
    /* 常驻合成层：WebKit bug 307471——同播放栏，防相邻图标亚像素抖动 */
    will-change: opacity;
}

.volume-value.is-visible {
    opacity: 1;
}

.volume-icon {
    display: inline-flex;
    font-size: 20px;
    color: rgba(255, 255, 255, 0.6);
    cursor: pointer;
    transition: color 0.15s;
}

.volume-icon:hover {
    color: rgba(255, 255, 255, 0.9);
}

.volume-bar {
    width: 100px;
    height: 4px;
    appearance: none;
    border-radius: 999px;
    /* 两段式胶囊（与播放栏一致）：已选音量（主题色）+ 底色；--value 由模板传入（0~100%） */
    background: linear-gradient(90deg,
            var(--ds-accent-red) 0 var(--value, 0%),
            rgba(255, 255, 255, 0.16) var(--value, 0%) 100%);
    outline: none;
    cursor: pointer;
}

.volume-bar::-webkit-slider-thumb {
    width: 10px;
    height: 10px;
    appearance: none;
    border-radius: 999px;
    background: #fff;
}

.lyric-artist {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.55);
}

.lyric-progress {
    display: flex;
    margin-top: 6px;
    flex-direction: column;
    align-items: center;
}

.lyric-progress .pro-row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
}

.lyric-progress .time {
    flex: none;
    min-width: 38px;
    font-size: 11px;
    color: rgba(255, 255, 255, 0.5);
    font-variant-numeric: tabular-nums;
    text-align: center;
    letter-spacing: 1px;
}

.lyric-progress .progress-bar {
    flex: 1;
    height: 6px;
    margin: 0;
    appearance: none;
    border-radius: 999px;
    /* 三段式胶囊（与播放栏一致）：已播放（主题色）→ 已缓存（中灰）→ 底色（深灰）。
       两个百分比由模板 :style 以 CSS 变量 --played / --buffered 传入（0~100%） */
    background: linear-gradient(90deg,
            var(--ds-accent-red) 0 var(--played, 0%),
            #6b6b6b var(--played, 0%) var(--buffered, 0%),
            rgba(255, 255, 255, 0.16) var(--buffered, 0%) 100%);
    outline: none;
    cursor: pointer;
}

.lyric-progress .progress-bar::-webkit-slider-thumb {
    width: 12px;
    height: 12px;
    appearance: none;
    border-radius: 999px;
    background: #fff;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.4);
}

.format-badge {
    margin-top: 10px;
    padding: 2px 10px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    font-size: 11px;
    color: rgba(255, 255, 255, 0.75);
    letter-spacing: 1px;
}

.lyric-ctrls {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 20px;
    margin-top: 8px;
}

.ctrl-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    padding: 0;
    overflow: hidden;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: rgba(255, 255, 255, 0.75);
    cursor: pointer;
    transition: background-color 0.15s, color 0.15s;
}

.ctrl-btn:hover {
    background: rgba(255, 255, 255, 0.1);
    color: #fff;
}

.ctrl-btn--main {
    width: 46px;
    height: 46px;
    background: var(--ds-accent-red);
    color: #fff;
}

.ctrl-btn--main:hover {
    background: var(--ds-accent-red-hover);
}

.ctrl-btn--main svg {
    width: 18px;
    height: 18px;
}

/* 收藏心（控制行末位），同播放栏：红色态优先于 hover 白色 */
.ctrl-btn.is-fav {
    color: var(--ds-accent-red);
}

/* ==================== 右列：歌词 ==================== */
.lyric-panel {
    position: relative;
    flex: 1;
    height: min(76vh, 700px);
}

/* 歌词延迟微调按钮（仅鼠标悬停歌词区时显现） */
.lyric-tools {
    position: absolute;
    top: 0;
    right: 0;
    z-index: 2;
    display: flex;
    flex-direction: column;
    gap: 10px;
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.18s;
}

.lyric-panel:hover .lyric-tools {
    opacity: 1;
    pointer-events: auto;
}

.tool-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 46px;
    height: 46px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgba(40, 40, 43, 0.88);
    color: rgba(255, 255, 255, 0.9);
    cursor: pointer;
    transition: background-color 0.15s, opacity 0.15s;
}

.tool-btn:hover:not(:disabled) {
    background: rgba(64, 64, 68, 0.92);
}

.tool-btn:disabled {
    opacity: 0.35;
    cursor: default;
}

.tool-btn svg {
    width: 20px;
    height: 20px;
    display: block;
}

.lyric-lyrics {
    position: relative;
    height: 100%;
    overflow-y: auto;
    /* 右侧留白给时间徽章 */
    padding: 32vh 100px 32vh 0;
    scrollbar-width: none;
    /* 上下渐隐遮罩 */
    mask-image: linear-gradient(to bottom, transparent, #000 18%, #000 82%, transparent);
    -webkit-mask-image: linear-gradient(to bottom, transparent, #000 18%, #000 82%, transparent);
}

.lyric-lyrics::-webkit-scrollbar {
    display: none;
}

.lyric-line {
    position: relative;
    margin: 0 0 24px;
    font-size: 20px;
    line-height: 1.5;
    color: rgba(255, 255, 255, 0.4);
    cursor: pointer;
    transition: color 0.2s, font-size 0.2s;
}

.lyric-line:hover {
    color: rgba(255, 255, 255, 0.7);
}

.lyric-line.is-active {
    color: #fff;
    font-size: 26px;
    font-weight: 700;
}

/* 滚动时显示的中线时间徽章（固定于面板垂直居中，不随内容滚动） */
.line-time {
    position: absolute;
    top: 50%;
    right: 0;
    transform: translateY(-50%);
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.16);
    color: rgba(255, 255, 255, 0.92);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transition: opacity 0.25s;
}

.line-time.is-visible {
    opacity: 1;
}

.lyric-empty {
    margin: 0;
    color: rgba(255, 255, 255, 0.4);
    font-size: 18px;
    text-align: center;
    cursor: default;
}

/* 开关过渡：从下往上遮盖整个界面，关闭时反向滑下 */
.lyric-slide-enter-active,
.lyric-slide-leave-active {
    transition: transform 0.5s cubic-bezier(0.22, 1, 0.36, 1);
}

.lyric-slide-enter-from,
.lyric-slide-leave-to {
    transform: translateY(100%);
}

.icon-slot {
    display: inline-flex;
    font-size: 18px;
}

.icon-slot svg {
    display: block;
}
</style>
