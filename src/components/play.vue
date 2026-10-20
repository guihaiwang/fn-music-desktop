<template>
    <div class="play-tool">
        <!-- 左：封面 + 曲目信息 -->
        <div class="np">
            <span class="np-cover" title="歌词" @click="lyricOpen = true">
                <img v-if="cover" :src="cover" alt="" draggable="false" />
                <span v-else class="np-cover-fallback" v-html="DefaultSongIcon"></span>
                <!-- hover 遮罩：split 图标，点击打开全屏歌词 -->
                <span class="np-cover-hover"><span v-html="SplitIcon"></span></span>
            </span>
            <span class="np-info">
                <span class="np-title" :title="title">{{ title }}</span>
                <span class="np-artist" :title="artist">{{ artist }}</span>
            </span>
        </div>

        <!-- 中：进度条 + 时间 + 控制按钮 + 音量-->
        <div class="progress">
            <div class="pro-up">
                <button type="button" class="ctrl-btn" aria-label="收藏" tabindex="-1"
                    :class="{ 'is-fav': player.current?.isFavorite }" @click="toggleFavorite(player.current)">
                    <span class="icon-slot" v-html="player.current?.isFavorite ? FavoriteIcon : UnFavoriteIcon"></span>
                </button>
                <button type="button" class="ctrl-btn" :aria-label="`播放模式：${playModeMeta[player.playMode].label}`"
                    :title="playModeMeta[player.playMode].label" tabindex="-1" @click="player.cyclePlayMode()">
                    <span class="icon-slot" v-html="playModeMeta[player.playMode].icon"></span>
                </button>
                <button type="button" class="ctrl-btn" aria-label="上一首" tabindex="-1" @click="player.prev()">
                    <span class="icon-slot" v-html="PrevIcon"></span>
                </button>
                <button type="button" class="ctrl-btn ctrl-btn--main" :aria-label="player.playing ? '暂停' : '播放'"
                    tabindex="-1" @click="player.toggle()">
                    <span v-if="player.loading" class="spin"></span>
                    <span v-else class="icon-slot" v-html="player.playing ? PauseIcon : PlayIcon"></span>
                </button>
                <button type="button" class="ctrl-btn" aria-label="下一首" tabindex="-1" @click="player.next()">
                    <span class="icon-slot" v-html="NextIcon"></span>
                </button>
                <!-- <button type="button" class="ctrl-btn ctrl-btn--lyric" aria-label="歌词" title="歌词" tabindex="-1"
                    @click="lyricOpen = true">
                    <span class="icon-slot">词</span>
                </button> -->
                <button v-if="!player.roamMode" type="button" class="ctrl-btn" aria-label="播放列表" title="播放列表"
                    tabindex="-1" data-playlist-toggle @click="queueOpen = !queueOpen">
                    <span class="icon-slot" v-html="List1Icon"></span>
                </button>
                <!-- 漫游模式：图标替换为漫游标识，点击不打开播放列表 -->
                <button v-else type="button" class="ctrl-btn" aria-label="漫游播放中" title="漫游播放中" tabindex="-1">
                    <span class="icon-slot" v-html="RoamIcon"></span>
                </button>

            </div>
            <div class="pro-down">
                <span class="time">{{ fmtTime(player.position) }}</span>
                <input class="progress-bar" type="range" min="0" :max="maxPosition" step="0.1"
                    :value="Math.min(player.position, maxPosition)" :disabled="!player.current" aria-label="播放进度"
                    :style="{ '--played': playedPct + '%', '--buffered': bufferedPct + '%' }" @input="onSeekInput"
                    @change="onSeekCommit" />
                <span class="time">{{ fmtTime(player.duration) }}</span>
            </div>
        </div>

        <!-- 右：控制按钮 + 音量 -->
        <div class="controls">
            <span class="volume" :aria-label="`音量 ${Math.round(player.volume * 100)}%`">
                <!-- 音量数值：调整期间显示，停止调整 1s 后淡出（opacity 过渡，固定占位不位移） -->
                <span class="volume-value" :class="{ 'is-visible': volumeVisible }">{{
                    Math.round(player.volume * 100)
                }}%</span>
                <span class="volume-icon" :title="player.isMuted ? '取消静音' : '静音'"
                    :aria-label="player.isMuted ? '取消静音' : '静音'" @click="onMuteToggle"
                    v-html="player.isMuted ? MuteIcon : SoundIcon"></span>
                <input class="volume-bar" type="range" min="0" max="1" step="0.01" :value="player.volume"
                    :style="{ '--value': volumePct + '%' }" @wheel="onWheelHandle" aria-label="音量"
                    @input="onVolumeInput" />
            </span>
        </div>

        <!-- 播放列表抽屉（右侧滑出） -->
        <PlayQueue v-model:open="queueOpen" />

        <!-- 全屏歌词弹窗 -->
        <LyricOverlay v-model:open="lyricOpen" />
    </div>
</template>

