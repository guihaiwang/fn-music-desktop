<template>
    <div class="artist-detail-view">
        <ArtistDetail :artist-id="artistId" />
    </div>
</template>

<script setup lang="ts">
/**
 * 歌手详情页（路由 /home/artists/:artistId）：
 * 内容与歌手页右栏完全一致 → 复用公共组件 ArtistDetail，这里只负责占满容器。
 */
import ArtistDetail from '../../components/artistDetail.vue'

defineProps<{ artistId: string }>()
</script>

<style scoped>
.artist-detail-view {
    display: flex;
    width: 100%;
    height: 100%;
    min-height: 0;
    overflow: hidden;
}
</style>
