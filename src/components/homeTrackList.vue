<script setup lang="ts">
/**
 * 首页曲目列表（最近播放 / 最近添加歌曲共用）—— 对齐原版 Qe/et 行形态：
 * - 列数随容器宽度自适应（原版 t()：cols = min(3, max(1, floor((w+8)/318)))，
 *   ResizeObserver 驱动；行数 = ceil(itemCount/cols)，grid 列优先填充
 *   → 窄 1 列、中 2 列、宽 3 列，宽屏最多 3 列）
 * - 行：封面 40px（无封面用 defaultSong.svg 音符占位）+ 标题/歌手 + 时长
 * - hover：封面中央浮现播放钮（遮罩 + 白色三角，原版观感）；
 *   行尾操作区 = 收藏心形（真切换，乐观更新 + toast）+ 红圆「更多」DropdownMenu
 *   （对齐原版菜单：播放/下一首播放/加入播放列表/收藏/添加到歌单/查看专辑/查看歌手/歌曲信息）
 * - 播放类动作暂为占位（待播放器 store 接入），收藏走 favoriteTrackApi 真实切换
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { fetchCoverUrl, COVER_SIZE, favoriteTrackApi } from "../api/music"
import { ApiError } from "../api/http"
import { message } from "./message/message"
import DropdownMenu from "./DropdownMenu.vue"
import type { DropdownItem } from "./DropdownMenu.vue"
import type { Track } from "../api/models"

import PlayIcon from "../assets/iconfont/play.svg?raw"
import LeftDownIcon from "../assets/iconfont/leftDown.svg?raw"
import ListIcon from "../assets/iconfont/list.svg?raw"
import FavoriteIcon from "../assets/iconfont/favorite.svg?raw"
import UnfavoriteIcon from "../assets/iconfont/unfavorite.svg?raw"
import LibraryIcon from "../assets/iconfont/library.svg?raw"
import AlbumsIcon from "../assets/iconfont/albums.svg?raw"
import ArtistsIcon from "../assets/iconfont/artists.svg?raw"
import InfoIcon from "../assets/iconfont/info.svg?raw"
import DefaultSongIcon from "../assets/iconfont/defaultSong.svg?raw"

const props = defineProps<{
  tracks: Track[]
  loading?: boolean
}>()

const emit = defineEmits<{
  /** 行点击 / 播放按钮（待播放器接入后由父级处理） */
  play: [track: Track]
  /** 菜单动作（playNext/addToQueue/addToPlaylist/viewAlbum/viewArtist/info） */
  menu: [payload: { action: string; track: Track }]
}>()

/* ==================== 封面 blob URL ==================== */

const coverUrls = ref<Record<string, string>>({})

watch(
  () => props.tracks,
  (tracks) => {
    for (const t of tracks) {
      const coverId = t.coverId || t.album?.coverId
      if (!coverId || coverUrls.value[coverId]) continue
      void fetchCoverUrl(coverId, COVER_SIZE.Small).then((url) => {
        if (url) coverUrls.value[coverId] = url
      })
    }
  },
  { immediate: true, deep: false },
)

function coverOf(t: Track): string | undefined {
  const coverId = t.coverId || t.album?.coverId
  return coverId ? coverUrls.value[coverId] : undefined
}

function fmtArtists(t: Track): string {
  const names = (t.artists ?? []).map((a) => a.name).filter(Boolean)
  return names.length ? names.join(" / ") : "-"
}

