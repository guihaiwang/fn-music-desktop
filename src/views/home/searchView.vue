<template>
    <div class="search-view">
        <div class="search-content">
            <!-- 标题：搜索 + 关键词（品牌红） -->
            <h1 class="search-heading">
                <span>搜索</span>
                <span class="heading-query">{{ query }}</span>
            </h1>

            <!-- Tab 栏 + 右侧操作（播放全部/批量操作仅歌曲 tab 显示；批量模式 tabs 位换成操作组） -->
            <div class="toolbar">
                <template v-if="activeTab === 'track' && selectionMode">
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
                    <div class="tabs" role="tablist">
                        <button v-for="t in visibleTabs" :key="t.id" type="button" class="tab"
                            :class="{ 'is-active': t.id === activeTab }" role="tab" :aria-selected="t.id === activeTab"
                            @click="switchTab(t.id)">
                            <span class="tab-label">{{ t.label }}</span>
                            <span v-if="t.total != null" class="tab-total">{{ t.total }}</span>
                        </button>
                    </div>
                    <div class="toolbar-actions" v-if="activeTab === 'track'">
                        <button type="button" class="pill pill--primary" @click="playAll">
                            <span v-html="Play" class="pill-icon"></span>
                            <span>播放全部</span>
                        </button>
                        <button type="button" class="pill" @click="enterSelectionMode">
                            <span v-html="Multiple" class="pill-icon"></span>
                            <span>批量操作</span>
                        </button>
                    </div>
                </template>
            </div>

            <!-- 歌曲 Tab：公共歌曲表格组件（trackTable） -->
            <TrackTable v-if="activeTab === 'track'" class="fill-table" :tracks="trackResults" :loading="loading.track"
                :selection-mode="selectionMode" :selected-ids="selectedIds" :total="totals.track"
                :reset-key="`search|${query}`" empty-text="暂无匹配结果" @play="playTrack" @toggle-favorite="toggleFavorite"
                @toggle-select="toggleSelect" @toggle-select-all="toggleSelectAll" @context-menu="openTrackMenu"
                @menu-select="onMenuSelect" />

            <!-- 专辑 Tab：大卡网格（右下曲目数徽章 + hover 中央红播放钮；封装滚动条 + 触底加载） -->
            <Scrollbar v-else-if="activeTab === 'album'" :ref="setGridRef('album')" class="result-scroll"
                @scroll="maybeLoadMoreTab('album')">
                <div class="card-grid card-grid--album">
                    <template v-if="loading.album">
                        <div v-for="i in 8" :key="`ska-${i}`" class="grid-card grid-card--skeleton" aria-hidden="true">
                            <span class="sk sk-square skeleton-shimmer"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 72%"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 46%"></span>
                        </div>
                    </template>
                    <template v-else>
                        <button v-for="al in albumResults" :key="al.guid" type="button" class="album-card" tabindex="-1"
                            @click="openAlbum(al)">
                            <span class="album-cover">
                                <img v-if="covers[al.coverId || '']" :src="covers[al.coverId || '']" alt=""
                                    draggable="false" />
                                <span v-else class="grid-cover-fallback" v-html="AlbumsIcon"></span>
                                <!-- hover 中央红色播放大圆钮 -->
                                <span class="album-play" aria-hidden="true">
                                    <span v-html="Play"></span>
                                </span>
                                <!-- 右下角曲目数徽章（常显） -->
                                <span v-if="al.trackCount != null" class="album-count-badge">{{ al.trackCount }}</span>
                            </span>
                            <span class="album-title">{{ al.name }}</span>
                            <span class="album-artists">{{ fmtArtists(al.artists) }}</span>
                        </button>
                        <div v-if="albumResults.length === 0" class="block-empty">暂无匹配结果</div>
                    </template>
                </div>
            </Scrollbar>

            <!-- 歌手 Tab：圆头像网格（封装滚动条 + 触底加载） -->
            <Scrollbar v-else-if="activeTab === 'artist'" :ref="setGridRef('artist')" class="result-scroll"
                @scroll="maybeLoadMoreTab('artist')">
                <div class="card-grid card-grid--artist">
                    <template v-if="loading.artist">
                        <div v-for="i in 6" :key="`skar-${i}`" class="grid-card grid-card--artist grid-card--skeleton"
                            aria-hidden="true">
                            <span class="sk sk-avatar skeleton-shimmer"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 64%"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 42%"></span>
                        </div>
                    </template>
                    <template v-else>
                        <button v-for="ar in artistResults" :key="ar.guid" type="button"
                            class="grid-card grid-card--artist" tabindex="-1" @click="openArtist(ar)">
                            <span class="artist-avatar">
                                <img v-if="covers[ar.coverId || '']" :src="covers[ar.coverId || '']" alt=""
                                    draggable="false" />
                                <span v-else class="grid-cover-fallback" v-html="UserIcon"></span>
                            </span>
                            <span class="grid-title">{{ ar.name }}</span>
                            <span class="grid-meta">{{ artistStats(ar) }}</span>
                        </button>
                        <div v-if="artistResults.length === 0" class="block-empty">暂无匹配结果</div>
                    </template>
                </div>
            </Scrollbar>

            <!-- 歌单 Tab：网格卡片（封装滚动条 + 触底加载） -->
            <Scrollbar v-else-if="activeTab === 'playlist'" :ref="setGridRef('playlist')" class="result-scroll"
                @scroll="maybeLoadMoreTab('playlist')">
                <div class="card-grid">
                    <template v-if="loading.playlist">
                        <div v-for="i in 8" :key="`skp-${i}`" class="grid-card grid-card--skeleton" aria-hidden="true">
                            <span class="sk sk-square skeleton-shimmer"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 66%"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 40%"></span>
                        </div>
                    </template>
                    <template v-else>
                        <button v-for="p in playlistResults" :key="p.guid" type="button" class="grid-card" tabindex="-1"
                            @click="openPlaylist(p)">
                            <span class="grid-cover">
                                <img v-if="covers[p.coverId || '']" :src="covers[p.coverId || '']" alt=""
                                    draggable="false" />
                                <span v-else class="grid-cover-fallback" v-html="ListIcon"></span>
                            </span>
                            <span class="grid-title">{{ p.name }}</span>
                            <span class="grid-meta">{{ p.trackCount != null ? `${p.trackCount} 首` : '歌单' }}</span>
                        </button>
                        <div v-if="playlistResults.length === 0" class="block-empty">暂无匹配结果
                        </div>
                    </template>
                </div>
            </Scrollbar>

            <!-- 行右键菜单（独立组件，与「更多」同菜单） -->
            <TrackContextMenu :open="ctxMenu.open" :position="{ x: ctxMenu.x, y: ctxMenu.y }" :track="ctxMenu.track"
                @close="closeTrackMenu" @action="onTrackContextAction" />
        </div>
    </div>
