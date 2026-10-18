<template>
    <div class="recent-view">
            <div class="recent-content">
                <!-- 头部：最近封面（与首页最近播放卡同款 WebGL + 时钟图标） + 标题/副标题 + 按钮组 -->
                <div class="recent-header">
                    <div class="recent-cover" aria-hidden="true">
                        <!-- 原版 K.recent 变体参数 + J() 时钟 glyph（fill rgba(255,255,255,0.5)） -->
                        <MeshGradient :colors="['#0A2A1A', '#1B5E3B', '#77B5A0', '#2ECC71']" :speed="1.3"
                            :scale="1.5" :distortion="0.5" :swirl="0.08" />
                        <span class="recent-cover-glyph">
                            <svg viewBox="0 0 72 72" :fill="GLYPH_FILL" aria-hidden="true">
                                <path :d="CLOCK_PATH" />
                            </svg>
                        </span>
                    </div>
                    <div class="recent-header-info">
                        <h1 class="recent-heading">最近</h1>
                        <div class="recent-sub">共 {{ tracks.length }} 首歌曲</div>

                        <div class="toolbar">
                            <template v-if="selectionMode">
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
                                <div class="toolbar-actions">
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
                    </div>
                </div>

                <!-- 曲目表格（公共组件） -->
                <TrackTable class="fill-table" :tracks="tracks" :loading="loading" :selection-mode="selectionMode"
                    :selected-ids="selectedIds" :total="recentTotal ?? tracks.length" :has-more="hasMore"
                    :loading-more="loadingMore" reset-key="recent" empty-text="暂无播放记录" @play="playTrack"
                    @toggle-favorite="toggleFavorite" @toggle-select="toggleSelect" @load-more="loadMore"
                    @toggle-select-all="toggleSelectAll" @context-menu="openTrackMenu" @menu-select="onMenuSelect" />
            </div>

        <!-- 行右键菜单 -->
        <TrackContextMenu :open="ctxMenu.open" :position="{ x: ctxMenu.x, y: ctxMenu.y }" :track="ctxMenu.track"
            @close="closeTrackMenu" @action="onTrackContextAction" />
    </div>
</template>

<script setup lang="ts">
/**
 * 最近播放页（对齐原版 /recent）：
 * - 头部封面 = 首页「最近播放」卡同款 WebGL（K.recent 参数）+ 时钟图标（原版 J()，72 viewBox）
 * - 数据：playHistoryApi.list（分页，取 100 条）
 * - 列表复用公共 trackTable：编号 hover 播放 / 收藏切换 / 更多菜单 / 右键 / 批量模式
 */
import { computed, ref } from 'vue'
import { playHistoryApi } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import TrackTable from '../../components/trackTable.vue'
import TrackContextMenu from '../../components/trackContextMenu.vue'
import MeshGradient from '../../components/meshGradient.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import type { Track } from '../../api/models'
import { handleTrackMenuAction, toggleTrackFavorite } from '../../utils/trackMenu'
import { usePagedList } from '../../utils/paging'

import Play from '../../assets/iconfont/play.svg?raw'
import Multiple from '../../assets/iconfont/multiple.svg?raw'
import ListIcon from '../../assets/iconfont/list.svg?raw'
import LibraryIcon from '../../assets/iconfont/library.svg?raw'

/* glyph：原版 J() 时钟（72 viewBox，fill 白 50%） */
const CLOCK_PATH =
    'M35.9985 5.99854C52.5671 5.99854 65.9985 19.43 65.9985 35.9985C65.9985 52.5671 52.5671 65.9985 35.9985 65.9985C19.43 65.9985 5.99854 52.5671 5.99854 35.9985C5.99854 19.43 19.43 5.99854 35.9985 5.99854ZM36.0024 19.8003C34.5113 19.8001 33.3024 21.0093 33.3022 22.5005L33.3003 35.688V36.7798L34.0591 37.5649L43.0591 46.8765C44.0954 47.9481 45.8044 47.9778 46.8765 46.9419C47.9485 45.9058 47.9775 44.1968 46.9419 43.1245L38.7007 34.5972L38.7017 22.5005C38.7017 21.0097 37.4931 19.8009 36.0024 19.8003Z'
const GLYPH_FILL = 'rgba(255, 255, 255, 0.5)'

/* ==================== 数据（分页 + 触底加载） ==================== */

const {
    items: tracks,
    total: recentTotal,
    loading,
    loadingMore,
    hasMore,
    reload: loadRecent,
    loadMore,
} = usePagedList<Track>({
    fetchPage: (page, size) => playHistoryApi.list({ page, size }),
    onError: (e) => message.error(e instanceof ApiError ? e.message : '加载最近播放失败'),
})

void loadRecent()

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
    console.info(`[recent] play selected: ${selectedCount.value} tracks`)
}

function addSelectedToQueue() {
    console.info(`[recent] add selected to queue: ${selectedCount.value} tracks`)
}

function addSelectedToPlaylist() {
    console.info(`[recent] add selected to playlist: ${selectedCount.value} tracks`)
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
    console.info(`[recent] track menu action: ${item.key}`, track)
}

function onTrackContextAction(payload: { action: string; track: Track }) {
    if (payload.action === 'play') {
        playTrack(payload.track)
        return
    }
    console.info(`[recent] track context action: ${payload.action}`, payload.track)
}

/* ==================== 播放占位（待播放器 store） ==================== */

function playAll() {
    console.info(`[recent] play all: ${tracks.value.length} tracks`)
}

function playTrack(track: Track) {
    console.info(`[recent] play track: ${track.title} (${track.guid})`)
}
</script>

<style scoped>
.recent-view {
    display: flex;
    width: 100%;
    height: 100%;
    flex-direction: column;
    overflow: hidden;
}

.recent-content {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 20px;
    padding: 20px 40px 40px;
}

.recent-heading {
    margin: 0;
    font-size: 28px;
    font-weight: 600;
    line-height: 36px;
    color: #fff;
}

/* 头部：左封面（WebGL + 时钟）+ 右标题/副标题/按钮组 */
.recent-header {
    display: flex;
    align-items: flex-end;
    gap: 24px;
}

.recent-cover {
    position: relative;
    display: flex;
    width: 200px;
    height: 200px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.05);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.3);
}

.recent-cover-glyph {
    position: relative;
    z-index: 1;
    display: inline-flex;
    filter: drop-shadow(0 6px 16px rgba(0, 0, 0, 0.25));
}

.recent-cover-glyph :deep(svg) {
    width: 72px;
    height: 72px;
}

.recent-header-info {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 4px;
}

.recent-sub {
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
    width: 12px;
    height: 12px;
}

/* 表格填充剩余高度（内部滚动 + 虚拟滚动） */
.fill-table {
    flex: 1;
    min-height: 0;
}
</style>
