<template>
    <div class="artists-view">
        <!-- 左侧：歌手列表（对齐原版 /artists 左栏） -->
        <aside class="artists-sidebar">
            <div class="sidebar-head">
                <span class="sidebar-title">歌手 · {{ total ?? 0 }}</span>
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
                        <div v-for="i in 10" :key="`sk-${i}`" class="artist-item artist-item--skeleton"
                            aria-hidden="true">
                            <span class="sk sk-avatar skeleton-shimmer"></span>
                            <span class="artist-info">
                                <span class="sk sk-name skeleton-shimmer"></span>
                                <span class="sk sk-sub skeleton-shimmer"></span>
                            </span>
                        </div>
                    </template>
                    <template v-else>
                        <button v-for="a in sortedArtists" :key="a.guid" type="button" class="artist-item"
                            :class="{ 'is-active': a.guid === activeGuid }" tabindex="-1" @click="selectArtist(a)">
                            <span class="artist-avatar artist-avatar--sm">
                                <img v-if="listCovers[a.guid]" :src="listCovers[a.guid]" alt="" draggable="false" />
                                <span v-else class="avatar-fallback" v-html="ArtistsIcon"></span>
                            </span>
                            <span class="artist-info">
                                <span class="artist-name">{{ a.name }}</span>
                                <span class="artist-meta">{{ fmtMeta(a) }}</span>
                            </span>
                        </button>
                    </template>
                </div>
            </Scrollbar>
        </aside>

        <!-- 右侧：选中歌手详情（头部 + 歌曲/专辑 Tab） -->
        <section class="artists-main">
            <div class="main-content">
                <div class="detail-header">
                    <span class="artist-avatar artist-avatar--lg">
                        <img v-if="activeCover" :src="activeCover" alt="" draggable="false" />
                        <span v-else class="avatar-fallback" v-html="ArtistsIcon"></span>
                    </span>
                    <div class="detail-info">
                        <h1 class="detail-title">{{ active?.name ?? '歌手' }}</h1>
                        <div class="detail-sub">{{ fmtMeta(active) }}</div>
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
                                    <span class="icon-btn" role="button" aria-label="排序" tabindex="-1">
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
                </div>

                <!-- Tab：歌曲 / 专辑 -->
                <div class="detail-tabs" role="tablist">
                    <button type="button" class="tab" :class="{ 'is-active': activeTab === 'track' }"
                        @click="activeTab = 'track'">
                        歌曲 <span class="tab-count">{{ trackTotal ?? active?.trackCount ?? tracks.length }}</span>
                    </button>
                    <button type="button" class="tab" :class="{ 'is-active': activeTab === 'album' }"
                        @click="activeTab = 'album'">
                        专辑 <span class="tab-count">{{ albumTotal ?? active?.albumCount ?? albums.length }}</span>
                    </button>
                </div>

                <TrackTable v-if="activeTab === 'track'" class="fill-table" :tracks="tracks" :loading="tracksLoading"
                    :selection-mode="selectionMode" :selected-ids="selectedIds"
                    :total="trackTotal ?? active?.trackCount ?? tracks.length" :has-more="hasMore"
                    :loading-more="loadingMore" :reset-key="`${activeGuid}|${sortOrder}`" :show-favorite-column="true"
                    empty-text="该歌手暂无歌曲" @play="playTrack" @toggle-favorite="toggleFavorite"
                    @toggle-select="toggleSelect" @toggle-select-all="toggleSelectAll" @load-more="loadMore"
                    @context-menu="openTrackMenu" @menu-select="onMenuSelect" />

                <!-- 专辑网格：封装滚动条 + 触底加载 -->
                <Scrollbar v-else ref="albumsScrollRef" class="albums-scroll" @scroll="onAlbumsScroll">
                    <div class="albums-grid">
                        <template v-if="albumsLoading">
                            <div v-for="i in 8" :key="`ska-${i}`" class="album-card album-card--skeleton"
                                aria-hidden="true">
                                <span class="sk sk-square skeleton-shimmer"></span>
                                <span class="sk sk-line skeleton-shimmer" style="width: 72%"></span>
                                <span class="sk sk-line skeleton-shimmer" style="width: 46%"></span>
                            </div>
                        </template>
                        <template v-else>
                            <AlbumCard v-for="al in albums" :key="al.guid" :album="al" @open="openAlbum"
                                @play="playAlbum" />
                            <div v-if="albums.length === 0" class="block-empty">暂无专辑</div>
                        </template>
                    </div>
                </Scrollbar>
            </div>
        </section>

        <!-- 行右键菜单 -->
        <TrackContextMenu :open="ctxMenu.open" :position="{ x: ctxMenu.x, y: ctxMenu.y }" :track="ctxMenu.track"
            @close="closeTrackMenu" @action="onTrackContextAction" />
    </div>
</template>

