<template>
    <aside ref="rootEl" class="play-queue" :class="{ 'is-open': open }" aria-label="播放列表">
        <!-- 头部：标题 + 数量 ｜ 清空 / 关闭（padding-top 躲开 App.vue 的 40px 拖拽层） -->
        <div class="pq-head">
            <span class="pq-title">播放列表<sub v-if="player.queue.length"
                    class="pq-count">{{ player.queue.length }}</sub></span>
            <span class="pq-head-actions">
                <button type="button" class="pq-icon-btn" title="清空播放列表" aria-label="清空播放列表" tabindex="-1"
                    :disabled="!player.queue.length" @click="player.clearQueue()">
                    <span class="icon-slot" v-html="DeleteIcon"></span>
                </button>
                <span class="pq-divider"></span>
                <button type="button" class="pq-icon-btn" title="关闭" aria-label="关闭" tabindex="-1"
                    @click="emit('update:open', false)">
                    <span class="icon-slot" v-html="CloseIcon"></span>
                </button>
            </span>
        </div>

        <!-- 队列列表（虚拟滚动：只渲染可视窗口内的行 + 绝对定位行槽） -->
        <Scrollbar v-if="player.queue.length" ref="scrollbarRef" class="pq-scroll" @scroll="onScroll">
            <div class="pq-list" :style="{ height: `${totalHeight}px` }">
                <div v-for="item in windowItems" :key="`${item.track.guid}-${item.index}`" class="pq-row-slot"
                    :style="{ transform: `translateY(${item.top}px)` }">
                    <div class="pq-row" :class="{ 'is-playing': isPlaying(item.index) }" :data-index="item.index"
                        @click="onRowClick(item.index)"
                        @contextmenu.prevent="openRowMenu($event, item.track, item.index)">
                        <span class="pq-cover">
                            <img v-if="covers[item.track.guid]" :src="covers[item.track.guid]" alt="" draggable="false"
                                loading="lazy" />
                            <span v-else class="pq-cover-fallback" v-html="DefaultSongIcon"></span>
                            <!-- 播放中：封面槽位两态——默认等化条，行 hover 换成暂停图标（点击暂停/继续） -->
                            <span v-if="isPlaying(item.index)" class="pq-cover-playing">
                                <span class="pq-cover-eq"
                                    aria-hidden="true"><span></span><span></span><span></span></span>
                                <button type="button" class="pq-cover-pause" aria-label="暂停" tabindex="-1"
                                    @click.stop="player.toggle()">
                                    <span v-html="PauseIcon"></span>
                                </button>
                            </span>
                            <!-- 非播放中：hover 封面浮现播放图标 -->
                            <span v-else class="pq-cover-play" aria-hidden="true" v-html="PlayIcon"></span>
                        </span>
                        <span class="pq-info">
                            <span class="pq-name" :title="item.track.title">{{ item.track.title }}</span>
                            <span class="pq-artists" :title="fmtArtists(item.track)">{{ fmtArtists(item.track) }}</span>
                        </span>
                        <span class="pq-duration">{{ fmtDuration(item.track.duration) }}</span>
                        <button type="button" class="pq-remove" :aria-label="`从播放列表移除 ${item.track.title}`"
                            tabindex="-1" @click.stop="player.removeAt(item.index)">
                            <span class="icon-slot" v-html="DeleteIcon"></span>
                        </button>
                    </div>
                </div>
            </div>
        </Scrollbar>
        <div v-else class="pq-empty">播放列表为空</div>

        <!-- 行右键菜单（全列表单例，点击时定位） -->
        <DropdownMenu ref="rowMenuRef" class="pq-menu-singleton" :items="rowMenuItems" placement="bottom-start"
            :min-width="180" @select="onRowMenuSelect">
            <span></span>
        </DropdownMenu>
    </aside>
</template>

