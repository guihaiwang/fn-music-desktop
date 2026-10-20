<template>
    <div class="playlist-view">
        <div class="pl-content">
            <!-- 头部：封面（有封面图用真图，无则与收藏页同款 WebGL 渐变 + 心形）+ 标题/副标题 + 按钮组 -->
            <div class="pl-header">
                <div class="pl-cover" aria-hidden="true">
                    <img v-if="cover" :src="cover" alt="" draggable="false" />
                    <template v-else>
                        <!-- 与首页收藏卡同款 WebGL MeshGradient（原版 K favorites 变体参数） -->
                        <MeshGradient :colors="['#FF6B35', '#FF1744', '#FF9100', '#FFD740']" :speed="1.8" :scale="0.9"
                            :distortion="0.6" :swirl="0.2" />
                        <span class="pl-cover-heart">
                            <svg viewBox="0 0 72 72" fill="currentColor" aria-hidden="true">
                                <path :d="HEART_PATH" />
                            </svg>
                        </span>
                    </template>
                </div>
                <div class="pl-header-info">
                    <h1 class="pl-heading">{{ playlist?.name ?? '歌单' }}</h1>
                    <div class="pl-sub">共 {{ trackTotal ?? playlist?.trackCount ?? 0 }} 首歌曲</div>

                    <!-- 按钮组（普通：播放全部/随机/排序/更多；批量：播放/加入播放列表/添加到歌单 + 完成） -->
                    <div class="toolbar">
                        <template v-if="selectionMode">
                            <div class="toolbar-actions">
                                <button type="button" class="ds-pill ds-pill--primary" @click="playSelected">
                                    <span v-html="Play" class="pill-icon"></span>
                                    <span>播放</span>
                                </button>
                                <button type="button" class="ds-pill" @click="addSelectedToQueue">
                                    <span v-html="ListIcon" class="pill-icon"></span>
                                    <span>加入播放列表</span>
                                </button>
                                <DropdownMenu :items="multiPlaylistItems" placement="bottom-start" :min-width="180"
                                    @select="onMultiPlaylistSelect" @before-open="loadPlaylists">
                                    <button type="button" class="ds-pill">
                                        <span v-html="LibraryIcon" class="pill-icon"></span>
                                        <span>添加到歌单</span>
                                    </button>
                                </DropdownMenu>
                            </div>
                            <button type="button" class="ds-pill" @click="exitSelectionMode">
                                <span>完成</span>
                            </button>
                        </template>
                        <template v-else>
                            <div class="toolbar-actions">
                                <button type="button" class="ds-pill ds-pill--primary" @click="playAll">
                                    <span v-html="Play" class="pill-icon"></span>
                                    <span>播放全部</span>
                                </button>
                                <button type="button" class="ds-pill" @click="playShuffle">
                                    <span v-html="Shuffle" class="pill-icon"></span>
                                    <span>随机</span>
                                </button>
                                <DropdownMenu :items="sortMenuItems" placement="bottom-end" :min-width="160"
                                    @select="onHeaderMenuSelect">
                                    <span class="ds-pill ds-pill--icon" role="button" aria-label="排序" tabindex="-1">
                                        <span class="icon-slot" v-html="Sort"></span>
                                    </span>
                                </DropdownMenu>
                                <DropdownMenu :items="headerMenuItems" placement="bottom-end" :min-width="160"
                                    @select="onHeaderMenuSelect">
                                    <span class="ds-pill ds-pill--icon" role="button" aria-label="更多操作" tabindex="-1">
                                        <span class="icon-slot" v-html="More"></span>
                                    </span>
                                </DropdownMenu>
                            </div>
                        </template>
                    </div>
                </div>
            </div>

            <!-- 曲目表格（公共组件；行尾 ♥ 为曲目收藏态切换，与搜索/音乐库同语义） -->
            <TrackTable class="fill-table" :tracks="tracks" :loading="loading" :selection-mode="selectionMode"
                :selected-ids="selectedIds" :total="trackTotal" :has-more="hasMore" :loading-more="loadingMore"
                :reset-key="`${playlistId}|${sortField}|${sortOrder}`" empty-text="歌单暂无歌曲" @play="playTrack"
                @toggle-favorite="toggleFavorite" @toggle-select="toggleSelect" @toggle-select-all="toggleSelectAll"
                @load-more="loadMore" @context-menu="openTrackMenu" @menu-select="onMenuSelect" />
        </div>

        <!-- 行右键菜单（独立组件，与「更多」同菜单） -->
        <TrackContextMenu :open="ctxMenu.open" :position="{ x: ctxMenu.x, y: ctxMenu.y }" :track="ctxMenu.track"
            @close="closeTrackMenu" @action="onTrackContextAction" />
    </div>
