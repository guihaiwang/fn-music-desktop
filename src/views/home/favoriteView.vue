<template>
    <div class="favorite-view">
            <div class="fav-content">
                <!-- 头部：渐变封面 + 标题/副标题 + 按钮组 -->
                <div class="fav-header">
                    <div class="fav-cover" aria-hidden="true">
                        <!-- 与首页收藏卡同款 WebGL MeshGradient（原版 K favorites 变体参数） -->
                        <MeshGradient :colors="['#FF6B35', '#FF1744', '#FF9100', '#FFD740']" :speed="1.8" :scale="0.9"
                            :distortion="0.6" :swirl="0.2" />
                        <span class="fav-cover-heart">
                            <svg viewBox="0 0 72 72" fill="currentColor" aria-hidden="true">
                                <path :d="FAV_HEART_PATH" />
                            </svg>
                        </span>
                    </div>
                    <div class="fav-header-info">
                        <h1 class="fav-heading">收藏</h1>
                        <div class="fav-sub">共 {{ totals.track ?? 0 }} 首歌曲</div>

                        <!-- 按钮组（普通：播放全部/随机/排序/更多；批量：播放/加入播放列表/添加到歌单 + 完成） -->
                        <div class="toolbar">
                            <template v-if="selectionMode">
                                <div class="toolbar-actions">
                                    <button type="button" class="pill pill--primary" @click="playSelected">
                                        <span v-html="Play" class="pill-icon"></span>
                                        <span>播放</span>
                                    </button>
                                    <button type="button" class="pill" @click="addSelectedToQueue">
                                        <span v-html="ListIcon" class="pill-icon"></span>
                                        <span>加入播放列表</span>
                                    </button>
                                    <button type="button" class="pill" @click="addSelectedToPlaylist">
                                        <span v-html="LibraryIcon" class="pill-icon"></span>
                                        <span>添加到歌单</span>
                                    </button>
                                </div>
                                <button type="button" class="pill" @click="exitSelectionMode">
                                    <span>完成</span>
                                </button>
                            </template>
                            <template v-else>
                                <div class="toolbar-actions">
                                    <button type="button" class="pill pill--primary" @click="playAll">
                                        <span v-html="Play" class="pill-icon"></span>
                                        <span>播放全部</span>
                                    </button>
                                    <button type="button" class="pill" @click="playShuffle">
                                        <span v-html="Shuffle" class="pill-icon"></span>
                                        <span>随机</span>
                                    </button>
                                    <DropdownMenu :items="sortMenuItems" placement="bottom-end" :min-width="160"
                                        @select="onHeaderMenuSelect">
                                        <span class="pill pill--icon" role="button" aria-label="排序" tabindex="-1">
                                            <span class="icon-slot" v-html="Sort"></span>
                                        </span>
                                    </DropdownMenu>
                                    <DropdownMenu :items="headerMenuItems" placement="bottom-end" :min-width="160"
                                        @select="onHeaderMenuSelect">
                                        <span class="pill pill--icon" role="button" aria-label="更多操作" tabindex="-1">
                                            <span class="icon-slot" v-html="More"></span>
                                        </span>
                                    </DropdownMenu>
                                </div>
                            </template>
                        </div>
                    </div>
                </div>

                <!-- 曲目表格（公共组件；收藏页语义：收藏按钮=取消收藏） -->
                <TrackTable class="fill-table" :tracks="tracks" :loading="loading" :selection-mode="selectionMode"
                    :selected-ids="selectedIds" :total="totals.track" favorite-mode="unfavorite"
                    empty-text="暂无收藏，去歌曲列表添加吧" @play="playTrack" @unfavorite="onUnfavorite"
                    @toggle-select="toggleSelect" @toggle-select-all="toggleSelectAll"
                    @context-menu="openTrackMenu" @menu-select="onMenuSelect" />
            </div>

        <!-- 行右键菜单（独立组件，与「更多」同菜单） -->
        <TrackContextMenu :open="ctxMenu.open" :position="{ x: ctxMenu.x, y: ctxMenu.y }" :track="ctxMenu.track"
            unfavorite-as-action @close="closeTrackMenu" @action="onTrackContextAction" />
    </div>
</template>