<script setup lang="ts">
/**
 * 播放列表抽屉（从右滑出，全局挂在底部播放栏上）：
 * - 头部：标题 + 数量 ｜ 播放模式（顺序/列表循环/单曲循环）/ 清空 / 关闭
 * - 行：封面（播放中＝等化条动画，行 hover 换成暂停图标；其它行 hover 浮现播放钮）
 *   + 歌名 + 歌手 + 时长；点击其它行切歌，点击当前正在播放行＝暂停/继续
 * - 右键菜单：播放 / 添加到收藏 / 添加到歌单（子菜单，走歌单缓存）/ 从播放列表移除
 * - **虚拟滚动**：内部滚动，仅渲染可视窗口内的行（固定行高 56px，上下各 overscan 6 行），
 *   队列上千首也保持顺滑
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { usePlayerStore } from '../stores/player'
import { fetchCoverUrl, COVER_SIZE, getCachedPlaylists, playlistList } from '../api/music'
import Scrollbar from './Scrollbar.vue'
import DropdownMenu from './DropdownMenu.vue'
import type { DropdownItem } from './DropdownMenu.vue'
import type { Track } from '../api/models'
import { toggleTrackFavorite, addTrackToPlaylist, buildPlaylistChildren, openTrackInfo } from '../utils/trackMenu'
import { openPlaylistDialog } from '../utils/playlistDialog'
import { PauseIcon } from '../utils/playerUi'

import PlayIcon from '../assets/iconfont/play.svg?raw'
import CloseIcon from '../assets/iconfont/close.svg?raw'
import DeleteIcon from '../assets/iconfont/delete.svg?raw'
import FavoriteIcon from '../assets/iconfont/favorite.svg?raw'
import UnfavoriteIcon from '../assets/iconfont/unfavorite.svg?raw'
import PageIcon from '../assets/iconfont/page.svg?raw'
import InfoIcon from '../assets/iconfont/info.svg?raw'
import DefaultSongIcon from '../assets/iconfont/defaultSong.svg?raw'

const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ 'update:open': [value: boolean] }>()

const player = usePlayerStore()

/** 是否「正在播放」该行：当前队列位置且播放器处于播放态（与曲目列表同一套判断） */
function isPlaying(index: number): boolean {
    return index === player.index && player.playing
}

/**
 * 行点击：当前正在播放行 → 暂停/继续（player.toggle()，不再从头重播）；
 * 其它行 → 切到该曲目（player.playAt）。
 */
function onRowClick(index: number): void {
    if (index === player.index) void player.toggle()
    else void player.playAt(index)
}

/* ==================== 点击抽屉外部关闭 ====================
   pointerdown 捕获阶段监听；开抽屉的那次点击通过 data-playlist-toggle 豁免
   （否则 toggle 的 pointerdown 会立刻把刚开的抽屉关掉） */
const rootEl = ref<HTMLElement | null>(null)

function onOutsidePointerDown(e: PointerEvent): void {
    const target = e.target as Element | null
    if (!target) return
    if (rootEl.value?.contains(target)) return
    if (target.closest('[data-playlist-toggle]')) return
    emit('update:open', false)
}

watch(
    () => props.open,
    (open) => {
        if (open) {
            // 等本轮事件循环结束再挂监听，跳过打开抽屉的那次点击
            setTimeout(() => document.addEventListener('pointerdown', onOutsidePointerDown, true), 0)
        } else {
            document.removeEventListener('pointerdown', onOutsidePointerDown, true)
        }
    },
)

onBeforeUnmount(() => {
    document.removeEventListener('pointerdown', onOutsidePointerDown, true)
})

/* ==================== 虚拟滚动 ====================
   固定行高 + 只渲染可视窗口内的行（绝对定位 translateY 行槽），上下各 overscan 6 行，
   队列上千首也只维护可视窗口那一小段 DOM。
   PAD 为上下留白，对齐原 .pq-list 的 8px padding。 */
const ROW_H = 56
const PAD = 8
const OVERSCAN = 6

const scrollbarRef = ref<InstanceType<typeof Scrollbar> | null>(null)
const scrollTop = ref(0)
const viewportH = ref(400)
let ro: ResizeObserver | null = null

/** 读取滚动容器可视高度（队列/窗口尺寸变化时重测） */
function refreshViewport(): void {
    const el = scrollbarRef.value?.$el as HTMLElement | undefined
    if (el) viewportH.value = el.clientHeight || 400
}

