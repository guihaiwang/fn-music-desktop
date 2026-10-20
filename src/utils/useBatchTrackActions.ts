/**
 * 多选批量操作公共组合式函数：
 * 把「加入播放列表（追加队列末尾）」+「添加到歌单（歌单子菜单 + 新建歌单）」
 * 这段逻辑从收藏页 / 最近页等列表页抽出共用，**行为以收藏页现有实现为唯一标准**
 * （提示文案、歌单子菜单数据源与子项构建、缓存失效时机都保持一致）。
 *
 * 用法（页面 script setup 内）：
 *   const { playSelected, addSelectedToQueue, multiPlaylistItems, loadPlaylists, onMultiPlaylistSelect } =
 *     useBatchTrackActions({ tracks, selectedIds, logTag: '[favorites]' })
 * 模板（「添加到歌单」按钮）：
 *   <DropdownMenu :items="multiPlaylistItems" placement="bottom-start" :min-width="180"
 *     @select="onMultiPlaylistSelect" @before-open="loadPlaylists">
 *     <button type="button" class="ds-pill">…添加到歌单…</button>
 *   </DropdownMenu>
 *
 * 说明：pages 侧的 tracks / selectedIds 由各自的数据源与多选态提供，本函数只消费它们，
 * 不重复管理选中集合，保留各页自身的语义差异。
 */
import { computed, type Ref } from "vue"
import type { DropdownItem } from "../components/DropdownMenu.vue"
import type { Track } from "../api/models"
import { getCachedPlaylists, playlistList } from "../api/music"
import { addTracksToPlaylist, buildPlaylistChildren } from "./trackMenu"
import { openPlaylistDialog } from "./playlistDialog"
import { message } from "../components/message/message"
import { usePlayerStore } from "../stores/player"

export interface UseBatchTrackActionsOptions {
    /** 当前列表曲目（页面数据源，用于按列表顺序取选中项） */
    tracks: Ref<Track[]>
    /** 多选态选中的曲目 guid 集合 */
    selectedIds: Ref<Set<string>>
    /** 控制台日志前缀（各页便于定位，如 '[favorites]' / '[recent]'） */
    logTag?: string
}

export interface UseBatchTrackActionsReturn {
    /** 多选「播放选中曲目」：按列表原有顺序整表入队并开始播放 */
    playSelected: () => void
    /** 多选「加入播放列表」：批量追加到当前播放队列末尾 */
    addSelectedToQueue: () => void
    /** 「添加到歌单」子菜单项（复用右键/更多菜单的同一数据源与同一子项构建逻辑） */
    multiPlaylistItems: Ref<DropdownItem[]>
    /** 打开歌单子菜单前刷新歌单列表（命中缓存则同步就绪，新建/删除后自动更新） */
    loadPlaylists: () => Promise<void>
    /** 多选「添加到歌单」：新建歌单走公共弹窗入口；选中歌单则把选中曲目批量加入 */
    onMultiPlaylistSelect: (item: DropdownItem) => void
}

/**
 * 创建多选批量操作能力。
 * @param options tracks / selectedIds 由调用页面提供，logTag 仅用于控制台日志前缀
 */
export function useBatchTrackActions(options: UseBatchTrackActionsOptions): UseBatchTrackActionsReturn {
    const { tracks, selectedIds, logTag = "[batch]" } = options
    const player = usePlayerStore()

    /** 当前选中的曲目（按列表顺序，供批量操作复用） */
    function selectedTracks(): Track[] {
        const ids = selectedIds.value
        return tracks.value.filter((t) => ids.has(t.guid))
    }

    /**
     * 多选「播放选中曲目」：把选中曲目按**列表原有顺序**整表入队并从首曲开始播放。
     * - 顺序由 selectedTracks() 保证（对 tracks 做 filter，天然保持列表顺序，与点击选中先后无关）；
     * - 不强制切换播放模式（跟随用户当前选择）：playAll 仅整表入队 + 指定起始索引，
     *   随机模式下也不会额外随机起始，首曲即选中列表的第一首（随机只作用于「下一曲」）；
     * - 选中为空时与 addSelectedToQueue 一致：静默 no-op。
     */
    function playSelected() {
        const list = selectedTracks()
        if (!list.length) return
        void player.playAll(list)
    }

    /** 多选「加入播放列表」：批量追加到当前播放队列末尾（store 内一次性 push，只持久化/提示一次） */
    function addSelectedToQueue() {
        const list = selectedTracks()
        if (!list.length) return
        player.addManyToQueue(list)
        message.success("已加入播放列表")
    }

    /** 「添加到歌单」子菜单：复用右键/更多菜单的同一数据源与同一子项构建逻辑 */
    const multiPlaylistItems = computed<DropdownItem[]>(() => buildPlaylistChildren(playlistList.value))

    /** 打开歌单子菜单前刷新歌单列表（命中缓存则同步就绪，新建/删除后自动更新） */
    async function loadPlaylists() {
        try {
            await getCachedPlaylists()
        } catch (e) {
            console.error(`${logTag} load playlists failed:`, e)
        }
    }

    /** 多选「添加到歌单」：新建歌单走公共弹窗入口；选中歌单则把选中曲目批量加入 */
    function onMultiPlaylistSelect(item: DropdownItem) {
        if (item.key === "createPlaylist") {
            openPlaylistDialog()
            return
        }
        if (item.key.startsWith("pl:")) {
            const ids = selectedTracks().map((t) => t.guid)
            if (!ids.length) return
            void addTracksToPlaylist(item.key.slice(3), item.label, ids)
        }
    }

    return { playSelected, addSelectedToQueue, multiPlaylistItems, loadPlaylists, onMultiPlaylistSelect }
}