</template>

<script setup lang="ts">
/**
 * 搜索结果页 —— 复刻原版 /search?q=&tab=（chunk 8a84e406...-Co7tf338.js）：
 * - 标题「搜索 {q}」（关键词品牌红）+ Tab 栏（歌曲/专辑/歌手/歌单，无结果或未加载的
 *   Tab 隐藏，与原版 ke() 过滤一致；当前 tab 无效时回退第一个）
 * - 歌曲 Tab 为表格形态（# 序号 / 封面+标题+歌手 / 专辑 / 收藏 / 时长 / 大小 / 格式），
 *   专辑/歌手/歌单 Tab 为网格卡片（歌手圆头像 + 统计行）
 * - 数据：track 全量 + album/artist/playlist 第一页 24 条（对齐原版首屏）；q 或 tab
 *   变化（顶栏重新搜索/建议点击）自动重载，tab 切换以 replace 写回 URL（原版一致）
 * - 播放全部/批量操作为占位（待播放器 store）；行内收藏为真实切换（乐观更新）
 */
import { computed, nextTick, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { searchApi, fetchCoverUrl, COVER_SIZE, favoriteTrackApi } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import TrackContextMenu from '../../components/trackContextMenu.vue'
import TrackTable from '../../components/trackTable.vue'
import Scrollbar from '../../components/Scrollbar.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import { handleTrackMenuAction } from '../../utils/trackMenu'
import { isNearBottom, scrollWrapOf, usePagedList } from '../../utils/paging'
import type { Album, Artist, EntityRef, Playlist, Track } from '../../api/models'

import Play from '../../assets/iconfont/play.svg?raw'
import Multiple from '../../assets/iconfont/multiple.svg?raw'
import LibraryIcon from '../../assets/iconfont/library.svg?raw'
import AlbumsIcon from '../../assets/iconfont/albums.svg?raw'
import UserIcon from '../../assets/iconfont/user.svg?raw'
import ListIcon from '../../assets/iconfont/list.svg?raw'

type TabId = 'track' | 'album' | 'artist' | 'playlist'

const route = useRoute()
const router = useRouter()

const query = computed(() => (typeof route.query.q === 'string' ? route.query.q.trim() : ''))

/* ==================== 数据 ==================== */

/** 曲目搜索接口只接受 q、一次返回全量结果 → 无下一页（已全部获取） */
const trackResults = ref<Track[]>([])
const trackTotal = ref<number | null>(null)
const trackLoading = ref(true)

/** 当前搜索词（各 Tab 的 fetchPage 读取它，换词后旧响应由 pager 的 token 丢弃） */
const searchQ = ref('')
const SEARCH_PAGE_SIZE = 24

const albumPager = usePagedList<Album>({
    pageSize: SEARCH_PAGE_SIZE,
    fetchPage: (page, size) => searchApi.album({ q: searchQ.value, page, size }),
    onError: (e) => console.error('[search] album failed:', e),
})
const artistPager = usePagedList<Artist>({
    pageSize: SEARCH_PAGE_SIZE,
    fetchPage: (page, size) => searchApi.artist({ q: searchQ.value, page, size }),
    onError: (e) => console.error('[search] artist failed:', e),
})
const playlistPager = usePagedList<Playlist>({
    pageSize: SEARCH_PAGE_SIZE,
    fetchPage: (page, size) => searchApi.playlist({ q: searchQ.value, page, size }),
    onError: (e) => console.error('[search] playlist failed:', e),
})

const albumResults = computed(() => albumPager.items.value)
const artistResults = computed(() => artistPager.items.value)
const playlistResults = computed(() => playlistPager.items.value)

const totals = computed<Record<TabId, number | null>>(() => ({
    track: trackTotal.value,
    album: albumPager.total.value,
    artist: artistPager.total.value,
    playlist: playlistPager.total.value,
}))

const loading = computed<Record<TabId, boolean>>(() => ({
    track: trackLoading.value,
    album: albumPager.loading.value,
    artist: artistPager.loading.value,
    playlist: playlistPager.loading.value,
}))

/** 有效 Tab：total 已加载且 >0 才显示（原版 ke() 过滤行为） */
const visibleTabs = computed(() => [
    { id: 'track' as TabId, label: '歌曲', total: totals.value.track },
    { id: 'album' as TabId, label: '专辑', total: totals.value.album },
    { id: 'artist' as TabId, label: '歌手', total: totals.value.artist },
    { id: 'playlist' as TabId, label: '歌单', total: totals.value.playlist },
].filter((t) => t.total != null && t.total > 0))

/** 当前 tab：URL 指定；不在有效列表时回退第一个（原版 G 回退逻辑） */
const activeTab = computed<TabId>(() => {
    const urlTab = typeof route.query.tab === 'string' ? route.query.tab : 'track'
    const valid = visibleTabs.value.some((t) => t.id === urlTab)
    if (valid) return urlTab as TabId
    return visibleTabs.value[0]?.id ?? 'track'
})

function switchTab(id: TabId) {
    if (id === activeTab.value) return
    router.replace({ query: { ...route.query, tab: id } })
}

async function loadResults(q: string) {
    searchQ.value = q
    trackTotal.value = null
    trackLoading.value = true
    // 换词：先清空旧结果，reload 才会走骨架分支，也不会短暂显示上一次搜索的结果
    for (const pager of [albumPager, artistPager, playlistPager]) {
        pager.items.value = []
        pager.total.value = null
    }
    // 四个接口并行（分页 pager 自己管理 loading/total）
    void albumPager.reload()
    void artistPager.reload()
    void playlistPager.reload()
    try {
        const track = await searchApi.track({ q })
        trackResults.value = track?.list ?? []
        trackTotal.value = track?.total ?? 0
    } catch (e) {
        console.error('[search] track failed:', e)
        trackResults.value = []
        trackTotal.value = 0
    } finally {
        trackLoading.value = false
    }
}

/* ==================== 专辑/歌手/歌单 Tab：网格触底加载 ==================== */

type GridTab = 'album' | 'artist' | 'playlist'

/** 三个 Tab 的滚动条组件实例（触底检测需要内部 wrap 的滚动尺寸） */
const gridRefs: Record<GridTab, InstanceType<typeof Scrollbar> | null> = {
    album: null,
    artist: null,
    playlist: null,
}

function pagerOf(tab: GridTab) {
    return tab === 'album' ? albumPager : tab === 'artist' ? artistPager : playlistPager
}

/** 模板 :ref 回调：记录当前网格的滚动条实例 */
function setGridRef(tab: GridTab) {
    return (el: unknown) => {
        gridRefs[tab] = (el as InstanceType<typeof Scrollbar> | null) ?? null
    }
}

/** 距底部 200px 内 → 拉下一页 */
function maybeLoadMoreTab(tab: GridTab) {
    const pager = pagerOf(tab)
    if (pager.loading.value || pager.loadingMore.value || !pager.hasMore.value) return
    const wrap = scrollWrapOf(gridRefs[tab]?.$el as HTMLElement | undefined)
    if (isNearBottom(wrap)) void pager.loadMore()
}

/* 切换 Tab / 追加数据后补一次检测（结果不足一屏时自动续拉） */
watch(
    [activeTab, () => albumResults.value.length, () => artistResults.value.length, () => playlistResults.value.length],
    () => {
        if (activeTab.value === 'track') return
        void nextTick(() => maybeLoadMoreTab(activeTab.value as GridTab))
    },
    { flush: 'post' },
)

/* q 变化（顶栏重新搜索、建议点击）→ 重载；仅 tab 切换（query 引用变但 q 不变）不重载 */
watch(
    () => (typeof route.query.q === 'string' ? route.query.q.trim() : ''),
    (q) => {
        if (q && route.name === 'home-search') void loadResults(q)
    },
    { immediate: true },
)

/* ==================== 封面 ==================== */

const covers = ref<Record<string, string>>({})
const trackCovers = ref<Record<string, string>>({})

function loadCovers(coverIds: (string | undefined)[]) {
    for (const coverId of coverIds) {
        if (!coverId || covers.value[coverId]) continue
        // 专辑卡封面用 600 尺寸（与服务端专辑封面请求一致）
        void fetchCoverUrl(coverId, COVER_SIZE.Medium).then((url) => {
            if (url) covers.value[coverId] = url
        })
    }
}

/* 专辑/歌手/歌单封面：数据变化（首屏或触底追加）即补拉 */
watch(albumResults, (list) => loadCovers(list.map((a) => a.coverId)))
watch(artistResults, (list) => loadCovers(list.map((a) => a.coverId)))
watch(playlistResults, (list) => loadCovers(list.map((p) => p.coverId)))

/* 曲目封面取自身或专辑 coverId，按 guid 记录 */
watch(trackResults, (tracks) => {
    for (const t of tracks) {
        if (trackCovers.value[t.guid]) continue
        const coverId = t.coverId || t.album?.coverId
        if (!coverId) continue
        void fetchCoverUrl(coverId, COVER_SIZE.Small).then((url) => {
            if (url) trackCovers.value[t.guid] = url
        })
    }
}, { immediate: true, deep: false })

/* ==================== 收藏（乐观更新 + 失败回滚，与首页一致） ==================== */

const toggling = ref(new Set<string>())

async function toggleFavorite(track: Track) {
    if (toggling.value.has(track.guid)) return
    toggling.value.add(track.guid)
    const next = !track.isFavorite
    track.isFavorite = next
    try {
        await (next
            ? favoriteTrackApi.create({ trackGUID: track.guid })
            : favoriteTrackApi.delete({ trackGUID: track.guid }))
        message.success(next ? '已收藏' : '已取消收藏')
    } catch (e) {
        track.isFavorite = !next
        message.error(e instanceof ApiError ? e.message : '操作失败，请重试')
    } finally {
        toggling.value.delete(track.guid)
    }
}

/* ==================== 行尾更多菜单（复刻 homeTrackList 的曲目下拉） ==================== */

/** 更多按钮的菜单动作：收藏/加入歌单共享处理，其余上抛页面 */
async function onMenuSelect(item: DropdownItem, track: Track) {
    const handled = await handleTrackMenuAction(item, track)
    if (handled) return
    if (item.key === 'play') {
        playTrack(track)
        return
    }
    console.info(`[search] track menu action: ${item.key}`, track)
}

/** 右键菜单（TrackContextMenu 内部处理收藏/加歌单）上抛的动作 */
function onTrackContextAction(payload: { action: string; track: Track }) {
    if (payload.action === 'play') {
        playTrack(payload.track)
        return
    }
    console.info(`[search] track context action: ${payload.action}`, payload.track)
}

/* ==================== 行右键菜单（与「更多」同菜单） ==================== */

const ctxMenu = ref({ open: false, x: 0, y: 0, track: null as Track | null })

function openTrackMenu(e: MouseEvent, track: Track) {
    ctxMenu.value = { open: true, x: e.clientX, y: e.clientY, track }
}

function closeTrackMenu() {
    ctxMenu.value = { ...ctxMenu.value, open: false }
}

/* ==================== 批量选择模式（对齐原版截图：全选圈/行选择圈/常显收藏列） ==================== */

const selectionMode = ref(false)
const selectedIds = ref(new Set<string>())

const allSelected = computed(
    () => trackResults.value.length > 0 && trackResults.value.every((t) => selectedIds.value.has(t.guid)),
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
    selectedIds.value = allSelected.value
        ? new Set()
        : new Set(trackResults.value.map((t) => t.guid))
}

/* 换搜索词时若仍在批量模式，旧选择作废 */
watch(query, () => {
    if (selectionMode.value) selectedIds.value = new Set()
})

function playSelected() {
    console.info(`[search] play selected: ${selectedCount.value} tracks`)
}

function addSelectedToQueue() {
    console.info(`[search] add selected to queue: ${selectedCount.value} tracks`)
}

function addSelectedToPlaylist() {
    console.info(`[search] add selected to playlist: ${selectedCount.value} tracks`)
}

/* ==================== 交互占位（待播放器 store / 批量模式任务） ==================== */

function playAll() {
    console.info(`[search] play all: ${query.value} (${trackResults.value.length} tracks)`)
}

function playTrack(track: Track) {
    console.info(`[search] play track: ${track.title} (${track.guid})`)
}

function openAlbum(album: Album) {
    void router.push({ name: 'home-albums-detail', params: { albumId: album.guid } })
}

function openArtist(artist: Artist) {
    console.info(`[search] open artist: ${artist.name} (${artist.guid})`)
}

function openPlaylist(playlist: Playlist) {
    console.info(`[search] open playlist: ${playlist.name} (${playlist.guid})`)
}

/* ==================== 格式化 ==================== */

function fmtArtists(artists?: EntityRef[]): string {
    const names = (artists ?? []).map((a) => a.name).filter(Boolean)
    return names.length ? names.join(' / ') : '未知歌手'
}


function artistStats(a: Artist): string {
    if (a.albumCount && a.albumCount > 0) {
        return `${a.albumCount} 张专辑 · ${a.trackCount ?? 0} 首歌`
    }
    return `${a.trackCount ?? 0} 首`
}
</script>

<style scoped>
.search-view {
    display: flex;
    width: 100%;
    height: 100%;
    flex-direction: column;
    overflow: hidden;
}

.search-content {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 20px;
    padding: 20px;
}

/* 标题：搜索 {关键词}（关键词品牌红大字，对齐原版截图） */
.search-heading {
    display: flex;
    align-items: baseline;
    gap: 12px;
    margin: 0;
    font-size: 28px;
    font-weight: 600;
    line-height: 36px;
    color: #fff;
}

.heading-query {
    color: var(--ds-accent-red);
}

/* ==================== Tab 栏 + 右侧操作 ==================== */

.toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
}

