<template>
    <div class="artists-view">
        <!-- 左侧：歌手列表（对齐原版 /artists 左栏；虚拟滚动 + 触底分页） -->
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
            <Scrollbar ref="scrollRef" class="sidebar-scroll" @scroll="onListScroll">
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
                    <div v-else-if="artists.length === 0" class="list-empty">暂无歌手</div>
                    <!-- 虚拟滚动：容器撑满全部行高，仅渲染可视窗口内的行 -->
                    <div v-else class="artists-virtual" :style="{ height: `${contentH}px` }">
                        <button v-for="item in windowItems" :key="item.artist.guid" type="button"
                            class="artist-item artist-item--virtual"
                            :class="{ 'is-active': item.artist.guid === activeGuid }"
                            :style="{ transform: `translateY(${item.top}px)` }" tabindex="-1"
                            @click="selectArtist(item.artist)">
                            <span class="artist-avatar artist-avatar--sm">
                                <img v-if="listCovers[item.artist.guid]" :src="listCovers[item.artist.guid]" alt=""
                                    draggable="false" />
                                <span v-else class="avatar-fallback" v-html="ArtistsIcon"></span>
                            </span>
                            <span class="artist-info">
                                <span class="artist-name">{{ item.artist.name }}</span>
                                <span class="artist-meta">{{ fmtMeta(item.artist) }}</span>
                            </span>
                        </button>
                        <div v-if="loadingMore" class="list-loading-more"
                            :style="{ transform: `translateY(${artists.length * ROW_H}px)` }">加载中…</div>
                    </div>
                </div>
            </Scrollbar>
        </aside>

        <!-- 右侧：选中歌手详情（公共组件：头部 + 歌曲/专辑 Tab） -->
        <section class="artists-main">
            <ArtistDetail v-if="activeGuid" :artist-id="activeGuid" :artist="activeArtist" />
            <div v-else-if="!loading" class="main-empty">暂无歌手</div>
        </section>
    </div>
</template>

<script setup lang="ts">
/**
 * 歌手页（对齐原版 /artists 两栏布局）：
 * - 左栏：歌手列表（圆头像 + 名字 + 「N 首歌 · M 张专辑」，选中高亮），顶部「歌手 · N」+ 排序
 * - 右栏：选中歌手详情，复用公共组件 ArtistDetail（与 /home/artists/:artistId 同一套内容）
 *
 * 左栏数据：分页 + 虚拟滚动
 * - 单页 size = 50，触底（距底部 200px 内）追加下一页
 * - 排序走服务端 sort 参数（字段名对齐接口）：歌曲数 trackCount（默认，降序）/ 歌手名 name /
 *   专辑数 albumCount + 方向 asc|desc；切换排序 → 页码归 1 重查并回顶部
 * - 仅渲染可视窗口内的行（行高固定 58px），首屏加载后默认选中第一个歌手
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { artistApi, fetchCoverUrl, COVER_SIZE } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import Scrollbar from '../../components/Scrollbar.vue'
import DropdownMenu from '../../components/DropdownMenu.vue'
import ArtistDetail from '../../components/artistDetail.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import type { Artist } from '../../api/models'
import { SCROLL_THRESHOLD, usePagedList } from '../../utils/paging'

import SortIcon from '../../assets/iconfont/sort.svg?raw'
import ArtistsIcon from '../../assets/iconfont/artists.svg?raw'

/* ==================== 左侧：歌手列表 ==================== */

const activeGuid = ref<string | null>(null)
/** 传给详情组件的种子对象（首屏直接显示名字/统计，不用等 detail 接口） */
const activeArtist = ref<Artist | null>(null)

/** 左栏排序：字段（按歌手名 / 按歌曲数 / 按专辑数）+ 方向；默认按歌曲数降序 */
const listSortField = ref<'name' | 'trackCount' | 'albumCount'>('trackCount')
const listSortOrder = ref<'asc' | 'desc'>('desc')

/** 歌手分页（服务端排序，单页 50，触底追加） */
const {
    items: artists,
    total,
    loading,
    loadingMore,
    hasMore,
    reload: reloadArtists,
    loadMore: loadMoreArtists,
} = usePagedList<Artist>({
    pageSize: 50,
    fetchPage: (page, size) =>
        artistApi.list({ page, size, sort: { field: listSortField.value, order: listSortOrder.value } }),
    onError: (e) => message.error(e instanceof ApiError ? e.message : '加载歌手失败'),
})

/** 首屏/排序变化：拉第一页；无选中项时默认选中第一个歌手 */
async function loadArtists() {
    await reloadArtists()
    if (artists.value.length && !activeGuid.value) selectArtist(artists.value[0])
}

void loadArtists()

const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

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

