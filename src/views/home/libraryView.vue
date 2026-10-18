<template>
    <div class="library-view">
            <div class="library-content">
                <!-- 头部（对齐原版截图）：左标题/副标题，右按钮组（随机漫游 / 排序 / 多选） -->
                <div class="library-header">
                    <div class="library-header-info">
                        <h1 class="library-heading">音乐库</h1>
                        <div class="library-sub">共 {{ total ?? 0 }} 首歌</div>
                    </div>

                    <div class="toolbar">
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
                            <button type="button" class="pill pill--primary" @click="playShuffle">
                                <span v-html="Play" class="pill-icon"></span>
                                <span>随机漫游</span>
                            </button>
                            <DropdownMenu :items="sortMenuItems" placement="bottom-end" :min-width="160"
                                @select="onSortSelect">
                                <span class="pill pill--icon" role="button" aria-label="排序" tabindex="-1">
                                    <span class="icon-slot" v-html="Sort"></span>
                                </span>
                            </DropdownMenu>
                            <button type="button" class="pill pill--icon" aria-label="多选" tabindex="-1"
                                @click="enterSelectionMode">
                                <span class="icon-slot" v-html="Multiple"></span>
                            </button>
                        </template>
                    </div>
                </div>

                <!-- 曲目表格（公共组件） -->
                <TrackTable class="fill-table" :tracks="sortedTracks" :loading="loading" :selection-mode="selectionMode"
                    :selected-ids="selectedIds" :total="total" :show-favorite-column="true"
                    empty-text="音乐库暂无歌曲" @play="playTrack" @toggle-favorite="toggleFavorite"
                    @toggle-select="toggleSelect" @toggle-select-all="toggleSelectAll"
                    @context-menu="openTrackMenu" @menu-select="onMenuSelect" />
            </div>

        <!-- 行右键菜单 -->
        <TrackContextMenu :open="ctxMenu.open" :position="{ x: ctxMenu.x, y: ctxMenu.y }" :track="ctxMenu.track"
            @close="closeTrackMenu" @action="onTrackContextAction" />
    </div>
</template>

<script setup lang="ts">
/**
 * 音乐库页（对齐原版 /library，无封面）：
 * - 头部只有标题「音乐库」+「共 N 首歌曲」+ 按钮组
 * - 数据：trackListApi.list（/track/list，pageSize 200 + includeStats，原版 ne({page, pageSize:200, includeStats:false})，
 *   这里开 includeStats 以展示时长/大小/格式列）
 * - 列表复用公共 trackTable：编号 hover 播放 / 收藏切换 / 更多菜单 / 右键 / 批量模式
 */
import { computed, ref } from 'vue'
import { trackListApi } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import DropdownMenu from '../../components/DropdownMenu.vue'
import TrackTable from '../../components/trackTable.vue'
import TrackContextMenu from '../../components/trackContextMenu.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import type { Track } from '../../api/models'
import { handleTrackMenuAction, toggleTrackFavorite } from '../../utils/trackMenu'

import Play from '../../assets/iconfont/play.svg?raw'
import Sort from '../../assets/iconfont/sort.svg?raw'
import Multiple from '../../assets/iconfont/multiple.svg?raw'
import ListIcon from '../../assets/iconfont/list.svg?raw'
import LibraryIcon from '../../assets/iconfont/library.svg?raw'

/* ==================== 数据 ==================== */

const tracks = ref<Track[]>([])
const total = ref<number | null>(null)
const loading = ref(true)

async function loadLibrary() {
    loading.value = true
    try {
        const resp = await trackListApi.list({ page: 1, size: 200, includeStats: true })
        tracks.value = resp?.list ?? []
        total.value = resp?.total ?? tracks.value.length
    } catch (e) {
        console.error('[library] load failed:', e)
        tracks.value = []
        total.value = 0
        message.error(e instanceof ApiError ? e.message : '加载音乐库失败')
    } finally {
        loading.value = false
    }
}

void loadLibrary()