<script setup lang="ts">
/**
 * 收藏页 —— 复刻原版 /favorites（chunk C7Eq6TX1 的 ne 列表逻辑）：
 * - favoriteTrackApi.list 全量（收藏时间倒序），标题「收藏 + 数量」
 * - 表格与搜索页歌曲 tab 同形态：编号 hover 播放、行尾 ♥ 收藏（真实切换，乐观更新 +
 *   toast，行保留仅状态变化，对齐原版 setQueryData 行为）+ 右键菜单
 * - 批量模式：全选圈/行选择圈/常显收藏列/播放·加入播放列表·添加到歌单（占位）/完成
 * - 排序暂固定收藏时间倒序（表头排序为后续任务）
 */
import { computed, ref } from 'vue'
import { favoriteTrackApi } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import DropdownMenu from '../../components/DropdownMenu.vue'
import TrackContextMenu from '../../components/trackContextMenu.vue'
import TrackTable from '../../components/trackTable.vue'
import MeshGradient from '../../components/meshGradient.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import { handleTrackMenuAction } from '../../utils/trackMenu'
import type { Track } from '../../api/models'

import Play from '../../assets/iconfont/play.svg?raw'
import Multiple from '../../assets/iconfont/multiple.svg?raw'
import More from '../../assets/iconfont/more.svg?raw'
import Sort from '../../assets/iconfont/sort.svg?raw'
import Shuffle from '../../assets/iconfont/random.svg?raw'
/** 首页收藏卡同款实心心形 path（72 viewBox，entryCard 的 q() 图标） */
const FAV_HEART_PATH =
    'M22.5 12.0015C13.3873 12.0015 6 19.3888 6 28.5015C6 45.0015 25.5 60.0015 36 63.4908C46.5 60.0015 66 45.0015 66 28.5015C66 19.3888 58.6126 12.0015 49.5 12.0015C43.9196 12.0015 38.9861 14.7718 36 19.0122C33.0139 14.7718 28.0804 12.0015 22.5 12.0015Z'
import ListIcon from '../../assets/iconfont/list.svg?raw'
import LibraryIcon from '../../assets/iconfont/library.svg?raw'

/** 排序菜单勾选标记（内联 svg，iconfont 无 check 图标）；未选中项用 opacity:0 的勾占位对齐 */
const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

/* ==================== 数据 ==================== */

const tracks = ref<Track[]>([])
const totals = ref<{ track: number | null }>({ track: null })
const loading = ref(true)

/* 排序状态（loadFavorites 依赖，须在其声明前定义） */
const sortField = ref<'favoriteAt' | 'title'>('favoriteAt')
const sortOrder = ref<'asc' | 'desc'>('desc')

async function loadFavorites() {
    loading.value = true
    totals.value.track = null
    try {
        // 排序按头部菜单选择（默认按添加日期降序）；size 取大值近似全量
        const resp = await favoriteTrackApi.list({
            page: 1,
            size: 1000,
            sort: { field: sortField.value, order: sortOrder.value },
        })
        tracks.value = resp?.list ?? []
        totals.value.track = resp?.total ?? tracks.value.length
    } catch (e) {
        console.error('[favorites] load failed:', e)
        tracks.value = []
        totals.value.track = 0
        message.error(e instanceof ApiError ? e.message : '加载收藏失败')
    } finally {
        loading.value = false
    }
}

void loadFavorites()

/* ==================== 头部「更多」菜单 + 排序菜单 + 歌单子菜单数据 ==================== */

const headerMenuItems = computed<DropdownItem[]>(() => [
    { key: 'multiSelect', label: '多选', icon: Multiple },
    { key: 'purge', label: '清除失效曲目', icon: ListIcon },
])

function onHeaderMenuSelect(item: DropdownItem) {
    if (item.key === 'multiSelect') {
        enterSelectionMode()
        return
    }
    if (item.key === 'purge') {
        void purgeUnavailable()
        return
    }
    if (item.key.startsWith('field:')) {
        const field = item.key.slice(6) as 'favoriteAt' | 'title'
        if (field !== sortField.value) {
            sortField.value = field
            void loadFavorites()
        }
        return
    }
    if (item.key.startsWith('order:')) {
        const order = item.key.slice(6) as 'asc' | 'desc'
        if (order !== sortOrder.value) {
            sortOrder.value = order
            void loadFavorites()
        }
    }
}

