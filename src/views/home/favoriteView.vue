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

            <!-- 曲目表格（公共组件；收藏页语义：收藏按钮=取消收藏） -->
            <TrackTable class="fill-table" :tracks="tracks" :loading="loading" :selection-mode="selectionMode"
                :selected-ids="selectedIds" :total="totals.track" favorite-mode="unfavorite"
                :has-more="hasMore" :loading-more="loadingMore" :reset-key="`${sortField}|${sortOrder}`"
                empty-text="暂无收藏，去歌曲列表添加吧" @play="playTrack" @unfavorite="onUnfavorite" @toggle-select="toggleSelect"
                @toggle-select-all="toggleSelectAll" @load-more="loadMore" @context-menu="openTrackMenu"
                @menu-select="onMenuSelect" />
        </div>

        <!-- 行右键菜单（独立组件，与「更多」同菜单） -->
        <TrackContextMenu :open="ctxMenu.open" :position="{ x: ctxMenu.x, y: ctxMenu.y }" :track="ctxMenu.track"
            unfavorite-as-action @close="closeTrackMenu" @action="onTrackContextAction" />
    </div>
</template>

<script setup lang="ts">
/**
 * 收藏页 —— 复刻原版 /favorites（chunk C7Eq6TX1 的 ne 列表逻辑）：
 * - favoriteTrackApi.list 分页（100 条/页，触底加载；sort=createdAt|title,asc|desc 走服务端），标题「收藏 + 数量」
 * - 表格与搜索页歌曲 tab 同形态：编号 hover 播放、行尾 ♥ 收藏（真实切换，乐观更新 +
 *   toast，行保留仅状态变化，对齐原版 setQueryData 行为）+ 右键菜单
 * - 批量模式：全选圈/行选择圈/常显收藏列/播放·加入播放列表（追加队列尾部）·添加到歌单（歌单子菜单）·完成
 * - 排序：按收藏日期 createdAt / 按歌曲名 title（服务端 sort），切换后重查第一页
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
import { useBatchTrackActions } from '../../utils/useBatchTrackActions'
import { usePlayerStore } from '../../stores/player'
import { usePagedList } from '../../utils/paging'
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

const player = usePlayerStore()

/* ==================== 数据（分页 + 触底加载） ==================== */

/* 排序状态（fetchPage 依赖，须在其声明前定义） */
const sortField = ref<'favoriteAt' | 'title'>('favoriteAt')
const sortOrder = ref<'asc' | 'desc'>('desc')

const {
    items: tracks,
    total: favoriteTotal,
    loading,
    loadingMore,
    hasMore,
    reload: loadFavorites,
    loadMore,
} = usePagedList<Track>({
    fetchPage: (page, size) =>
        favoriteTrackApi.list({ page, size, sort: { field: sortField.value, order: sortOrder.value } }),
    onError: (e) => message.error(e instanceof ApiError ? e.message : '加载收藏失败'),
})

/** 头部「共 N 首歌曲」+ 批量表头「全部 N 首」 */
const totals = computed(() => ({ track: favoriteTotal.value }))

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

/* 排序：字段（按收藏日期 createdAt / 按歌曲名 title，原版 FavoriteTrack 排序表）+ 方向，当前项打勾 */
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

/** 清除失效收藏曲目：先取失效数量（GET purge-track-count）→ 有失效再执行清除（POST purge-track），按数量提示 */
async function purgeUnavailable() {
    try {
        const { total } = await favoriteTrackApi.purgeTrackCount()
        if (total > 0) {
            // 计数接口只返回数量，真正删除走 purge-track（与 aside 的清除失效歌曲同一套配对写法）
            await favoriteTrackApi.purgeTrack()
            message.success(`已清除 ${total} 首失效歌曲`)
        } else {
            message.info('此列表没有失效歌曲')
        }
        void loadFavorites()
    } catch (e) {
        message.error(e instanceof ApiError ? e.message : '操作失败，请重试')
    }
}

/**
 * 随机播放：切到随机模式，并以随机首曲播放当前页面已拉取（含已翻页）的全部收藏曲目。
 * store 的随机只在「下一曲」时乱序，故这里额外传入随机 start 保证首曲也是随机。
 */
