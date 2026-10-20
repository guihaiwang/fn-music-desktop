<script setup lang="ts">
/**
 * 首页曲目列表（最近播放 / 最近添加歌曲共用）—— 对齐原版 Qe/et 行形态：
 * - 列数随容器宽度自适应（原版 t()：cols = min(3, max(1, floor((w+8)/318)))，
 *   ResizeObserver 驱动；行数 = ceil(itemCount/cols)，grid 列优先填充
 *   → 窄 1 列、中 2 列、宽 3 列，宽屏最多 3 列）
 * - 行：封面 40px（无封面用 defaultSong.svg 音符占位）+ 标题/歌手 + 时长
 * - hover：封面中央浮现播放钮（遮罩 + 白色三角，原版观感）
 * - 播放中（guid 匹配且 player.playing）：该行保持高亮 + 封面等化条动画，行尾操作区常显
 *   且带常显的暂停/继续钮（保持 hover 观感）；暂停后该行恢复默认样式，hover 才显示播放钮
 *   （当前曲目 hover 显示的是「继续播放」，点击续播而不从头重播）
 * - 行尾操作区 = 收藏心形（真切换，乐观更新 + toast）+ 红圆「更多」DropdownMenu
 *   （菜单配置复用 utils/trackMenu 公共能力：播放/下一首播放/加入播放列表/收藏/
 *    添加到歌单（子菜单）/查看专辑/查看歌手（多歌手子菜单）/歌曲信息）
 * - 播放动作由父级接入播放器 store；收藏 / 下一首播放 / 加入播放列表 / 添加到歌单 /
 *   新建歌单 / 查看专辑 由公共能力内部处理，其余动作（artist:<guid> / info）上抛父级
 */
import { computed, nextTick, ref, watch } from "vue"
import { fetchCoverUrl, COVER_SIZE, getCachedPlaylists, playlistList } from "../api/music"
import { usePlayerStore } from "../stores/player"
import { PauseIcon } from "../utils/playerUi"
import DropdownMenu from "./DropdownMenu.vue"
import type { DropdownItem } from "./DropdownMenu.vue"
import { buildTrackMenuItems, handleTrackMenuAction, toggleTrackFavorite } from "../utils/trackMenu"
import type { Track } from "../api/models"

import PlayIcon from "../assets/iconfont/play.svg?raw"
import FavoriteIcon from "../assets/iconfont/favorite.svg?raw"
import UnfavoriteIcon from "../assets/iconfont/unfavorite.svg?raw"
import DefaultSongIcon from "../assets/iconfont/defaultSong.svg?raw"
import MoreIcon from "../assets/iconfont/more.svg?raw"

const props = defineProps<{
  tracks: Track[]
  loading?: boolean
}>()

const emit = defineEmits<{
  /** 行点击 / 播放按钮（父级接入播放） */
  play: [track: Track]
  /** 菜单动作（收藏/加入歌单已由公共能力内部处理；其余 playNext/addToQueue/viewAlbum/artist:<guid>/info 上抛页面） */
  menu: [payload: { action: string; track: Track }]
}>()

const player = usePlayerStore()

/** 是否「正在播放」该行：guid 匹配且播放器处于播放态（暂停后本行恢复默认样式） */
function isPlaying(t: Track): boolean {
  return t.guid === player.current?.guid && player.playing
}

/** 是否为当前曲目（含暂停态）：决定封面钮点击是「暂停/继续」还是「播放」 */
function isCurrent(t: Track): boolean {
  return t.guid === player.current?.guid
}

/**
 * 播放中行常显的暂停/继续钮，以及封面钮的点击：
 * 当前曲目 → 暂停/继续（player.toggle()，不从头重播）；其他行 → 交给父级播放该曲目。
 */
function onTogglePlay(t: Track) {
  if (isCurrent(t)) {
    void player.toggle()
    return
  }
  onPlay(t)
}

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

/* ==================== 收藏切换（公共能力：乐观更新 + 失败回滚 + toast） ==================== */

/** 心形按钮点击：切换收藏（复用曲目菜单的公共实现） */
function onToggleFavorite(track: Track) {
  void toggleTrackFavorite(track)
}

