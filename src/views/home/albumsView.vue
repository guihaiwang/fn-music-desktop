<template>
    <div class="albums-view">
        <div class="albums-content">
            <!-- 头部：标题/数量 + 右上排序（下拉菜单，对齐原版） -->
            <div class="albums-header">
                <div class="albums-header-info">
                    <h1 class="albums-heading">专辑</h1>
                    <div class="albums-sub">共 {{ total ?? 0 }} 张专辑</div>
                </div>
                <DropdownMenu :items="sortMenuItems" placement="bottom-end" :min-width="170" @select="onSortSelect">
                    <span class="icon-btn" role="button" aria-label="排序" tabindex="-1">
                        <span class="icon-slot" v-html="SortIcon"></span>
                    </span>
                </DropdownMenu>
            </div>

            <!-- 专辑网格（虚拟滚动：按行渲染可视窗口，卡片宽度 180–220 自适应） -->
            <Scrollbar ref="scrollRef" class="albums-scroll" @scroll="onGridScroll">
                <template v-if="loading">
                    <div class="albums-skeleton">
                        <div v-for="i in 10" :key="`sk-${i}`" class="album-skeleton" aria-hidden="true">
                            <span class="sk sk-square skeleton-shimmer"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 72%"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 46%"></span>
                        </div>
                    </div>
                </template>
                <div v-else-if="albums.length === 0" class="block-empty">暂无专辑</div>
                <div v-else class="albums-virtual" :style="{ height: `${totalH}px` }">
                    <div v-for="row in visibleRows" :key="row.index" class="album-row"
                        :style="{ transform: `translateY(${row.index * rowH}px)` }">
                        <AlbumCard v-for="al in row.items" :key="al.guid" :album="al" class="album-slot"
                            :style="{ width: `${cardW}px`, flex: 'none', maxWidth: 'none' }" @open="openAlbum"
                            @play="playAlbum" />
                    </div>
                </div>
            </Scrollbar>
        </div>
    </div>
</template>

<script setup lang="ts">
/**
 * 专辑页：标题「专辑」+ 共 N 张专辑 + 右上排序下拉 + 专辑卡网格。
 * - 排序走服务端 sort 参数（字段名对齐接口）：
 *   更新日期 newTrackAddedAt / 发行年份 releaseYear / 专辑名 name / 歌手名 artistName / 歌曲数 trackCount
 *   + 方向 asc|desc；切换排序 → 页码归 1 重新查询，列表回顶部
 * - 分页 + 触底加载：距底部 200px 内追加下一页（虚拟滚动按行高换算）
 * - 卡片复用公共 AlbumCard（与搜索页 / 歌手页专辑列表一致）
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { albumApi } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import DropdownMenu from '../../components/DropdownMenu.vue'
import Scrollbar from '../../components/Scrollbar.vue'
import AlbumCard from '../../components/albumCard.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import type { Album } from '../../api/models'
import { SCROLL_THRESHOLD, usePagedList } from '../../utils/paging'
import { playFirstPageAlbum } from '../../utils/playAll'
import { usePlayerStore } from '../../stores/player'

import SortIcon from '../../assets/iconfont/sort.svg?raw'

/* 菜单勾选标记（未选中项 opacity:0 占位对齐） */
const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

/* ==================== 排序（服务端 sort 参数） ==================== */

const router = useRouter()

/** 排序字段 = 接口 sort 的字段名 */
type AlbumSortField = 'newTrackAddedAt' | 'releaseYear' | 'name' | 'artistName' | 'trackCount'

const sortField = ref<AlbumSortField>('newTrackAddedAt')
const sortOrder = ref<'asc' | 'desc'>('desc')

/** 排序标识：变化时网格回到顶部 */
const sortKey = computed(() => `${sortField.value}|${sortOrder.value}`)

/* ==================== 数据（分页 + 触底加载） ==================== */

const {
    items: albums,
    total,
    loading,
    loadingMore,
    hasMore,
    reload: loadAlbums,
    loadMore,
} = usePagedList<Album>({
    fetchPage: (page, size) =>
        albumApi.list({ page, size, sort: { field: sortField.value, order: sortOrder.value } }),
    onError: (e) => message.error(e instanceof ApiError ? e.message : '加载专辑失败'),
})