<script setup lang="ts">
/**
 * 歌手页（对齐原版 /artists 两栏布局）：
 * - 左栏：歌手列表（圆头像 + 名字 + 「N 首歌 · M 张专辑」，选中高亮），顶部「歌手 · N」+ 排序
 * - 右栏：选中歌手详情——大圆头像 + 名字/统计 + 按钮组（播放全部·排序·更多）
 *   + Tab（歌曲 / 专辑）+ 歌曲表（公共 trackTable）/ 专辑网格
 * - 数据：artistApi.list → 默认选中第一个 → artistApi.detail + trackApi.artistDetailList + albumApi.artistDetailList
 */
import { computed, nextTick, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { albumApi, artistApi, trackApi, fetchCoverUrl, COVER_SIZE } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import Scrollbar from '../../components/Scrollbar.vue'
import DropdownMenu from '../../components/DropdownMenu.vue'
import TrackTable from '../../components/trackTable.vue'
import AlbumCard from '../../components/albumCard.vue'
import TrackContextMenu from '../../components/trackContextMenu.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import type { Album, Artist, Track } from '../../api/models'
import { handleTrackMenuAction, toggleTrackFavorite } from '../../utils/trackMenu'
import { isNearBottom, scrollWrapOf, usePagedList } from '../../utils/paging'

import Play from '../../assets/iconfont/play.svg?raw'
import SortIcon from '../../assets/iconfont/sort.svg?raw'
import ArtistsIcon from '../../assets/iconfont/artists.svg?raw'
import ListIcon from '../../assets/iconfont/list.svg?raw'
import LibraryIcon from '../../assets/iconfont/library.svg?raw'
import Multiple from '../../assets/iconfont/multiple.svg?raw'

/* ==================== 左栏：歌手列表 ==================== */

const router = useRouter()

const artists = ref<Artist[]>([])
const total = ref<number | null>(null)
const loading = ref(true)
const activeGuid = ref<string | null>(null)
/** 左栏排序：字段（按歌手名 / 按歌曲数 / 按专辑数）+ 方向；默认按歌曲数降序 */
const listSortField = ref<'name' | 'trackCount' | 'albumCount'>('trackCount')
const listSortOrder = ref<'asc' | 'desc'>('desc')

const listSortMenuItems = computed<DropdownItem[]>(() => [
    { key: 'lfield:name', label: '按歌手名', icon: listSortField.value === 'name' ? CheckIcon : CheckIconGhost },
    {
        key: 'lfield:trackCount',
        label: '按歌曲数',
        icon: listSortField.value === 'trackCount' ? CheckIcon : CheckIconGhost,
    },
    {
        key: 'lfield:albumCount',
        label: '按专辑数',
        icon: listSortField.value === 'albumCount' ? CheckIcon : CheckIconGhost,
    },
    { key: 'lsort-divider', label: '', divider: true },
    { key: 'lorder:asc', label: '升序', icon: listSortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'lorder:desc', label: '降序', icon: listSortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

function onListSortSelect(item: DropdownItem) {
    if (item.key.startsWith('lfield:')) {
        listSortField.value = item.key.slice(7) as 'name' | 'trackCount' | 'albumCount'
        return
    }
    if (item.key.startsWith('lorder:')) {
        listSortOrder.value = item.key.slice(7) as 'asc' | 'desc'
    }
}

const sortedArtists = computed(() => {
    const factor = listSortOrder.value === 'asc' ? 1 : -1
    return [...artists.value].sort((a, b) => {
        if (listSortField.value === 'trackCount') return ((a.trackCount ?? 0) - (b.trackCount ?? 0)) * factor
        if (listSortField.value === 'albumCount') return ((a.albumCount ?? 0) - (b.albumCount ?? 0)) * factor
        return a.name.localeCompare(b.name, 'zh') * factor
    })
})

const listCovers = ref<Record<string, string>>({})

function loadListCovers() {
    for (const a of artists.value) {
        if (listCovers.value[a.guid] || !a.coverId) continue
        void fetchCoverUrl(a.coverId, COVER_SIZE.Small).then((url) => {
            if (url) listCovers.value[a.guid] = url
        })
    }
}

async function loadArtists() {
    loading.value = true
    try {
        const resp = await artistApi.list({ page: 1, size: 200, sort: { field: 'name', order: 'asc' } })
        artists.value = resp?.list ?? []
        total.value = resp?.total ?? artists.value.length
        loadListCovers()
        if (artists.value.length && !activeGuid.value) {
            void selectArtist(sortedArtists.value[0])
        }
    } catch (e) {
        console.error('[artists] load failed:', e)
        artists.value = []
        total.value = 0
        message.error(e instanceof ApiError ? e.message : '加载歌手失败')
    } finally {
        loading.value = false
    }
}

void loadArtists()

function fmtMeta(a: Artist | null | undefined): string {
    if (!a) return ''
    const parts: string[] = []
    if (a.trackCount != null) parts.push(`${a.trackCount} 首歌`)
    if (a.albumCount != null) parts.push(`${a.albumCount} 张专辑`)
    return parts.join(' · ') || '暂无统计'
}

/* ==================== 右栏：详情 ==================== */

const active = ref<Artist | null>(null)
const activeCover = ref<string | null>(null)
const activeTab = ref<'track' | 'album'>('track')

/** 歌曲排序方向（原版 ArtistTrack 只有「按添加日期 createdAt」一个字段，仅方向可选） */
const sortOrder = ref<'asc' | 'desc'>('desc')

/* 歌曲 Tab：分页 + 触底加载 */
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
            artistGUID: activeGuid.value ?? '',
            page,
            size,
            sort: { field: 'createdAt', order: sortOrder.value },
        }),
    onError: (e) => message.error(e instanceof ApiError ? e.message : '加载歌手详情失败'),
})