.tabs {
    display: flex;
    align-items: center;
    gap: 24px;
}

.tab {
    display: inline-flex;
    align-items: baseline;
    gap: 4px;
    border: 0;
    background: transparent;
    padding: 6px 0;
    cursor: pointer;
    border-bottom: 2px solid transparent;
    transition: color 0.15s, border-color 0.15s;
}

.tab-label {
    font-size: 14px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.55);
}

.tab-total {
    font-size: 12px;
    color: rgba(255, 255, 255, 0.4);
}

.tab:hover .tab-label {
    color: rgba(255, 255, 255, 0.85);
}

/* 当前 Tab：品牌红文字 + 红色下划线（对齐原版截图） */
.tab.is-active {
    border-bottom-color: var(--ds-accent-red);
}

.tab.is-active .tab-label {
    color: var(--ds-accent-red);
}

.tab.is-active .tab-total {
    color: color-mix(in srgb, var(--ds-accent-red) 70%, transparent);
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
    width: 13px;
    height: 13px;
}

/* ==================== 歌曲 Tab：表格 ==================== */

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

/* 表头：小号灰字 + 底部细线（对齐原版表头） */
.track-head {
    height: 40px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.45);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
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

.col-actions {
    display: flex;
    justify-content: flex-end;
}

/* ==================== 行尾操作区（复刻 homeTrackList：收藏 + 红圈更多） ==================== */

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