/* ==================== 行尾「更多」菜单（公共配置：含添加到歌单 / 查看歌手子菜单） ==================== */

/** 「添加到歌单」子菜单数据：直接读全局单一数据源（新建/删除歌单后自动更新） */
async function loadPlaylists() {
  try {
    await getCachedPlaylists()
  } catch (e) {
    console.error("[home-track-list] load playlists failed:", e)
  }
}

/** 菜单动作：收藏/加入歌单由公共能力内部处理，播放上抛 play，其余上抛 menu 交页面处理 */
async function onMenuSelect(item: DropdownItem, track: Track) {
  const handled = await handleTrackMenuAction(item, track)
  if (handled) return
  if (item.key === "play") {
    emit("play", track)
    return
  }
  emit("menu", { action: item.key, track })
}

function onPlay(track: Track) {
  emit("play", track)
}

/* ==================== 行尾「更多」菜单（全列表单例） ==================== */

const rowMenuRef = ref<InstanceType<typeof DropdownMenu> | null>(null)
const rowMenuTrack = ref<Track | null>(null)
const rowMenuItems = computed<DropdownItem[]>(() =>
  rowMenuTrack.value ? buildTrackMenuItems(rowMenuTrack.value, playlistList.value) : [],
)

async function openRowMenu(e: MouseEvent, t: Track) {
  e.stopPropagation()
  // await 前取 rect（事件结束后 currentTarget 会被清空）
  const rect = (e.currentTarget as HTMLElement | null)?.getBoundingClientRect()
  if (!rect) return
  rowMenuTrack.value = t
  // 子菜单需歌单列表：命中缓存时同步就绪，未命中则异步补齐后响应式更新
  void loadPlaylists()
  await nextTick()
  rowMenuRef.value?.openAt(rect.right, rect.bottom + 4, 'right')
}

function onRowMenuSelect(item: DropdownItem) {
  if (rowMenuTrack.value) onMenuSelect(item, rowMenuTrack.value)
}
</script>

<template>
  <div ref="listRef" class="track-list">
    <div v-for="t in tracks" :key="t.guid" class="track-row ds-play-host" :class="{ 'is-playing': isPlaying(t) }"
      @click="onPlay(t)">
      <span class="track-cover-wrap">
        <img v-if="coverOf(t)" :src="coverOf(t)" alt="" class="track-cover" loading="lazy" decoding="async"
          draggable="false" />
        <span v-else class="track-cover track-cover--empty" aria-hidden="true">
          <span v-html="DefaultSongIcon" class="track-cover-fallback"></span>
        </span>
        <!-- 播放中：封面等化条动画（暂停后本行恢复默认样式，不再显示） -->
        <span v-if="isPlaying(t)" class="track-cover-playing" aria-hidden="true">
          <span></span><span></span><span></span>
        </span>
        <!-- 非播放中：hover 封面浮现播放钮（当前曲目暂停后 hover 即「继续播放」） -->
        <button v-else type="button" class="track-cover-play ds-play-btn ds-play-btn--mask ds-play-btn--md"
          :aria-label="isCurrent(t) ? '继续播放' : '播放'" tabindex="-1" @click.stop="onTogglePlay(t)">
          <span v-html="PlayIcon"></span>
        </button>
      </span>
      <span class="track-meta">
        <span class="track-title">{{ t.title }}</span>
        <span class="track-artists">{{ fmtArtists(t) }}</span>
      </span>

      <!-- hover 行尾操作区（原版 actionNode：收藏 + 更多）；播放中该区常显（保持 hover 观感） -->
      <span class="track-actions" @click.stop>
        <!-- 播放中：暂停/继续钮常显（与 trackTable 序号位暂停钮同语义） -->
        <button v-if="isPlaying(t)" type="button" class="track-action-toggle" aria-label="暂停" tabindex="-1"
          @click.stop="onTogglePlay(t)">
          <span v-html="PauseIcon"></span>
        </button>
        <button type="button" class="track-action-fav" :class="{ 'is-fav': t.isFavorite }"
          :aria-label="t.isFavorite ? '取消收藏' : '收藏'" tabindex="-1" @click.stop="onToggleFavorite(t)">
          <span v-html="t.isFavorite ? FavoriteIcon : UnfavoriteIcon"></span>
        </button>
        <span class="track-action-more" role="button" aria-label="更多操作" tabindex="-1"
          @click.stop="openRowMenu($event, t)" v-html="MoreIcon"></span>
      </span>
    </div>
  </div>

  <!-- 行尾「更多」菜单：全列表单例（命令式弹出，避免每行渲染菜单组件） -->
  <DropdownMenu ref="rowMenuRef" class="row-menu-singleton" :items="rowMenuItems" placement="bottom-end"
    :min-width="180" @select="onRowMenuSelect">
    <!-- 空插槽：不渲染内置 ··· 触发器（菜单由 openAt 命令式定位弹出） -->
    <span />
  </DropdownMenu>
