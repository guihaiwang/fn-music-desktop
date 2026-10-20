<script setup lang="ts">
/**
 * 歌曲表格（公共组件）—— 搜索页「歌曲」tab 与收藏页共用。
 *
 * 能力：
 * - 普通模式：编号 hover 播放、行尾「收藏 + 更多菜单」、右键菜单事件
 * - 批量模式：表头全选圈 + 行选择圈、常显收藏列、表头「全部 N 首」
 * - 骨架屏 / 空态；封面自动加载（走 fetchCoverUrl 缓存）
 * - **虚拟滚动**：表格区内部滚动，仅渲染可视窗口内的行（行高固定 64px，上下各 overscan 6 行）；
 *   选中状态存于 guid 集合，滚动不影响多选
 * - **行尾「更多」菜单为全表单例**：命令式在按钮位置弹出，避免每行渲染一个菜单组件
 *
 * 收藏语义（favoriteMode）：
 * - 'toggle'（默认，搜索页）：♥ 图标随收藏状态切换，点击 emit toggle-favorite
 * - 'unfavorite'（收藏页）：列表均为已收藏，图标统一为「取消收藏」（描边心），点击 emit unfavorite
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import Scrollbar from './Scrollbar.vue'
import DropdownMenu from './DropdownMenu.vue'
import type { DropdownItem } from './DropdownMenu.vue'
import { fetchCoverUrl, getCachedPlaylists, playlistList, COVER_SIZE } from '../api/music'
import type { EntityRef, Track } from '../api/models'
import { buildTrackMenuItems } from '../utils/trackMenu'
import { usePlayerStore } from '../stores/player'
import { PauseIcon } from '../utils/playerUi'
import { SCROLL_THRESHOLD } from '../utils/paging'

import Play from '../assets/iconfont/play.svg?raw'
import Favorite from '../assets/iconfont/favorite.svg?raw'
import Unfavorite from '../assets/iconfont/unfavorite.svg?raw'
import More from '../assets/iconfont/more.svg?raw'
import DefaultSongIcon from '../assets/iconfont/defaultSong.svg?raw'

const props = withDefaults(
    defineProps<{
        tracks: Track[]
        loading?: boolean
        selectionMode?: boolean
        selectedIds?: Set<string>
        /** 批量模式表头「全部 N 首」的数量 */
        total?: number | null
        favoriteMode?: 'toggle' | 'unfavorite'
        /** 普通模式也常显「收藏」列（原版音乐库表头：收藏列常驻） */
        showFavoriteColumn?: boolean
        emptyText?: string
        skeletonCount?: number
        /** 还有下一页（触底加载；false 时不发 load-more） */
        hasMore?: boolean
        /** 正在加载下一页（避免重复触发） */
        loadingMore?: boolean
        /**
         * 数据源标识：变化时列表回到顶部。
         * 触底追加数据不能回顶，所以不再监听 tracks 本身；排序切换 / 换歌手 / 换风格
         * / 换专辑 / 换搜索词等「整列表替换」场景由页面把它拼进这个 key。
         */
        resetKey?: string | number
    }>(),
    {
        loading: false,
        selectionMode: false,
        selectedIds: () => new Set<string>(),
        total: null,
        favoriteMode: 'toggle',
        showFavoriteColumn: false,
        emptyText: '暂无内容',
        skeletonCount: 10,
        hasMore: false,
        loadingMore: false,
        resetKey: '',
    },
)

const emit = defineEmits<{
    play: [track: Track]
    'toggle-favorite': [track: Track]
    unfavorite: [track: Track]
    'toggle-select': [guid: string]
    'toggle-select-all': []
    'context-menu': [event: MouseEvent, track: Track]
    'menu-select': [item: DropdownItem, track: Track]
    /** 距底部 200px 内（虚拟滚动按行高换算）→ 请求下一页 */
    'load-more': []
}>()

const allSelected = computed(
    () => props.tracks.length > 0 && props.tracks.every((t) => props.selectedIds.has(t.guid)),
)

