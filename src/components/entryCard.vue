<script setup lang="ts">
/**
 * 首页入口卡片（WebGL 背景）—— 复刻原版 J 组件 + K 变体配置 + q/J/Y 图标：
 * - 200x200 圆角 MeshGradient 图形铺满卡片，中央白色 glyph（上移 16px）
 * - 整卡点击 = 进入对应页面（原版 onClick），hover 右下角出现播放小圆钮
 * - 3 个变体（原版 K，参数逐项对应）：
 *   favorites（收藏，橙红）/ recent（最近播放，绿）/ recentlyAdded（最近添加，灰）
 */
import { computed } from "vue"
import MeshGradient from "./meshGradient.vue"
import Play from "../assets/iconfont/play.svg?raw"

export type EntryVariant = "favorites" | "recent" | "recentlyAdded"

/* 原版 K：各变体 shader 参数 */
const VARIANT_PARAMS: Record<
  EntryVariant,
  { colors: string[]; speed: number; scale: number; distortion: number; swirl: number }
> = {
  favorites: {
    colors: ["#FF6B35", "#FF1744", "#FF9100", "#FFD740"],
    speed: 1.8,
    scale: 0.9,
    distortion: 0.6,
    swirl: 0.2,
  },
  recent: {
    colors: ["#0A2A1A", "#1B5E3B", "#77B5A0", "#2ECC71"],
    speed: 1.3,
    scale: 1.5,
    distortion: 0.5,
    swirl: 0.08,
  },
  recentlyAdded: {
    colors: ["#3C3C3C", "#777777", "#B7B7B7", "#545454"],
    speed: 1.1,
    scale: 1.4,
    distortion: 0.5,
    swirl: 0.06,
  },
}

/* glyph 填充色：原版 H = var(--semi-color-white-50, rgba(255,255,255,0.5)) */
const GLYPH_FILL = "rgba(255, 255, 255, 0.5)"

/* 原版 q()：心形（收藏） */
const HEART_PATH =
  "M22.5 12.0015C13.3873 12.0015 6 19.3888 6 28.5015C6 45.0015 25.5 60.0015 36 63.4908C46.5 60.0015 66 45.0015 66 28.5015C66 19.3888 58.6126 12.0015 49.5 12.0015C43.9196 12.0015 38.9861 14.7718 36 19.0122C33.0139 14.7718 28.0804 12.0015 22.5 12.0015Z"

/* 原版 J()：时钟（最近播放） */
const CLOCK_PATH =
  "M35.9985 5.99854C52.5671 5.99854 65.9985 19.43 65.9985 35.9985C65.9985 52.5671 52.5671 65.9985 35.9985 65.9985C19.43 65.9985 5.99854 52.5671 5.99854 35.9985C5.99854 19.43 19.43 5.99854 35.9985 5.99854ZM36.0024 19.8003C34.5113 19.8001 33.3024 21.0093 33.3022 22.5005L33.3003 35.688V36.7798L34.0591 37.5649L43.0591 46.8765C44.0954 47.9481 45.8044 47.9778 46.8765 46.9419C47.9485 45.9058 47.9775 44.1968 46.9419 43.1245L38.7007 34.5972L38.7017 22.5005C38.7017 21.0097 37.4931 19.8009 36.0024 19.8003Z"

/* 原版 Y()/jS：圆环内加号（最近添加，24 viewBox —— 心/钟是 72 viewBox，注意区分） */
const PLUS_PATH =
  "M1 12C1 5.925 5.925 1 12 1s11 4.925 11 11-4.925 11-11 11S1 18.075 1 12zm11 5a1 1 0 01-1-1v-3H8a1 1 0 110-2h3V8a1 1 0 112 0v3h3a1 1 0 110 2h-3v3a1 1 0 01-1 1z"

const props = withDefaults(
  defineProps<{
    label: string
    variant: EntryVariant
    /** 播放请求进行中：播放钮转圈并禁用 */
    playPending?: boolean
  }>(),
  { playPending: false },
)

const emit = defineEmits<{
  /** 点击卡片主体（原版 onClick） */
  open: []
  /** 点击播放小钮（原版 onPlay） */
  play: []
}>()

const params = computed(() => VARIANT_PARAMS[props.variant])

/* glyph svg 的 viewBox：心/钟 72，加号 24（放错 viewBox 会缩成角落小点） */
const glyphViewBox = computed(() =>
  props.variant === "recentlyAdded" ? "0 0 24 24" : "0 0 72 72",
)