/* 选择模式列模板：圆圈/全选 + 歌曲 + 专辑 + 收藏 + 时长 + 大小 + 格式（无行尾操作列） */
.track-head.is-select-mode,
.track-row.is-select-mode {
    grid-template-columns: 48px minmax(0, 1fr) minmax(0, 1fr) 48px 72px 88px 72px;
}

/* 选择圆圈（对齐原版截图：行首空心圆，选中红底白勾） */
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

/* 全选表头：圆圈 + 「全部 N 首」文字 */
.track-head .select-circle {
    vertical-align: middle;
}

.track-head.is-select-mode .col-song {
    color: rgba(255, 255, 255, 0.6);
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

.col-song {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 12px;
}

.song-cover {
    position: relative;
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

/* ==================== 专辑/歌单/歌手 Tab：网格卡片 ==================== */

/* 结果滚动区：由封装的 Scrollbar 承担滚动（歌曲 tab 由表格内部滚动） */
.result-scroll {
    flex: 1;
    min-height: 0;
}

/* 给滑块预留留白，避免压住最右一列卡片 */
.result-scroll :deep(.fnm-scrollbar__wrap) {
    padding-right: 10px;
}

.card-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, 184px);
    gap: 16px;
    align-content: start;
}

/* 专辑卡网格（184px 小卡，封面与卡片同宽）；align-items:start 消除 grid 拉伸出的底部空白 */
.card-grid--album {
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 16px;
}