function fmtDuration(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000))
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`
}

/* ==================== 列数自适应（原版 Qe 的 t() 逻辑，按需求钳 2-4 列） ==================== */

const listRef = ref<HTMLElement | null>(null)
/** 列数：min(4, max(2, floor((宽+8)/318)))，随容器宽度 2-4 列 */
const cols = ref(2)
const rows = computed(() => Math.max(1, Math.ceil(props.tracks.length / cols.value)))

let resizeObserver: ResizeObserver | null = null

function updateCols() {
  const el = listRef.value
  if (!el) return
  const next = Math.min(4, Math.max(2, Math.floor((el.clientWidth + 8) / 318)))
  if (next !== cols.value) cols.value = next
}

onMounted(() => {
  if (listRef.value && typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(updateCols)
    resizeObserver.observe(listRef.value)
  }
  updateCols()
})

onBeforeUnmount(() => {
  resizeObserver?.disconnect()
  resizeObserver = null
})

/* ==================== 收藏切换（乐观更新 + 失败回滚） ==================== */

const toggling = ref(new Set<string>())

async function toggleFavorite(track: Track) {
  if (toggling.value.has(track.guid)) return
  toggling.value.add(track.guid)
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
    toggling.value.delete(track.guid)
  }
}

/* ==================== 更多菜单（对齐原版曲目下拉） ==================== */

function menuItemsFor(track: Track): DropdownItem[] {
  return [
    { key: "play", label: "播放", icon: PlayIcon },
    { key: "playNext", label: "下一首播放", icon: LeftDownIcon },
    { key: "addToQueue", label: "加入播放列表", icon: ListIcon },
    {
      key: "favorite",
      label: track.isFavorite ? "取消收藏" : "收藏",
      icon: track.isFavorite ? UnfavoriteIcon : FavoriteIcon,
      divider: true,
    },
    { key: "addToPlaylist", label: "添加到歌单", icon: LibraryIcon },
    { key: "viewAlbum", label: "查看专辑", icon: AlbumsIcon, divider: true },
    { key: "viewArtist", label: "查看歌手", icon: ArtistsIcon },
    { key: "info", label: "歌曲信息", icon: InfoIcon, divider: true },
  ]
}

function onMenuSelect(item: DropdownItem, track: Track) {
  if (item.key === "favorite") {
    void toggleFavorite(track)
    return
  }
  if (item.key === "play") {
    emit("play", track)
    return
  }
  emit("menu", { action: item.key, track })
}

function onPlay(track: Track) {
  emit("play", track)
}
</script>

<template>
  <div ref="listRef" class="track-list" :style="{
    gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`,
    gridTemplateRows: `repeat(${rows}, 60px)`,
  }">
    <div v-for="t in tracks" :key="t.guid" class="track-row" @click="onPlay(t)">
      <span class="track-cover-wrap">
        <img v-if="coverOf(t)" :src="coverOf(t)" alt="" class="track-cover" loading="lazy" decoding="async"
          draggable="false" />
        <span v-else class="track-cover track-cover--empty" aria-hidden="true">
          <span v-html="DefaultSongIcon" class="track-cover-fallback"></span>
        </span>
        <!-- hover 封面浮现播放钮（遮罩 + 白色三角，原版观感） -->
        <button type="button" class="track-cover-play" aria-label="播放" tabindex="-1" @click.stop="onPlay(t)">
          <span v-html="PlayIcon"></span>
        </button>
      </span>
      <span class="track-meta">
        <span class="track-title">{{ t.title }}</span>
        <span class="track-artists">{{ fmtArtists(t) }}</span>
      </span>
      <span class="track-duration">{{ fmtDuration(t.duration) }}</span>

      <!-- hover 行尾操作区（原版 actionNode：收藏 + 更多） -->
      <span class="track-actions" @click.stop>
        <button type="button" class="track-action-fav" :class="{ 'is-fav': t.isFavorite }"
          :aria-label="t.isFavorite ? '取消收藏' : '收藏'" tabindex="-1" @click.stop="toggleFavorite(t)">
          <span v-html="t.isFavorite ? FavoriteIcon : UnfavoriteIcon"></span>
        </button>
        <DropdownMenu :items="menuItemsFor(t)" placement="bottom-end" :min-width="180"
          @select="item => onMenuSelect(item, t)">
          <span class="track-action-more" role="button" aria-label="更多操作" tabindex="-1">
            <svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor" aria-hidden="true">
              <circle cx="5" cy="12" r="1.9" />
              <circle cx="12" cy="12" r="1.9" />
              <circle cx="19" cy="12" r="1.9" />
            </svg>
          </span>
        </DropdownMenu>
      </span>
    </div>
  </div>
