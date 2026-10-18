<template>
    <div class="genres-view">
        <!-- 左侧：风格列表（对齐原版 /genres 左栏） -->
        <aside class="genres-sidebar">
            <div class="sidebar-head">
                <span class="sidebar-title">风格 · {{ genres.length }}</span>
                <DropdownMenu :items="listSortMenuItems" placement="bottom-end" :min-width="160"
                    @select="onListSortSelect">
                    <span class="icon-btn icon-btn--sm" role="button" aria-label="排序" tabindex="-1">
                        <span class="icon-slot" v-html="SortIcon"></span>
                    </span>
                </DropdownMenu>
            </div>
            <Scrollbar>
                <div class="sidebar-list">
                    <template v-if="loading">
                        <div v-for="i in 8" :key="`sk-${i}`" class="genre-item genre-item--skeleton" aria-hidden="true">
                            <span class="sk sk-name skeleton-shimmer"></span>
                            <span class="sk sk-sub skeleton-shimmer"></span>
                            <span class="sk sk-disc skeleton-shimmer"></span>
                        </div>
                    </template>
                    <template v-else>
                        <button v-for="(g, i) in sortedGenres" :key="g.guid" type="button" class="genre-item"
                            :class="{ 'is-active': g.guid === activeGuid }" tabindex="-1" @click="selectGenre(g)">
                            <span class="genre-info">
                                <span class="genre-name">{{ g.name }}</span>
                                <span class="genre-count">{{ g.trackCount ?? 0 }} 首歌</span>
                            </span>
                            <!-- 右侧圆形黑胶：黑胶底图 + 四色圆片轮转 -->
                            <span class="genre-disc" aria-hidden="true">
                                <img class="genre-disc-vinyl" :src="VinylImg" alt="" draggable="false" />
                                <img class="genre-disc-label" :src="discFor(i)" alt="" draggable="false" />
                            </span>
                        </button>
                    </template>
                </div>
            </Scrollbar>
        </aside>

        <!-- 右侧：选中风格详情（头部 + 歌曲表） -->
        <section class="genres-main">
            <div class="main-content">
                <div class="detail-header">
                    <div class="detail-info">
                        <h1 class="detail-title">{{ active?.name ?? '风格' }}</h1>
                        <div class="detail-sub">{{ active?.trackCount ?? 0 }} 首歌</div>
                        <div class="detail-actions">
                            <template v-if="selectionMode">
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
                                <button type="button" class="pill" @click="exitSelectionMode">
                                    <span>完成</span>
                                </button>
                            </template>
                            <template v-else>
                                <button type="button" class="pill" @click="playAll">
                                    <span v-html="Play" class="pill-icon"></span>
                                    <span>播放全部</span>
                                </button>
                                <!-- 排序（圆形图标钮 + 下拉菜单） -->
                                <DropdownMenu :items="sortMenuItems" placement="bottom-start" :min-width="160"
                                    @select="onSortSelect">
                                    <span class="icon-btn" role="button" aria-label="歌曲排序" tabindex="-1">
                                        <span class="icon-slot" v-html="SortIcon"></span>
                                    </span>
                                </DropdownMenu>
                                <!-- 多选入口（圆形图标钮） -->
                                <button type="button" class="icon-btn" aria-label="多选" tabindex="-1"
                                    @click="enterSelectionMode">
                                    <span class="icon-slot" v-html="Multiple"></span>
                                </button>
                            </template>
                        </div>
                    </div>
                    <!-- 右侧大黑胶（右缘裁切，对齐原版） -->
                    <div class="detail-vinyl" aria-hidden="true" :class="{ 'selection': selectionMode }">
                        <img class="detail-vinyl-img" :src="VinylImg" alt="" draggable="false" />
                        <img class="detail-vinyl-label" :src="discFor(activeIndex)" alt="" draggable="false" />
                    </div>
                </div>

                <TrackTable class="fill-table" :tracks="tracks" :loading="tracksLoading" :selection-mode="selectionMode"
                    :selected-ids="selectedIds" :total="trackTotal ?? active?.trackCount ?? 0" :has-more="hasMore"
                    :loading-more="loadingMore" :reset-key="`${activeGuid}|${sortField}|${sortOrder}`"
                    :show-favorite-column="true" empty-text="该风格下暂无歌曲" @play="playTrack"
                    @toggle-favorite="toggleFavorite" @toggle-select="toggleSelect" @toggle-select-all="toggleSelectAll"
                    @load-more="loadMore" @context-menu="openTrackMenu" @menu-select="onMenuSelect" />
            </div>
        </section>

        <!-- 行右键菜单 -->
        <TrackContextMenu :open="ctxMenu.open" :position="{ x: ctxMenu.x, y: ctxMenu.y }" :track="ctxMenu.track"
            @close="closeTrackMenu" @action="onTrackContextAction" />
    </div>