.card-grid--artist {
    grid-template-columns: repeat(auto-fill, 156px);
}

.grid-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    text-align: left;
    cursor: pointer;
    transition: background-color 0.15s, transform 0.15s;
}

.grid-card:hover {
    background: rgba(255, 255, 255, 0.06);
    transform: translateY(-2px);
}

.grid-cover {
    display: flex;
    width: 168px;
    height: 168px;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.07);
}

.grid-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.grid-cover-fallback {
    display: inline-flex;
    font-size: 44px;
    color: rgba(255, 255, 255, 0.3);
}

.grid-cover-fallback :deep(svg) {
    width: 44px;
    height: 44px;
}

/* ==================== 专辑大卡（对齐截图：大封面 + 右下曲目数徽章 + hover 中央红播放钮） ==================== */

.album-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    border: 0;
    border-radius: 10px;
    /* 底部 10px：hover 高亮在文字下方留白 */
    padding: 0 0 10px;
    background: transparent;
    text-align: left;
    cursor: pointer;
    transition: background-color 0.2s;
}

.album-card:hover {
    background: rgba(255, 255, 255, 0.06);
}

.album-cover {
    position: relative;
    display: block;
    width: 100%;
    overflow: hidden;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.07);
    aspect-ratio: 1;
}

.album-cover img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.album-cover .grid-cover-fallback {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
}