/** 观测滚动容器尺寸（Scrollbar 由 v-if 控制，队列由空变非空时才挂载，需在其出现后再观测） */
function observe_viewport(): void {
    ro?.disconnect()
    ro = null
    const el = scrollbarRef.value?.$el as HTMLElement | undefined
    if (!el) return
    refreshViewport()
    if (typeof ResizeObserver !== 'undefined') {
        ro = new ResizeObserver(refreshViewport)
        ro.observe(el)
    }
}

onMounted(() => void nextTick(observe_viewport))
watch(() => player.queue.length > 0, () => void nextTick(observe_viewport))

onBeforeUnmount(() => {
    ro?.disconnect()
    ro = null
})

function onScroll(pos: { scrollTop: number }): void {
    scrollTop.value = pos.scrollTop
}

const startIndex = computed(() => Math.max(0, Math.floor(scrollTop.value / ROW_H) - OVERSCAN))
const endIndex = computed(() =>
    Math.min(player.queue.length, Math.ceil((scrollTop.value + viewportH.value) / ROW_H) + OVERSCAN),
)

/** 可视窗口内的行：{ 曲目, 队列原始 index, translateY 偏移 } */
const windowItems = computed(() => {
    const rows: { track: Track; index: number; top: number }[] = []
    for (let i = startIndex.value; i < endIndex.value; i++) {
        const track = player.queue[i]
        if (track) rows.push({ track, index: i, top: PAD + i * ROW_H })
    }
    return rows
})

/** 虚拟内容总高：全部行高 + 上下留白 */
const totalHeight = computed(() => player.queue.length * ROW_H + PAD * 2)

/* ==================== 展开时定位当前播放行 ==================== */

/**
 * 把当前播放行滚动到可视区（居中）：
 * scrollTop = clamp(index*ROW_H + PAD - (viewportH - ROW_H)/2, 0, 总高 - 可视高)。
 * 改完内部 scrollTop 变量后再走 Scrollbar 暴露的 setScrollTop 改原生 wrap.scrollTop，
 * 其 scroll 事件会同步自绘滑块（避免只改内部变量导致滑块与内容不同步）。
 */
function scrollCurrentIntoView(): void {
    const idx = player.index
    if (idx < 0 || !player.queue.length) return
    const maxScroll = Math.max(0, totalHeight.value - viewportH.value)
    const target = idx * ROW_H + PAD - (viewportH.value - ROW_H) / 2
    const top = Math.max(0, Math.min(target, maxScroll))
    scrollTop.value = top
    scrollbarRef.value?.setScrollTop(top)
}

/* 抽屉展开后容器尺寸才可靠（队列行由 v-if 控制），nextTick 等 DOM 落位再定位 */
watch(
    () => props.open,
    (open) => {
        if (!open) return
        void nextTick(() => {
            refreshViewport()
            scrollCurrentIntoView()
        })
    },
)

/* ==================== 封面加载 ==================== */

const covers = ref<Record<string, string>>({})

function loadCovers(): void {
    for (const t of player.queue) {
        if (covers.value[t.guid]) continue
        const coverId = t.coverId || t.album?.coverId
        if (!coverId) continue
        void fetchCoverUrl(coverId, COVER_SIZE.Small).then((url) => {
            if (url) covers.value[t.guid] = url
        })
    }
}

watch(() => player.queue.map((t) => t.guid).join(','), loadCovers, { immediate: true })

/* ==================== 右键菜单（单例） ==================== */

const rowMenuRef = ref<InstanceType<typeof DropdownMenu> | null>(null)
const menuTrack = ref<Track | null>(null)
const menuIndex = ref(-1)

const rowMenuItems = computed<DropdownItem[]>(() => {
    const t = menuTrack.value
    if (!t) return []
    return [
        { key: 'play', label: '播放', icon: PlayIcon },
        {
            key: 'favorite',
            label: t.isFavorite ? '取消收藏' : '添加到收藏',
            icon: t.isFavorite ? UnfavoriteIcon : FavoriteIcon,
        },
        {
            key: 'addToPlaylist',
            label: '添加到歌单',
            icon: PageIcon,
            // 「添加到歌单」子菜单：歌单列表读全局单一数据源（新建/删除后自动更新）
            children: buildPlaylistChildren(playlistList.value),
        },
        { key: 'info', label: '歌曲信息', icon: InfoIcon, divider: true },
        { key: 'remove', label: '从播放列表移除', icon: DeleteIcon },
    ]
})

