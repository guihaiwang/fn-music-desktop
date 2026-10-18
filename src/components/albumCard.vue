<script setup lang="ts">
/**
 * 专辑卡片（公共组件）—— 搜索页 / 歌手页 / 专辑页共用。
 *
 * - 封面：album.coverId 走 fetchCoverUrl 缓存，无封面显示专辑图标兜底
 * - hover：封面中央主题色播放圆钮（click.stop → emit play）
 * - 右下角曲目数徽章；专辑名 + 歌手名（单行省略 + 左右 6px 内边距）
 */
import { computed, ref, watch } from 'vue'
import { fetchCoverUrl, COVER_SIZE } from '../api/music'
import type { Album } from '../api/models'

import Play from '../assets/iconfont/play.svg?raw'
import AlbumsIcon from '../assets/iconfont/albums.svg?raw'

const props = withDefaults(
    defineProps<{
        album: Album
        /** 是否显示歌手名（默认显示） */
        showArtist?: boolean
    }>(),
    { showArtist: true },
)

const emit = defineEmits<{
    open: [album: Album]
    play: [album: Album]
}>()

/* ==================== 封面 ==================== */

const cover = ref<string | null>(null)

async function loadCover() {
    cover.value = null
    if (!props.album.coverId) return
    cover.value = await fetchCoverUrl(props.album.coverId, COVER_SIZE.Medium)
}

watch(() => props.album.coverId, loadCover, { immediate: true })

/* ==================== 歌手名 ==================== */

const artistsText = computed(() => {
    const names = (props.album.artists ?? []).map((a) => a.name).filter(Boolean)
    return names.length ? names.join(' / ') : '未知歌手'
})
</script>

<template>
    <button type="button" class="album-card" tabindex="-1" @click="emit('open', album)">
        <span class="album-cover">
            <img v-if="cover" :src="cover" alt="" draggable="false" />
            <span v-else class="grid-cover-fallback" v-html="AlbumsIcon"></span>
            <!-- hover：封面中央主题色播放圆钮 -->
            <span class="album-play" role="button" aria-label="播放专辑" @click.stop="emit('play', album)">
                <span v-html="Play"></span>
            </span>
            <!-- 右下角曲目数徽章 -->
            <span v-if="album.trackCount != null" class="album-count-badge">{{ album.trackCount }}</span>
        </span>
        <span class="album-title">{{ album.name }}</span>
        <span v-if="showArtist" class="album-artists">{{ artistsText }}</span>
    </button>
</template>

<style scoped>
.album-card {
    display: flex;
    /* 宽度 180–220 之间弹性：容器为 flex-wrap，卡片按剩余空间拉伸但不超过 220 */
    flex: 1 1 180px;
    min-width: 180px;
    max-width: 220px;
    flex-direction: column;
    gap: 6px;
    border: 0;
    border-radius: 10px;
    /* 底部 10px：hover 高亮在文字下方留白 */
    padding: 0 0 10px;
    background: transparent;
    text-align: left;
    cursor: pointer;
    transition: background-color 0.2s;
}

.album-card:hover {
    background: rgba(255, 255, 255, 0.06);
}

.album-cover {
    position: relative;
    display: block;
    width: 100%;
    overflow: hidden;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.07);
    aspect-ratio: 1;
}

.album-cover img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.grid-cover-fallback {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 34px;
    color: rgba(255, 255, 255, 0.3);
}

.grid-cover-fallback :deep(svg) {
    width: 34px;
    height: 34px;
}

/* hover：封面中央主题色播放圆钮 */
.album-play {
    position: absolute;
    left: 50%;
    top: 50%;
    z-index: 1;
    display: flex;
    width: 44px;
    height: 44px;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    background: var(--ds-accent-red);
    color: #fff;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
    opacity: 0;
    transform: translate(-50%, -50%) scale(0.85);
    transition: opacity 0.18s, transform 0.18s;
}

.album-card:hover .album-play {
    opacity: 1;
    transform: translate(-50%, -50%) scale(1);
}

.album-play :deep(svg) {
    width: 16px;
    height: 16px;
}

/* 右下角曲目数徽章 */
.album-count-badge {
    position: absolute;
    right: 8px;
    bottom: 8px;
    z-index: 1;
    padding: 2px 9px;
    border-radius: 10px;
    background: rgba(0, 0, 0, 0.62);
    font-size: 12px;
    line-height: 18px;
    color: rgba(255, 255, 255, 0.9);
    font-variant-numeric: tabular-nums;
}

.album-title {
    display: block;
    width: 100%;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    padding: 0 6px;
    font-size: 14px;
    color: rgba(255, 255, 255, 0.92);
}

.album-artists {
    display: block;
    width: 100%;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    padding: 0 6px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.5);
}
</style>