/* ==================== 播放状态（与首页曲目行同一套逻辑） ====================
   播放中行：封面槽位两态——默认等化条动画，行 hover 换成暂停图标（点击暂停/继续）；
   序号位 hover 的播放钮对当前曲目亦为暂停/继续（图标随播放态切换），无常显暂停钮。 */

const player = usePlayerStore()
const router = useRouter()

/** 专辑名点击：跳该曲目所属专辑详情页（必须 @click.stop，避免冒泡触发行播放） */
function openAlbum(albumGuid: string) {
    void router.push({ name: 'home-albums-detail', params: { albumId: albumGuid } })
}

/** 歌手名点击：跳对应歌手详情页（必须 @click.stop，避免冒泡触发行播放） */
function openArtist(artistGuid: string) {
    void router.push({ name: 'home-artists-detail', params: { artistId: artistGuid } })
}

/** 是否「正在播放」该行：guid 匹配且播放器处于播放态（暂停后本行恢复默认行样式） */
function isPlaying(track: Track): boolean {
    return track.guid === player.current?.guid && player.playing
}

/** 是否为当前曲目（含暂停态）：决定序号位点击是「暂停/继续」还是「播放」 */
function isCurrent(track: Track): boolean {
    return track.guid === player.current?.guid
}

/** 序号位点击：当前曲目 → 暂停/继续（不从头重播）；其他行 → 播放该曲目 */
function onIndexPlay(track: Track) {
    if (isCurrent(track)) void player.toggle()
    else emit('play', track)
}

/* ==================== 横向滚动最小宽度 ====================
 * 各列 min-width 之和（含 gap 与左右 padding）：窗口比它窄时表格横向滚动；
 * 窗口足够宽时仍由 minmax() 弹性列铺满，不出现多余滚动条。
 * 取值挂在 Scrollbar 的 view 层（wrap 的直接内容），由它撑开横向可滚动区。 */
const tableMinWidth = computed(() => {
    if (props.selectionMode) return '704px' // 48+160+120+48+72+88+72 + 6×12 + 24
    if (props.showFavoriteColumn) return '776px' // 48+160+120+48+72+88+72+60 + 7×12 + 24
    return '740px' // 48+160+120+72+88+72+84 + 6×12 + 24
})

/* ==================== 虚拟滚动 ==================== */

const ROW_H = 64
const OVERSCAN = 6

const scrollbarRef = ref<InstanceType<typeof Scrollbar> | null>(null)
const bodyScrollTop = ref(0)
const viewportH = ref(600)
let ro: ResizeObserver | null = null

function refreshViewport() {
    const el = scrollbarRef.value?.$el as HTMLElement | undefined
    if (el) viewportH.value = el.clientHeight || 600
}

onMounted(() => {
    refreshViewport()
    const el = scrollbarRef.value?.$el as HTMLElement | undefined
    if (el && typeof ResizeObserver !== 'undefined') {
        ro = new ResizeObserver(refreshViewport)
        ro.observe(el)
    }
})

onBeforeUnmount(() => {
    ro?.disconnect()
    ro = null
})

function onBodyScroll(payload: { scrollTop: number }) {
    bodyScrollTop.value = payload.scrollTop
    maybeLoadMore()
}

/* ==================== 触底加载（阈值 200px，按虚拟内容高度换算） ==================== */

/**
 * 剩余可滚动距离 = 全部行的虚拟总高 − 当前滚动位置 − 视口高。
 * 小于阈值即认为「快触底」，通知页面拉下一页；页面自身用 loadingMore 防重入。
 * 列表总高不足一屏时剩余为负，也会触发——正好自动把视口填满。
 */
function maybeLoadMore() {
    if (!props.hasMore || props.loading || props.loadingMore) return
    const contentH = props.tracks.length * ROW_H
    if (contentH - bodyScrollTop.value - viewportH.value <= SCROLL_THRESHOLD) emit('load-more')
}

/* 数据追加 / 视口变化后补一次检测（首屏数据不足一屏、或窗口放大） */
watch(
    [() => props.tracks.length, () => props.hasMore, () => props.loadingMore, viewportH],
    () => void nextTick(maybeLoadMore),
    { flush: 'post' },
)

