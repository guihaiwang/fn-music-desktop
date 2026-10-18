<script setup lang="ts">
/**
 * 首页横向媒体区（最近添加专辑 / 歌单共用）—— 对齐原版 ye/U/B 组件形态：
 * - 184px 方形封面卡横向滚动，标题 + 副信息两行文字
 * - 无封面用 albums.svg 唱片图标占位（对齐原版空封面观感）
 * - hover 卡片右下角出现红色圆形播放钮（原版 V：bottom-3 right-3，hover 显现）
 * - 左右箭头幻灯（原版 B）：半透明玻璃胶囊，滚动步进 = floor(可视宽/208)*208，
 *   到边自动隐藏对应箭头；scroll + ResizeObserver 驱动状态
 * - 播放为占位事件（待播放器 store 接入）
 */
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { fetchCoverUrl, COVER_SIZE } from "../api/music"

export interface HomeMediaItem {
  id: string
  title: string
  meta: string
  coverId?: string
}

import PlayIcon from "../assets/iconfont/play.svg?raw"
import LeftIcon from "../assets/iconfont/left.svg?raw"
import RightIcon from "../assets/iconfont/right.svg?raw"
import AlbumsIcon from "../assets/iconfont/albums.svg?raw"

const props = defineProps<{
  items: HomeMediaItem[]
  loading?: boolean
}>()

const emit = defineEmits<{
  /** 点击卡片主体（导航由父级处理） */
  open: [item: HomeMediaItem]
  /** 播放按钮（待播放器接入） */
  play: [item: HomeMediaItem]
}>()

const coverUrls = ref<Record<string, string>>({})

function loadCovers(items: HomeMediaItem[]) {
  for (const it of items) {
    const coverId = it.coverId
    if (!coverId || coverUrls.value[coverId]) continue
    void fetchCoverUrl(coverId, COVER_SIZE.Medium).then((url) => {
      if (url) coverUrls.value[coverId] = url
    })
  }
}

function coverOf(item: HomeMediaItem): string | undefined {
  return item.coverId ? coverUrls.value[item.coverId] : undefined
}

watch(
  () => props.items,
  (items) => {
    loadCovers(items)
    // items 异步到达后内容宽度变化，ResizeObserver 观察不到容器自身尺寸变化，
    // 需在渲染后手动同步箭头状态（否则歌单/专辑区箭头不出现）
    void nextTick(updateScrollState)
  },
  { immediate: true, deep: false },
)

/* ==================== 左右箭头幻灯（原版 B + Se） ==================== */

const scrollerRef = ref<HTMLElement | null>(null)
const canScrollLeft = ref(false)
const canScrollRight = ref(false)

/** 原版 H=2：边缘判定容差 */
const EDGE_EPSILON = 2
/** 原版步进单元：卡片 184 + gap 16 = 200，原版按 208 取整 */
const STEP_UNIT = 208

function updateScrollState() {
  const el = scrollerRef.value
  if (!el) {
    canScrollLeft.value = false
    canScrollRight.value = false
    return
  }
  const max = el.scrollWidth - el.clientWidth
  canScrollLeft.value = el.scrollLeft > EDGE_EPSILON
  canScrollRight.value = el.scrollLeft < max - EDGE_EPSILON
}

/* 原生 scrollTo smooth 观感生硬，改用 rAF 自定义缓动（easeInOutCubic 480ms），
   与原版 web 的平滑步进观感对齐；动画期间允许被新一轮点击接管 */
let scrollAnimId: number | null = null

function animateScrollTo(target: number) {
  const el = scrollerRef.value
  if (!el) return
  if (scrollAnimId !== null) window.cancelAnimationFrame(scrollAnimId)
  const from = el.scrollLeft
  const dist = target - from
  if (Math.abs(dist) < 1) return
  const duration = 480
  const start = performance.now()
  const easeInOutCubic = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2)
  const step = (now: number) => {
    const p = Math.min(1, (now - start) / duration)
    el.scrollLeft = from + dist * easeInOutCubic(p)
    scrollAnimId = p < 1 ? window.requestAnimationFrame(step) : null
  }
  scrollAnimId = window.requestAnimationFrame(step)
}

/** 原版 b()：步进 = floor(可视宽 / 208) * 208（至少 1 个单元） */
function scrollByStep(direction: "left" | "right") {
  const el = scrollerRef.value
  if (!el) return
  const unit = Math.max(1, Math.floor(el.clientWidth / STEP_UNIT)) * STEP_UNIT
  const target = direction === "left" ? el.scrollLeft - unit : el.scrollLeft + unit
  const max = el.scrollWidth - el.clientWidth
  animateScrollTo(Math.max(0, Math.min(target, max)))
}

let resizeObserver: ResizeObserver | null = null