</template>

<script setup lang="ts">
/**
 * 歌单页 —— /home/playlists/:playlistId，结构与收藏页（favoriteView）一致：
 * - 头部：歌单封面（playlist.coverId → 真图；无封面 → 收藏页同款 MeshGradient + 心形兜底）
 *   + 歌单名 + 「共 N 首歌曲」+ 按钮组（播放全部 / 随机 / 排序 / 更多）
 * - 曲目：trackApi.playlistDetailList 分页（100 条/页，触底加载）
 *   排序走服务端 sort：按添加日期 createdAt（线上字段映射 trackAddedAt，同原版 Zy 表）/ 按歌曲名 title
 * - 行尾 ♥ = 曲目收藏态切换（toggleTrackFavorite，乐观更新 + toast）
 * - 更多菜单：多选 / 清除失效曲目（playlistApi.purgeTrack，成功后重载 + 失效歌单列表缓存）
 */
import { computed, ref, watch } from 'vue'
import { playlistApi, trackApi, fetchCoverUrl, COVER_SIZE, invalidatePlaylistCache } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import DropdownMenu from '../../components/DropdownMenu.vue'
import TrackContextMenu from '../../components/trackContextMenu.vue'
import TrackTable from '../../components/trackTable.vue'
import MeshGradient from '../../components/meshGradient.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import { handleTrackMenuAction, toggleTrackFavorite } from '../../utils/trackMenu'
import { useBatchTrackActions } from '../../utils/useBatchTrackActions'
import { usePlayerStore } from '../../stores/player'
import { usePagedList } from '../../utils/paging'
import type { Playlist, Track } from '../../api/models'

import Play from '../../assets/iconfont/play.svg?raw'
import Multiple from '../../assets/iconfont/multiple.svg?raw'
import More from '../../assets/iconfont/more.svg?raw'
import Sort from '../../assets/iconfont/sort.svg?raw'
import Shuffle from '../../assets/iconfont/random.svg?raw'
/** 首页收藏卡同款实心心形 path（72 viewBox，entryCard 的 q() 图标），无封面歌单的兜底图形 */
const HEART_PATH =
    'M22.5 12.0015C13.3873 12.0015 6 19.3888 6 28.5015C6 45.0015 25.5 60.0015 36 63.4908C46.5 60.0015 66 45.0015 66 28.5015C66 19.3888 58.6126 12.0015 49.5 12.0015C43.9196 12.0015 38.9861 14.7718 36 19.0122C33.0139 14.7718 28.0804 12.0015 22.5 12.0015Z'
import ListIcon from '../../assets/iconfont/list.svg?raw'
import LibraryIcon from '../../assets/iconfont/library.svg?raw'

const props = defineProps<{ playlistId: string }>()

/** 排序菜单勾选标记（内联 svg，iconfont 无 check 图标）；未选中项用 opacity:0 的勾占位对齐 */
const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

/* ==================== 歌单信息 ==================== */

const playlist = ref<Playlist | null>(null)
const cover = ref<string | null>(null)

