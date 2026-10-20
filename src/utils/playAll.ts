/**
 * 「播放全部」共享逻辑：按分页接口取全量曲目后整表入队播放。
 *
 * 背景：各页「播放全部」原先只播当前已加载的一页数据，首页入口卡更是只有首屏 12 首；
 * 这里统一成「取全量曲目 → player.playAll」，首页卡片与各页按钮复用同一实现，避免两处各写一份。
 *
 * 约定：
 * - 以 key 做在途去重（同一目标重复点击直接忽略），失败 / 空列表给出 message 提示
 * - 一律整表入队（player.playAll），不用 playTrack 逐首点播
 */
import { favoriteTrackApi, playHistoryApi, trackApi } from "../api/music";
import type { PagedResponse, SortParam, Track } from "../api/models";
import { ApiError } from "../api/http";
import { message } from "../components/message/message";
import { usePlayerStore } from "../stores/player";
import { PAGE_SIZE } from "./paging";

/** 单次「播放全部」最多拉取的页数（超大列表兜底，避免无限翻页拖住交互） */
const MAX_PAGES = 50;

/** 在途请求 key 集合（同一目标重复点击直接忽略） */
const inFlight = new Set<string>();

/** 曲目分页接口签名（page 从 1 开始） */
type FetchTrackPage = (page: number, size: number) => Promise<PagedResponse<Track> | null | undefined>;

/**
 * 循环拉取分页接口直到取满（返回不足一页 / 已达 total / 达页数上限即停）。
 * 按 guid 去重，防止服务端分页边界重复。
 */
async function fetchAllTracks(fetchPage: FetchTrackPage, pageSize: number): Promise<Track[]> {
  const all: Track[] = [];
  const seen = new Set<string>();
  for (let page = 1; page <= MAX_PAGES; page++) {
    const resp = await fetchPage(page, pageSize);
    const list = resp?.list ?? [];
    if (!list.length) break;
    for (const t of list) {
      if (t.guid && seen.has(t.guid)) continue;
      if (t.guid) seen.add(t.guid);
      all.push(t);
    }
    const total = resp?.total;
    if (total != null && all.length >= total) break;
    if (list.length < pageSize) break;
  }
  return all;
}

/**
 * 「取全量 → playAll」执行体：key 去重、失败提示、空列表提示。
 * @param key 在途去重键（如 favorites / recent / album:<guid>）
 * @param errorText 请求失败时的提示文案
 * @param fetchPage 该目标的分页取数函数
 * @param pageSize 每页条数（与页面自身分页步长保持一致）
 */
async function playAllByPage(
  key: string,
  errorText: string,
  fetchPage: FetchTrackPage,
  pageSize = PAGE_SIZE,
): Promise<void> {
  if (inFlight.has(key)) return;
  inFlight.add(key);
  try {
    const tracks = await fetchAllTracks(fetchPage, pageSize);
    if (!tracks.length) {
      message.info("暂无可播放的歌曲");
      return;
    }
    void usePlayerStore().playAll(tracks);
  } catch (e) {
    message.error(e instanceof ApiError ? e.message : errorText);
  } finally {
    inFlight.delete(key);
  }
}

/**
 * 播放全部收藏曲目（首页收藏卡与收藏页「播放全部」共用）。
 * @param sort 收藏页当前排序（省略时用服务端默认排序）
 */
export function playAllFavorites(sort?: SortParam): Promise<void> {
  return playAllByPage("favorites", "播放收藏失败", (page, size) =>
    sort ? favoriteTrackApi.list({ page, size, sort }) : favoriteTrackApi.list({ page, size }),
  );
}

/** 播放全部最近播放曲目（首页最近播放卡与最近页「播放全部」共用） */
export function playAllRecent(): Promise<void> {
  return playAllByPage("recent", "播放最近播放失败", (page, size) =>
    playHistoryApi.list({ page, size }),
  );
}

/**
 * 播放某个专辑的全部曲目（首页专辑卡与专辑详情页「播放全部」共用）。
 * @param albumGUID 专辑 guid
 * @param sort 专辑详情页当前排序（省略时用服务端默认排序）
 */
export function playAllAlbum(albumGUID: string, sort?: SortParam): Promise<void> {
  return playAllByPage(
    `album:${albumGUID}`,
    "播放专辑失败",
    (page, size) =>
      sort
        ? trackApi.albumDetailList({ albumGUID, page, size, sort })
        : trackApi.albumDetailList({ albumGUID, page, size }),
    120,
  );
}

/**
 * 播放某个歌单的全部曲目（首页歌单卡与歌单页「播放全部」共用）。
 * @param playlistGUID 歌单 guid
 * @param sort 歌单页当前排序（省略时用服务端默认排序）
 */
export function playAllPlaylist(playlistGUID: string, sort?: SortParam): Promise<void> {
  return playAllByPage(`playlist:${playlistGUID}`, "播放歌单失败", (page, size) =>
    sort
      ? trackApi.playlistDetailList({ playlistGUID, page, size, sort })
      : trackApi.playlistDetailList({ playlistGUID, page, size }),
  );
}
