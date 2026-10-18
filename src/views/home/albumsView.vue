<template>
    <div class="albums-view">
        <Scrollbar>
            <div class="albums-content">
                <!-- 头部：标题/数量 + 右上排序（下拉菜单，对齐原版） -->
                <div class="albums-header">
                    <div class="albums-header-info">
                        <h1 class="albums-heading">专辑</h1>
                        <div class="albums-sub">共 {{ total ?? 0 }} 张专辑</div>
                    </div>
                    <DropdownMenu :items="sortMenuItems" placement="bottom-end" :min-width="170" @select="onSortSelect">
                        <span class="icon-btn" role="button" aria-label="排序" tabindex="-1">
                            <span class="icon-slot" v-html="SortIcon"></span>
                        </span>
                    </DropdownMenu>
                </div>

                <!-- 专辑网格（复刻搜索页专辑卡样式） -->
                <div class="albums-grid">
                    <template v-if="loading">
                        <div v-for="i in 10" :key="`sk-${i}`" class="album-skeleton" aria-hidden="true">
                            <span class="sk sk-square skeleton-shimmer"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 72%"></span>
                            <span class="sk sk-line skeleton-shimmer" style="width: 46%"></span>
                        </div>
                    </template>
                    <template v-else>
                        <AlbumCard v-for="al in sortedAlbums" :key="al.guid" :album="al" @open="openAlbum"
                            @play="playAlbum" />
                        <div v-if="albums.length === 0" class="block-empty">暂无专辑</div>
                    </template>
                </div>
            </div>
        </Scrollbar>
    </div>
</template>

<script setup lang="ts">
/**
 * 专辑页：标题「专辑」+ 共 N 张专辑 + 右上排序下拉 + 专辑卡网格。
 * - 排序（对齐原版菜单）：按更新日期（默认，保持服务端顺序）/ 按发行年份 / 按专辑名 / 按歌手名 / 按歌曲数 + 升降序
 * - 卡片复用公共 AlbumCard（与搜索页 / 歌手页专辑列表一致）
 * - 数据：albumApi.list（size 500 全量，页面内前端排序）
 */
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import { albumApi } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import Scrollbar from '../../components/Scrollbar.vue'
import DropdownMenu from '../../components/DropdownMenu.vue'
import AlbumCard from '../../components/albumCard.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import type { Album } from '../../api/models'

import SortIcon from '../../assets/iconfont/sort.svg?raw'

/* 菜单勾选标记（未选中项 opacity:0 占位对齐） */
const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

/* ==================== 数据 ==================== */

const router = useRouter()

const albums = ref<Album[]>([])
const total = ref<number | null>(null)
const loading = ref(true)

/** 服务端返回的原始顺序（「按更新日期」= 恢复该顺序） */
const baseOrder = ref<Map<string, number>>(new Map())

async function loadAlbums() {
    loading.value = true
    try {
        const resp = await albumApi.list({ page: 1, size: 500 })
        albums.value = resp?.list ?? []
        total.value = resp?.total ?? albums.value.length
        baseOrder.value = new Map(albums.value.map((a, i) => [a.guid, i]))
    } catch (e) {
        console.error('[albums] load failed:', e)
        albums.value = []
        total.value = 0
        message.error(e instanceof ApiError ? e.message : '加载专辑失败')
    } finally {
        loading.value = false
    }
}

void loadAlbums()

/* ==================== 排序 ==================== */

const sortField = ref<'updatedAt' | 'releaseYear' | 'title' | 'artist' | 'trackCount'>('updatedAt')
const sortOrder = ref<'asc' | 'desc'>('desc')

