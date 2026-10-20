/**
 * 歌单弹窗（新建 / 编辑）公共入口 —— 全局单例。
 *
 * 目的：侧边栏「歌单 +」按钮与曲目菜单「添加到歌单 → 新建歌单」复用同一套流程，
 * 不各自实现一份。真正的弹窗组件（components/addPlaylist.vue）常驻挂载在侧边栏
 * （aside.vue，首页布局内全局可见），本模块只维护其开关状态与调用方回调。
 *
 * 用法：
 *   openPlaylistDialog()                             // 新建
 *   openPlaylistDialog({ edit: playlist })           // 编辑
 *   openPlaylistDialog({ onCreated: (pl) => ... })   // 新建成功后的调用方动作（如跳转新歌单）
 *
 * 弹窗组件侧（aside.vue）：
 *   @created="notifyPlaylistCreated" @saved="notifyPlaylistSaved" @close="closePlaylistDialog"
 */
import { reactive } from "vue"
import type { Playlist } from "../api/models"
import { getCachedPlaylists } from "../api/music"

/** 弹窗状态：edit 非空即编辑模式；回调由打开方提供 */
export const playlistDialog = reactive<{
    open: boolean
    edit: Playlist | null
    onCreated?: (playlist: Playlist) => void
    onSaved?: (playlist: Playlist) => void
}>({ open: false, edit: null })

export interface PlaylistDialogOptions {
    /** 编辑目标（非空 = 编辑模式；缺省为新建） */
    edit?: Playlist | null
    /** 新建成功回调 */
    onCreated?: (playlist: Playlist) => void
    /** 编辑保存成功回调 */
    onSaved?: (playlist: Playlist) => void
}

/** 打开歌单弹窗（新建 / 编辑；公共入口，任何需要新建歌单的地方都调用它） */
export function openPlaylistDialog(options: PlaylistDialogOptions = {}): void {
    playlistDialog.edit = options.edit ?? null
    playlistDialog.onCreated = options.onCreated
    playlistDialog.onSaved = options.onSaved
    playlistDialog.open = true
}

/** 关闭弹窗并清空回调（弹窗组件 @close 时调用） */
export function closePlaylistDialog(): void {
    playlistDialog.open = false
    playlistDialog.edit = null
    playlistDialog.onCreated = undefined
    playlistDialog.onSaved = undefined
}

/** 歌单数据变化（新建/改名）后刷新全局单一数据源，供菜单子菜单等消费方同步 */
function refreshPlaylistSource(): void {
    void getCachedPlaylists(true).catch((e) => console.error("[playlist-dialog] refresh playlists failed:", e))
}

/** 弹窗组件 @created：先刷新歌单数据源，再回调调用方（如跳转到新歌单） */
export function notifyPlaylistCreated(playlist: Playlist): void {
    refreshPlaylistSource()
    playlistDialog.onCreated?.(playlist)
}

/** 弹窗组件 @saved：先刷新歌单数据源，再回调调用方 */
export function notifyPlaylistSaved(playlist: Playlist): void {
    refreshPlaylistSource()
    playlistDialog.onSaved?.(playlist)
}
