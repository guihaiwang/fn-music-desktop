<template>
    <div class="play-tool">
        <!-- 左：封面 + 曲目信息 -->
        <div class="np">
            <span class="np-cover">
                <img v-if="cover" :src="cover" alt="" draggable="false" />
                <span v-else class="np-cover-fallback" v-html="DefaultSongIcon"></span>
            </span>
            <span class="np-info">
                <span class="np-title" :title="title">{{ title }}</span>
                <span class="np-artist" :title="artist">{{ artist }}</span>
            </span>
        </div>

        <!-- 中：进度条 + 时间 + 控制按钮 + 音量-->
        <div class="progress">
            <div class="pro-up">
                <button type="button" class="ctrl-btn" aria-label="播放模式切换" tabindex="-1" @click="togglePlayMode">
                    <span class="icon-slot" v-html="playModeIcons[playMode]"></span>
                </button>
                <button type="button" class="ctrl-btn" aria-label="收藏" tabindex="-1"
                    :class="{ 'is-fav': player.current?.isFavorite }" @click="toggleFavorite(player.current)">
                    <span class="icon-slot" v-html="player.current?.isFavorite ? FavoriteIcon : UnFavoriteIcon"></span>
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
                <button type="button" class="ctrl-btn" aria-label="歌词" tabindex="-1" @click="togglePlayMode">
                    <span class="icon-slot">词</span>
                </button>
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
                    @input="onSeekInput" @change="onSeekCommit" />
                <span class="time">{{ fmtTime(player.duration) }}</span>
            </div>
        </div>

        <!-- 右：控制按钮 + 音量 -->
        <div class="controls">
            <span class="volume" :aria-label="`音量 ${Math.round(player.volume * 100)}%`">
                <span class="volume-value">{{ Math.round(player.volume * 100) }}%</span>
                <span class="volume-icon" v-html="SoundIcon"></span>
                <input class="volume-bar" type="range" min="0" max="1" step="0.01" :value="player.volume"
                    @wheel="onWheelHandle" aria-label="音量" @input="onVolumeInput" />
            </span>
        </div>

        <!-- 播放列表抽屉（右侧滑出） -->
        <PlayQueue v-model:open="queueOpen" />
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
import LoopIcon from '../assets/iconfont/loop.svg?raw'
import SingleIcon from '../assets/iconfont/single.svg?raw'
import RandomIcon from '../assets/iconfont/random.svg?raw'
import SequenceIcon from '../assets/iconfont/sequence.svg?raw'

/** 暂停图标（iconfont 无 pause，内联双竖条） */
const PauseIcon = `<svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor" aria-hidden="true"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>`
const playMode = ref(0)
const player = usePlayerStore()
const playModeIcons = [LoopIcon, SingleIcon, RandomIcon, SequenceIcon]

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
}

function fmtTime(secs: number): string {
    const s = Math.max(0, Math.round(secs))
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}

function toggleFavorite(track: Track | null) {
    if (!track) return
    void toggleTrackFavorite(track)
}

function togglePlayMode() {
    playMode.value = (playMode.value + 1) % 4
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
        player.volume = Math.min(1, player.volume + 0.01)
        wheelAcc = 0
        clearTimeout(resetTimer)
    } else if (wheelAcc <= -WHEEL_UNIT) {
        player.volume = Math.max(0, player.volume - 0.01)
        wheelAcc = 0
        clearTimeout(resetTimer)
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
        gap: 30px;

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
            height: 4px;
            margin: 0;
            appearance: none;
            border-radius: 999px;
            background: rgba(255, 255, 255, 0.16);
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
    display: inline-flex;
    width: 36px;
    height: 36px;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 999px;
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
    display: inline-flex;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 18px;
}

.icon-slot svg {
    display: block;
    width: 100%;
    height: 100%;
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
}

.volume-bar {
    width: 100px;
    height: 4px;
    appearance: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.16);
    outline: none;
    cursor: pointer;
}

.volume-value {
    font-size: 12px;
    width: 30px;
}

.volume-bar::-webkit-slider-thumb {
    width: 10px;
    height: 10px;
    appearance: none;
    border-radius: 999px;
    background: #fff;
}
</style>