/* 排序：字段（按添加日期 favoriteAt / 按歌曲名 title）+ 方向，当前项打勾（对齐原版截图） */
const sortMenuItems = computed<DropdownItem[]>(() => [
    {
        key: 'field:favoriteAt',
        label: '按收藏日期',
        icon: sortField.value === 'favoriteAt' ? CheckIcon : CheckIconGhost,
    },
    { key: 'field:title', label: '按歌曲名', icon: sortField.value === 'title' ? CheckIcon : CheckIconGhost },
    { key: 'sort-divider', label: '', divider: true },
    { key: 'order:asc', label: '升序', icon: sortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'order:desc', label: '降序', icon: sortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

/** 清除失效收藏曲目（真调用，成功后重载列表） */
async function purgeUnavailable() {
    try {
        await favoriteTrackApi.purgeTrack()
        message.success('已清除失效曲目')
        void loadFavorites()
    } catch (e) {
        message.error(e instanceof ApiError ? e.message : '操作失败，请重试')
    }
}

function playShuffle() {
    console.info('[favorites] shuffle play (pending player store)')
}

/* ==================== 取消收藏（收藏页语义：取消后从列表移除） ==================== */

const unfavoriting = new Set<string>()

async function onUnfavorite(track: Track) {
    if (unfavoriting.has(track.guid)) return
    unfavoriting.add(track.guid)
    try {
        await favoriteTrackApi.delete({ trackGUID: track.guid })
        tracks.value = tracks.value.filter((t) => t.guid !== track.guid)
        totals.value.track = tracks.value.length
        message.success('已取消收藏')
    } catch (e) {
        message.error(e instanceof ApiError ? e.message : '操作失败，请重试')
    } finally {
        unfavoriting.delete(track.guid)
    }
}

/* ==================== 批量选择模式 ==================== */

const selectionMode = ref(false)
const selectedIds = ref(new Set<string>())

const allSelected = computed(
    () => tracks.value.length > 0 && tracks.value.every((t) => selectedIds.value.has(t.guid)),
)

const selectedCount = computed(() => selectedIds.value.size)

function enterSelectionMode() {
    selectionMode.value = true
    selectedIds.value = new Set()
}

function exitSelectionMode() {
    selectionMode.value = false
    selectedIds.value = new Set()
}

function toggleSelect(guid: string) {
    const next = new Set(selectedIds.value)
    if (next.has(guid)) next.delete(guid)
    else next.add(guid)
    selectedIds.value = next
}

function toggleSelectAll() {
    selectedIds.value = allSelected.value ? new Set() : new Set(tracks.value.map((t) => t.guid))
}

function playSelected() {
    console.info(`[favorites] play selected: ${selectedCount.value} tracks`)
}

function addSelectedToQueue() {
    console.info(`[favorites] add selected to queue: ${selectedCount.value} tracks`)
}

function addSelectedToPlaylist() {
    console.info(`[favorites] add selected to playlist: ${selectedCount.value} tracks`)
}

/* ==================== 更多菜单 / 右键菜单 ==================== */

/** 更多按钮的菜单动作：取消收藏走「移出列表」语义，其余共享处理 */
async function onMenuSelect(item: DropdownItem, track: Track) {
    if (item.key === 'favorite') {
        void onUnfavorite(track)
        return
    }
    const handled = await handleTrackMenuAction(item, track)
    if (handled) return
    if (item.key === 'play') {
        playTrack(track)
        return
    }
    console.info(`[favorites] track menu action: ${item.key}`, track)
}

/** 右键菜单（TrackContextMenu 内部处理收藏/加歌单）上抛的动作 */
function onTrackContextAction(payload: { action: string; track: Track }) {
    if (payload.action === 'play') {
        playTrack(payload.track)
        return
    }
    if (payload.action === 'favorite') {
        // 收藏页语义：取消收藏即从列表移除
        void onUnfavorite(payload.track)
        return
    }
    console.info(`[favorites] track context action: ${payload.action}`, payload.track)
}

const ctxMenu = ref({ open: false, x: 0, y: 0, track: null as Track | null })

function openTrackMenu(e: MouseEvent, track: Track) {
    ctxMenu.value = { open: true, x: e.clientX, y: e.clientY, track }
}

function closeTrackMenu() {
    ctxMenu.value = { ...ctxMenu.value, open: false }
}

/* ==================== 交互占位（待播放器 store 接入） ==================== */

function playAll() {
    console.info(`[favorites] play all: ${tracks.value.length} tracks`)
}

function playTrack(track: Track) {
    console.info(`[favorites] play track: ${track.title} (${track.guid})`)
}

/* ==================== 格式化 ==================== */

</script>

<style scoped>
.favorite-view {
    display: flex;
    width: 100%;
    height: 100%;
    flex-direction: column;
    overflow: hidden;
}

.fav-content {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 20px;
    padding: 20px 40px 40px;
}

/* 标题：收藏 + 数量（数量品牌红） */
.fav-heading {
    margin: 0;
    font-size: 28px;
    font-weight: 600;
    line-height: 36px;
    color: #fff;
}

/* 头部：左大封面（橙红渐变 + 白心，对齐原版收藏头图）+ 右标题/副标题/按钮组 */
.fav-header {
    display: flex;
    align-items: flex-end;
    gap: 24px;
}

.fav-cover {
    position: relative;
    display: flex;
    width: 200px;
    height: 200px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.05);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.3);
}

.fav-cover-heart {
    position: relative;
    z-index: 1;
    display: inline-flex;
    font-size: 76px;
    color: rgba(255, 255, 255, 0.9);
    filter: drop-shadow(0 6px 16px rgba(0, 0, 0, 0.25));
}

.fav-cover-heart :deep(svg) {
    width: 76px;
    height: 76px;
}

.fav-header-info {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 4px;
}

.fav-sub {
    font-size: 13px;
    color: rgba(255, 255, 255, 0.6);
}

.toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    margin-top: 8px;
}