</template>

<script setup lang="ts">
/**
 * 风格页（对齐原版 /genres 两栏布局）：
 * - 左栏：风格列表（黑胶+四色圆片卡，选中高亮），顶部「风格 · N」+ 排序
 * - 右栏：选中风格详情——大标题/歌曲数/按钮组（播放全部·排序·更多）+ 右侧大黑胶图 + 歌曲表
 * - 数据：genreApi.list → 默认选中第一个 → genreApi.detail + genreApi.tracks
 */
import { computed, ref } from 'vue'
import { genreApi, trackApi } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import Scrollbar from '../../components/Scrollbar.vue'
import DropdownMenu from '../../components/DropdownMenu.vue'
import TrackTable from '../../components/trackTable.vue'
import TrackContextMenu from '../../components/trackContextMenu.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import type { Genre, Track } from '../../api/models'
import { handleTrackMenuAction, toggleTrackFavorite } from '../../utils/trackMenu'
import { usePagedList } from '../../utils/paging'

import Play from '../../assets/iconfont/play.svg?raw'
import SortIcon from '../../assets/iconfont/sort.svg?raw'
import ListIcon from '../../assets/iconfont/list.svg?raw'
import LibraryIcon from '../../assets/iconfont/library.svg?raw'
import Multiple from '../../assets/iconfont/multiple.svg?raw'

/** 菜单勾选标记（未选中项 opacity:0 占位对齐） */
const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

/* 原版静态素材（黑胶底图 + 四色圆片） */
import VinylImg from '../../assets/img/e3ba714b9dea4d46515e0d34d1308a90-DQVsBSpq.png'
import DiscRed from '../../assets/img/7188f0e79ea10876037c79c6f87299a9-Cgw5lzRX.png'
import DiscYellow from '../../assets/img/8fd296947e4ebe29c5de73e228014328-2Lf-pfop.png'
import DiscBlue from '../../assets/img/fe6b399e8b335321f01045478088622f-B5vQbi9w.png'
import DiscPurple from '../../assets/img/30feaf73b7affe92b1ad89163ee3c61e-B771vOZJ.png'

const DISCS = [DiscRed, DiscYellow, DiscBlue, DiscPurple]

function discFor(index: number): string {
    return DISCS[((index % DISCS.length) + DISCS.length) % DISCS.length]
}

/* ==================== 左栏：风格列表 ==================== */

const genres = ref<Genre[]>([])
const loading = ref(true)
const activeGuid = ref<string | null>(null)

/** 左栏排序：字段（风格名 / 按歌曲数）+ 方向；默认按歌曲数降序（对齐原版顺序） */
const listSortField = ref<'name' | 'count'>('count')
const listSortOrder = ref<'asc' | 'desc'>('desc')