function openRowMenu(e: MouseEvent, track: Track, index: number): void {
    // 注意：await 之后 e.currentTarget 会被清空，先记录坐标
    const x = e.clientX
    const y = e.clientY
    menuTrack.value = track
    menuIndex.value = index
    // 命中缓存时歌单列表已就绪（响应式），未命中则异步补齐
    void getCachedPlaylists().catch(() => { /* 失败不阻塞菜单弹出 */ })
    void nextTick(() => rowMenuRef.value?.openAt(x, y, 'right'))
}

async function onRowMenuSelect(item: DropdownItem): Promise<void> {
    const t = menuTrack.value
    const idx = menuIndex.value
    if (!t || idx < 0) return
    if (item.key === 'play') {
        void player.playAt(idx)
        return
    }
    if (item.key === 'favorite') {
        void toggleTrackFavorite(t)
        return
    }
    if (item.key.startsWith('pl:')) {
        void addTrackToPlaylist(item.key.slice(3), item.label ?? '', t)
        return
    }
    if (item.key === 'createPlaylist') {
        // 与侧边栏「+」共用同一套新建歌单弹窗入口（新建后歌单数据源自动刷新）
        openPlaylistDialog()
        return
    }
    if (item.key === 'info') {
        // 打开全局「歌曲信息」弹窗（HomeView 常驻单例）
        openTrackInfo(t)
        return
    }
    if (item.key === 'remove') {
        void player.removeAt(idx)
        return
    }
    console.info('[play-queue] menu action:', item.key, t)
}

/* ==================== 格式化 ==================== */

function fmtArtists(t: Track): string {
    return (t.artists ?? []).map((a) => a.name).join(' / ')
}

function fmtDuration(ms: number): string {
    const s = Math.max(0, Math.round(ms / 1000))
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}
</script>

<style scoped>
.play-queue {
    position: fixed;
    top: 55px;
    right: 0;
    bottom: 85px;
    z-index: 60;
    display: flex;
    width: 360px;
    flex-direction: column;
    background: #131316;
    border-left: 1px solid rgba(255, 255, 255, 0.08);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: var(--radius) 0 0 var(--radius);
    box-shadow: -12px 0 32px rgba(255, 255, 255, 0.02);
    transform: translateX(100%);
    /* 收起动画：visibility 延迟到滑出完成后再隐藏（否则瞬间消失看不到动画） */
    transition: transform 0.25s ease, visibility 0s linear 0.25s;
    pointer-events: none;
    visibility: hidden;
}

/* WKWebView（macOS）的 user-select 需要 -webkit- 前缀；不依赖原生 CSS 嵌套，直接平铺 */
.play-queue,
.play-queue * {
    user-select: none;
    -webkit-user-select: none;
}

.play-queue.is-open {
    transform: translateX(0);
    pointer-events: auto;
    visibility: visible;
    transition: transform 0.25s ease, visibility 0s;
}

/* ==================== 头部 ==================== */

.pq-head {
    display: flex;
    height: 64px;
    flex: none;
    align-items: center;
    justify-content: space-between;
    padding: 0 16px 0 20px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
}

.pq-title {
    font-size: 16px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
    user-select: none;
    -webkit-user-select: none;
}

.pq-count {
    margin-left: 6px;
    font-size: 11px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.45);
    user-select: none;
    -webkit-user-select: none;
}

.pq-head-actions {
    display: flex;
    align-items: center;
    gap: 4px;
}

.pq-icon-btn {
    display: inline-flex;
    width: 32px;
    height: 32px;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.65);
    cursor: pointer;
    transition: background-color 0.15s, color 0.15s;
}

.pq-icon-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.1);
    color: #fff;
}

.pq-icon-btn:disabled {
    opacity: 0.35;
    cursor: default;
}

.pq-divider {
    width: 1px;
    height: 16px;
    margin: 0 6px;
    background: rgba(255, 255, 255, 0.12);
}

.icon-slot {
    display: inline-flex;
    width: 16px;
    height: 16px;
}

.icon-slot svg {
    display: block;
    width: 100%;
    height: 100%;
}

/* ==================== 列表 ==================== */