.toolbar-spacer {
    flex: 1;
}

/* 纯图标胶囊（排序/更多）；svg 外包固定尺寸 slot 层（v-html/svg 直挂 flex 在此上下文宽度解析异常） */
.pill--icon {
    width: 36px;
    padding: 0;
    justify-content: center;
}

.icon-slot {
    display: block;
    width: 13px;
    height: 13px;
    flex: none;
}

.icon-slot svg {
    display: block;
    width: 100%;
    height: 100%;
}

.toolbar-actions {
    display: flex;
    align-items: center;
    gap: 12px;
}

.pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 18px;
    border: 0;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    color: rgba(255, 255, 255, 0.92);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    transition: background-color 0.15s, transform 0.12s;
}

.pill:hover {
    background: rgba(255, 255, 255, 0.16);
}

.pill:active {
    transform: scale(0.97);
}

.pill--primary {
    background: var(--ds-accent-red);
    color: #fff;
}

.pill--primary:hover {
    background: var(--ds-accent-red-hover);
}

.pill-icon {
    display: inline-flex;
    font-size: 12px;
}

.pill-icon :deep(svg) {
    width: 12px;
    height: 12px;
}

/* ==================== 表格 ==================== */

.track-table {
    display: flex;
    flex-direction: column;
}

.track-head,
.track-row {
    display: grid;
    grid-template-columns: 48px minmax(0, 1fr) minmax(0, 1fr) 72px 88px 72px 84px;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
}

.track-head.is-select-mode,
.track-row.is-select-mode {
    grid-template-columns: 48px minmax(0, 1fr) minmax(0, 1fr) 48px 72px 88px 72px;
}

.track-head {
    height: 40px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.45);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
}

.track-head.is-select-mode .col-song {
    color: rgba(255, 255, 255, 0.6);
}

.track-row {
    height: 64px;
    border-radius: 10px;
    cursor: pointer;
    transition: background-color 0.15s;
}

.track-row:hover {
    background: rgba(255, 255, 255, 0.06);
}

.track-row--skeleton {
    cursor: default;
}

.col-index {
    position: relative;
    display: flex;
    align-items: center;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.45);
    font-variant-numeric: tabular-nums;
}

/* hover 行：编号隐去，浮现播放图标（白色，无 hover 效果） */
.index-play {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    border: 0;
    padding: 0;
    background: transparent;
    color: #fff;
    cursor: pointer;
    opacity: 0;
    transition: opacity 0.12s;
}