onMounted(() => {
  const el = scrollerRef.value
  if (!el) return
  el.addEventListener("scroll", updateScrollState, { passive: true })
  if (typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(updateScrollState)
    resizeObserver.observe(el)
  }
  void nextTick(updateScrollState)
})

onBeforeUnmount(() => {
  if (scrollAnimId !== null) window.cancelAnimationFrame(scrollAnimId)
  scrollerRef.value?.removeEventListener("scroll", updateScrollState)
  resizeObserver?.disconnect()
  resizeObserver = null
})

defineExpose({ updateScrollState })
</script>

<template>
  <div class="media-block">
    <div ref="scrollerRef" class="media-scroller">
      <div v-for="it in items" :key="it.id" class="media-card" @click="emit('open', it)">
        <div class="media-cover-wrap">
          <img v-if="coverOf(it)" :src="coverOf(it)" alt="" class="media-cover" loading="lazy" decoding="async"
            draggable="false" />
          <span v-else class="media-cover media-cover--empty" aria-hidden="true">
            <span v-html="AlbumsIcon" class="media-cover-fallback"></span>
          </span>
          <!-- hover 播放钮（原版 V：bottom-3 right-3，hover 显现） -->
          <button type="button" class="media-play" :aria-label="`播放${it.title}`" tabindex="-1"
            @click.stop="emit('play', it)">
            <span v-html="PlayIcon"></span>
          </button>
        </div>
        <span class="media-title">{{ it.title }}</span>
        <span class="media-meta">{{ it.meta }}</span>
      </div>
    </div>

    <!-- 左右箭头（原版 B：52x30 玻璃胶囊，top calc(50%-26px)） -->
    <div v-show="canScrollLeft" class="media-arrow is-left" role="button" aria-label="向前滚动" tabindex="-1"
      @click.stop="scrollByStep('left')">
      <span v-html="LeftIcon"></span>
    </div>
    <div v-show="canScrollRight" class="media-arrow is-right" role="button" aria-label="向后滚动" tabindex="-1"
      @click.stop="scrollByStep('right')">
      <span v-html="RightIcon"></span>
    </div>
  </div>
</template>

<style scoped>
.media-block {
    position: relative;
}

.media-scroller {
    display: flex;
    gap: 16px;
    overflow-x: auto;
    padding-bottom: 8px;
    scrollbar-width: none;
}

.media-scroller::-webkit-scrollbar {
    display: none;
}

.media-card {
    display: flex;
    width: 184px;
    flex-shrink: 0;
    flex-direction: column;
    text-align: left;
    cursor: pointer;
}

.media-cover-wrap {
    position: relative;
    overflow: hidden;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.07);
    aspect-ratio: 1;
}

.media-cover {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 0.3s;
}

.media-card:hover .media-cover {
    transform: scale(1.03);
}

.media-cover--empty {
    display: flex;
    align-items: center;
    justify-content: center;
}

.media-cover-fallback {
    display: inline-flex;
    font-size: 40px;
    color: rgba(255, 255, 255, 0.3);
}

.media-cover-fallback :deep(svg) {
    width: 40px;
    height: 40px;
}

/* hover 播放钮（原版 V：32px 红色圆钮） */
.media-play {
    position: absolute;
    bottom: 12px;
    right: 12px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: 999px;
    background: #f62c55;
    color: #fff;
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.3);
    opacity: 0;
    cursor: pointer;
    transition: opacity 0.2s, background-color 0.18s, transform 0.16s;
}

.media-card:hover .media-play,
.media-play:focus-visible {
    opacity: 1;
}

.media-play:hover {
    background: #e0264c;
}

.media-play:active {
    transform: scale(0.96);
}

.media-play :deep(svg) {
    width: 12px;
    height: 12px;
}

.media-title {
    margin-top: 12px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 600;
    line-height: 20px;
    color: rgba(255, 255, 255, 0.92);
}

.media-meta {
    margin-top: 2px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12px;
    line-height: 16px;
    color: rgba(255, 255, 255, 0.5);
}

/* ==================== 左右箭头（原版 B） ==================== */

.media-arrow {
    position: absolute;
    top: calc(50% - 26px - 4px);
    z-index: 30;
    display: flex;
    width: 30px;
    height: 52px;
    align-items: center;
    justify-content: center;
    border-radius: 44px;
    background: rgba(255, 255, 255, 0.15);
    color: rgba(255, 255, 255, 0.8);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.22);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    cursor: pointer;
    transition: background-color 0.15s, color 0.15s;
}

.media-arrow:hover {
    background: rgba(255, 255, 255, 0.2);
    color: #fff;
}

.media-arrow.is-left {
    left: 9px;
}

.media-arrow.is-right {
    right: 9px;
}

.media-arrow :deep(svg) {
    width: 24px;
    height: 24px;
}
</style>
