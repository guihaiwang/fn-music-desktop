<template>
    <div class="index-view">
        <Scrollbar>
            <div class="index-content">
                <!-- 首页入口 4 卡：漫游（图片）+ 收藏/最近播放/最近添加（WebGL） -->
                <section class="entries">
                    <div class="entry-cell">
                        <RoamCard label="漫游" :play-pending="roamPending" @play="onPlayRoam" />
                    </div>
                    <div class="entry-cell">
                        <EntryCard label="收藏" variant="favorites" :play-pending="entryPending.favorites"
                            @open="goFavorites" @play="onPlayEntry('favorites')" />
                    </div>
                    <div class="entry-cell">
                        <EntryCard label="最近播放" variant="recent" :play-pending="entryPending.recent" @open="goRecent"
                            @play="onPlayEntry('recent')" />
                    </div>
                    <div class="entry-cell">
                        <EntryCard label="最近添加" variant="recentlyAdded" @open="goRecentlyAdded"
                            @play="onPlayEntry('recentlyAdded')" />
                    </div>
                </section>

                <section class="block">
                    <h2 class="block-title">最近播放</h2>
                    <HomeTrackList v-if="recentTracks.length" :tracks="recentTracks" @play="onRecentPlay"
                        @menu="onTrackMenu" />
                    <div v-else-if="loading.recent" class="track-skeleton" aria-hidden="true">
                        <div v-for="i in 6" :key="i" class="track-skeleton-row">
                            <span class="sk sk-cover skeleton-shimmer"></span>
                            <span class="sk-lines">
                                <span class="sk sk-line skeleton-shimmer" style="width: 62%"></span>
                                <span class="sk sk-line skeleton-shimmer" style="width: 38%"></span>
                            </span>
                        </div>
                    </div>
                    <div v-else class="block-empty">暂无内容</div>
                </section>
                <section class="block">
                    <h2 class="block-title">最近添加专辑</h2>
                    <HomeMediaScroller v-if="albumItems.length" :items="albumItems" @open="onAlbumOpen"
                        @play="onAlbumPlay" />
                    <div v-else-if="loading.albums" class="media-skeleton" aria-hidden="true">
                        <div v-for="i in 4" :key="i" class="media-skeleton-card">
                            <span class="sk sk-square skeleton-shimmer"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 72%"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 46%"></span>
                        </div>
                    </div>
                    <div v-else class="block-empty">暂无内容</div>
                </section>
                <section class="block">
                    <h2 class="block-title">最近添加歌曲</h2>
                    <HomeTrackList v-if="addedTracks.length" :tracks="addedTracks" @play="onAddedPlay"
                        @menu="onTrackMenu" />
                    <div v-else-if="loading.added" class="track-skeleton" aria-hidden="true">
                        <div v-for="i in 6" :key="i" class="track-skeleton-row">
                            <span class="sk sk-cover skeleton-shimmer"></span>
                            <span class="sk-lines">
                                <span class="sk sk-line skeleton-shimmer" style="width: 55%"></span>
                                <span class="sk sk-line skeleton-shimmer" style="width: 32%"></span>
                            </span>
                        </div>
                    </div>
                    <div v-else class="block-empty">暂无内容</div>
                </section>
                <section class="block">
                    <h2 class="block-title">歌单</h2>
                    <HomeMediaScroller v-if="playlistItems.length" :items="playlistItems" @open="onPlaylistOpen"
                        @play="onPlaylistPlay" />
                    <div v-else-if="loading.playlists" class="media-skeleton" aria-hidden="true">
                        <div v-for="i in 4" :key="i" class="media-skeleton-card">
                            <span class="sk sk-square skeleton-shimmer"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 64%"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 38%"></span>
                        </div>
                    </div>
                    <div v-else class="block-empty">暂无内容</div>
                </section>
            </div>
        </Scrollbar>

        <!-- 歌曲信息弹窗（公共组件；首页行「更多 → 歌曲信息」是它的首个调用方） -->
        <TrackInfoDialog v-model:open="infoOpen" :guid="infoTrack?.guid ?? ''" :track="infoTrack" />
    </div>
</template>