.pq-scroll {
    flex: 1;
    min-height: 0;
}

/* 虚拟内容层：高度由内联样式给出（全部行高 + 上下留白），行槽绝对定位 */
.pq-list {
    position: relative;
}

/* 虚拟行槽：绝对定位 + translateY；左右各内缩 8px（对齐原列表的 8px padding） */
.pq-row-slot {
    position: absolute;
    top: 0;
    left: 8px;
    right: 8px;
    height: 56px;
}

.pq-row {
    display: flex;
    height: 56px;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
    border-radius: 10px;
    cursor: pointer;
    transition: background-color 0.15s;
}

.pq-row:hover {
    background: rgba(255, 255, 255, 0.06);
}

/* 播放中：保持高亮（等价 hover 之上的高亮底），暂停后恢复默认行样式 */
.pq-row.is-playing {
    background: rgba(255, 255, 255, 0.1);
}

.pq-cover {
    position: relative;
    display: flex;
    width: 40px;
    height: 40px;
    flex: none;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.07);
}

.pq-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.pq-cover-fallback {
    display: inline-flex;
    color: rgba(255, 255, 255, 0.3);
}

.pq-cover-fallback :deep(svg) {
    width: 16px;
    height: 16px;
}

/* 非播放中 / hover：封面浮现播放钮 */
.pq-cover-play {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.4);
    color: #fff;
    opacity: 0;
    transition: opacity 0.15s;
}

.pq-cover-play :deep(svg) {
    width: 14px;
    height: 14px;
}

.pq-row:hover .pq-cover-play {
    opacity: 1;
}

/* ==================== 播放中：封面槽位两态（等化条 ↔ hover 暂停图标） ==================== */
.pq-cover-playing {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.4);
    color: #fff;
    pointer-events: none;
}

.pq-cover-eq {
    display: flex;
    align-items: center;
    gap: 3px;
}

.pq-cover-eq>span {
    width: 3px;
    height: 14px;
    border-radius: 2px;
    background: var(--ds-accent-red);
    animation: pq-cover-eq 0.9s ease-in-out infinite;
}

.pq-cover-eq>span:nth-child(2) {
    animation-delay: 0.15s;
}

.pq-cover-eq>span:nth-child(3) {
    animation-delay: 0.3s;
}

@keyframes pq-cover-eq {

    0%,
    100% {
        transform: scaleY(0.35);
    }

    50% {
        transform: scaleY(1);
    }
}

/* 同槽位第二态：暂停按钮（覆盖等化条，仅行 hover 时显现） */
.pq-cover-pause {
    position: absolute;
    inset: 0;
    display: none;
    align-items: center;
    justify-content: center;
    border: 0;
    padding: 0;
    border-radius: inherit;
    background: rgba(0, 0, 0, 0.4);
    color: #fff;
    cursor: pointer;
    pointer-events: auto;
}

.pq-cover-pause :deep(svg) {
    width: 14px;
    height: 14px;
}

/* 行 hover：等化条让位，同槽位换成暂停图标 */
.pq-row:hover .pq-cover-eq {
    display: none;
}

.pq-row:hover .pq-cover-pause {
    display: inline-flex;
}

.pq-info {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 3px;
}

.pq-name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 13px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
}

.pq-row.is-playing .pq-name {
    color: var(--ds-accent-red);
}

.pq-artists {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 11px;
    color: rgba(255, 255, 255, 0.45);
}

.pq-duration {
    flex: none;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.45);
    font-variant-numeric: tabular-nums;
}

/* hover：时长让位给删除按钮 */
.pq-remove {
    display: none;
    flex: none;
    width: 26px;
    height: 26px;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.55);
    cursor: pointer;
    transition: background-color 0.15s, color 0.15s;
}

.pq-remove:hover {
    background: rgba(255, 255, 255, 0.1);
    color: var(--ds-danger);
}

.pq-row:hover .pq-duration {
    display: none;
}

.pq-row:hover .pq-remove {
    display: inline-flex;
}

.pq-empty {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.4);
}

/* 单例右键菜单锚点：绝对定位 0 尺寸，不占布局 */
.pq-menu-singleton {
    position: absolute;
    width: 0;
    height: 0;
    overflow: hidden;
}
</style>
