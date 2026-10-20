/**
 * 首页「快捷播放」共享逻辑：入口卡（收藏 / 最近播放）/ 媒体卡（专辑 / 歌单）
 * 只取对应目标的「第一页」曲目后整表入队播放。
 *
 * 需求（P0 回退播放范围）：首页快捷播放只取第一页；各页「播放全部」只播当前已拉取列表
 * （各页不走本文件，直接 player.playAll(已加载列表)）。
 *
 * 约定：
 * - 以 key 做在途去重（同一目标重复点击直接忽略），失败 / 空列表给出 message 提示
 * - 一律整表入队（player.playAll），不用 playTrack 逐首点播
 */
import { favoriteTrackApi, playHistoryApi, trackApi } from "../api/music"
import type { PagedResponse, Track } from "../api/models"
import { ApiError } from "../api/http"
import { message } from "../components/message/message"
import { usePlayerStore } from "../stores/player"
import { PAGE_SIZE } from "./paging"

/** 在途请求 key 集合（同一目标重复点击直接忽略） */
const inFlight = new Set<string>()

/** 曲目分页接口签名（page 从 1 开始） */
type FetchTrackPage = (page: number, size: number) => Promise<PagedResponse<Track> | null | undefined>

/**
 * 「取第一页 → playAll」执行体：key 去重、失败提示、空列表提示。
 * @param key 在途去重键（如 favorites / recent / album:<guid>）
 * @param errorText 请求失败时的提示文案
 * @param fetchPage 该目标的分页取数函数
 * @param randomStart true 时以随机首曲播放（对齐收藏页随机播放；false 从第 1 首起）
 */
async function playFirstPage(
  key: string,
  errorText: string,
  fetchPage: FetchTrackPage,
  randomStart = false,
): Promise<void> {
  if (inFlight.has(key)) return
  inFlight.add(key)
  try {
    const resp = await fetchPage(1, PAGE_SIZE)
    const tracks = resp?.list ?? []
    if (!tracks.length) {
      message.info("暂无可播放的歌曲")
      return
    }
    const start = randomStart ? Math.floor(Math.random() * tracks.length) : 0
    void usePlayerStore().playAll(tracks, start)
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : errorText)
  } finally {
    inFlight.delete(key)
  }
}

/** 首页收藏卡快捷播放：只取收藏第一页 */
export function playFirstPageFavorites(): Promise<void> {
  return playFirstPage("favorites", "播放收藏失败", (page, size) => favoriteTrackApi.list({ page, size }))
}

/** 首页最近播放卡快捷播放：只取最近播放第一页 */
export function playFirstPageRecent(): Promise<void> {
  return playFirstPage("recent", "播放最近播放失败", (page, size) => playHistoryApi.list({ page, size }))
}

/** 首页专辑卡快捷播放：只取该专辑曲目第一页 */
export function playFirstPageAlbum(albumGUID: string): Promise<void> {
  return playFirstPage(`album:${albumGUID}`, "播放专辑失败", (page, size) =>
    trackApi.albumDetailList({ albumGUID, page, size }),
  )
}

/** 首页歌单卡快捷播放：只取该歌单曲目第一页 */
export function playFirstPagePlaylist(playlistGUID: string): Promise<void> {
  return playFirstPage(`playlist:${playlistGUID}`, "播放歌单失败", (page, size) =>
    trackApi.playlistDetailList({ playlistGUID, page, size }),
  )
}

/** 侧边栏歌单右键「随机播放」：只取该歌单曲目第一页，并以随机首曲播放（对齐收藏页随机） */
export function playFirstPagePlaylistShuffle(playlistGUID: string): Promise<void> {
  return playFirstPage(
    `playlist-shuffle:${playlistGUID}`,
    "播放歌单失败",
    (page, size) => trackApi.playlistDetailList({ playlistGUID, page, size }),
    true,
  )
}