/* 专辑 Tab：分页 + 触底加载 */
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
        albumApi.artistDetailList({ artistGUID: activeGuid.value ?? '', page, size }),
    onError: (e) => message.error(e instanceof ApiError ? e.message : '加载歌手专辑失败'),
})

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
    console.info(`[artists] play selected: ${selectedCount.value} tracks`)
}

function addSelectedToQueue() {
    console.info(`[artists] add selected to queue: ${selectedCount.value} tracks`)
}

function addSelectedToPlaylist() {
    console.info(`[artists] add selected to playlist: ${selectedCount.value} tracks`)
}

const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

const sortMenuItems = computed<DropdownItem[]>(() => [
    { key: 'field:createdAt', label: '按添加日期', icon: CheckIcon },
    { key: 'sort-divider', label: '', divider: true },
    { key: 'order:asc', label: '升序', icon: sortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'order:desc', label: '降序', icon: sortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

/** 方向变化 → 以新 sort 参数重查第一页 */
function onSortSelect(item: DropdownItem) {
    if (!item.key.startsWith('order:')) return
    const order = item.key.slice(6) as 'asc' | 'desc'
    if (order === sortOrder.value) return
    sortOrder.value = order
    if (activeGuid.value) void loadTracks()
}

async function selectArtist(artist: Artist) {
    if (!artist) return
    activeGuid.value = artist.guid
    active.value = artist
    activeCover.value = null
    void loadTracks()
    void loadAlbums()
    try {
        const detail = await artistApi.detail({ guid: artist.guid }).catch(() => null)
        if (activeGuid.value !== artist.guid) return
        active.value = detail ?? artist
        if (active.value?.coverId) {
            activeCover.value = await fetchCoverUrl(active.value.coverId, COVER_SIZE.Large)
        }
    } catch (e) {
        console.error('[artists] load detail failed:', e)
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
    console.info(`[artists] track menu action: ${item.key}`, track)
}

function onTrackContextAction(payload: { action: string; track: Track }) {
    if (payload.action === 'play') {
        playTrack(payload.track)
        return
    }
    console.info(`[artists] track context action: ${payload.action}`, payload.track)
}

function playAll() {
    console.info(`[artists] play all: ${tracks.value.length} tracks (${active.value?.name ?? ''})`)
}

function playTrack(track: Track) {
    console.info(`[artists] play track: ${track.title} (${track.guid})`)
}

function openAlbum(al: Album) {
    void router.push({ name: 'home-albums-detail', params: { albumId: al.guid } })
}

function playAlbum(al: Album) {
    console.info(`[artists] play album: ${al.name} (${al.guid})`)
}

</script>

<style scoped>
.artists-view {
    display: flex;
    width: 100%;
    height: 100%;
    overflow: hidden;
}

/* ==================== 左栏 ==================== */

.artists-sidebar {
    display: flex;
    width: 220px;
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
    gap: 2px;
    padding: 4px 8px 20px;
}

/* 歌手项：小圆头像 + 名字 + 统计 */
.artist-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 10px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    text-align: left;
    cursor: pointer;
    transition: background-color 0.15s;
}

.artist-item:hover {
    background: rgba(255, 255, 255, 0.06);
}

.artist-item.is-active {
    background: rgba(255, 255, 255, 0.1);
}

.artist-info {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 2px;
}

.artist-name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
}

.artist-meta {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 11px;
    color: rgba(255, 255, 255, 0.45);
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

.artist-avatar--sm {
    width: 44px;
    height: 44px;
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

.artist-item--skeleton {
    cursor: default;
}

.sk {
    display: block;
    border-radius: 8px;
}

.sk-avatar {
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: 999px;
}

.sk-name {
    width: 70%;
    height: 13px;
}

.sk-sub {
    width: 50%;
    height: 10px;
}

/* ==================== 右栏 ==================== */

.artists-main {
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

/* 按钮 */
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

/* hover：封面中央主题色播放圆钮 */
/* 右下角曲目数徽章 */
.album-card--skeleton {
    cursor: default;
}

.album-card--skeleton:hover {
    background: transparent;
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
    grid-column: 1 / -1;
    display: flex;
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