const listSortMenuItems = computed<DropdownItem[]>(() => [
    { key: 'lfield:name', label: '风格名', icon: listSortField.value === 'name' ? CheckIcon : CheckIconGhost },
    { key: 'lfield:count', label: '按歌曲数', icon: listSortField.value === 'count' ? CheckIcon : CheckIconGhost },
    { key: 'lsort-divider', label: '', divider: true },
    { key: 'lorder:asc', label: '升序', icon: listSortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'lorder:desc', label: '降序', icon: listSortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

function onListSortSelect(item: DropdownItem) {
    if (item.key.startsWith('lfield:')) {
        listSortField.value = item.key.slice(7) as 'name' | 'count'
        return
    }
    if (item.key.startsWith('lorder:')) {
        listSortOrder.value = item.key.slice(7) as 'asc' | 'desc'
    }
}

const sortedGenres = computed(() => {
    const factor = listSortOrder.value === 'asc' ? 1 : -1
    return [...genres.value].sort((a, b) => {
        if (listSortField.value === 'count') return ((a.trackCount ?? 0) - (b.trackCount ?? 0)) * factor
        return a.name.localeCompare(b.name, 'zh') * factor
    })
})

const activeIndex = computed(() => Math.max(0, sortedGenres.value.findIndex((g) => g.guid === activeGuid.value)))

async function loadGenres() {
    loading.value = true
    try {
        const resp = await genreApi.list({ page: 1, size: 200 })
        genres.value = resp?.list ?? []
        if (genres.value.length && !activeGuid.value) {
            void selectGenre(sortedGenres.value[0])
        }
    } catch (e) {
        console.error('[genres] load failed:', e)
        genres.value = []
        message.error(e instanceof ApiError ? e.message : '加载风格失败')
    } finally {
        loading.value = false
    }
}

void loadGenres()

/* ==================== 右栏：选中风格详情 ==================== */

/* 曲目排序：原版 GenreTrack = 按添加日期 createdAt / 按歌手 artistName（服务端 sort 参数） */
const sortField = ref<'createdAt' | 'artistName'>('createdAt')
const sortOrder = ref<'asc' | 'desc'>('desc')

const active = ref<Genre | null>(null)

const {
    items: tracks,
    total: trackTotal,
    loading: tracksLoading,
    loadingMore,
    hasMore,
    reload: loadTracks,
    loadMore,
} = usePagedList<Track>({
    fetchPage: (page, size) =>
        trackApi.genreDetailList({
            genreGUID: activeGuid.value ?? '',
            page,
            size,
            sort: { field: sortField.value, order: sortOrder.value },
        }),
    onError: (e) => message.error(e instanceof ApiError ? e.message : '加载风格详情失败'),
})

/* 批量选择模式 */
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
    console.info(`[genres] play selected: ${selectedCount.value} tracks`)
}

function addSelectedToQueue() {
    console.info(`[genres] add selected to queue: ${selectedCount.value} tracks`)
}

function addSelectedToPlaylist() {
    console.info(`[genres] add selected to playlist: ${selectedCount.value} tracks`)
}

const sortMenuItems = computed<DropdownItem[]>(() => [
    {
        key: 'field:createdAt',
        label: '按添加日期',
        icon: sortField.value === 'createdAt' ? CheckIcon : CheckIconGhost,
    },
    {
        key: 'field:artistName',
        label: '按歌手',
        icon: sortField.value === 'artistName' ? CheckIcon : CheckIconGhost,
    },
    { key: 'sort-divider', label: '', divider: true },
    { key: 'order:asc', label: '升序', icon: sortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'order:desc', label: '降序', icon: sortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

/** 排序变化 → 以新 sort 参数重查第一页 */
function onSortSelect(item: DropdownItem) {
    if (item.key.startsWith('field:')) {
        const field = item.key.slice(6) as 'createdAt' | 'artistName'
        if (field === sortField.value) return
        sortField.value = field
    } else if (item.key.startsWith('order:')) {
        const order = item.key.slice(6) as 'asc' | 'desc'
        if (order === sortOrder.value) return
        sortOrder.value = order
    } else {
        return
    }
    if (activeGuid.value) void loadTracks()
}

async function selectGenre(genre: Genre) {
    if (!genre) return
    activeGuid.value = genre.guid
    void loadTracks()
    active.value = genre
    try {
        const detail = await genreApi.detail({ guid: genre.guid }).catch(() => null)
        // 快速切换时丢弃过期响应（activeGuid 已指向别的风格）
        if (activeGuid.value === genre.guid) active.value = detail ?? genre
    } catch (e) {
        console.error('[genres] load detail failed:', e)
    }
}

/* ==================== 交互 ==================== */

const ctxMenu = ref({ open: false, x: 0, y: 0, track: null as Track | null })

function openTrackMenu(e: MouseEvent, track: Track) {
    ctxMenu.value = { open: true, x: e.clientX, y: e.clientY, track }
}

function closeTrackMenu() {
    ctxMenu.value = { ...ctxMenu.value, open: false }
}

function toggleFavorite(track: Track) {
    void toggleTrackFavorite(track)
}

async function onMenuSelect(item: DropdownItem, track: Track) {
    const handled = await handleTrackMenuAction(item, track)
    if (handled) return
    if (item.key === 'play') {
        playTrack(track)
        return
    }
    console.info(`[genres] track menu action: ${item.key}`, track)
}

function onTrackContextAction(payload: { action: string; track: Track }) {
    if (payload.action === 'play') {
        playTrack(payload.track)
        return
    }
    console.info(`[genres] track context action: ${payload.action}`, payload.track)
}

function playAll() {
    console.info(`[genres] play all: ${tracks.value.length} tracks (${active.value?.name ?? ''})`)
}

function playTrack(track: Track) {
    console.info(`[genres] play track: ${track.title} (${track.guid})`)
}

</script>

<style scoped>
.genres-view {
    display: flex;
    width: 100%;
    height: 100%;
    overflow: hidden;
}

/* ==================== 左栏 ==================== */

.genres-sidebar {
    display: flex;
    width: 204px;
    flex: none;
    flex-direction: column;
    min-height: 0;
    border-right: 1px solid rgba(255, 255, 255, 0.06);
}

.sidebar-head {
    display: flex;
    height: 44px;
    flex: none;
    align-items: center;
    justify-content: space-between;
    padding: 0 12px 0 20px;
}

.sidebar-title {
    font-size: 12px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.55);
}

.sidebar-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 4px 12px 20px;
}

/* 风格卡（左栏）：180px 宽；名字+歌数，右侧黑胶超界 */
.genre-item {
    position: relative;
    display: flex;
    width: 180px;
    height: 80px;
    align-items: center;
    overflow: hidden;
    padding: 0 14px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.05);
    text-align: left;
    cursor: pointer;
    transition: background-color 0.2s, border-color 0.2s;
}

.genre-item:hover {
    background: rgba(255, 255, 255, 0.09);
}

.genre-item.is-active {
    background: rgba(255, 255, 255, 0.1);
    border-color: rgba(255, 255, 255, 0.2);
}

/* 灰色蒙版：非 active/hover 时覆盖整卡（含文字与唱片），淡出动画 */
.genre-item::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 2;
    background: rgba(16, 16, 19, 0.45);
    opacity: 1;
    pointer-events: none;
    transition: opacity 0.24s ease;
}

.genre-item.is-active::after,
.genre-item:hover::after {
    opacity: 0;
}

.genre-info {
    position: relative;
    z-index: 1;
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 4px;
}

.genre-name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 15px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
}