<script setup lang="ts">
/**
 * 首页 —— 复刻原版首页（chunk 8a84e406...-DP1498bO.js 的 nt 组件）：
 * - 顶部 4 卡入口区：漫游（原版 Ge，图片卡）+ 收藏/最近播放/最近添加
 *   （原版 J，WebGL MeshGradient 背景，shader 拔取见 components/meshGradient.vue）
 * - 点击导航对齐原版：收藏->/favorites、最近播放->/recent、最近添加->/library
 * - 数据（对齐原版 Ne overview 查询 + 用户指定接口）：
 *   最近播放 /play-history/list?page=1&size=12
 *   最近添加歌曲 /track/list?page=1&size=12&sort=createdAt,desc
 *   最近添加专辑 /album/list?page=1&size=12&sort=newTrackAddedAt,desc
 *   歌单 /playlist/list + /playlist/batch-detail 补曲目数（原版同款两段式）
 */
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue"
import { useRoute, useRouter } from "vue-router"
import RoamCard from "../../components/roamCard.vue"
import EntryCard from "../../components/entryCard.vue"
import Scrollbar from "../../components/Scrollbar.vue"
import HomeTrackList from "../../components/homeTrackList.vue"
import HomeMediaScroller from "../../components/homeMediaScroller.vue"
import TrackInfoDialog from "../../components/trackInfoDialog.vue"
import type { HomeMediaItem } from "../../components/homeMediaScroller.vue"
import { albumApi, playHistoryApi, playlistApi, setPlaylistList, trackApi } from "../../api/music"
import type { Album, Playlist, Track } from "../../api/models"
import { usePlayerStore } from "../../stores/player"
import {
    playFirstPageAlbum,
    playFirstPageFavorites,
    playFirstPagePlaylist,
    playFirstPageRecent,
} from "../../utils/playAll"
import { message } from "../../components/message/message"

const PAGE_SIZE = 12

const router = useRouter()
const route = useRoute()
const player = usePlayerStore()

const roamPending = ref(false)

function goFavorites() {
    router.push({ name: "home-favorites" })
}

function goRecent() {
    router.push({ name: "home-recent" })
}

function goRecentlyAdded() {
    // 原版跳 /library 并带 createdAt desc 排序，入库页按同名入口处理
    router.push({ name: "home-library" })
}

/** 漫游播放：调用播放器 store 的 startRoam（服务端 roam-start 驱动播放序列） */
async function onPlayRoam() {
    if (roamPending.value) return
    roamPending.value = true
    try {
        await player.startRoam()
    } catch (e) {
        message.error(e instanceof Error ? e.message : "漫游播放失败")
    } finally {
        roamPending.value = false
    }
}

type EntryKey = "favorites" | "recent" | "recentlyAdded"

/** 入口卡「播放」在途状态（防重复点击；EntryCard 播放钮据此转圈） */
const entryPending = reactive<Record<EntryKey, boolean>>({
    favorites: false,
    recent: false,
    recentlyAdded: false,
})

/**
 * 入口卡「快捷播放」（只取第一页）：
 * - 收藏 → 取该用户收藏第一页曲目入队
 * - 最近播放 → 取最近播放第一页曲目入队
 * - 最近添加 → 直接播首页已加载的「最近添加歌曲」列表（本身就是第一页），不再发请求
 */
async function onPlayEntry(key: EntryKey) {
    if (entryPending[key]) return
    if (key === "recentlyAdded") {
        if (!addedTracks.value.length) return
        void player.playAll(addedTracks.value)
        return
    }
    entryPending[key] = true
    try {
        await (key === "favorites" ? playFirstPageFavorites() : playFirstPageRecent())
    } finally {
        entryPending[key] = false
    }
}

/* ==================== 首页数据 ==================== */

const recentTracks = ref<Track[]>([])
const addedTracks = ref<Track[]>([])
const albums = ref<Album[]>([])
const playlists = ref<Playlist[]>([])

const loading = reactive({ recent: true, added: true, albums: true, playlists: true })

const albumItems = computed<HomeMediaItem[]>(() =>
    albums.value.map((a) => ({
        id: a.guid,
        title: a.name,
        meta:
            (a.artists ?? []).map((x) => x.name).filter(Boolean).join(" / ") ||
            (a.trackCount != null ? `${a.trackCount} 首` : "专辑"),
        coverId: a.coverId,
    })),
)

const playlistItems = computed<HomeMediaItem[]>(() =>
    playlists.value.map((p) => ({
        id: p.guid,
        title: p.name,
        meta: p.trackCount != null ? `${p.trackCount} 首` : "歌单",
        coverId: p.coverId,
    })),
)

async function loadRecentTracks() {
    try {
        const resp = await playHistoryApi.list({ page: 1, size: PAGE_SIZE })
        recentTracks.value = resp?.list ?? []
    } catch (e) {
        console.error("[home] load recent tracks failed:", e)
    } finally {
        loading.recent = false
    }
}