/** 排序切换：更新字段/方向后按新排序重查第一页，列表回顶部 */
function onListSortSelect(item: DropdownItem) {
    if (item.key.startsWith('lfield:')) {
        const field = item.key.slice(7) as 'name' | 'trackCount' | 'albumCount'
        if (field === listSortField.value) return
        listSortField.value = field
    } else if (item.key.startsWith('lorder:')) {
        const order = item.key.slice(7) as 'asc' | 'desc'
        if (order === listSortOrder.value) return
        listSortOrder.value = order
    } else {
        return
    }
    listScrollTop.value = 0
    void nextTick(() => scrollRef.value?.setScrollTop(0))
    void loadArtists()
}

const listCovers = ref<Record<string, string>>({})

/** 已加载列表（含触底追加）封面：按 guid 去重，缺失封面不清空已有 */
function loadListCovers() {
    for (const a of artists.value) {
        if (listCovers.value[a.guid] || !a.coverId) continue
        void fetchCoverUrl(a.coverId, COVER_SIZE.Small).then((url) => {
            if (url) listCovers.value[a.guid] = url
        })
    }
}

watch(() => artists.value, loadListCovers, { flush: 'post' })

/* ==================== 虚拟滚动（按行窗口渲染，Scrollbar 承载滚动） ==================== */

/** 行高 = 项高 56 + 间距 2 */
const ROW_H = 58
const OVERSCAN_ROWS = 4
/** 「加载中…」占位高 */
const LOADING_MORE_H = 32

const scrollRef = ref<InstanceType<typeof Scrollbar> | null>(null)
const listScrollTop = ref(0)
const viewportH = ref(400)
let ro: ResizeObserver | null = null

function refreshViewport() {
    const el = scrollRef.value?.$el as HTMLElement | undefined
    if (el) viewportH.value = el.clientHeight || 400
}

onMounted(() => {
    refreshViewport()
    const el = scrollRef.value?.$el as HTMLElement | undefined
    if (el && typeof ResizeObserver !== 'undefined') {
        ro = new ResizeObserver(refreshViewport)
        ro.observe(el)
    }
})

onBeforeUnmount(() => {
    ro?.disconnect()
    ro = null
})

function onListScroll(payload: { scrollTop: number }) {
    listScrollTop.value = payload.scrollTop
    maybeLoadMore()
}

/** 虚拟内容总高（含触底加载占位） */
const contentH = computed(() => artists.value.length * ROW_H + (loadingMore.value ? LOADING_MORE_H : 0))

/** 触底加载：剩余可滚动距离 ≤ 200px 时拉下一页（页面用 loadingMore 防重入） */
function maybeLoadMore() {
    if (!hasMore.value || loading.value || loadingMore.value) return
    if (contentH.value - listScrollTop.value - viewportH.value <= SCROLL_THRESHOLD) {
        void loadMoreArtists()
    }
}

/* 追加数据 / 视口变化后补一次检测（首屏不足一屏时自动续拉） */
watch([() => artists.value.length, hasMore, loadingMore, viewportH], () => void nextTick(maybeLoadMore), {
    flush: 'post',
})

const startRow = computed(() => Math.max(0, Math.floor(listScrollTop.value / ROW_H) - OVERSCAN_ROWS))
const endRow = computed(() =>
    Math.min(artists.value.length, Math.ceil((listScrollTop.value + viewportH.value) / ROW_H) + OVERSCAN_ROWS),
)

const windowItems = computed(() => {
    const rows: { artist: Artist; top: number }[] = []
    for (let i = startRow.value; i < endRow.value; i++) {
        const artist = artists.value[i]
        if (artist) rows.push({ artist, top: i * ROW_H })
    }
    return rows
})

/* ==================== 通用 ==================== */

function fmtMeta(a: Artist | null | undefined): string {
    if (!a) return ''
    const parts: string[] = []
    if (a.trackCount != null) parts.push(`${a.trackCount} 首歌`)
    if (a.albumCount != null) parts.push(`${a.albumCount} 张专辑`)
    return parts.join(' · ') || '暂无统计'
}

function selectArtist(artist: Artist) {
    if (!artist) return
    activeGuid.value = artist.guid
    activeArtist.value = artist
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
    width: 200px;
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

/* 列表滚动区：占用标题栏之外的全部高度（min-height:0 才不会被内容撑开） */
.sidebar-scroll {
    min-height: 0;
    flex: 1;
}

.sidebar-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 8px 20px;
}

/* 虚拟滚动容器：撑满全部行高，行以绝对定位 + translateY 落位 */
.artists-virtual {
    position: relative;
}

.artist-item--virtual {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 56px;
}

.list-loading-more {
    position: absolute;
    left: 0;
    right: 0;
    display: flex;
    height: 32px;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.4);
}

.list-empty {
    padding: 24px 0;
    text-align: center;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.4);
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

.main-empty {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.4);
}

/* 排序图标钮（侧栏小号） */
.icon-btn {
    display: inline-flex;
    width: 28px;
    height: 28px;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.85);
    cursor: pointer;
    transition: background-color 0.15s;
}

.icon-btn:hover {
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
</style>
