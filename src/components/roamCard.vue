<script setup lang="ts">
/**
 * 首页漫游卡片 —— 复刻原版 Ge 组件：
 * - 灰渐变底 + 原版黑白纹理背景图（15cc321b...png），左上 -2° 旋转的
 *   「黑胶唱片（ec67dc69...png）+ 封面（daace469...png）」组合
 * - 整卡点击 = 开始漫游播放（原版无导航），hover 右下角出现播放小圆钮
 * - 默认卡片样式 ze（无取色 palette 时的固定值，原版模块级常量 We）
 */
import Play from "../assets/iconfont/play.svg?raw"
import RoamIcon from "../assets/iconfont/roam.svg?raw"
import RoamBg from "../assets/img/15cc321b4f0fee9808015b5096042bd3-DBck34IX.png"
import RoamCover from "../assets/img/daace4696e347e2e49d2cf9be1b75729-qRvmgRf8.png"
import RoamVinyl from "../assets/img/ec67dc69375cf72dda509b489d31eb32-BVgRJO7f.png"

withDefaults(
  defineProps<{
    label: string
    /** 播放请求进行中：播放钮转圈并禁用 */
    playPending?: boolean
  }>(),
  { playPending: false },
)

const emit = defineEmits<{
  /** 点击整卡或播放钮（原版 onPlay） */
  play: []
}>()
</script>

<template>
  <div class="roam-card">
    <div class="roam-card__hit" role="button" :aria-label="label" @click="emit('play')"></div>

    <!-- 背景纹理图 + 底部暗化渐变（原版 after 叠层） -->
    <span class="roam-card__bg" aria-hidden="true">
      <img :src="RoamBg" alt="" class="roam-card__bg-img" draggable="false" />
    </span>

    <!-- 左上旋转组合：黑胶 + 封面 -->
    <span class="roam-card__disc" aria-hidden="true">
      <img :src="RoamVinyl" alt="" class="roam-card__disc-vinyl" draggable="false" />
      <img :src="RoamCover" alt="" class="roam-card__disc-cover" draggable="false" />
    </span>

    <span class="roam-card__label">
      <span v-html="RoamIcon" class="roam-card__label-icon"></span>
      <span>{{ label }}</span>
    </span>

    <div class="roam-card__play" :class="{ 'is-pending': playPending }" role="button"
      :aria-label="`播放${label}`" :aria-busy="playPending" @click.stop="emit('play')">
      <span v-html="Play" class="roam-card__play-icon"></span>
    </div>
  </div>
</template>

<style scoped>
.roam-card {
  position: relative;
  height: 100%;
  min-width: 0;
  border-radius: 12px;
  color: #fff;
  /* 原版 ze/We：默认渐变背景 + 卡片阴影色 */
  --roam-card-shadow: rgba(0, 0, 0, 0.24);
  background: linear-gradient(135deg, #f7f7f7 0%, #dddddd 50%, #b7b7b7 100%);
  box-shadow: 0 20px 60px var(--roam-card-shadow);
}

.roam-card__hit {
  position: absolute;
  inset: 0;
  z-index: 10;
  border-radius: 12px;
  text-align: left;
  cursor: pointer;
}

.roam-card__bg {
  position: absolute;
  inset: 0;
  overflow: hidden;
  border-radius: 12px;
}

/* 原版 after：底部轻暗化 */
.roam-card__bg::after {
  content: "";
  position: absolute;
  inset: 0;
  background: linear-gradient(180deg, transparent 0%, rgba(0, 0, 0, 0.08) 100%);
}

.roam-card__bg-img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

/* 原版：left-[7%] top-[-3%] h-[70%] aspect-[1.19] -rotate-2
   高度随卡片等比缩放（去掉 120-168px 钳制，配合 entry-cell 容器查询） */
.roam-card__disc {
  position: absolute;
  left: 7%;
  top: -3%;
  z-index: 20;
  display: block;
  height: 70%;
  aspect-ratio: 1.19;
  transform-origin: center;
  transform: rotate(-2deg);
  pointer-events: none;
}

.roam-card__disc-vinyl {
  position: absolute;
  left: 33%;
  top: 10%;
  height: 78%;
  aspect-ratio: 1;
}

.roam-card__disc-cover {
  position: absolute;
  left: 0;
  top: 0;
  height: 100%;
  width: auto;
  aspect-ratio: 1;
  border-radius: 10px;
  box-shadow: 0 10px 15px -3px rgba(0, 0, 0, 0.2), 0 4px 6px -4px rgba(0, 0, 0, 0.2);
}

.roam-card__label {
  pointer-events: none;
  position: absolute;
  bottom: 20px;
  left: 20px;
  z-index: 20;
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 15px;
  font-weight: 600;
  line-height: 20px;
  color: #fff;
}

.roam-card__label-icon {
  display: inline-flex;
  font-size: 22px;
}

.roam-card__label-icon :deep(svg) {
  width: 22px;
  height: 22px;
}

.roam-card__play {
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
  transition: opacity 0.2s, background-color 0.18s, transform 0.16s;
}

.roam-card:hover .roam-card__play,
.roam-card__play:focus-visible {
  opacity: 1;
}

.roam-card__play:hover:not(.is-pending) {
  background: var(--ds-accent-red-hover);
}

.roam-card__play:active:not(.is-pending) {
  transform: scale(0.96);
}

.roam-card__play {
  cursor: pointer;
}

.roam-card__play.is-pending {
  cursor: not-allowed;
  opacity: 1;
}

.roam-card__play-icon {
  display: inline-flex;
  font-size: 12px;
  line-height: 1;
}

.roam-card__play-icon :deep(svg) {
  width: 12px;
  height: 12px;
}

.roam-card__play.is-pending .roam-card__play-icon :deep(svg) {
  display: none;
}

.roam-card__play.is-pending::after {
  content: "";
  width: 12px;
  height: 12px;
  border: 2px solid rgba(255, 255, 255, 0.35);
  border-top-color: #fff;
  border-radius: 50%;
  animation: roam-card-spin 0.8s linear infinite;
}

@keyframes roam-card-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
