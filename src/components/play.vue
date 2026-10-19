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

        <!-- 中：进度条 + 时间 -->
        <div class="progress">
            <span class="time">{{ fmtTime(player.position) }}</span>
            <input class="progress-bar" type="range" min="0" :max="maxPosition" step="0.1"
                :value="Math.min(player.position, maxPosition)" :disabled="!player.current" aria-label="播放进度"
                @input="onSeekInput" @change="onSeekCommit" />
            <span class="time">{{ fmtTime(player.duration) }}</span>
        </div>

        <!-- 右：控制按钮 + 音量 -->
        <div class="controls">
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
            <span class="volume" :aria-label="`音量 ${Math.round(player.volume * 100)}%`">
                <span class="volume-icon" v-html="SoundIcon"></span>
                <input class="volume-bar" type="range" min="0" max="1" step="0.01" :value="player.volume"
                    aria-label="音量" @input="onVolumeInput" />
            </span>
            <button v-if="!player.roamMode" type="button" class="ctrl-btn" aria-label="播放列表" title="播放列表" tabindex="-1"
                data-playlist-toggle @click="queueOpen = !queueOpen">
                <span class="icon-slot" v-html="List1Icon"></span>
            </button>
            <!-- 漫游模式：图标替换为漫游标识，点击不打开播放列表 -->
            <button v-else type="button" class="ctrl-btn" aria-label="漫游播放中" title="漫游播放中" tabindex="-1">
                <span class="icon-slot" v-html="RoamIcon"></span>
            </button>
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

import PlayIcon from '../assets/iconfont/play.svg?raw'
import PrevIcon from '../assets/iconfont/prev.svg?raw'
import NextIcon from '../assets/iconfont/next.svg?raw'
import SoundIcon from '../assets/iconfont/sound.svg?raw'
import List1Icon from '../assets/iconfont/list1.svg?raw'
import RoamIcon from '../assets/iconfont/roam.svg?raw'
import DefaultSongIcon from '../assets/iconfont/defaultSong.svg?raw'

/** 暂停图标（iconfont 无 pause，内联双竖条） */
const PauseIcon = `<svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor" aria-hidden="true"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>`

const player = usePlayerStore()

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

onMounted(() => {
    void player.init()
})
</script>

<style scoped>
.play-tool {
    display: flex;
    align-items: center;
    gap: 16px;
    width: 100%;
    height: 100%;
    padding: 0 16px;
}

/* ==================== 左：当前曲目 ==================== */

.np {
    display: flex;
    width: 220px;
    flex: none;
    align-items: center;
    gap: 10px;
    min-width: 0;
}

.np-cover {
    position: relative;
    display: flex;
    width: 48px;
    height: 48px;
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
    gap: 2px;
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

/* ==================== 中：进度 ==================== */

.progress {
    display: flex;
    min-width: 0;
    flex: 1;
    align-items: center;
    gap: 10px;
}

.time {
    flex: none;
    min-width: 38px;
    font-size: 11px;
    color: rgba(255, 255, 255, 0.5);
    font-variant-numeric: tabular-nums;
    text-align: center;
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

/* ==================== 右：控制 ==================== */

.controls {
    display: flex;
    width: 220px;
    flex: none;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
}

.ctrl-btn {
    display: inline-flex;
    width: 32px;
    height: 32px;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 999px;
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
    width: 38px;
    height: 38px;
    background: var(--ds-accent-red);
    color: #fff;
}

.ctrl-btn--main:hover {
    background: var(--ds-accent-red-hover);
}

.icon-slot {
    display: inline-flex;
    width: 14px;
    height: 14px;
}

.icon-slot svg {
    display: block;
    width: 100%;
    height: 100%;
}

.spin {
    width: 14px;
    height: 14px;
    border: 2px solid rgba(255, 255, 255, 0.35);
    border-top-color: #fff;
    border-radius: 999px;
    animation: bar-spin 0.8s linear infinite;
}

@keyframes bar-spin {
    to {
        transform: rotate(360deg);
    }
}

.volume {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-left: 8px;
}

.volume-icon {
    display: inline-flex;
    width: 14px;
    height: 14px;
    color: rgba(255, 255, 255, 0.6);
}

.volume-icon :deep(svg) {
    display: block;
    width: 100%;
    height: 100%;
}

.volume-bar {
    width: 72px;
    height: 4px;
    appearance: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.16);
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
</style>
