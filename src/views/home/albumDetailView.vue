<template>
    <div class="album-detail-view">
            <div class="detail-content">
                <!-- 头部（对齐原版截图）：左封面 + 右「专辑」小标 / 大标题 / 元信息 / 按钮组 -->
                <div class="detail-header">
                    <div class="album-cover">
                        <img v-if="cover" :src="cover" alt="" draggable="false" />
                        <span v-else class="cover-fallback" v-html="AlbumsIcon"></span>
                    </div>
                    <div class="detail-info">
                        <div class="eyebrow">专辑</div>
                        <h1 class="detail-title">{{ album?.name ?? '专辑' }}</h1>
                        <div class="detail-meta">{{ metaText }}</div>

                        <div v-if="!selectionMode" class="detail-actions">
                            <button type="button" class="pill" @click="playAll">
                                <span v-html="Play" class="pill-icon"></span>
                                <span>播放全部</span>
                            </button>
                            <button type="button" class="icon-btn" aria-label="多选" tabindex="-1"
                                @click="enterSelectionMode">
                                <span class="icon-slot" v-html="Multiple"></span>
                            </button>
                            <DropdownMenu :items="sortMenuItems" placement="bottom-start" :min-width="160"
                                @select="onSortSelect">
                                <span class="icon-btn" role="button" aria-label="排序" tabindex="-1">
                                    <span class="icon-slot" v-html="SortIcon"></span>
                                </span>
                            </DropdownMenu>
                        </div>
                        <!-- 批量模式 -->
                        <div v-else class="detail-actions">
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
                        </div>
                    </div>
                </div>

                <!-- 歌曲表（公共组件，收藏列常显） -->
                <TrackTable class="fill-table" :tracks="sortedTracks" :loading="loading" :selection-mode="selectionMode"
                    :selected-ids="selectedIds" :total="trackTotal ?? album?.trackCount ?? tracks.length"
                    :has-more="hasMore" :loading-more="loadingMore"
                    :reset-key="`${albumId}|${sortField}|${sortOrder}`"
                    :show-favorite-column="true" empty-text="该专辑暂无歌曲" @play="playTrack"
                    @toggle-favorite="toggleFavorite" @toggle-select="toggleSelect" @load-more="loadMore"
                    @toggle-select-all="toggleSelectAll" @context-menu="openTrackMenu"
                    @menu-select="onMenuSelect" />
            </div>

        <!-- 行右键菜单 -->
        <TrackContextMenu :open="ctxMenu.open" :position="{ x: ctxMenu.x, y: ctxMenu.y }" :track="ctxMenu.track"
            @close="closeTrackMenu" @action="onTrackContextAction" />
    </div>
</template>

<script setup lang="ts">
/**
 * 专辑详情页（/home/albums/:albumId，对齐原版截图）：
 * - 头部：左封面 + 「专辑」小标 + 大标题 + 元信息（歌手 · 发行年份 · N 首歌）+ 按钮组（播放全部/多选/排序）
 * - 歌曲表复用公共 trackTable（收藏列常显）、批量模式与右键菜单同其他页面
 * - 数据：albumApi.detail（兜底 albumApi.list 中的项）+ trackApi.albumDetailList
 */
import { computed, ref, watch } from 'vue'
import { albumApi, trackApi, fetchCoverUrl, COVER_SIZE } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import DropdownMenu from '../../components/DropdownMenu.vue'
import TrackTable from '../../components/trackTable.vue'
import TrackContextMenu from '../../components/trackContextMenu.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import type { Album, Track } from '../../api/models'
import { handleTrackMenuAction, toggleTrackFavorite } from '../../utils/trackMenu'
import { usePagedList } from '../../utils/paging'

import Play from '../../assets/iconfont/play.svg?raw'
import Multiple from '../../assets/iconfont/multiple.svg?raw'
import SortIcon from '../../assets/iconfont/sort.svg?raw'
import ListIcon from '../../assets/iconfont/list.svg?raw'
import LibraryIcon from '../../assets/iconfont/library.svg?raw'
import AlbumsIcon from '../../assets/iconfont/albums.svg?raw'

const props = defineProps<{ albumId: string }>()

/* 菜单勾选标记（未选中项 opacity:0 占位对齐） */
const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

/* ==================== 数据（专辑信息 + 曲目分页/触底加载） ==================== */

const album = ref<Album | null>(null)
const cover = ref<string | null>(null)

const {
    items: tracks,
    total: trackTotal,
    loading,
    loadingMore,
    hasMore,
    reload: loadTracks,
    loadMore,
} = usePagedList<Track>({
    // 单张专辑曲目通常一页即可（用户指定 size 120），超出才触底追加
    pageSize: 120,
    fetchPage: (page, size) => trackApi.albumDetailList({ albumGUID: props.albumId, page, size }),
    onError: (e) => message.error(e instanceof ApiError ? e.message : '加载专辑详情失败'),
})

async function loadDetail() {
    album.value = null
    cover.value = null
    void loadTracks()
    try {
        album.value = (await albumApi.detail({ guid: props.albumId }).catch(() => null)) ?? null
        cover.value = album.value?.coverId
            ? await fetchCoverUrl(album.value.coverId, COVER_SIZE.Medium)
            : null
    } catch (e) {
        console.error('[album-detail] load album failed:', e)
    }
}