.index-play :deep(svg) {
    width: 14px;
    height: 14px;
}

.track-row:hover .index-num {
    visibility: hidden;
}

.track-row:hover .index-play {
    opacity: 1;
}

.col-song {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 12px;
}

.song-cover {
    display: flex;
    width: 40px;
    height: 40px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.07);
}

.song-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.song-cover-fallback {
    display: inline-flex;
    font-size: 18px;
    color: rgba(255, 255, 255, 0.35);
}

.song-cover-fallback :deep(svg) {
    width: 18px;
    height: 18px;
}

.song-meta {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 2px;
}

.song-title {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
}

.song-artists {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.5);
}

.col-album,
.col-duration,
.col-size,
.col-format {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.6);
    font-variant-numeric: tabular-nums;
}

.col-actions {
    display: flex;
    justify-content: flex-end;
}

/* ==================== 行尾操作区（收藏 + 红圈更多） ==================== */

.track-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.15s;
}

.track-row:hover .track-actions,
.track-actions:focus-within {
    opacity: 1;
    pointer-events: auto;
}

.track-action-fav,
.track-action-more {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.45);
    cursor: pointer;
    transition: color 0.15s, background-color 0.15s, transform 0.12s;
}

.track-action-fav :deep(svg),
.track-action-more :deep(svg) {
    width: 16px;
    height: 16px;
}

.track-action-fav:hover {
    color: rgba(255, 255, 255, 0.85);
}

.track-action-fav:active,
.track-action-more:active {
    transform: scale(0.92);
}

/* 已收藏：品牌红实心 */
.track-action-fav.is-fav {
    color: var(--ds-accent-red);
}

.track-action-fav.is-fav:hover {
    color: var(--ds-accent-red-bright);
}

/* 更多：白色图标（透明底，无 hover 效果） */
.track-action-more {
    width: 26px;
    height: 26px;
    color: #fff;
}

/* ==================== 批量选择模式 ==================== */

.select-circle {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    padding: 0;
    border: 1.5px solid rgba(255, 255, 255, 0.4);
    border-radius: 999px;
    background: transparent;
    color: #fff;
    cursor: pointer;
    transition: border-color 0.15s, background-color 0.15s;
}

.select-circle:hover {
    border-color: rgba(255, 255, 255, 0.75);
}

.select-circle.is-selected {
    border-color: var(--ds-accent-red);
    background: var(--ds-accent-red);
}

.select-circle :deep(svg) {
    width: 10px;
    height: 10px;
}

/* 批量模式收藏列（常显 ♥） */
.col-fav {
    display: flex;
    justify-content: center;
}

.fav-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.45);
    cursor: pointer;
    transition: color 0.15s, transform 0.12s;
}

.fav-button :deep(svg) {
    width: 16px;
    height: 16px;
}

.fav-button:hover {
    color: rgba(255, 255, 255, 0.85);
}

.fav-button:active {
    transform: scale(0.92);
}

.fav-button.is-fav {
    color: var(--ds-accent-red);
}

.fav-button.is-fav:hover {
    color: var(--ds-accent-red-bright);
}

/* ==================== 骨架屏 ==================== */

.sk {
    display: block;
    flex-shrink: 0;
    border-radius: 8px;
}

.sk-line {
    height: 12px;
}

.sk-lines {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 10px;
}

.sk-index {
    width: 24px;
    height: 14px;
}

.sk-song-cover {
    width: 40px;
    height: 40px;
    border-radius: 6px;
}

.sk-cover {
    width: 18px;
    height: 18px;
    border-radius: 6px;
}

.block-empty {
    display: flex;
    min-height: 180px;
    align-items: center;
    justify-content: center;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.04);
    font-size: 13px;
    color: rgba(255, 255, 255, 0.4);
}
</style>

<style>
/* 非 scoped：v-html 注入的 svg 不带 data-v 属性，scoped :deep 选择器在此未命中 */
.pill--icon svg {
    width: 13px;
    height: 13px;
}

/* 表格填充剩余高度（内部滚动 + 虚拟滚动） */
.fill-table {
    flex: 1;
    min-height: 0;
}
</style>
