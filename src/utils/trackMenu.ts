/**
 * 歌曲菜单（更多按钮 / 右键菜单）共享逻辑：
 * - buildTrackMenuItems：统一构建菜单项（含「添加到歌单」/「查看歌手」子菜单）
 * - handleTrackMenuAction：统一处理菜单动作（收藏切换 / 下一首播放 / 加入播放列表 /
 *   添加到歌单 / 新建歌单 / 查看专辑 / 查看歌手 / 歌曲信息 均在此实现，
 *   保证首页行、表格页、右键菜单、各详情页行为一致）
 *
 * 多处复用（首页曲目列表、搜索页、收藏页、歌手/专辑/歌单详情页的「更多」按钮与右键菜单）。
 */
import { reactive } from "vue"
import type { DropdownItem } from "../components/DropdownMenu.vue"
import type { Playlist, Track } from "../api/models"
import { favoriteTrackApi, playlistApi, invalidatePlaylistCache } from "../api/music"
import { ApiError } from "../api/http"
import { message } from "../components/message/message"
import { usePlayerStore } from "../stores/player"
import { openPlaylistDialog } from "./playlistDialog"

import Play from "../assets/iconfont/play.svg?raw"
import LeftDown from "../assets/iconfont/leftDown.svg?raw"
import List from "../assets/iconfont/list.svg?raw"
import Favorite from "../assets/iconfont/favorite.svg?raw"
import Unfavorite from "../assets/iconfont/unfavorite.svg?raw"
import Page from "../assets/iconfont/page.svg?raw"
import Albums from "../assets/iconfont/albums.svg?raw"
import Artists from "../assets/iconfont/artists.svg?raw"
import User from "../assets/iconfont/user.svg?raw"
import Info from "../assets/iconfont/info.svg?raw"

/**
 * 「歌曲信息」弹窗的全局单例状态：菜单里的 info 动作统一打开它，
 * 由 HomeView 常驻挂载的唯一 TrackInfoDialog 消费
 * （避免每个页面各自挂一份弹窗、各自实现一遍 info 分支）。
 */
export const trackInfoDialog = reactive<{ open: boolean; track: Track | null }>({
  open: false,
  track: null,
})

/** 打开「歌曲信息」弹窗（菜单 info 动作 / 任何需要展示歌曲信息处调用） */
export function openTrackInfo(track: Track): void {
  trackInfoDialog.track = track
  trackInfoDialog.open = true
}

/** 「添加到歌单」子菜单项：新建歌单 + 歌单列表（icon 用 page.svg 歌单图标） */
export function buildPlaylistChildren(playlists: Playlist[]): DropdownItem[] {
  return [
    { key: "createPlaylist", label: "新建歌单", icon: Page },
    { key: "pl-divider", label: "", divider: true },
    ...playlists.map((p) => ({ key: `pl:${p.guid}`, label: p.name, icon: List })),
  ]
}

/**
 * 曲目菜单项（对齐原版：播放/下一首播放/加入播放列表 ｜ 收藏/添加到歌单 ｜ 查看专辑/查看歌手 ｜ 歌曲信息）
 *
 * @param excludeKeys 可选：需要排除的菜单项 key（如专辑详情页排除自身对应的 viewAlbum）。
 *        过滤统一在本函数内完成，调用方无需各自处理；过滤后会自动清理分割线边界
 *        （菜单开头/结尾的孤立分割线、连续两条分割线），保证弹层观感完整。
 *        不传时菜单项与顺序与既有行为完全一致。
 */
export function buildTrackMenuItems(
  track: Track,
  playlists: Playlist[],
  excludeKeys?: string[],
): DropdownItem[] {
  const items: DropdownItem[] = [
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
    buildArtistMenuItem(track),
    { key: "info", label: "歌曲信息", icon: Info, divider: true },
  ]
  if (!excludeKeys?.length) return items
  return normalizeMenuDividers(items.filter((i) => !excludeKeys.includes(i.key)))
}

/**
 * 清理菜单分割线边界（排除菜单项后调用）：
 * DropdownMenu 的 `divider: true` 表示「在**该项之上**画分割线」，纯分割线项则是 label 为空的项。
 * - 纯分割线：位于菜单开头、或紧跟上一条分割线（连续两条）→ 丢弃；结尾的孤立分割线也丢弃
 * - 普通项：自带分割线但位于菜单开头、或紧跟一条纯分割线 → 去掉该 divider 标记，避免孤立/连续
 */