<script setup lang="ts">
/**
 * 底部播放栏：当前曲目 + 进度 + 控制 + 音量。
 * 状态/事件全部走 player store（引擎在 Rust 主进程）。
 */
import { computed, onMounted, ref, watch } from 'vue'
import { usePlayerStore } from '../stores/player'
import { fetchCoverUrl, COVER_SIZE } from '../api/music'
import PlayQueue from './playQueue.vue'
import { Track } from '../api/models.ts'
import { toggleTrackFavorite } from '../utils/trackMenu.ts'

import PlayIcon from '../assets/iconfont/play.svg?raw'
import PrevIcon from '../assets/iconfont/prev.svg?raw'
import NextIcon from '../assets/iconfont/next.svg?raw'
import SoundIcon from '../assets/iconfont/sound.svg?raw'
import List1Icon from '../assets/iconfont/list1.svg?raw'
import RoamIcon from '../assets/iconfont/roam.svg?raw'
import DefaultSongIcon from '../assets/iconfont/defaultSong.svg?raw'
import FavoriteIcon from '../assets/iconfont/favorite.svg?raw'
import UnFavoriteIcon from '../assets/iconfont/unfavorite.svg?raw'
import MuteIcon from '../assets/iconfont/mute.svg?raw'
import SplitIcon from '../assets/iconfont/split.svg?raw'
import LyricOverlay from './lyricOverlay.vue'
import { playModeMeta, PauseIcon } from '../utils/playerUi.ts'

const player = usePlayerStore()

/** 歌词弹窗开关（封面 hover 图标 / 词按钮打开） */
const lyricOpen = ref(false)

/** 播放列表抽屉开关 */
const queueOpen = ref(false)

const title = computed(() => player.current?.title ?? '未在播放')
const artist = computed(() => {
    if (!player.current) return ''
    return (player.current.artists ?? []).map((a) => a.name).join(' / ')
})

/* 封面：曲目自身 coverId 优先，其次专辑 */
const cover = ref<string | null>(null)

async function loadCover(): Promise<void> {
    const t = player.current
    const coverId = t?.coverId || t?.album?.coverId
    cover.value = null
    if (!coverId) return
    const url = await fetchCoverUrl(coverId, COVER_SIZE.Small)
    if (t && player.current && t.guid === player.current.guid) {
        cover.value = url
    }
}

watch(() => player.current?.guid, () => void loadCover(), { immediate: true })

/* 进度拖拽：input 更新显示，change 才真正 seek。
   拖动期间通过 store 标志屏蔽引擎的进度回写（引擎还是旧值，会把滑块拽回去） */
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

function onVolumeInput(e: Event): void {
    player.setVolume(Number((e.target as HTMLInputElement).value))
    showVolumeValue()
}

/* ==================== 音量数值显隐 ====================
 * 调整音量（滚轮 / 拖滑块 / 点静音）期间显示百分比，停止调整 1s 后淡出。
 * 用 opacity 过渡且元素固定占位，显隐不引起布局位移。 */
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

/* 静音：逻辑在 store（isMuted/toggleMute，歌词弹窗共用），这里包装一下顺带点亮音量数值 */
function onMuteToggle(): void {
    player.toggleMute()
    showVolumeValue()
}

function fmtTime(secs: number): string {
    const s = Math.max(0, Math.round(secs))
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}

function toggleFavorite(track: Track | null) {
    if (!track) return
    void toggleTrackFavorite(track)
}

let wheelAcc = 0
let resetTimer: number | undefined = undefined
const WHEEL_UNIT = 15 // 标准一格总增量，固定120
const RESET_TIME = 400 // 400ms无滚轮，清空累加
function onWheelHandle(e: WheelEvent): void {
    e.preventDefault()
    wheelAcc += e.deltaY
    clearTimeout(resetTimer)
    resetTimer = setTimeout(() => {
        wheelAcc = 0
    }, RESET_TIME)
    if (wheelAcc >= WHEEL_UNIT) {
        player.setVolume(player.volume + 0.01)
        wheelAcc = 0
        clearTimeout(resetTimer)
        showVolumeValue()
    } else if (wheelAcc <= -WHEEL_UNIT) {
        player.setVolume(player.volume - 0.01)
        wheelAcc = 0
        clearTimeout(resetTimer)
        showVolumeValue()
    }
}

onMounted(() => {
    void player.init()
})
</script>

<style scoped>
.play-tool {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 100%;
    padding: 0 20px;
}

/* ==================== 左：当前曲目 ==================== */
.np {
    display: flex;
    width: 220px;
    flex: none;
    align-items: center;
    gap: 16px;
    min-width: 0;
}

.np-cover {
    position: relative;
    display: flex;
    width: 56px;
    height: 56px;
    flex: none;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.07);
}

.np-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.np-cover-hover {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.45);
    color: #fff;
    opacity: 0;
    transition: opacity 0.15s;
    cursor: pointer;
    font-size: 24px;
}

.np-cover:hover .np-cover-hover {
    opacity: 1;
}

.np-cover-hover svg {
    width: 18px;
    height: 18px;
    display: block;
}