/* hover：封面中央红色播放圆钮 */
.album-play {
    position: absolute;
    left: 50%;
    top: 50%;
    z-index: 1;
    display: flex;
    width: 44px;
    height: 44px;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    background: var(--ds-accent-red);
    color: #fff;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
    opacity: 0;
    transform: translate(-50%, -50%) scale(0.85);
    transition: opacity 0.18s, transform 0.18s;
}

.album-card:hover .album-play {
    opacity: 1;
    transform: translate(-50%, -50%) scale(1);
}

.album-play :deep(svg) {
    width: 16px;
    height: 16px;
    margin-left: 2px;
}

/* 右下角曲目数徽章（常显，深色圆角块） */
.album-count-badge {
    position: absolute;
    right: 8px;
    bottom: 8px;
    z-index: 1;
    padding: 2px 9px;
    border-radius: 10px;
    background: rgba(0, 0, 0, 0.62);
    font-size: 12px;
    line-height: 18px;
    color: rgba(255, 255, 255, 0.9);
    font-variant-numeric: tabular-nums;
}

.album-title {
    display: block;
    width: 100%;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    padding: 0 6px;
    font-size: 14px;
    color: rgba(255, 255, 255, 0.92);
}

.album-artists {
    display: block;
    width: 100%;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    padding: 0 6px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.5);
}

/* 歌手：140px 圆头像（原版 Ve） */
.artist-avatar {
    display: flex;
    width: 140px;
    height: 140px;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.07);
    color: rgba(255, 255, 255, 0.3);
}

.artist-avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.grid-card--artist {
    align-items: center;
    text-align: center;
    padding-bottom: 12px;
}

.grid-title {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
}

.grid-meta {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.5);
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
    grid-column: 1 / -1;
}

/* ==================== 骨架屏（api 加载中，shimmer 动画类在全局 main.css） ==================== */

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

/* 表格行骨架：序号条 + 封面方 + 行列条 */
.track-row--skeleton {
    cursor: default;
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

/* 网格卡骨架：方形封面 + 标题/副信息两条 */
.grid-card--skeleton {
    cursor: default;
}

.sk-square {
    width: 100%;
    aspect-ratio: 1;
    border-radius: 10px;
}

.sk-avatar {
    width: 140px;
    height: 140px;
    border-radius: 999px;
}

.fill-table {
    flex: 1;
    min-height: 0;
}
</style>