</template>

<style scoped>
/* 原版 Qe：列优先 grid；列数/行数由 script 按容器宽度计算（内联样式） */
.track-list {
    display: grid;
    grid-auto-flow: column;
    gap: 8px;
}

.track-row {
    position: relative;
    display: flex;
    height: 60px;
    min-width: 0;
    align-items: center;
    gap: 12px;
    padding: 0 10px;
    border-radius: 10px;
    cursor: pointer;
    transition: background-color 0.15s;
}

.track-row:hover {
    background: rgba(255, 255, 255, 0.06);
}

/* ==================== 封面 + hover 播放钮 ==================== */

.track-cover-wrap {
    position: relative;
    width: 40px;
    height: 40px;
    flex-shrink: 0;
    border-radius: 6px;
    overflow: hidden;
}

.track-cover {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.track-cover--empty {
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(255, 255, 255, 0.07);
}

.track-cover-fallback {
    display: inline-flex;
    font-size: 18px;
    color: rgba(255, 255, 255, 0.35);
}

.track-cover-fallback :deep(svg) {
    width: 18px;
    height: 18px;
}

/* hover 封面浮现播放钮：暗化遮罩 + 白色三角（对齐原版曲目行） */
.track-cover-play {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 0;
    padding: 0;
    background: rgba(0, 0, 0, 0.35);
    color: #fff;
    cursor: pointer;
    opacity: 0;
    transition: opacity 0.15s;
}

.track-cover-play:hover {
    background: rgba(0, 0, 0, 0.5);
}

.track-row:hover .track-cover-play,
.track-cover-play:focus-visible {
    opacity: 1;
}

.track-cover-play :deep(svg) {
    width: 14px;
    height: 14px;
}

.track-meta {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 2px;
}

.track-title {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 500;
    line-height: 20px;
    color: rgba(255, 255, 255, 0.92);
}

.track-artists {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12px;
    line-height: 16px;
    color: rgba(255, 255, 255, 0.5);
}

.track-duration {
    flex-shrink: 0;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.45);
    font-variant-numeric: tabular-nums;
}

/* ==================== hover 行尾操作区（原版 actionNode：收藏 + 更多） ==================== */

.track-actions {
    position: absolute;
    right: 10px;
    top: 0;
    height: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 24px;
    /* 底色渐隐衔接行 hover 背景，避免遮住时长文字时生硬 */
    background: linear-gradient(90deg, transparent 0%, rgba(255, 255, 255, 0.06) 26%);
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.15s;
}

/* hover 行，或菜单打开（触发器获焦）时保持可见 */
.track-row:hover .track-actions,
.track-actions:focus-within {
    opacity: 1;
    pointer-events: auto;
}

.track-action-fav,
.track-action-more {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.45);
    cursor: pointer;
    transition: color 0.15s, background-color 0.15s, transform 0.12s;
}

.track-action-fav :deep(svg) {
    width: 16px;
    height: 16px;
}

.track-action-fav:hover {
    color: rgba(255, 255, 255, 0.85);
}

.track-action-fav:active {
    transform: scale(0.92);
}

/* 已收藏：品牌红实心（原版 --ds-accent-red #F62C55） */
.track-action-fav.is-fav {
    color: #f62c55;
}

.track-action-fav.is-fav:hover {
    color: #ff4d6e;
}

/* 更多：红色圆底（对齐原版截图） */
.track-action-more {
    width: 26px;
    height: 26px;
    background: #f62c55;
    color: #fff;
    box-shadow: 0 2px 8px rgba(246, 44, 85, 0.4);
}

.track-action-more:hover {
    background: #e0264c;
    color: #fff;
}

.track-action-more:active {
    transform: scale(0.92);
}
</style>