function normalizeMenuDividers(items: DropdownItem[]): DropdownItem[] {
  const isPureDivider = (i?: DropdownItem): boolean => !!i && i.divider === true && !i.label
  const out: DropdownItem[] = []
  for (const item of items) {
    if (isPureDivider(item)) {
      if (!out.length || isPureDivider(out[out.length - 1])) continue
      out.push(item)
      continue
    }
    if (item.divider && (!out.length || isPureDivider(out[out.length - 1]))) {
      out.push({ ...item, divider: false })
      continue
    }
    out.push(item)
  }
  // 结尾若是孤立分割线则丢弃
  while (out.length && isPureDivider(out[out.length - 1])) out.pop()
  return out
}

/**
 * 构建「查看歌手」菜单项（公共能力，首页/各列表页复用）：
 * - 多歌手（>1）：hover 展开子菜单，逐个歌手一项（子项 key = `artist:<guid>`，label 为歌手名）
 * - 单歌手：普通项，key = `artist:<guid>`
 * - 无歌手：禁用占位项（key = viewArtist）
 *
 * 调用方按 key 前缀 `artist:` 取 guid 处理跳转；无 guid 项忽略即可。
 */
export function buildArtistMenuItem(track: Track): DropdownItem {
  const artists = (track.artists ?? []).filter((a) => a.guid && a.name)
  if (artists.length > 1) {
    return {
      key: "viewArtist",
      label: "查看歌手",
      icon: Artists,
      children: artists.map((a) => ({ key: `artist:${a.guid}`, label: a.name ?? "", icon: User })),
    }
  }
  if (artists.length === 1) {
    return { key: `artist:${artists[0].guid}`, label: "查看歌手", icon: Artists }
  }
  return { key: "viewArtist", label: "查看歌手", icon: Artists, disabled: true }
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

/** 把曲目批量加入歌单（真实 API + toast；成功后失效歌单列表缓存以刷新曲目数） */
export async function addTracksToPlaylist(
  guid: string,
  playlistName: string,
  trackGUIDs: string[],
): Promise<void> {
  if (!trackGUIDs.length) return
  try {
    await playlistApi.addTrack({ guid, trackGUIDs })
    invalidatePlaylistCache()
    message.success(`已添加到歌单「${playlistName}」`)
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : "添加失败，请重试")
  }
}

/** 把单首曲目加入歌单（菜单项 pl:<guid> 用；内部复用批量实现，不另写一份） */
export async function addTrackToPlaylist(guid: string, playlistName: string, track: Track): Promise<void> {
  await addTracksToPlaylist(guid, playlistName, [track.guid])
}

/**
 * 统一处理菜单动作：返回 true 表示已内部处理；返回 false 表示需要调用方处理（仅 play，
 * 因为「播放」要按调用方所在列表的上下文播放，无法在公共层决定）。
 *
 * 已内部处理：
 * - favorite：收藏切换
 * - pl:<guid>：添加到歌单
 * - playNext：「下一首播放」= 插入到当前曲目之后（player.playNext）
 * - addToQueue：「加入播放列表」= 追加到队列末尾（player.addToQueue）
 * - createPlaylist：打开公共「新建歌单」弹窗（与侧边栏「+」同一入口）
 * - viewAlbum：跳转该曲目所属专辑详情页（track.album.guid）
 * - artist:<guid>：跳转对应歌手详情页（无 guid 时忽略）
 * - info：打开公共「歌曲信息」弹窗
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
  if (item.key === "playNext") {
    usePlayerStore().playNext(track)
    message.success("已设为下一首")
    return true
  }
  if (item.key === "addToQueue") {
    usePlayerStore().addToQueue(track)
    message.success("已加入播放列表")
    return true
  }
  if (item.key === "createPlaylist") {
    openPlaylistDialog()
    return true
  }
  if (item.key === "viewAlbum") {
    const albumGuid = track.album?.guid
    // 动态引入 router：避免 utils → router → 视图 → utils 的静态循环依赖
    if (albumGuid) {
      const { default: router } = await import("../router")
      void router.push({ name: "home-albums-detail", params: { albumId: albumGuid } })
    }
    return true
  }
  // 查看歌手：子项 key = artist:<guid>（无 guid 的占位项已在 buildArtistMenuItem 里过滤/禁用）
  if (item.key.startsWith("artist:")) {
    const artistGuid = item.key.slice("artist:".length)
    if (artistGuid) {
      const { default: router } = await import("../router")
      void router.push({ name: "home-artists-detail", params: { artistId: artistGuid } })
    }
    return true
  }
  if (item.key === "info") {
    openTrackInfo(track)
    return true
  }
  return false
}
