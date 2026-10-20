<template>
    <div class="artist-detail">
        <!-- 头部：大圆头像 + 名字/统计/按钮组（播放全部·排序·多选） -->
        <div class="detail-header">
            <span class="artist-avatar artist-avatar--lg">
                <img v-if="cover" :src="cover" alt="" draggable="false" />
                <span v-else class="avatar-fallback" v-html="ArtistsIcon"></span>
            </span>
            <div class="detail-info">
                <h1 class="detail-title">{{ info?.name ?? '歌手' }}</h1>
                <div class="detail-sub">{{ fmtMeta(info) }}</div>
                <div class="detail-actions">
                    <template v-if="selectionMode">
                        <button type="button" class="ds-pill ds-pill--lg ds-pill--primary" @click="playSelected">
                            <span v-html="Play" class="pill-icon"></span>
                            <span>播放</span>
                        </button>
                        <button type="button" class="ds-pill ds-pill--lg" @click="addSelectedToQueue">
                            <span v-html="ListIcon" class="pill-icon"></span>
                            <span>加入播放列表</span>
                        </button>
                        <!-- 添加到歌单：歌单子菜单（含新建歌单），与右键/更多菜单同一数据源 -->
                        <DropdownMenu :items="multiPlaylistItems" placement="bottom-start" :min-width="180"
                            @select="onMultiPlaylistSelect" @before-open="loadPlaylists">
                            <button type="button" class="ds-pill ds-pill--lg">
                                <span v-html="LibraryIcon" class="pill-icon"></span>
                                <span>添加到歌单</span>
                            </button>
                        </DropdownMenu>
                        <button type="button" class="ds-pill ds-pill--lg" @click="exitSelectionMode">
                            <span>完成</span>
                        </button>
                    </template>
                    <template v-else>
                        <!-- 播放全部 / 多选仅在「歌曲」Tab 显示（专辑 Tab 由卡片播放钮直接顺序播放） -->
                        <button v-if="activeTab === 'track'" type="button" class="ds-pill ds-pill--lg ds-pill--primary"
                            @click="playAll">
                            <span v-html="Play" class="pill-icon"></span>
                            <span>播放全部</span>
                        </button>
                        <!-- 排序（圆形图标钮 + 下拉菜单）：菜单项随 Tab 切换（歌曲 / 专辑 两套字段） -->
                        <DropdownMenu :items="sortMenuItems" placement="bottom-start" :min-width="160"
                            @select="onSortSelect">
                            <span class="icon-btn" role="button" aria-label="排序" tabindex="-1">
                                <span class="icon-slot" v-html="SortIcon"></span>
                            </span>
                        </DropdownMenu>
                        <!-- 多选入口（圆形图标钮），仅歌曲 Tab -->
                        <button v-if="activeTab === 'track'" type="button" class="icon-btn" aria-label="多选" tabindex="-1"
                            @click="enterSelectionMode">
                            <span class="icon-slot" v-html="Multiple"></span>
                        </button>
                    </template>
                </div>
            </div>
        </div>

        <!-- Tab：歌曲 / 专辑 -->
        <div class="detail-tabs" role="tablist">
            <button type="button" class="tab" :class="{ 'is-active': activeTab === 'track' }"
                @click="activeTab = 'track'">
                歌曲 <span class="tab-count">{{ trackTotal ?? info?.trackCount ?? tracks.length }}</span>
            </button>
            <button type="button" class="tab" :class="{ 'is-active': activeTab === 'album' }"
                @click="activeTab = 'album'">
                专辑 <span class="tab-count">{{ albumTotal ?? info?.albumCount ?? albums.length }}</span>
            </button>
        </div>

        <TrackTable v-if="activeTab === 'track'" class="fill-table" :tracks="tracks" :loading="tracksLoading"
            :selection-mode="selectionMode" :selected-ids="selectedIds"
            :total="trackTotal ?? info?.trackCount ?? tracks.length" :has-more="hasMore" :loading-more="loadingMore"
            :reset-key="`${artistId}|${sortOrder}`" empty-text="该歌手暂无歌曲"
            @play="playTrack" @toggle-favorite="toggleFavorite" @toggle-select="toggleSelect"
            @toggle-select-all="toggleSelectAll" @load-more="loadMore" @context-menu="openTrackMenu"
            @menu-select="onMenuSelect" />

        <!-- 专辑网格：封装滚动条 + 触底加载 -->
        <Scrollbar v-else ref="albumsScrollRef" class="albums-scroll" @scroll="onAlbumsScroll">
            <div class="albums-grid">
                <template v-if="albumsLoading">
                    <div v-for="i in 8" :key="`ska-${i}`" class="album-card album-card--skeleton" aria-hidden="true">
                        <span class="sk sk-square skeleton-shimmer"></span>
                        <span class="sk sk-line skeleton-shimmer" style="width: 72%"></span>
                        <span class="sk sk-line skeleton-shimmer" style="width: 46%"></span>
                    </div>
                </template>
                <template v-else>
                    <AlbumCard v-for="al in albums" :key="al.guid" :album="al" @open="openAlbum" @play="playAlbum" />
                    <div v-if="albums.length === 0" class="block-empty">暂无专辑</div>
                </template>
            </div>
        </Scrollbar>

        <!-- 行右键菜单 -->
        <TrackContextMenu :open="ctxMenu.open" :position="{ x: ctxMenu.x, y: ctxMenu.y }" :track="ctxMenu.track"
            @close="closeTrackMenu" @action="onTrackContextAction" />
    </div>