</template>

<style scoped>
.row-menu-singleton {
  position: absolute;
  width: 0;
  height: 0;
  overflow: hidden;
}

.track-list {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
  /* gap: 8px; */
}

.track-row {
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

/* 播放中：保持高亮（等价 hover 底色），暂停后自动回到默认行样式 */
.track-row.is-playing {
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
/* 播放钮：位置/层级由封面容器决定，视觉统一由 main.css 的 .ds-play-btn--mask 提供 */
.track-cover-play {
  z-index: 2;
}

/* ==================== 正在播放标识（封面等化条） ====================
   播放中行在封面上叠加三根跳动条；暂停后本行回到默认样式（不显示标识），
   暂停/继续操作由行尾常显的暂停钮提供，故此处不再让位淡出。 */
.track-cover-playing {
  position: absolute;
  inset: 0;
  z-index: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 3px;
  background: rgba(0, 0, 0, 0.35);
  pointer-events: none;
  transition: opacity 0.15s;
}

.track-cover-playing span {
  width: 3px;
  height: 14px;
  border-radius: 2px;
  background: var(--ds-accent-red);
  animation: track-cover-eq 0.9s ease-in-out infinite;
}

.track-cover-playing span:nth-child(2) {
  animation-delay: 0.15s;
}

.track-cover-playing span:nth-child(3) {
  animation-delay: 0.3s;
}

@keyframes track-cover-eq {

  0%,
  100% {
    transform: scaleY(0.35);
  }

  50% {
    transform: scaleY(1);
  }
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
  height: 100%;
  display: flex;
  align-items: center;
  gap: 6px;
  opacity: 0;
  pointer-events: none;
  transition: opacity 0.15s;
}

/* hover 行、播放中行（保持 hover 观感），或菜单打开（触发器获焦）时保持可见 */
.track-row:hover .track-actions,
.track-row.is-playing .track-actions,
.track-actions:focus-within {
  opacity: 1;
  pointer-events: auto;
}

.track-action-toggle,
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
  cursor: pointer;
  transition: color 0.15s, background-color 0.15s, transform 0.12s;
}

/* 播放中行的暂停/继续钮：白色图标（与收藏钮、更多钮同尺寸） */
.track-action-toggle {
  color: #fff;
}

.track-action-toggle:hover {
  background: #ffffff1f;
}

.track-action-toggle:active {
  transform: scale(0.92);
}

/* 收藏钮：未收藏 = 跟随当前位置字体色；已收藏 = 主题色（见 .is-fav） */
.track-action-fav {
  color: inherit;
}

.track-action-toggle :deep(svg),
.track-action-fav :deep(svg) {
  width: 16px;
  height: 16px;
}

.track-action-fav:active {
  transform: scale(0.92);
}

/* 已收藏：品牌红实心（原版 --ds-accent-red var(--ds-accent-red)） */
.track-action-fav.is-fav {
  color: var(--ds-accent-red);
}

.track-action-fav.is-fav:hover {
  color: var(--ds-accent-red-bright);
}

/* 更多：红色圆底（对齐原版截图） */
.track-action-more {
  width: 26px;
  height: 26px;
  color: #fff;
}

.track-action-more:hover {
  background: #ffffff1f;
  color: #fff;
}

.track-action-more:active {
  transform: scale(0.92);
}
</style>