/* ==================== 排序（前端排序，对齐原版表头排序体验简化版） ==================== */

const sortField = ref<'title' | 'album' | 'duration'>('title')
const sortOrder = ref<'asc' | 'desc'>('asc')

/** 排序菜单勾选标记（未选中项 opacity:0 占位对齐） */
const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

const sortMenuItems = computed<DropdownItem[]>(() => [
    { key: 'field:title', label: '按歌曲名', icon: sortField.value === 'title' ? CheckIcon : CheckIconGhost },
    { key: 'field:album', label: '按专辑', icon: sortField.value === 'album' ? CheckIcon : CheckIconGhost },
    { key: 'field:duration', label: '按时长', icon: sortField.value === 'duration' ? CheckIcon : CheckIconGhost },
    { key: 'sort-divider', label: '', divider: true },
    { key: 'order:asc', label: '升序', icon: sortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'order:desc', label: '降序', icon: sortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

function onSortSelect(item: DropdownItem) {
    if (item.key.startsWith('field:')) {
        sortField.value = item.key.slice(6) as 'title' | 'album' | 'duration'
        return
    }
    if (item.key.startsWith('order:')) {
        sortOrder.value = item.key.slice(6) as 'asc' | 'desc'
    }
}

const sortedTracks = computed(() => {
    const factor = sortOrder.value === 'asc' ? 1 : -1
    const field = sortField.value
    return [...tracks.value].sort((a, b) => {
        if (field === 'duration') return (a.duration - b.duration) * factor
        if (field === 'album') {
            return String(a.album?.name ?? '').localeCompare(String(b.album?.name ?? ''), 'zh') * factor
        }
        return a.title.localeCompare(b.title, 'zh') * factor
    })
})

/* ==================== 收藏切换 ==================== */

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

const selectedCount = computed(() => selectedIds.value.size)

function playSelected() {
    console.info(`[library] play selected: ${selectedCount.value} tracks`)
}

function addSelectedToQueue() {
    console.info(`[library] add selected to queue: ${selectedCount.value} tracks`)
}

function addSelectedToPlaylist() {
    console.info(`[library] add selected to playlist: ${selectedCount.value} tracks`)
}

/* ==================== 菜单动作 ==================== */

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
    console.info(`[library] track menu action: ${item.key}`, track)
}

function onTrackContextAction(payload: { action: string; track: Track }) {
    if (payload.action === 'play') {
        playTrack(payload.track)
        return
    }
    console.info(`[library] track context action: ${payload.action}`, payload.track)
}

/* ==================== 播放占位（待播放器 store） ==================== */

/** 随机漫游：随机顺序播放全部（播放器 store 接入前占位） */
function playShuffle() {
    console.info(`[library] shuffle roam: ${tracks.value.length} tracks`)
}

function playTrack(track: Track) {
    console.info(`[library] play track: ${track.title} (${track.guid})`)
}
</script>

<style scoped>
.library-view {
    display: flex;
    width: 100%;
    height: 100%;
    flex-direction: column;
    overflow: hidden;
}

.library-content {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 20px;
    padding: 20px 40px 40px;
}

/* 头部（无封面，对齐截图）：左标题/副标题，右按钮组同行 */
.library-header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 24px;
}

.library-header-info {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 6px;
}

.library-heading {
    margin: 0;
    font-size: 28px;
    font-weight: 600;
    line-height: 36px;
    color: #fff;
}

.library-sub {
    font-size: 13px;
    color: rgba(255, 255, 255, 0.6);
}

.toolbar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    padding-bottom: 2px;
}

.toolbar-actions {
    display: flex;
    align-items: center;
    gap: 12px;
}

/* 纯图标钮（排序/多选）；v-html svg 需显式尺寸（见 .icon-slot） */
.pill--icon {
    width: 36px;
    padding: 0;
    justify-content: center;
}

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
    width: 12px;
    height: 12px;
}

/* 表格填充剩余高度（内部滚动 + 虚拟滚动） */
.fill-table {
    flex: 1;
    min-height: 0;
}
</style>