const sortMenuItems = computed<DropdownItem[]>(() => [
    {
        key: 'field:updatedAt',
        label: '按更新日期',
        icon: sortField.value === 'updatedAt' ? CheckIcon : CheckIconGhost,
    },
    {
        key: 'field:releaseYear',
        label: '按发行年份',
        icon: sortField.value === 'releaseYear' ? CheckIcon : CheckIconGhost,
    },
    { key: 'field:title', label: '按专辑名', icon: sortField.value === 'title' ? CheckIcon : CheckIconGhost },
    { key: 'field:artist', label: '按歌手名', icon: sortField.value === 'artist' ? CheckIcon : CheckIconGhost },
    {
        key: 'field:trackCount',
        label: '按歌曲数',
        icon: sortField.value === 'trackCount' ? CheckIcon : CheckIconGhost,
    },
    { key: 'sort-divider', label: '', divider: true },
    { key: 'order:asc', label: '升序', icon: sortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'order:desc', label: '降序', icon: sortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

function onSortSelect(item: DropdownItem) {
    if (item.key.startsWith('field:')) {
        sortField.value = item.key.slice(6) as typeof sortField.value
        return
    }
    if (item.key.startsWith('order:')) {
        sortOrder.value = item.key.slice(6) as 'asc' | 'desc'
    }
}

function artistNameOf(al: Album): string {
    return (al.artists ?? []).map((x) => x.name).filter(Boolean).join('/') || '未知歌手'
}

const sortedAlbums = computed(() => {
    const factor = sortOrder.value === 'asc' ? 1 : -1
    return [...albums.value].sort((a, b) => {
        switch (sortField.value) {
            case 'releaseYear':
                // 按发行年份：originalReleaseYear
                return ((a.originalReleaseYear ?? 0) - (b.originalReleaseYear ?? 0)) * factor
            case 'title':
                return a.name.localeCompare(b.name, 'zh') * factor
            case 'artist':
                return artistNameOf(a).localeCompare(artistNameOf(b), 'zh') * factor
            case 'trackCount':
                return ((a.trackCount ?? 0) - (b.trackCount ?? 0)) * factor
            default:
                // 按更新日期：服务端原始顺序（后端默认按更新日期返回）
                return ((baseOrder.value.get(a.guid) ?? 0) - (baseOrder.value.get(b.guid) ?? 0)) * factor
        }
    })
})

/* ==================== 交互（详情页后续接入） ==================== */

function openAlbum(album: Album) {
    void router.push({ name: 'home-albums-detail', params: { albumId: album.guid } })
}

function playAlbum(album: Album) {
    console.info(`[albums] play album: ${album.name} (${album.guid})`)
}
</script>

<style scoped>
.albums-view {
    width: 100%;
    height: 100%;
    overflow: hidden;
}

.albums-content {
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding: 20px 40px 40px;
}

/* 头部：标题/数量左，排序按钮右 */
.albums-header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 24px;
}

.albums-header-info {
    display: flex;
    flex-direction: column;
    gap: 6px;
}

.albums-heading {
    margin: 0;
    font-size: 28px;
    font-weight: 600;
    line-height: 36px;
    color: #fff;
}

.albums-sub {
    font-size: 13px;
    color: rgba(255, 255, 255, 0.6);
}

.icon-btn {
    display: inline-flex;
    width: 36px;
    height: 36px;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    color: rgba(255, 255, 255, 0.85);
    cursor: pointer;
    transition: background-color 0.15s;
}

.icon-btn:hover {
    background: rgba(255, 255, 255, 0.16);
}

.icon-slot {
    display: block;
    width: 14px;
    height: 14px;
}

.icon-slot svg {
    display: block;
    width: 100%;
    height: 100%;
}

/* 专辑网格（5 列，卡样式由 AlbumCard 提供） */
.albums-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 20px 20px;
}

/* 骨架 */
.album-skeleton {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 10px;
}

.sk {
    display: block;
    border-radius: 8px;
}

.sk-square {
    width: 100%;
    aspect-ratio: 1;
    border-radius: 8px;
}

.sk-line {
    height: 12px;
}

.block-empty {
    grid-column: 1 / -1;
    display: flex;
    min-height: 180px;
    align-items: center;
    justify-content: center;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.04);
    font-size: 13px;
    color: rgba(255, 255, 255, 0.4);
}
</style>