const startIndex = computed(() => Math.max(0, Math.floor(bodyScrollTop.value / ROW_H) - OVERSCAN))
const endIndex = computed(() =>
    Math.min(props.tracks.length, Math.ceil((bodyScrollTop.value + viewportH.value) / ROW_H) + OVERSCAN),
)

const windowItems = computed(() => {
    const rows: { track: Track; index: number; top: number }[] = []
    for (let i = startIndex.value; i < endIndex.value; i++) {
        const track = props.tracks[i]
        if (track) rows.push({ track, index: i, top: i * ROW_H })
    }
    return rows
})

/** 数据源切换（排序 / 换歌手 / 换风格 / 换专辑 / 换搜索词）→ 回到顶部。
 *  注意不能监听 tracks：触底追加会换数组引用，那样子列表每加载一页就跳回顶部。 */
watch(
    () => props.resetKey,
    () => {
        bodyScrollTop.value = 0
        void nextTick(() => scrollbarRef.value?.setScrollTop(0))
    },
)

/* ==================== 行交互（事件委托：全表 1 个监听，避免每行绑定） ==================== */

function trackFromEvent(e: MouseEvent): Track | null {
    const el = (e.target as HTMLElement | null)?.closest('.track-row-slot')
    const guid = el?.getAttribute('data-guid')
    if (!guid) return null
    return props.tracks.find((t) => t.guid === guid) ?? null
}

function onBodyClick(e: MouseEvent) {
    // 行内按钮（选择圈/收藏/更多/播放）均已 stop 传播，这里只会命中行空白区域
    const track = trackFromEvent(e)
    if (!track) return
    if (props.selectionMode) emit('toggle-select', track.guid)
    else emit('play', track)
}

function onBodyContextMenu(e: MouseEvent) {
    const track = trackFromEvent(e)
    if (track) emit('context-menu', e, track)
}

/* ==================== 行尾「更多」菜单（全表单例） ==================== */

/** 「添加到歌单」子菜单数据：直接读全局单一数据源（新建/删除歌单后自动更新） */
async function loadPlaylists() {
    try {
        await getCachedPlaylists()
    } catch (e) {
        console.error('[track-table] load playlists failed:', e)
    }
}

function menuItemsFor(track: Track): DropdownItem[] {
    return buildTrackMenuItems(track, playlistList.value)
}

const rowMenuRef = ref<InstanceType<typeof DropdownMenu> | null>(null)
const rowMenuTrack = ref<Track | null>(null)
const rowMenuItems = computed<DropdownItem[]>(() =>
    rowMenuTrack.value ? menuItemsFor(rowMenuTrack.value) : [],
)

async function openRowMenu(e: MouseEvent, track: Track) {
    e.stopPropagation()
    // 注意：await 之后 e.currentTarget 会被浏览器清空，必须先行取值
    const rect = (e.currentTarget as HTMLElement | null)?.getBoundingClientRect()
    if (!rect) return
    rowMenuTrack.value = track
    await nextTick()
    rowMenuRef.value?.openAt(rect.right, rect.bottom + 4, 'right')
}

function onRowMenuSelect(item: DropdownItem) {
    if (rowMenuTrack.value) emit('menu-select', item, rowMenuTrack.value)
}

/* ==================== 收藏按钮 ==================== */

function onFavClick(track: Track) {
    if (props.favoriteMode === 'unfavorite') {
        emit('unfavorite', track)
        return
    }
    emit('toggle-favorite', track)
}

/* ==================== 封面 ==================== */

const covers = ref<Record<string, string>>({})

function loadCovers() {
    for (const t of props.tracks) {
        if (covers.value[t.guid]) continue
        const coverId = t.coverId || t.album?.coverId
        if (!coverId) continue
        void fetchCoverUrl(coverId, COVER_SIZE.Small).then((url) => {
            if (url) covers.value[t.guid] = url
        })
    }
}

watch(() => props.tracks, loadCovers, { immediate: true, deep: false })