void loadAlbums()

const sortMenuItems = computed<DropdownItem[]>(() => [
    {
        key: 'field:newTrackAddedAt',
        label: '按更新日期',
        icon: sortField.value === 'newTrackAddedAt' ? CheckIcon : CheckIconGhost,
    },
    {
        key: 'field:releaseYear',
        label: '按发行年份',
        icon: sortField.value === 'releaseYear' ? CheckIcon : CheckIconGhost,
    },
    { key: 'field:name', label: '按专辑名', icon: sortField.value === 'name' ? CheckIcon : CheckIconGhost },
    {
        key: 'field:artistName',
        label: '按歌手名',
        icon: sortField.value === 'artistName' ? CheckIcon : CheckIconGhost,
    },
    {
        key: 'field:trackCount',
        label: '按歌曲数',
        icon: sortField.value === 'trackCount' ? CheckIcon : CheckIconGhost,
    },
    { key: 'sort-divider', label: '', divider: true },
    { key: 'order:asc', label: '升序', icon: sortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'order:desc', label: '降序', icon: sortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

/** 切换排序：更新参数后按新排序重新查询第一页（服务端排序，必须重查） */
function onSortSelect(item: DropdownItem) {
    if (item.key.startsWith('field:')) {
        const field = item.key.slice(6) as AlbumSortField
        if (field === sortField.value) return
        sortField.value = field
    } else if (item.key.startsWith('order:')) {
        const order = item.key.slice(6) as 'asc' | 'desc'
        if (order === sortOrder.value) return
        sortOrder.value = order
    } else {
        return
    }
    void loadAlbums()
}

/* ==================== 虚拟滚动（按行窗口渲染，Scrollbar 组件承载） ==================== */

const GAP = 20
/** 无明显卡片可测量时的兜底文字区高度（专辑名 + 歌手名 + 间距） */
const TEXT_H_FALLBACK = 61
const TARGET_W = 210
const OVERSCAN_ROWS = 3

const scrollRef = ref<InstanceType<typeof Scrollbar> | null>(null)
const gridW = ref(0)
const viewportH = ref(600)
const scrollTop = ref(0)
const cardH = ref(0)
let ro: ResizeObserver | null = null

function scrollEl(): HTMLElement | undefined {
    return scrollRef.value?.$el as HTMLElement | undefined
}

function refreshMetrics() {
    const el = scrollEl()
    if (!el) return
    gridW.value = el.clientWidth
    viewportH.value = el.clientHeight || 600
}

/** 实测卡片高度（避免常量估算在长列表中累积误差，导致滚动高度不准） */
function measureCard() {
    const el = scrollEl()?.querySelector('.album-card') as HTMLElement | null
    if (el && el.offsetHeight > 0) cardH.value = el.offsetHeight
}

onMounted(() => {
    refreshMetrics()
    const el = scrollEl()
    if (el && typeof ResizeObserver !== 'undefined') {
        ro = new ResizeObserver(() => {
            refreshMetrics()
            void nextTick(measureCard)
        })
        ro.observe(el)
    }
    void nextTick(measureCard)
})

onBeforeUnmount(() => {
    ro?.disconnect()
    ro = null
})

function onGridScroll(payload: { scrollTop: number }) {
    scrollTop.value = payload.scrollTop
    maybeLoadMore()
}

/* 触底加载：剩余滚动距离（虚拟总高 − 已滚 − 视口）≤ 200px 时拉下一页 */
function maybeLoadMore() {
    if (!hasMore.value || loading.value || loadingMore.value) return
    if (totalH.value - scrollTop.value - viewportH.value <= SCROLL_THRESHOLD) void loadMore()
}

/* 追加数据 / 行数变化 / 视口变化后补一次检测（首屏不足一屏时自动续拉） */
watch([() => albums.value.length, hasMore, loadingMore, viewportH], () => void nextTick(maybeLoadMore), {
    flush: 'post',
})

/** 列数：以目标卡宽 210 计算（卡宽落在 180–220 区间） */
const cols = computed(() => {
    const w = gridW.value
    if (!w) return 4
    return Math.max(1, Math.round((w + GAP) / (TARGET_W + GAP)))
})

const cardW = computed(() =>
    Math.max(180, Math.floor((gridW.value - GAP * (cols.value - 1)) / cols.value)),
)

const rowH = computed(() => (cardH.value || cardW.value + TEXT_H_FALLBACK) + GAP)
const rowCount = computed(() => Math.ceil(albums.value.length / cols.value))
const totalH = computed(() => Math.max(0, rowCount.value * rowH.value - GAP))

const startRow = computed(() => Math.max(0, Math.floor(scrollTop.value / rowH.value) - OVERSCAN_ROWS))
const endRow = computed(() =>
    Math.min(rowCount.value, Math.ceil((scrollTop.value + viewportH.value) / rowH.value) + OVERSCAN_ROWS),
)

const visibleRows = computed(() => {
    const rows: { index: number; items: Album[] }[] = []
    for (let r = startRow.value; r < endRow.value; r++) {
        rows.push({ index: r, items: albums.value.slice(r * cols.value, (r + 1) * cols.value) })
    }
    return rows
})

/* 列数 / 数据变化后重新测量卡高（DOM 更新完成后） */
watch([cols, () => albums.value.length], () => void nextTick(measureCard), { flush: 'post' })

/** 排序切换 / 列数变化时回到顶部（触底追加不回顶） */
watch([sortKey, cols], () => {
    scrollTop.value = 0
    void nextTick(() => scrollRef.value?.setScrollTop(0))
})

/* ==================== 交互（详情页后续接入） ==================== */

const player = usePlayerStore()

function openAlbum(album: Album) {
    void router.push({ name: 'home-albums-detail', params: { albumId: album.guid } })
}

/**
 * 专辑卡封面播放钮：先把播放模式显式切到顺序（不继承用户上次的随机/单曲模式），
 * 再取该专辑「第一页」曲目整表入队播放（与首页专辑卡快捷播放同一规则，
 * 见 utils/playAll：卡片类入口只取第一页，不再全量分页拉取）。
 */
function playAlbum(album: Album) {
    player.setPlayMode('order')
    void playFirstPageAlbum(album.guid)
}
</script>

<style scoped>
.albums-view {
    display: flex;
    width: 100%;
    height: 100%;
    flex-direction: column;
    overflow: hidden;

    * {
        user-select: none;
        -webkit-user-select: none;
    }
}

.albums-content {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 20px;
    padding: 20px;
}

/* 头部：标题/数量左，排序按钮右 */
.albums-header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 24px;
}

.albums-header-info {
    display: flex;
    flex-direction: column;
    gap: 6px;
}

.albums-heading {
    margin: 0;
    font-size: 28px;
    font-weight: 600;
    line-height: 36px;
    color: #fff;
}

.albums-sub {
    font-size: 13px;
    color: rgba(255, 255, 255, 0.6);
}

.icon-btn {
    display: inline-flex;
    width: 36px;
    height: 36px;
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

/* 专辑网格（5 列，卡样式由 AlbumCard 提供） */
/* 虚拟滚动容器（Scrollbar 组件：自绘滚动条，滑块最小 24px） */
.albums-scroll {
    min-height: 0;
    flex: 1;
}

.albums-virtual {
    position: relative;
}

.album-row {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    display: flex;
    gap: 20px;
}

/* 虚拟行内卡片：宽度由行内联样式控制（列宽自适应 180–220） */
.album-slot :deep(.album-card) {
    flex: none;
    max-width: none;
}

/* 骨架（loading 时普通流换行） */
.albums-skeleton {
    display: flex;
    flex-wrap: wrap;
    gap: 20px;
}

/* 骨架 */
.album-skeleton {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 10px;
}

.sk {
    display: block;
    border-radius: 8px;
}

.sk-square {
    width: 100%;
    aspect-ratio: 1;
    border-radius: 8px;
}

.sk-line {
    height: 12px;
}

.block-empty {
    grid-column: 1 / -1;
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