async function loadAddedTracks() {
    try {
        const resp = await trackApi.list({
            page: 1,
            size: PAGE_SIZE,
            sort: { field: "createdAt", order: "desc" },
        })
        addedTracks.value = resp?.list ?? []
    } catch (e) {
        console.error("[home] load added tracks failed:", e)
    } finally {
        loading.added = false
    }
}

async function loadAlbums() {
    try {
        const resp = await albumApi.list({
            page: 1,
            size: PAGE_SIZE,
            sort: { field: "newTrackAddedAt", order: "desc" },
        })
        albums.value = resp?.list ?? []
    } catch (e) {
        console.error("[home] load albums failed:", e)
    } finally {
        loading.albums = false
    }
}

async function loadPlaylists() {
    try {
        const { list } = await playlistApi.list()
        const top = list.slice(0, PAGE_SIZE)
        // 原版两段式：列表 + batch-detail 批量补曲目数（补充失败不阻塞展示）
        if (top.length) {
            try {
                const counts = await playlistApi.batchDetail({
                    guids: top.map((p) => p.guid).join(","),
                })
                const map = new Map((counts?.list ?? []).map((c) => [c.guid, c.trackCount]))
                for (const p of top) {
                    if (p.trackCount == null) p.trackCount = map.get(p.guid)
                }
            } catch (e) {
                console.error("[home] load playlist track counts failed:", e)
            }
        }
        // 首页作为歌单数据源的刷新者：把本次请求到的完整列表写入全局缓存
        // （侧边栏 / 菜单子菜单 / 歌单页读同一份；首页展示其前 N 项，两者同源一致；
        //  上面补好的 trackCount 就写在 top 的同一批对象上，会一并反映到缓存）
        setPlaylistList(list)
        playlists.value = top
    } catch (e) {
        console.error("[home] load playlists failed:", e)
    } finally {
        loading.playlists = false
    }
}

onMounted(() => {
    void loadRecentTracks()
    void loadAddedTracks()
    void loadAlbums()
    void loadPlaylists()
})

/* ==================== 切歌后刷新首页数据 ====================
 * 切歌会改变「最近播放」等数据，因此停留在首页时重新拉取各区块一次。
 * - 只监听 player.current?.guid：播放/暂停、拖动进度、音量变化都不会触发
 * - 600ms debounce：连点「下一首」时只发最后一轮请求，不重复打接口
 * - 只在首页路由生效：离开首页（或组件被缓存）不发请求；卸载时清掉定时器
 * - 只重跑数据请求：不重建 DOM、不触发路由跳转
 */
const RELOAD_DEBOUNCE_MS = 600
let reloadTimer: ReturnType<typeof setTimeout> | null = null

/** 重新拉取首页全部区块（最近播放 / 最近添加歌曲 / 最近添加专辑 / 歌单） */
function reloadHomeData(): void {
    void loadRecentTracks()
    void loadAddedTracks()
    void loadAlbums()
    void loadPlaylists()
}

/** 安排一次防抖后的刷新；当前不在首页路由时直接忽略 */
function scheduleHomeReload(): void {
    if (route.name !== "home-index") return
    if (reloadTimer) clearTimeout(reloadTimer)
    reloadTimer = setTimeout(() => {
        reloadTimer = null
        // 防抖窗口内可能已导航离开首页，回调时再确认一次
        if (route.name !== "home-index") return
        reloadHomeData()
    }, RELOAD_DEBOUNCE_MS)
}

watch(
    () => player.current?.guid,
    (guid, prevGuid) => {
        // 仅「换了一首曲目」才刷新（暂停后恢复同一首、guid 未变则不触发）
        if (!guid || guid === prevGuid) return
        scheduleHomeReload()
    },
)

onBeforeUnmount(() => {
    if (reloadTimer) clearTimeout(reloadTimer)
})

/* ==================== 数据区交互 ==================== */

/** 最近播放区块行点击：在该区块列表内播放选中曲目 */
function onRecentPlay(track: Track) {
    void player.playTrack(track, recentTracks.value)
}

/** 最近添加区块行点击：在该区块列表内播放选中曲目 */
function onAddedPlay(track: Track) {
    void player.playTrack(track, addedTracks.value)
}

/** 媒体卡（专辑 / 歌单）播放在途集合：防同一卡片重复点击 */
const mediaPlayPending = new Set<string>()