async function loadPlaylist() {
    const guid = props.playlistId
    if (!guid) return
    try {
        const detail = await playlistApi.detail({ guid })
        if (props.playlistId !== guid) return
        playlist.value = detail ?? null
        cover.value = detail?.coverId ? await fetchCoverUrl(detail.coverId, COVER_SIZE.Medium) : null
    } catch (e) {
        console.error('[playlist] load detail failed:', e)
        message.error(e instanceof ApiError ? e.message : '加载歌单失败')
    }
}

const player = usePlayerStore()

/* ==================== 数据（分页 + 触底加载） ==================== */

/* 排序状态（fetchPage 依赖，须在其声明前定义）；字段名沿用原版内部名，createdAt 出网映射 trackAddedAt */
const sortField = ref<'createdAt' | 'title'>('createdAt')
const sortOrder = ref<'asc' | 'desc'>('desc')

const {
    items: tracks,
    total: trackTotal,
    loading,
    loadingMore,
    hasMore,
    reload: loadTracks,
    loadMore,
} = usePagedList<Track>({
    fetchPage: (page, size) =>
        trackApi.playlistDetailList({
            playlistGUID: props.playlistId,
            page,
            size,
            sort: {
                field: sortField.value === 'createdAt' ? 'trackAddedAt' : 'title',
                order: sortOrder.value,
            },
        }),
    onError: (e) => message.error(e instanceof ApiError ? e.message : '加载歌单曲目失败'),
})

/* ==================== 头部「更多」菜单 + 排序菜单 ==================== */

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
        const field = item.key.slice(6) as 'createdAt' | 'title'
        if (field !== sortField.value) {
            sortField.value = field
            void loadTracks()
        }
        return
    }
    if (item.key.startsWith('order:')) {
        const order = item.key.slice(6) as 'asc' | 'desc'
        if (order !== sortOrder.value) {
            sortOrder.value = order
            void loadTracks()
        }
    }
}