/* ==================== 格式化 ==================== */

/**
 * 有效歌手（仅有名字的）——逐个渲染用：有 guid 的渲染成可点跳详情，无 guid 的为纯文本。
 * 过滤规则与旧 fmtArtists 一致（忽略无名歌手）；分隔符与间距保持「 / 」观感。
 */
function namedArtists(artists?: EntityRef[]): EntityRef[] {
    return (artists ?? []).filter((a) => a.name)
}

function fmtDuration(ms: number): string {
    const total = Math.max(0, Math.round(ms / 1000))
    return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`
}

function fmtSize(t: Track): string {
    const bytes = t.audioSpec?.size
    if (bytes == null || bytes <= 0) return '-'
    return `${(bytes / 1024 / 1024).toFixed(1)} MB`
}

function fmtFormat(t: Track): string {
    const format = t.audioSpec?.format
    return format ? format.toUpperCase() : '-'
}
</script>

<template>
    <div class="track-table">
        <!-- 外层：横向滚动容器（表头与行内容同处一个水平滚动区 → 横向滚动天然同步）。
             纵向仍由内层 Scrollbar 承担（虚拟滚动逻辑不变），内层 wrap 无横向溢出，
             横向滚轮/触控板手势会冒泡到本层。 -->
        <Scrollbar class="track-table-x" :view-style="{ height: '100%', minWidth: tableMinWidth }">
            <div class="track-inner">
                <div class="track-head"
                    :class="{ 'is-select-mode': selectionMode, 'has-fav-col': !selectionMode && showFavoriteColumn }">
                    <template v-if="selectionMode">
                        <span class="col-index">
                            <button type="button" class="select-circle" :class="{ 'is-selected': allSelected }"
                                :aria-label="allSelected ? '取消全选' : '全选'" tabindex="-1"
                                @click.stop="emit('toggle-select-all')">
                                <svg v-if="allSelected" viewBox="0 0 24 24" width="10" height="10" fill="none"
                                    stroke="currentColor" stroke-width="3" stroke-linecap="round"
                                    stroke-linejoin="round" aria-hidden="true">
                                    <path d="M4 12.5l5 5L20 6.5" />
                                </svg>
                            </button>
                        </span>
                        <span class="col-song">全部 {{ total ?? 0 }} 首</span>
                        <span class="col-album">专辑</span>
                        <span class="col-fav">收藏</span>
                        <span class="col-duration">时长</span>
                        <span class="col-size">大小</span>
                        <span class="col-format">格式</span>
                    </template>
                    <template v-else>
                        <span class="col-index">#</span>
                        <span class="col-song">歌曲</span>
                        <span class="col-album">专辑</span>
                        <span v-if="showFavoriteColumn" class="col-fav">收藏</span>
                        <span class="col-duration">时长</span>
                        <span class="col-size">大小</span>
                        <span class="col-format">格式</span>
                        <span class="col-actions"></span>
                    </template>
                </div>

                <!-- 表格体：内部纵向滚动 + 虚拟窗口渲染 -->
                <Scrollbar ref="scrollbarRef" class="track-body" @scroll="onBodyScroll" @click="onBodyClick"
                    @contextmenu.prevent="onBodyContextMenu">
                    <template v-if="loading">
                        <div v-for="i in skeletonCount" :key="`sk-${i}`" class="track-row track-row--skeleton"
                            aria-hidden="true">
                            <span class="sk sk-index skeleton-shimmer"></span>
                            <span class="col-song">
                                <span class="sk sk-song-cover skeleton-shimmer"></span>
                                <span class="sk-lines">
                                    <span class="sk sk-line skeleton-shimmer" style="width: 58%"></span>
                                    <span class="sk sk-line skeleton-shimmer" style="width: 34%"></span>
                                </span>
                            </span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 68%"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 55%"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 62%"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 58%"></span>
                            <span class="col-actions"><span class="sk sk-cover skeleton-shimmer"></span></span>
                        </div>
                    </template>
                    <div v-else-if="tracks.length === 0" class="block-empty">{{ emptyText }}</div>
                    <div v-else class="track-body-virtual" :style="{ height: `${tracks.length * ROW_H}px` }">
                        <div v-for="item in windowItems" :key="item.track.guid" class="track-row-slot"
                            :data-guid="item.track.guid" :style="{ transform: `translateY(${item.top}px)` }">
                            <div class="track-row ds-play-host" :class="{
                                'is-select-mode': selectionMode,
                                'has-fav-col': !selectionMode && showFavoriteColumn,
                                'is-selected': selectionMode && selectedIds.has(item.track.guid),
                                'is-playing': isPlaying(item.track),
                            }">
                                <span class="col-index">
                                    <template v-if="selectionMode">
                                        <button type="button" class="select-circle"
                                            :class="{ 'is-selected': selectedIds.has(item.track.guid) }"
                                            :aria-label="selectedIds.has(item.track.guid) ? '取消选择' : '选择'" tabindex="-1"
                                            @click.stop="emit('toggle-select', item.track.guid)">
                                            <svg v-if="selectedIds.has(item.track.guid)" viewBox="0 0 24 24" width="10"
                                                height="10" fill="none" stroke="currentColor" stroke-width="3"
                                                stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                                <path d="M4 12.5l5 5L20 6.5" />
                                            </svg>
                                        </button>
                                    </template>
                                    <template v-else>
                                        <span class="index-num">{{ String(item.index + 1).padStart(2, '0') }}</span>
                                        <!-- 序号位 hover 播放钮：播放中行的当前曲目点击为暂停/继续（图标随之切换，无常显暂停钮） -->
                                        <button type="button"
                                            class="index-play ds-play-btn ds-play-btn--plain ds-play-btn--md"
                                            :aria-label="isPlaying(item.track) ? '暂停' : '播放'" tabindex="-1"
                                            @click.stop="onIndexPlay(item.track)">
                                            <span v-html="isPlaying(item.track) ? PauseIcon : Play"></span>
                                        </button>
                                    </template>
                                </span>
                                <span class="col-song">
                                    <span class="song-cover">
                                        <img v-if="covers[item.track.guid]" :src="covers[item.track.guid]" alt=""
                                            draggable="false" />
                                        <span v-else class="song-cover-fallback" v-html="DefaultSongIcon"></span>
                                        <!-- 播放中：封面槽位两态——默认等化条动画，行 hover 换成暂停图标 -->
                                        <span v-if="isPlaying(item.track)" class="song-cover-playing"
                                            aria-hidden="true">
                                            <span></span><span></span><span></span>
                                        </span>
                                        <button v-if="isPlaying(item.track)" type="button"
                                            class="song-cover-pause ds-play-btn ds-play-btn--mask ds-play-btn--md"
                                            aria-label="暂停" tabindex="-1" @click.stop="player.toggle()">
                                            <span v-html="PauseIcon"></span>
                                        </button>
                                    </span>
                                    <span class="song-meta">
                                        <span class="song-title">{{ item.track.title }}</span>
                                        <!-- 歌手名逐个渲染：有 guid 的可点跳歌手详情（@click.stop 不触发行播放） -->
                                        <span class="song-artists">
                                            <template v-if="namedArtists(item.track.artists).length">
                                                <template v-for="(a, i) in namedArtists(item.track.artists)"
                                                    :key="a.guid || i">
                                                    <span v-if="i > 0" class="artist-sep"> / </span>
                                                    <span v-if="a.guid" class="artist-link" role="button" tabindex="-1"
                                                        @click.stop="openArtist(a.guid)">{{ a.name }}</span>
                                                    <span v-else>{{ a.name }}</span>
                                                </template>
                                            </template>
                                            <span v-else>未知歌手</span>
                                        </span>
                                    </span>
                                </span>
                                <!-- 专辑名：有名字时可点跳该曲目所属专辑详情（@click.stop 不触发行播放），无名则为占位 -->
                                <span v-if="item.track.album && item.track.album.name" class="col-album col-link"
                                    role="button" tabindex="-1" @click.stop="openAlbum(item.track.album.guid)">{{
                                        item.track.album.name }}</span>
                                <span v-else class="col-album">{{ item.track.album?.name || '-' }}</span>
                                <span v-if="selectionMode || showFavoriteColumn" class="col-fav">
                                    <button type="button" class="fav-button"
                                        :class="{ 'is-fav': item.track.isFavorite }"
                                        :aria-label="favoriteMode === 'unfavorite' ? '取消收藏' : item.track.isFavorite ? '取消收藏' : '收藏'"
                                        tabindex="-1" @click.stop="onFavClick(item.track)">
                                        <span v-html="item.track.isFavorite ? Favorite : Unfavorite"></span>
                                    </button>
                                </span>
                                <span class="col-duration">{{ fmtDuration(item.track.duration) }}</span>
                                <span class="col-size">{{ fmtSize(item.track) }}</span>
                                <span class="col-format">{{ fmtFormat(item.track) }}</span>
                                <span v-if="!selectionMode" class="col-actions">
                                    <span class="track-actions" @click.stop>
                                        <button type="button" class="track-action-fav" v-if="!showFavoriteColumn"
                                            :class="{ 'is-fav': favoriteMode === 'toggle' && item.track.isFavorite }"
                                            :aria-label="favoriteMode === 'unfavorite' ? '取消收藏' : item.track.isFavorite ? '取消收藏' : '收藏'"
                                            tabindex="-1" @click.stop="onFavClick(item.track)">
                                            <span
                                                v-html="favoriteMode === 'unfavorite' ? Unfavorite : item.track.isFavorite ? Favorite : Unfavorite"></span>
                                        </button>
                                        <!-- 更多：命令式菜单（全表单例，避免每行一个菜单组件） -->
                                        <span class="track-action-more" role="button" aria-label="更多操作" tabindex="-1"
                                            @click.stop="openRowMenu($event, item.track)" v-html="More"></span>
                                    </span>
                                </span>
                            </div>
                        </div>
                    </div>
                </Scrollbar>
            </div>
        </Scrollbar>

        <!-- 行尾「更多」菜单（全表单例；触发器隐藏，仅复用弹层） -->
        <DropdownMenu ref="rowMenuRef" class="row-menu-singleton" :items="rowMenuItems" placement="bottom-end"
            :min-width="180" @select="onRowMenuSelect" @before-open="loadPlaylists">
            <span />
        </DropdownMenu>
    </div>
</template>

<style scoped>
/* 单例菜单触发器：不占布局（弹层 Teleport 到 body） */
.row-menu-singleton {
    position: absolute;
    width: 0;
    height: 0;
    overflow: hidden;
}

.track-table {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
}

/* 外层横向滚动容器：占满表格剩余高度，横向滚动条落在表格底部（组件 wrap overflow:hidden，
   自绘滑块绝对定位在容器内，不会被裁掉） */
.track-table-x {
    flex: 1;
    min-height: 0;
}

/* 水平内容层：表头 + 行内容同处其中 → 横向滚动天然同步；
   高度撑满 wrap，内层纵向虚拟滚动才有确定的视口高度（minWidth 由 view-style 传入） */
.track-inner {
    display: flex;
    flex-direction: column;
    height: 100%;
}

.track-head,
.track-row {
    display: grid;
    /* 固定列给 min-width，歌曲/专辑列用 minmax 弹性伸展（宽窗口吸收剩余空间，窄窗口不塌陷） */
    grid-template-columns: 48px minmax(160px, 2fr) minmax(120px, 1.4fr) 72px 88px 72px 84px;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
}

.track-head.is-select-mode,
.track-row.is-select-mode {
    grid-template-columns: 48px minmax(160px, 2fr) minmax(120px, 1.4fr) 48px 72px 88px 72px;
}

/* 普通模式 + 常显收藏列（含行尾操作列） */
.track-head.has-fav-col,
.track-row.has-fav-col {
    grid-template-columns: 48px minmax(160px, 2fr) minmax(120px, 1.4fr) 48px 72px 88px 72px 60px;
}

.track-head {
    flex: none;
    height: 40px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.45);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
}

.track-head.is-select-mode .col-song {
    color: rgba(255, 255, 255, 0.6);
}

/* 表格体：内部滚动容器（flex 填充剩余高度） */
.track-body {
    flex: 1;
    min-height: 0;
}

.track-body-virtual {
    position: relative;
}

/* 虚拟行槽：绝对定位 + translateY，宽随表格 */
.track-row-slot {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 64px;
    padding: 2px;
}

.track-row {
    height: 62px;
    border-radius: 10px;
    cursor: pointer;
    transition: background-color 0.15s;
}

.track-row:hover {
    background: rgba(255, 255, 255, 0.06);
}

/* 播放中：保持高亮（等价 hover 底色），暂停后自动回到默认行样式 */
.track-row.is-playing {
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
/* 序号位播放钮：位置/显隐/视觉全部由 main.css 的 .ds-play-btn--plain 提供 */
.track-row:hover .index-num {
    visibility: hidden;
}

/* 播放中行：序号位 hover 播放钮图标切为暂停（点击=暂停/继续），无常显暂停钮 */

/* ==================== 当前播放行：封面等化条（与首页曲目行同一套观感） ====================
   播放中行在封面叠加三根跳动条；行 hover 时让位给同槽位的暂停图标
   （`.song-cover-pause`，遮罩式按钮默认 opacity:0，宿主 hover 时才显现）。 */
.song-cover-playing {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 3px;
    background: rgba(0, 0, 0, 0.35);
    pointer-events: none;
    transition: opacity 0.15s;
}

/* 封面暂停钮（同槽位第二态）：盖在等化条之上 */
.song-cover-pause {
    z-index: 2;
}

/* 行 hover：等化条让位，同槽位换成暂停图标 */
.track-row:hover .song-cover-playing {
    display: none;
}

.song-cover-playing span {
    width: 3px;
    height: 14px;
    border-radius: 2px;
    background: var(--ds-accent-red);
    animation: track-table-eq 0.9s ease-in-out infinite;
}

.song-cover-playing span:nth-child(2) {
    animation-delay: 0.15s;
}

.song-cover-playing span:nth-child(3) {
    animation-delay: 0.3s;
}

@keyframes track-table-eq {

    0%,
    100% {
        transform: scaleY(0.35);
    }

    50% {
        transform: scaleY(1);
    }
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

/* 专辑名 / 歌手名可点击（跳详情）：仅 hover 时变亮 + 下划线，克制、与表格风格一致；
   长名字沿用各自列的省略样式（.col-album / .song-artists 的 nowrap + ellipsis） */
.col-link,
.artist-link {
    cursor: pointer;
}

.col-link:hover,
.artist-link:hover {
    color: rgba(255, 255, 255, 0.92);
    text-decoration: underline;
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

/* ==================== 行尾操作区（收藏 + 更多） ==================== */

.track-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.15s;
}

/* hover 行、播放中行（保持 hover 观感），或菜单打开时保持可见 */
.track-row:hover .track-actions,
.track-row.is-playing .track-actions,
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
    cursor: pointer;
    transition: color 0.15s, background-color 0.15s, transform 0.12s;
}

/* 收藏钮：未收藏 = 跟随当前位置字体色；已收藏 = 主题色（见 .is-fav） */
.track-action-fav {
    color: inherit;
}

.track-action-fav :deep(svg),
.track-action-more :deep(svg) {
    width: 16px;
    height: 16px;
}

.track-action-fav:active,
.track-action-more:active {
    transform: scale(0.92);
}

/* 已收藏：主题色实心 */
.track-action-fav.is-fav {
    color: var(--ds-accent-red);
}

.track-action-fav.is-fav:hover {
    color: var(--ds-accent-red-bright);
}

/* 更多：白色图标（透明底） */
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
    color: inherit;
    cursor: pointer;
    transition: color 0.15s, transform 0.12s;
}

.fav-button :deep(svg) {
    width: 16px;
    height: 16px;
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
