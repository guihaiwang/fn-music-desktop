/**
 * 歌曲菜单（更多按钮 / 右键菜单）共享逻辑：
 * - buildTrackMenuItems：统一构建菜单项（含「添加到歌单」子菜单：新建歌单 + 歌单列表）
 * - handleTrackMenuAction：统一处理菜单动作（收藏切换 / 加入歌单为真实 API；其余返回 false 交调用方）
 *
 * 多处复用（搜索页、收藏页的「更多」按钮与右键菜单）。
 */
import type { DropdownItem } from "../components/DropdownMenu.vue"
import type { Playlist, Track } from "../api/models"
import { favoriteTrackApi, playlistApi, invalidatePlaylistCache } from "../api/music"
import { ApiError } from "../api/http"
import { message } from "../components/message/message"

import Play from "../assets/iconfont/play.svg?raw"
import LeftDown from "../assets/iconfont/leftDown.svg?raw"
import List from "../assets/iconfont/list.svg?raw"
import Favorite from "../assets/iconfont/favorite.svg?raw"
import Unfavorite from "../assets/iconfont/unfavorite.svg?raw"
import Page from "../assets/iconfont/page.svg?raw"
import Albums from "../assets/iconfont/albums.svg?raw"
import Artists from "../assets/iconfont/artists.svg?raw"
import Info from "../assets/iconfont/info.svg?raw"

/** 「添加到歌单」子菜单项：新建歌单 + 歌单列表（icon 用 page.svg 歌单图标） */
export function buildPlaylistChildren(playlists: Playlist[]): DropdownItem[] {
  return [
    { key: "createPlaylist", label: "新建歌单", icon: Page },
    { key: "pl-divider", label: "", divider: true },
    ...playlists.map((p) => ({ key: `pl:${p.guid}`, label: p.name, icon: List })),
  ]
}

/** 曲目菜单项（对齐原版：播放/下一首播放/加入播放列表 ｜ 收藏/添加到歌单 ｜ 查看专辑/查看歌手 ｜ 歌曲信息） */
export function buildTrackMenuItems(track: Track, playlists: Playlist[]): DropdownItem[] {
  return [
    { key: "play", label: "播放", icon: Play },
    { key: "playNext", label: "下一首播放", icon: LeftDown },
    { key: "addToQueue", label: "加入播放列表", icon: List },
    {
      key: "favorite",
      label: track.isFavorite ? "取消收藏" : "收藏",
      icon: track.isFavorite ? Unfavorite : Favorite,
      divider: true,
    },
    { key: "addToPlaylist", label: "添加到歌单", icon: Page, children: buildPlaylistChildren(playlists) },
    { key: "viewAlbum", label: "查看专辑", icon: Albums, divider: true },
    { key: "viewArtist", label: "查看歌手", icon: Artists },
    { key: "info", label: "歌曲信息", icon: Info, divider: true },
  ]
}

/** 收藏切换（乐观更新 + 失败回滚 + toast） */
const toggling = new Set<string>()

export async function toggleTrackFavorite(track: Track): Promise<void> {
  if (toggling.has(track.guid)) return
  toggling.add(track.guid)
  const next = !track.isFavorite
  track.isFavorite = next
  try {
    await (next
      ? favoriteTrackApi.create({ trackGUID: track.guid })
      : favoriteTrackApi.delete({ trackGUID: track.guid }))
    message.success(next ? "已收藏" : "已取消收藏")
  } catch (e) {
    track.isFavorite = !next
    message.error(e instanceof ApiError ? e.message : "操作失败，请重试")
  } finally {
    toggling.delete(track.guid)
  }
}

/** 把曲目加入歌单（真实 API + toast；成功后失效歌单列表缓存以刷新曲目数） */
export async function addTrackToPlaylist(guid: string, playlistName: string, track: Track): Promise<void> {
  try {
    await playlistApi.addTrack({ guid, trackGUIDs: [track.guid] })
    invalidatePlaylistCache()
    message.success(`已添加到「${playlistName}」`)
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : "添加失败，请重试")
  }
}

/**
 * 统一处理菜单动作：返回 true 表示已内部处理（收藏 / 加入歌单）；
 * 返回 false 表示需要调用方处理（play/playNext/addToQueue/createPlaylist/viewAlbum/viewArtist/info）
 */
export async function handleTrackMenuAction(item: DropdownItem, track: Track): Promise<boolean> {
  if (item.key === "favorite") {
    await toggleTrackFavorite(track)
    return true
  }
  if (item.key.startsWith("pl:")) {
    await addTrackToPlaylist(item.key.slice(3), item.label, track)
    return true
  }
  return false
}