/** 专辑卡快捷播放：只取该专辑第一页曲目 */
async function onAlbumPlay(item: HomeMediaItem) {
    const key = `album:${item.id}`
    if (mediaPlayPending.has(key)) return
    mediaPlayPending.add(key)
    try {
        await playFirstPageAlbum(item.id)
    } finally {
        mediaPlayPending.delete(key)
    }
}

/** 歌单卡快捷播放：只取该歌单第一页曲目 */
async function onPlaylistPlay(item: HomeMediaItem) {
    const key = `playlist:${item.id}`
    if (mediaPlayPending.has(key)) return
    mediaPlayPending.add(key)
    try {
        await playFirstPagePlaylist(item.id)
    } finally {
        mediaPlayPending.delete(key)
    }
}

/** 歌曲信息弹窗状态（首页行「更多 → 歌曲信息」触发；公共组件的首个调用方） */
const infoOpen = ref(false)
const infoTrack = ref<Track | null>(null)

/**
 * 首页曲目行「更多」菜单动作（收藏 / 下一首播放 / 加入播放列表 / 添加到歌单 / 新建歌单 /
 * 查看专辑 已由 utils/trackMenu 公共能力内部处理，不会走到这里）：
 * - info → 打开「歌曲信息」公共弹窗
 * - artist:<guid> → 跳转对应歌手详情
 * - 其余动作仅记录日志
 */
function onTrackMenu(payload: { action: string; track: Track }) {
    const { action, track } = payload
    if (action === "info") {
        infoTrack.value = track
        infoOpen.value = true
        return
    }
    if (action.startsWith("artist:")) {
        const artistId = action.slice("artist:".length)
        if (artistId) void router.push({ name: "home-artists-detail", params: { artistId } })
        return
    }
    console.info(`[home] track menu action: ${action}`, track)
}

function onAlbumOpen(item: HomeMediaItem) {
    // 原版跳 /albums?albumId=xxx&from=home（导航另行接入，本次仅接线播放）
    console.info(`[home] open album: ${item.title} (${item.id})`)
}

function onPlaylistOpen(item: HomeMediaItem) {
    // 原版跳 /playlists/$playlistId（导航另行接入，本次仅接线播放）
    console.info(`[home] open playlist: ${item.title} (${item.id})`)
}
</script>

<style scoped>
.index-view {
    width: 100%;
    height: 100%;
    overflow: hidden;

    * {
        user-select: none;
        -webkit-user-select: none;
    }
}

.index-content {
    display: flex;
    flex-direction: column;
    gap: 40px;
    padding: 12px 28px;
}

/* 原版 4 卡 grid：grid-cols-4 gap-4 pt-3 */
.entries {
    position: relative;
    z-index: 10;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 16px;
    padding-top: 12px;
}

/* 原版 $：比例撑高容器（背景图 1080x968 比例），卡片 absolute 铺满。
   container-type 使卡片内部（glyph/黑胶等）可用 cqw 随宽度等比缩放 */
.entry-cell {
    position: relative;
    container-type: inline-size;
    min-height: 0;
    min-width: 0;
    padding-top: 89.5522388%;

    >* {
        position: absolute;
        inset: 0;
    }
}

.block {
    display: flex;
    flex-direction: column;
    gap: 16px;
}

.block-title {
    margin: 0;
    font-size: 22px;
    font-weight: 600;
    line-height: 28px;
    color: #fff;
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

/* ==================== 骨架屏（api 加载中，shimmer 动画类在全局 main.css） ==================== */

.sk {
    display: block;
    flex-shrink: 0;
    border-radius: 8px;
}

/* 曲目行骨架：minmax(318px,1fr) 与 HomeTrackList 列宽算法一致，随宽度自适应排布 */
.track-skeleton {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(318px, 1fr));
    gap: 8px;
}

.track-skeleton-row {
    display: flex;
    height: 60px;
    align-items: center;
    gap: 12px;
    padding: 0 10px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.03);
}

.sk-cover {
    width: 40px;
    height: 40px;
    border-radius: 6px;
}

.sk-lines {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 10px;
}

.sk-line {
    height: 12px;
    border-radius: 6px;
}

/* 横滑卡骨架：184px 方形封面 + 标题/副信息两条 */
.media-skeleton {
    display: flex;
    gap: 16px;
    overflow: hidden;
}

.media-skeleton-card {
    display: flex;
    width: 184px;
    flex-shrink: 0;
    flex-direction: column;
    gap: 12px;
}

.sk-square {
    width: 184px;
    height: 184px;
    border-radius: 10px;
}
</style>