</template>

<script setup lang="ts">
/**
 * 歌手详情（公共组件，两处复用）：
 * - 歌手页右侧栏（artistsView）
 * - 歌手详情页 /home/artists/:artistId（artistDetailView）
 *
 * 内容：大圆头像 + 名字/统计 + 按钮组（播放全部·排序·多选）+ Tab（歌曲 / 专辑）
 *      + 歌曲表（公共 trackTable）/ 专辑网格（公共 AlbumCard + Scrollbar）
 *
 * 数据：artistApi.detail + trackApi.artistDetailList + albumApi.artistDetailList（分页 + 触底加载）
 * props:
 * - artistId：歌手 guid（必填，变化时重新加载并把多选状态归零）
 * - artist：列表里已有的歌手对象，作为首屏种子（避免标题先闪「歌手」再变名字）
 */
import { computed, nextTick, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { albumApi, artistApi, trackApi, fetchCoverUrl, COVER_SIZE } from '../api/music'
import { ApiError } from '../api/http'
import { message } from '../components/message/message'
import Scrollbar from './Scrollbar.vue'
import DropdownMenu from './DropdownMenu.vue'
import TrackTable from './trackTable.vue'
import AlbumCard from './albumCard.vue'
import TrackContextMenu from './trackContextMenu.vue'
import type { DropdownItem } from './DropdownMenu.vue'
import type { Album, Artist, Track } from '../api/models'
import { handleTrackMenuAction, toggleTrackFavorite } from '../utils/trackMenu'
import { useBatchTrackActions } from '../utils/useBatchTrackActions'
import { playFirstPageAlbum } from '../utils/playAll'
import { usePlayerStore } from '../stores/player'
import { isNearBottom, scrollWrapOf, usePagedList } from '../utils/paging'

import Play from '../assets/iconfont/play.svg?raw'
import SortIcon from '../assets/iconfont/sort.svg?raw'
import ArtistsIcon from '../assets/iconfont/artists.svg?raw'
import ListIcon from '../assets/iconfont/list.svg?raw'
import LibraryIcon from '../assets/iconfont/library.svg?raw'
import Multiple from '../assets/iconfont/multiple.svg?raw'

const props = withDefaults(
    defineProps<{
        artistId: string
        artist?: Artist | null
    }>(),
    { artist: null },
)

const router = useRouter()
const player = usePlayerStore()

/* ==================== 歌手信息 ==================== */

const info = ref<Artist | null>(props.artist ?? null)
const cover = ref<string | null>(null)
const activeTab = ref<'track' | 'album'>('track')

/** 歌曲排序方向（原版 ArtistTrack 只有「按添加日期 createdAt」一个字段，仅方向可选） */
const sortOrder = ref<'asc' | 'desc'>('desc')

/** 专辑 Tab 排序：字段（对齐 /album/artist-detail/list 的 sort）+ 方向；默认按发行年份降序 */
type AlbumSortField = 'newTrackAddedAt' | 'releaseYear' | 'name' | 'trackCount'
const albumSortField = ref<AlbumSortField>('releaseYear')
const albumSortOrder = ref<'asc' | 'desc'>('desc')

function fmtMeta(a: Artist | null | undefined): string {
    if (!a) return ''
    const parts: string[] = []
    if (a.trackCount != null) parts.push(`${a.trackCount} 首歌`)
    if (a.albumCount != null) parts.push(`${a.albumCount} 张专辑`)
    return parts.join(' · ') || '暂无统计'
}

async function loadDetail(id: string) {
    if (!id) return
    const detail = await artistApi.detail({ guid: id }).catch(() => null)
    if (props.artistId !== id) return // 已切到别的歌手
    if (detail) info.value = detail
    const coverId = info.value?.coverId
    cover.value = coverId ? await fetchCoverUrl(coverId, COVER_SIZE.Large) : null
}

/* ==================== 歌曲 Tab（分页 + 触底加载） ==================== */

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
        trackApi.artistDetailList({
            artistGUID: props.artistId,
            page,
            size,
            sort: { field: 'createdAt', order: sortOrder.value },
        }),
    onError: (e) => message.error(e instanceof ApiError ? e.message : '加载歌手详情失败'),
})