.np-cover-fallback {
    display: inline-flex;
    color: rgba(255, 255, 255, 0.3);
}

.np-cover-fallback :deep(svg) {
    width: 20px;
    height: 20px;
}

.np-info {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 8px;


    .np-title,
    .np-artist {
        user-select: auto;
        -webkit-user-select: auto;
    }

    .np-title {
        overflow: hidden;
        white-space: nowrap;
        text-overflow: ellipsis;
        font-size: 13px;
        font-weight: 600;
        color: rgba(255, 255, 255, 0.92);
    }

    .np-artist {
        overflow: hidden;
        white-space: nowrap;
        text-overflow: ellipsis;
        font-size: 11px;
        color: rgba(255, 255, 255, 0.5);
    }
}

/* ==================== 中：进度 ==================== */
.progress {
    display: flex;
    height: 100%;
    flex-direction: column;
    justify-content: flex-start;
    min-width: 0;
    flex: 1;
    align-items: stretch;
    gap: 2px;

    .pro-up {
        display: flex;
        height: 50px;
        align-items: center;
        justify-content: center;
        gap: 24px;

        .ctrl-btn--main {
            background: var(--ds-accent-red);
            color: #fff;

            &:hover {
                background: var(--ds-accent-red-hover);
            }

            .spin {
                width: 14px;
                height: 14px;
                border: 2px solid rgba(255, 255, 255, 0.35);
                border-top-color: #fff;
                border-radius: 999px;
                animation: bar-spin 0.8s linear infinite;
            }
        }



    }

    .pro-down {
        display: flex;
        align-items: center;

        .time {
            flex: none;
            min-width: 38px;
            font-size: 11px;
            color: rgba(255, 255, 255, 0.5);
            font-variant-numeric: tabular-nums;
            text-align: center;
            user-select: none;
            -webkit-user-select: none;
            letter-spacing: 1.5px;
        }

        .progress-bar {
            flex: 1;
            height: 6px;
            margin: 0;
            appearance: none;
            border-radius: 999px;
            /* 三段式胶囊（与歌词弹窗一致）：已播放（主题色）→ 已缓存（中灰）→ 底色（深灰）。
               两个百分比由模板 :style 以 CSS 变量 --played / --buffered 传入（0~100%） */
            background: linear-gradient(90deg,
                    var(--ds-accent-red) 0 var(--played, 0%),
                    #6b6b6b var(--played, 0%) var(--buffered, 0%),
                    rgba(255, 255, 255, 0.16) var(--buffered, 0%) 100%);
            outline: none;
            cursor: pointer;
        }

        .progress-bar::-webkit-slider-thumb {
            width: 12px;
            height: 12px;
            appearance: none;
            border-radius: 999px;
            background: #fff;
            box-shadow: 0 1px 4px rgba(0, 0, 0, 0.4);
        }
    }
}

.ctrl-btn {
    /* 固定尺寸 + 居中：收藏/播放暂停等图标互换时按钮盒不变，
       避免切歌、播放状态切换时相邻按钮被推动产生抖动 */
    display: flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    padding: 0;
    overflow: hidden;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: rgba(255, 255, 255, 0.75);
    cursor: pointer;
    transition: background-color 0.15s, color 0.15s;

    &:hover {
        background: rgba(255, 255, 255, 0.1);
        color: #fff;
    }

    &.is-fav {
        color: var(--ds-accent-red);
    }
}

/* ==================== 右：控制 ==================== */
.controls {
    display: flex;
    width: 170px;
    flex: none;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
}

.icon-slot {
    font-size: 18px;
}

/* svg 改 block：脱离行内基线排版，v-html 换图标（收藏/取消收藏等）时
   新旧节点绘制原点一致，避免 WebKit 亚像素取整差异造成的轻微抖动 */
.icon-slot svg {
    display: block;
}

@keyframes bar-spin {
    to {
        transform: rotate(360deg);
    }
}

.volume {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    width: 100%;
    gap: 6px;
}

.volume-icon {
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
    /* 两段式胶囊（与歌词弹窗一致）：已选音量（主题色）+ 底色；--value 由模板传入（0~100%） */
    background: linear-gradient(90deg,
            var(--ds-accent-red) 0 var(--value, 0%),
            rgba(255, 255, 255, 0.16) var(--value, 0%) 100%);
    outline: none;
    cursor: pointer;
}

.volume-value {
    font-size: 12px;
    width: 30px;
    user-select: none;
    -webkit-user-select: none;
    opacity: 0;
    transition: opacity 0.2s ease;
    /* 常驻合成层：WebKit bug 307471——opacity 过渡开始/结束时图层增减，会让相邻内联
       SVG（音量图标）在合成/非合成两条绘制路径间切换，亚像素取整不一致导致抖动 ≤1px */
    will-change: opacity;
}

.volume-value.is-visible {
    opacity: 1;
}

.volume-bar::-webkit-slider-thumb {
    width: 10px;
    height: 10px;
    appearance: none;
    border-radius: 999px;
    background: #fff;
}
</style>