function playShuffle() {
    const list = tracks.value
    if (!list.length) return
    player.setPlayMode('random')
    const start = Math.floor(Math.random() * list.length)
    void player.playAll(list, start)
}

/* ==================== 取消收藏（收藏页语义：取消后从列表移除） ==================== */

const unfavoriting = new Set<string>()

async function onUnfavorite(track: Track) {
    if (unfavoriting.has(track.guid)) return
    unfavoriting.add(track.guid)
    try {
        await favoriteTrackApi.delete({ trackGUID: track.guid })
        tracks.value = tracks.value.filter((t) => t.guid !== track.guid)
        // 取消收藏后总数同步减 1（total 参与 hasMore 判断，不能只改本地列表长度）
        favoriteTotal.value = Math.max(0, (favoriteTotal.value ?? tracks.value.length + 1) - 1)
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

/* 多选批量：加入播放列表 + 添加到歌单（歌单子菜单 / 新建歌单）—— 与最近页共用同一实现 */
const { playSelected, addSelectedToQueue, multiPlaylistItems, loadPlaylists, onMultiPlaylistSelect } = useBatchTrackActions({
    tracks,
    selectedIds,
    logTag: '[favorites]',
})

/* ==================== 更多菜单 / 右键菜单 ==================== */

/**
 * 处理公共能力（handleTrackMenuAction）未接管的动作：
 * play → 在当前列表内播放该曲目；其余动作仅记录日志
 * （查看专辑 / 查看歌手 / 歌曲信息 已由公共能力内部统一处理）。
 */
function runFallbackAction(action: string, track: Track) {
    if (action === 'play') {
        playTrack(track)
        return
    }
    console.info(`[favorites] track menu action: ${action}`, track)
}

/** 更多按钮的菜单动作：取消收藏走「移出列表」语义，其余共享处理 */
async function onMenuSelect(item: DropdownItem, track: Track) {
    if (item.key === 'favorite') {
        void onUnfavorite(track)
        return
    }
    const handled = await handleTrackMenuAction(item, track)
    if (handled) return
    runFallbackAction(item.key, track)
}

/** 右键菜单（TrackContextMenu 内部处理收藏/加歌单）上抛的动作 */
function onTrackContextAction(payload: { action: string; track: Track }) {
    if (payload.action === 'favorite') {
        // 收藏页语义：取消收藏即从列表移除
        void onUnfavorite(payload.track)
        return
    }
    runFallbackAction(payload.action, payload.track)
}

const ctxMenu = ref({ open: false, x: 0, y: 0, track: null as Track | null })

function openTrackMenu(e: MouseEvent, track: Track) {
    ctxMenu.value = { open: true, x: e.clientX, y: e.clientY, track }
}

function closeTrackMenu() {
    ctxMenu.value = { ...ctxMenu.value, open: false }
}

/* ==================== 播放 ==================== */

/** 播放全部：只播当前已拉取的收藏曲目（不再全量分页拉取） */
function playAll() {
    if (tracks.value.length) void player.playAll(tracks.value)
}

/** 行播放：在当前列表内播放该曲目 */
function playTrack(track: Track) {
    void player.playTrack(track, tracks.value)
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

    * {
        user-select: none;
        -webkit-user-select: none;
    }
}

.fav-content {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    padding: 20px;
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
    align-items: center;
    gap: 24px;
}

.fav-cover {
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

/* 心形随封面等比缩放（76 / 200 = 0.38） */
.fav-cover-heart {
    position: relative;
    z-index: 1;
    display: inline-flex;
    font-size: calc(var(--ds-header-image-size) * 0.38);
    color: rgba(255, 255, 255, 0.9);
    filter: drop-shadow(0 6px 16px rgba(0, 0, 0, 0.25));
}

.fav-cover-heart :deep(svg) {
    width: calc(var(--ds-header-image-size) * 0.38);
    height: calc(var(--ds-header-image-size) * 0.38);
}

.fav-header-info {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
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