/* ==================== 专辑 Tab（分页 + 触底加载，按需懒加载） ==================== */

/** 已请求过专辑数据的歌手 guid：专辑 tab 未打开前不发 artist-detail/list */
const albumsArtistId = ref<string | null>(null)

const {
    items: albums,
    total: albumTotal,
    loading: albumsLoading,
    loadingMore: albumsLoadingMore,
    hasMore: albumsHasMore,
    reload: loadAlbums,
    loadMore: loadMoreAlbums,
} = usePagedList<Album>({
    fetchPage: (page, size) =>
        albumApi.artistDetailList({
            artistGUID: props.artistId,
            page,
            size,
            sort: { field: albumSortField.value, order: albumSortOrder.value },
        }),
    onError: (e) => {
        // 加载失败：清除标记，待再次进入专辑 tab 时重试
        albumsArtistId.value = null
        message.error(e instanceof ApiError ? e.message : '加载歌手专辑失败')
    },
})

/** 按需加载当前歌手的专辑：专辑 tab 首次打开、或在专辑 tab 下切换歌手时触发 */
async function ensureAlbums() {
    const id = props.artistId
    if (!id || albumsArtistId.value === id) return
    albumsArtistId.value = id
    await loadAlbums()
}

/** 专辑排序切换：以新排序重查第一页并回到网格顶部（同时标记该歌手已加载） */
function reloadAlbums() {
    const id = props.artistId
    if (!id) return
    albumsArtistId.value = id
    void nextTick(() => albumsScrollRef.value?.setScrollTop(0))
    void loadAlbums()
}

/* 专辑 tab 激活 / 歌手切换时按需拉取（未打开专辑 tab 则不请求，避免多余调用） */
watch(
    [() => props.artistId, activeTab],
    () => {
        if (activeTab.value === 'album') void ensureAlbums()
    },
    { immediate: true },
)

const albumsScrollRef = ref<InstanceType<typeof Scrollbar> | null>(null)

/** 专辑网格触底（距底部 200px 内）加载下一页 */
function onAlbumsScroll() {
    if (!albumsHasMore.value || albumsLoading.value || albumsLoadingMore.value) return
    if (isNearBottom(scrollWrapOf(albumsScrollRef.value?.$el as HTMLElement | undefined))) {
        void loadMoreAlbums()
    }
}