.genre-count {
    font-size: 12px;
    color: rgba(255, 255, 255, 0.5);
}

/* 唱片：默认只露上半圆（位于卡片下半部），active / hover 上移到中部 */
.genre-disc {
    position: absolute;
    top: calc(100% - 34px);
    right: -30px;
    display: block;
    width: 112px;
    height: 112px;
    transition: top 0.28s cubic-bezier(0.22, 0.61, 0.36, 1);
}

.genre-item.is-active .genre-disc,
.genre-item:hover .genre-disc {
    top: calc(50% - 20px);
}

.genre-disc-vinyl {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
}

.genre-disc-label {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 40%;
    height: 40%;
    border-radius: 999px;
    object-fit: cover;
    transform: translate(-50%, -50%);
}

.genre-item--skeleton {
    cursor: default;
    width: 180px;
    height: 112px;
}

.sk {
    display: block;
    border-radius: 8px;
}

.sk-name {
    width: 88px;
    height: 15px;
}

.sk-sub {
    margin-top: 10px;
    width: 56px;
    height: 11px;
}

.sk-disc {
    position: absolute;
    top: calc(100% - 34px);
    right: -22px;
    width: 112px;
    height: 112px;
    border-radius: 999px;
}

/* ==================== 右栏 ==================== */

.genres-main {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    overflow: hidden;
}

.main-content {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    padding: 20px;
}

/* 头部：左标题/歌数/按钮组，右侧黑胶（右缘裁切）。
   高度与黑胶尺寸统一走 --ds-header-image-size，右侧裁切量按尺寸等比（原 300 图裁 60 = 20%） */
.detail-header {
    position: relative;
    display: flex;
    align-items: center;
    min-height: var(--ds-header-image-size);
    overflow: hidden;
    padding-right: 40px;
}

.detail-info {
    position: relative;
    z-index: 1;
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 8px;
}

.detail-title {
    margin: 0;
    font-size: 32px;
    font-weight: 600;
    line-height: 40px;
    color: #fff;
}

.detail-sub {
    font-size: 13px;
    color: rgba(255, 255, 255, 0.6);
}

.detail-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 12px;
}

.detail-vinyl {
    position: absolute;
    top: 100%;
    right: 50%;
    width: calc(var(--ds-header-image-size) * 2.8);
    height: calc(var(--ds-header-image-size) * 2.8);
    transform: translate(50%, -40%);
    pointer-events: none;
    transition: all 0.3s;
    opacity: 0.8;

    &.selection {
        transform: translate(50%, 10%);
        opacity: 0;
    }
}

.detail-vinyl-img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
}

.detail-vinyl-label {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 40%;
    height: 40%;
    border-radius: 999px;
    object-fit: cover;
    transform: translate(-50%, -50%);
}

/* 按钮（对齐原版灰胶囊 + 圆图标钮） */
.pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 40px;
    padding: 0 20px;
    border: 0;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    color: rgba(255, 255, 255, 0.92);
    font-size: 13px;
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
}

.pill-icon :deep(svg) {
    width: 12px;
    height: 12px;
}

.icon-btn {
    display: inline-flex;
    width: 40px;
    height: 40px;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    color: rgba(255, 255, 255, 0.85);
    cursor: pointer;
    transition: background-color 0.15s;
}

.icon-btn:hover {
    background: rgba(255, 255, 255, 0.16);
}

.icon-btn--sm {
    width: 28px;
    height: 28px;
    background: transparent;
}

.icon-btn--sm:hover {
    background: rgba(255, 255, 255, 0.1);
}

.icon-slot {
    display: block;
    width: 14px;
    height: 14px;
}

.icon-slot svg {
    display: block;
    width: 100%;
    height: 100%;
}

.fill-table {
    flex: 1;
    min-height: 0;
}
</style>