watch(() => props.albumId, loadDetail, { immediate: true })

/* ==================== 元信息 ==================== */

const metaText = computed(() => {
    if (!album.value) return ''
    const parts: string[] = []
    const names = (album.value.artists ?? []).map((a) => a.name).filter(Boolean)
    if (names.length) parts.push(names.join(' / '))
    if (album.value.originalReleaseYear) parts.push(`${album.value.originalReleaseYear} 年发行`)
    const count = album.value.trackCount ?? tracks.value.length
    parts.push(`${count} 首歌`)
    return parts.join(' · ')
})

/* ==================== 排序（按序号 / 按标题，对齐原版专辑详情菜单） ==================== */

const sortField = ref<'index' | 'title'>('index')
const sortOrder = ref<'asc' | 'desc'>('asc')

const sortMenuItems = computed<DropdownItem[]>(() => [
    { key: 'field:index', label: '按序号', icon: sortField.value === 'index' ? CheckIcon : CheckIconGhost },
    { key: 'field:title', label: '按标题', icon: sortField.value === 'title' ? CheckIcon : CheckIconGhost },
    { key: 'sort-divider', label: '', divider: true },
    { key: 'order:asc', label: '升序', icon: sortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'order:desc', label: '降序', icon: sortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

function onSortSelect(item: DropdownItem) {
    if (item.key.startsWith('field:')) {
        sortField.value = item.key.slice(6) as 'index' | 'title'
        return
    }
    if (item.key.startsWith('order:')) {
        sortOrder.value = item.key.slice(6) as 'asc' | 'desc'
    }
}

const sortedTracks = computed(() => {
    if (sortField.value === 'index') {
        // 按序号：保持服务端返回的曲目顺序（降序则反转）
        const arr = [...tracks.value]
        return sortOrder.value === 'asc' ? arr : arr.reverse()
    }
    const factor = sortOrder.value === 'asc' ? 1 : -1
    return [...tracks.value].sort((a, b) => a.title.localeCompare(b.title, 'zh') * factor)
})

/* ==================== 收藏 / 批量 / 菜单 ==================== */

function toggleFavorite(track: Track) {
    void toggleTrackFavorite(track)
}

const selectionMode = ref(false)
const selectedIds = ref(new Set<string>())

const allSelected = computed(
    () => sortedTracks.value.length > 0 && sortedTracks.value.every((t) => selectedIds.value.has(t.guid)),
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
    selectedIds.value = allSelected.value ? new Set() : new Set(sortedTracks.value.map((t) => t.guid))
}

function playSelected() {
    console.info(`[album-detail] play selected: ${selectedCount.value} tracks`)
}

function addSelectedToQueue() {
    console.info(`[album-detail] add selected to queue: ${selectedCount.value} tracks`)
}

function addSelectedToPlaylist() {
    console.info(`[album-detail] add selected to playlist: ${selectedCount.value} tracks`)
}

const ctxMenu = ref({ open: false, x: 0, y: 0, track: null as Track | null })

function openTrackMenu(e: MouseEvent, track: Track) {
    ctxMenu.value = { open: true, x: e.clientX, y: e.clientY, track }
}

function closeTrackMenu() {
    ctxMenu.value = { ...ctxMenu.value, open: false }
}

async function onMenuSelect(item: DropdownItem, track: Track) {
    const handled = await handleTrackMenuAction(item, track)
    if (handled) return
    if (item.key === 'play') {
        playTrack(track)
        return
    }
    console.info(`[album-detail] track menu action: ${item.key}`, track)
}

function onTrackContextAction(payload: { action: string; track: Track }) {
    if (payload.action === 'play') {
        playTrack(payload.track)
        return
    }
    console.info(`[album-detail] track context action: ${payload.action}`, payload.track)
}

/* ==================== 播放占位（待播放器 store） ==================== */

function playAll() {
    console.info(`[album-detail] play all: ${tracks.value.length} tracks`)
}

function playTrack(track: Track) {
    console.info(`[album-detail] play track: ${track.title} (${track.guid})`)
}
</script>

<style scoped>
.album-detail-view {
    display: flex;
    width: 100%;
    height: 100%;
    flex-direction: column;
    overflow: hidden;
}

.detail-content {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 24px;
    padding: 28px 40px 40px;
}

/* 头部：左封面 + 右信息/按钮组 */
.detail-header {
    display: flex;
    align-items: flex-end;
    gap: 28px;
}

.album-cover {
    position: relative;
    display: flex;
    width: 200px;
    height: 200px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.07);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.3);
}

.album-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.cover-fallback {
    display: inline-flex;
    font-size: 48px;
    color: rgba(255, 255, 255, 0.3);
}

.cover-fallback :deep(svg) {
    width: 48px;
    height: 48px;
}

.detail-info {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 4px;
}

/* 「专辑」小标（次级色） */
.eyebrow {
    font-size: 12px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.45);
}

.detail-title {
    margin: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 30px;
    font-weight: 600;
    line-height: 38px;
    color: #fff;
}

.detail-meta {
    font-size: 13px;
    color: rgba(255, 255, 255, 0.6);
}

.detail-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 12px;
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

/* 表格填充剩余高度（内部滚动 + 虚拟滚动） */
.fill-table {
    flex: 1;
    min-height: 0;
}
</style>