/* 切到专辑 Tab / 追加数据后补一次检测（不足一屏时自动续拉） */
watch([activeTab, () => albums.value.length, albumsHasMore], () => void nextTick(onAlbumsScroll), {
    flush: 'post',
})

/* ==================== 批量选择 ==================== */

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

/* 多选批量：播放 + 加入播放列表 + 添加到歌单（歌单子菜单 / 新建歌单）—— 与收藏页/最近页共用同一实现 */
const { playSelected, addSelectedToQueue, multiPlaylistItems, loadPlaylists, onMultiPlaylistSelect } = useBatchTrackActions({
    tracks,
    selectedIds,
    logTag: '[artist-detail]',
})

/* 切到专辑 Tab 时退出多选（专辑 Tab 无多选入口，避免残留批量按钮） */
watch(activeTab, (tab) => {
    if (tab === 'album') exitSelectionMode()
})

/* ==================== 排序 ==================== */

const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

/** 排序菜单项：随 Tab 切换——歌曲 Tab = 按添加日期 + 方向；专辑 Tab = 更新日期/发行年份/标题/歌曲数 + 方向 */
const sortMenuItems = computed<DropdownItem[]>(() => {
    if (activeTab.value === 'album') {
        const albumFields: { key: string; label: string; field: AlbumSortField }[] = [
            { key: 'field:newTrackAddedAt', label: '按更新日期', field: 'newTrackAddedAt' },
            { key: 'field:releaseYear', label: '按发行年份', field: 'releaseYear' },
            { key: 'field:name', label: '按标题', field: 'name' },
            { key: 'field:trackCount', label: '按歌曲数', field: 'trackCount' },
        ]
        return [
            ...albumFields.map((f) => ({
                key: f.key,
                label: f.label,
                icon: albumSortField.value === f.field ? CheckIcon : CheckIconGhost,
            })),
            { key: 'sort-divider', label: '', divider: true },
            { key: 'order:asc', label: '升序', icon: albumSortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
            { key: 'order:desc', label: '降序', icon: albumSortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
        ]
    }
    return [
        { key: 'field:createdAt', label: '按添加日期', icon: CheckIcon },
        { key: 'sort-divider', label: '', divider: true },
        { key: 'order:asc', label: '升序', icon: sortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
        { key: 'order:desc', label: '降序', icon: sortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
    ]
})

/** 排序变化 → 以新 sort 参数重查第一页（歌曲 Tab 查歌曲、专辑 Tab 查专辑） */
function onSortSelect(item: DropdownItem) {
    if (activeTab.value === 'album') {
        if (item.key.startsWith('field:')) {
            const field = item.key.slice(6) as AlbumSortField
            if (field === albumSortField.value) return
            albumSortField.value = field
        } else if (item.key.startsWith('order:')) {
            const order = item.key.slice(6) as 'asc' | 'desc'
            if (order === albumSortOrder.value) return
            albumSortOrder.value = order
        } else {
            return
        }
        if (props.artistId) reloadAlbums()
        return
    }
    if (!item.key.startsWith('order:')) return
    const order = item.key.slice(6) as 'asc' | 'desc'
    if (order === sortOrder.value) return
    sortOrder.value = order
    if (props.artistId) void loadTracks()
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
    console.info(`[artist-detail] track menu action: ${item.key}`, track)
}

function onTrackContextAction(payload: { action: string; track: Track }) {
    if (payload.action === 'play') {
        playTrack(payload.track)
        return
    }
    console.info(`[artist-detail] track context action: ${payload.action}`, payload.track)
}

function playAll() {
    if (tracks.value.length) void player.playAll(tracks.value)
}

function playTrack(track: Track) {
    void player.playTrack(track, tracks.value)
}

function openAlbum(al: Album) {
    void router.push({ name: 'home-albums-detail', params: { albumId: al.guid } })
}

/**
 * 专辑卡播放钮：先把播放模式显式切到顺序（不继承用户上次的随机/单曲模式），
 * 再取该专辑「第一页」曲目整表入队顺序播放（与专辑页卡片快捷播放同一规则，见 utils/playAll）。
 */
function playAlbum(al: Album) {
    player.setPlayMode('order')
    void playFirstPageAlbum(al.guid)
}

/* ==================== 数据源切换 ==================== */

/** 列表传入的种子对象（仅在 guid 匹配时采用） */
watch(
    () => props.artist,
    (v) => {
        if (v && v.guid === props.artistId) info.value = v
    },
)

watch(
    () => props.artistId,
    (id) => {
        info.value = props.artist && props.artist.guid === id ? props.artist : null
        cover.value = null
        // 多选的是「上一个歌手的曲目」，切歌手必须清空
        exitSelectionMode()
        if (!id) return
        void loadTracks()
        // 专辑数据按需懒加载（见 ensureAlbums）：专辑 tab 未打开时不请求 artist-detail/list
        void loadDetail(id)
    },
    { immediate: true },
)
</script>

<style scoped>
.artist-detail {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 8px;
    padding: 20px;
}

/* 头部：大圆头像 + 名字/统计/按钮组 */
.detail-header {
    display: flex;
    align-items: center;
    gap: 32px;
    min-height: 100px;
}

.artist-avatar {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.07);
}

.artist-avatar--lg {
    width: var(--ds-header-image-size);
    height: var(--ds-header-image-size);
}

.artist-avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.avatar-fallback {
    display: inline-flex;
    font-size: 20px;
    color: rgba(255, 255, 255, 0.3);
}

.avatar-fallback :deep(svg) {
    width: 20px;
    height: 20px;
}

.artist-avatar--lg .avatar-fallback {
    font-size: 56px;
}

.artist-avatar--lg .avatar-fallback :deep(svg) {
    width: 56px;
    height: 56px;
}

.detail-info {
    display: flex;
    min-width: 0;
    flex-direction: column;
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

/* Tab：歌曲 / 专辑 */
.detail-tabs {
    display: flex;
    align-items: center;
    gap: 28px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
}

.tab {
    position: relative;
    display: inline-flex;
    align-items: baseline;
    gap: 6px;
    padding: 0 2px 12px;
    border: 0;
    background: transparent;
    font-size: 15px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.5);
    cursor: pointer;
    transition: color 0.15s;
}

.tab:hover {
    color: rgba(255, 255, 255, 0.75);
}

.tab.is-active {
    color: #fff;
}

.tab.is-active::after {
    content: '';
    position: absolute;
    bottom: -1px;
    left: 0;
    right: 0;
    height: 2px;
    border-radius: 2px;
    background: var(--ds-accent-red);
}

.tab-count {
    font-size: 12px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.4);
}

/* 圆形图标钮（排序 / 多选） */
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

/* ==================== 专辑网格（复刻搜索页专辑卡样式） ==================== */

/* 专辑网格滚动区：由封装的 Scrollbar 承担滚动（歌曲 tab 由表格内部滚动） */
.albums-scroll {
    flex: 1;
    min-height: 0;
}

/* 滑块预留：不压住最右一列卡片 */
.albums-scroll :deep(.fnm-scrollbar__wrap) {
    padding-right: 10px;
}

.albums-grid {
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 20px 20px;
}

.album-card--skeleton {
    cursor: default;
}

.album-card--skeleton:hover {
    background: transparent;
}

.sk {
    display: block;
    border-radius: 8px;
}

.sk-square {
    width: 100%;
    aspect-ratio: 1;
    border-radius: 10px;
}

.sk-line {
    height: 12px;
}

.block-empty {
    display: flex;
    width: 100%;
    min-height: 160px;
    align-items: center;
    justify-content: center;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.04);
    font-size: 13px;
    color: rgba(255, 255, 255, 0.4);
}

.fill-table {
    flex: 1;
    min-height: 0;
}
</style>