/* 排序：按添加日期（createdAt → trackAddedAt）/ 按歌曲名 title，当前项打勾 */
const sortMenuItems = computed<DropdownItem[]>(() => [
    {
        key: 'field:createdAt',
        label: '按添加日期',
        icon: sortField.value === 'createdAt' ? CheckIcon : CheckIconGhost,
    },
    { key: 'field:title', label: '按歌曲名', icon: sortField.value === 'title' ? CheckIcon : CheckIconGhost },
    { key: 'sort-divider', label: '', divider: true },
    { key: 'order:asc', label: '升序', icon: sortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'order:desc', label: '降序', icon: sortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

/** 清除歌单内失效曲目（真调用，成功后重载列表并失效歌单列表缓存） */
async function purgeUnavailable() {
    try {
        await playlistApi.purgeTrack({ guid: props.playlistId })
        invalidatePlaylistCache()
        message.success('已清除失效曲目')
        void loadTracks()
    } catch (e) {
        message.error(e instanceof ApiError ? e.message : '操作失败，请重试')
    }
}

/**
 * 随机播放：切到随机模式，并以随机首曲播放当前已拉取（含已翻页）的全部歌单曲目。
 * 与收藏页 playShuffle 完全一致：store 的随机只在「下一曲」时乱序，故额外传入随机 start
 * 保证首曲也是随机。
 */
function playShuffle() {
    const list = tracks.value
    if (!list.length) return
    player.setPlayMode('random')
    const start = Math.floor(Math.random() * list.length)
    void player.playAll(list, start)
}

/* ==================== 行尾 ♥：曲目收藏态切换 ==================== */

function toggleFavorite(track: Track) {
    void toggleTrackFavorite(track)
}

/* ==================== 批量选择模式 ==================== */

const selectionMode = ref(false)
const selectedIds = ref(new Set<string>())

const allSelected = computed(
    () => tracks.value.length > 0 && tracks.value.every((t) => selectedIds.value.has(t.guid)),
)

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

/* ==================== 路由参数变化 ==================== */

/* 注意：immediate watch 在 setup 期间就会执行回调，必须放在 selectionMode 等所有状态声明之后（否则 TDZ） */
watch(
    () => props.playlistId,
    () => {
        playlist.value = null
        cover.value = null
        exitSelectionMode()
        void loadPlaylist()
        void loadTracks()
    },
    { immediate: true },
)

/* 多选批量：加入播放列表 + 添加到歌单（歌单子菜单 / 新建歌单）—— 与收藏页 / 最近页共用同一实现 */
const { playSelected, addSelectedToQueue, multiPlaylistItems, loadPlaylists, onMultiPlaylistSelect } = useBatchTrackActions({
    tracks,
    selectedIds,
    logTag: '[playlist]',
})

/* ==================== 更多菜单 / 右键菜单 ==================== */

/** 更多按钮的菜单动作：收藏切换走 toggleTrackFavorite，其余共享处理 */
async function onMenuSelect(item: DropdownItem, track: Track) {
    if (item.key === 'favorite') {
        void toggleTrackFavorite(track)
        return
    }
    const handled = await handleTrackMenuAction(item, track)
    if (handled) return
    if (item.key === 'play') {
        playTrack(track)
        return
    }
    console.info(`[playlist] track menu action: ${item.key}`, track)
}

/** 右键菜单（TrackContextMenu 内部处理收藏/加歌单）上抛的动作 */
function onTrackContextAction(payload: { action: string; track: Track }) {
    if (payload.action === 'play') {
        playTrack(payload.track)
        return
    }
    console.info(`[playlist] track context action: ${payload.action}`, payload.track)
}

const ctxMenu = ref({ open: false, x: 0, y: 0, track: null as Track | null })

function openTrackMenu(e: MouseEvent, track: Track) {
    ctxMenu.value = { open: true, x: e.clientX, y: e.clientY, track }
}

function closeTrackMenu() {
    ctxMenu.value = { ...ctxMenu.value, open: false }
}

/* ==================== 播放 ==================== */

/** 播放全部：只播当前已拉取的歌单曲目（不再全量分页拉取） */
function playAll() {
    if (tracks.value.length) void player.playAll(tracks.value)
}

/** 行播放：在当前列表内播放该曲目 */
function playTrack(track: Track) {
    void player.playTrack(track, tracks.value)
}
</script>

<style scoped>
.playlist-view {
    display: flex;
    width: 100%;
    height: 100%;
    flex-direction: column;
    overflow: hidden;
}

.pl-content {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    padding: 20px;
}

/* 标题：歌单名 */
.pl-heading {
    margin: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 28px;
    font-weight: 600;
    line-height: 36px;
    color: #fff;
}

/* 头部：左封面（真图优先，无封面用橙红渐变 + 白心，与收藏页一致）+ 右标题/副标题/按钮组 */
.pl-header {
    display: flex;
    align-items: center;
    gap: 24px;
}

.pl-cover {
    position: relative;
    display: flex;
    width: var(--ds-header-image-size);
    height: var(--ds-header-image-size);
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.05);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.3);
}

.pl-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

/* 心形随封面等比缩放（0.38，与收藏页一致） */
.pl-cover-heart {
    position: relative;
    z-index: 1;
    display: inline-flex;
    font-size: calc(var(--ds-header-image-size) * 0.38);
    color: rgba(255, 255, 255, 0.9);
    filter: drop-shadow(0 6px 16px rgba(0, 0, 0, 0.25));
}

.pl-cover-heart :deep(svg) {
    width: calc(var(--ds-header-image-size) * 0.38);
    height: calc(var(--ds-header-image-size) * 0.38);
}

.pl-header-info {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    padding-bottom: 4px;
}

.pl-sub {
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

/* svg 外包固定尺寸 slot 层（v-html/svg 直挂 flex 时宽度解析异常） */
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
</style>

<style>
/* 表格填充剩余高度（内部滚动 + 虚拟滚动） */
.fill-table {
    flex: 1;
    min-height: 0;
}
</style>