const glyphPath = computed(() =>
  props.variant === "favorites" ? HEART_PATH : props.variant === "recent" ? CLOCK_PATH : PLUS_PATH,
)
</script>

<template>
  <div class="entry-card">
    <div class="entry-card__hit" role="button" :aria-label="label" @click="emit('open')"></div>
    <div class="entry-card__webgl">
      <MeshGradient :colors="params.colors" :speed="params.speed" :scale="params.scale" :distortion="params.distortion"
        :swirl="params.swirl" />
      <span class="entry-card__glyph">
        <svg :viewBox="glyphViewBox" fill="none" aria-hidden="true">
          <!-- evenodd：圆内加号/时钟镂空透出 shader 底色（原版 jS 为 fillRule/clipRule evenodd） -->
          <path :d="glyphPath" :fill="GLYPH_FILL" fill-rule="evenodd" clip-rule="evenodd" />
        </svg>
      </span>
    </div>
    <span class="entry-card__label">{{ label }}</span>
    <div class="entry-card__play" :class="{ 'is-pending': playPending }" role="button" :aria-label="`播放${label}`"
      :aria-busy="playPending" @click.stop="emit('play')">
      <span v-html="Play" class="entry-card__play-icon"></span>
    </div>
  </div>
</template>

<style scoped>
.entry-card {
  position: relative;
  height: 100%;
  min-width: 0;
  overflow: hidden;
  border-radius: 12px;
  color: #fff;
  box-shadow: 0 20px 60px rgba(0, 0, 0, 0.22);
  transition: 0.3s;
}

/* 全卡命中层（原版 z-10 button） */
.entry-card__hit {
  position: absolute;
  inset: 0;
  z-index: 10;
  border-radius: 12px;
  text-align: left;
  cursor: pointer;
}

.entry-card__webgl {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  border-radius: 12px;
  clip-path: inset(0 round 12px);
}

/* 中央 glyph：原版 -translate-y-4（上移 16px）。
   尺寸/位移用 cqw 随卡片宽度等比缩放（容器为 .entry-cell，设计宽 268px：72px≈27cqw、16px≈6cqw）；
   label 与播放钮按需求保持固定尺寸 */
.entry-card__glyph {
  position: relative;
  z-index: 1;
  transform: translateY(-6cqw);
  pointer-events: none;
  font-size: 27cqw;
  line-height: 1;
  color: rgba(255, 255, 255, 0.5);
}

.entry-card__glyph :deep(svg) {
  width: 27cqw;
  height: 27cqw;
}

.entry-card__label {
  pointer-events: none;
  position: absolute;
  bottom: 20px;
  left: 20px;
  z-index: 20;
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 15px;
  font-weight: 600;
  line-height: 20px;
  color: #fff;
}

.entry-card__play {
  position: absolute;
  bottom: 16px;
  right: 16px;
  z-index: 30;
  width: 32px;
  height: 32px;
  border-radius: 999px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--ds-accent-red);
  color: #fff;
  box-shadow: 0 4px 12px rgba(0, 0, 0, 0.3);
  opacity: 0;
  cursor: pointer;
  transition: opacity 0.2s, background-color 0.18s, transform 0.16s;
}

.entry-card:hover .entry-card__play,
.entry-card__play:focus-visible {
  opacity: 1;
}

.entry-card__play:hover:not(.is-pending) {
  background: var(--ds-accent-red-hover);
}

.entry-card__play:active:not(.is-pending) {
  transform: scale(0.96);
}

.entry-card__play.is-pending {
  cursor: not-allowed;
  opacity: 1;
}

.entry-card__play-icon {
  display: inline-flex;
  font-size: 12px;
  line-height: 1;
}

.entry-card__play-icon :deep(svg) {
  width: 12px;
  height: 12px;
}

/* pending：播放图标换成旋转圆环（对齐原版 spinner 语义） */
.entry-card__play.is-pending .entry-card__play-icon :deep(svg) {
  display: none;
}

.entry-card__play.is-pending::after {
  content: "";
  width: 12px;
  height: 12px;
  border: 2px solid rgba(255, 255, 255, 0.35);
  border-top-color: #fff;
  border-radius: 50%;
  animation: entry-card-spin 0.8s linear infinite;
}

@keyframes entry-card-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
