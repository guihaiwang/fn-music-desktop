<template>
    <div class="artists-view">
        <!-- 左侧：歌手列表（对齐原版 /artists 左栏） -->
        <aside class="artists-sidebar">
            <div class="sidebar-head">
                <span class="sidebar-title">歌手 · {{ total ?? 0 }}</span>
                <DropdownMenu :items="listSortMenuItems" placement="bottom-end" :min-width="160"
                    @select="onListSortSelect">
                    <span class="icon-btn icon-btn--sm" role="button" aria-label="排序" tabindex="-1">
                        <span class="icon-slot" v-html="SortIcon"></span>
                    </span>
                </DropdownMenu>
            </div>
            <Scrollbar>
                <div class="sidebar-list">
                    <template v-if="loading">
                        <div v-for="i in 10" :key="`sk-${i}`" class="artist-item artist-item--skeleton"
                            aria-hidden="true">
                            <span class="sk sk-avatar skeleton-shimmer"></span>
                            <span class="artist-info">
                                <span class="sk sk-name skeleton-shimmer"></span>
                                <span class="sk sk-sub skeleton-shimmer"></span>
                            </span>
                        </div>
                    </template>
                    <template v-else>
                        <button v-for="a in sortedArtists" :key="a.guid" type="button" class="artist-item"
                            :class="{ 'is-active': a.guid === activeGuid }" tabindex="-1" @click="selectArtist(a)">
                            <span class="artist-avatar artist-avatar--sm">
                                <img v-if="listCovers[a.guid]" :src="listCovers[a.guid]" alt="" draggable="false" />
                                <span v-else class="avatar-fallback" v-html="ArtistsIcon"></span>
                            </span>
                            <span class="artist-info">
                                <span class="artist-name">{{ a.name }}</span>
                                <span class="artist-meta">{{ fmtMeta(a) }}</span>
                            </span>
                        </button>
                    </template>
                </div>
            </Scrollbar>
        </aside>

        <!-- 右侧：选中歌手详情（公共组件：头部 + 歌曲/专辑 Tab） -->
        <section class="artists-main">
            <ArtistDetail v-if="activeGuid" :artist-id="activeGuid" :artist="activeArtist" />
            <div v-else-if="!loading" class="main-empty">暂无歌手</div>
        </section>
    </div>
</template>

<script setup lang="ts">
/**
 * 歌手页（对齐原版 /artists 两栏布局）：
 * - 左栏：歌手列表（圆头像 + 名字 + 「N 首歌 · M 张专辑」，选中高亮），顶部「歌手 · N」+ 排序
 * - 右栏：选中歌手详情，复用公共组件 ArtistDetail（与 /home/artists/:artistId 同一套内容）
 * - 数据：artistApi.list → 默认选中第一个
 */
import { computed, ref } from 'vue'
import { artistApi, fetchCoverUrl, COVER_SIZE } from '../../api/music'
import { ApiError } from '../../api/http'
import { message } from '../../components/message/message'
import Scrollbar from '../../components/Scrollbar.vue'
import DropdownMenu from '../../components/DropdownMenu.vue'
import ArtistDetail from '../../components/artistDetail.vue'
import type { DropdownItem } from '../../components/DropdownMenu.vue'
import type { Artist } from '../../api/models'

import SortIcon from '../../assets/iconfont/sort.svg?raw'
import ArtistsIcon from '../../assets/iconfont/artists.svg?raw'

/* ==================== 左侧：歌手列表 ==================== */

const artists = ref<Artist[]>([])
const total = ref<number | null>(null)
const loading = ref(true)
const activeGuid = ref<string | null>(null)
/** 传给详情组件的种子对象（首屏直接显示名字/统计，不用等 detail 接口） */
const activeArtist = ref<Artist | null>(null)

/** 左栏排序：字段（按歌手名 / 按歌曲数 / 按专辑数）+ 方向；默认按歌曲数降序 */
const listSortField = ref<'name' | 'trackCount' | 'albumCount'>('trackCount')
const listSortOrder = ref<'asc' | 'desc'>('desc')

const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

const listSortMenuItems = computed<DropdownItem[]>(() => [
    { key: 'lfield:name', label: '按歌手名', icon: listSortField.value === 'name' ? CheckIcon : CheckIconGhost },
    {
        key: 'lfield:trackCount',
        label: '按歌曲数',
        icon: listSortField.value === 'trackCount' ? CheckIcon : CheckIconGhost,
    },
    {
        key: 'lfield:albumCount',
        label: '按专辑数',
        icon: listSortField.value === 'albumCount' ? CheckIcon : CheckIconGhost,
    },
    { key: 'lsort-divider', label: '', divider: true },
    { key: 'lorder:asc', label: '升序', icon: listSortOrder.value === 'asc' ? CheckIcon : CheckIconGhost },
    { key: 'lorder:desc', label: '降序', icon: listSortOrder.value === 'desc' ? CheckIcon : CheckIconGhost },
])

function onListSortSelect(item: DropdownItem) {
    if (item.key.startsWith('lfield:')) {
        listSortField.value = item.key.slice(7) as 'name' | 'trackCount' | 'albumCount'
        return
    }
    if (item.key.startsWith('lorder:')) {
        listSortOrder.value = item.key.slice(7) as 'asc' | 'desc'
    }
}

const sortedArtists = computed(() => {
    const factor = listSortOrder.value === 'asc' ? 1 : -1
    return [...artists.value].sort((a, b) => {
        if (listSortField.value === 'trackCount') return ((a.trackCount ?? 0) - (b.trackCount ?? 0)) * factor
        if (listSortField.value === 'albumCount') return ((a.albumCount ?? 0) - (b.albumCount ?? 0)) * factor
        return a.name.localeCompare(b.name, 'zh') * factor
    })
})

const listCovers = ref<Record<string, string>>({})

function loadListCovers() {
    for (const a of artists.value) {
        if (listCovers.value[a.guid] || !a.coverId) continue
        void fetchCoverUrl(a.coverId, COVER_SIZE.Small).then((url) => {
            if (url) listCovers.value[a.guid] = url
        })
    }
}

async function loadArtists() {
    loading.value = true
    try {
        const resp = await artistApi.list({ page: 1, size: 200, sort: { field: 'name', order: 'asc' } })
        artists.value = resp?.list ?? []
        total.value = resp?.total ?? artists.value.length
        loadListCovers()
        if (artists.value.length && !activeGuid.value) {
            void selectArtist(sortedArtists.value[0])
        }
    } catch (e) {
        console.error('[artists] load failed:', e)
        artists.value = []
        total.value = 0
        message.error(e instanceof ApiError ? e.message : '加载歌手失败')
    } finally {
        loading.value = false
    }
}

void loadArtists()

function fmtMeta(a: Artist | null | undefined): string {
    if (!a) return ''
    const parts: string[] = []
    if (a.trackCount != null) parts.push(`${a.trackCount} 首歌`)
    if (a.albumCount != null) parts.push(`${a.albumCount} 张专辑`)
    return parts.join(' · ') || '暂无统计'
}

function selectArtist(artist: Artist) {
    if (!artist) return
    activeGuid.value = artist.guid
    activeArtist.value = artist
}
</script>

<style scoped>
.artists-view {
    display: flex;
    width: 100%;
    height: 100%;
    overflow: hidden;
}

/* ==================== 左栏 ==================== */

.artists-sidebar {
    display: flex;
    width: 200px;
    flex: none;
    flex-direction: column;
    min-height: 0;
    border-right: 1px solid rgba(255, 255, 255, 0.06);
}

.sidebar-head {
    display: flex;
    height: 44px;
    flex: none;
    align-items: center;
    justify-content: space-between;
    padding: 0 12px 0 20px;
}

.sidebar-title {
    font-size: 12px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.55);
}

.sidebar-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 8px 20px;
}

/* 歌手项：小圆头像 + 名字 + 统计 */
.artist-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 10px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    text-align: left;
    cursor: pointer;
    transition: background-color 0.15s;
}

.artist-item:hover {
    background: rgba(255, 255, 255, 0.06);
}

.artist-item.is-active {
    background: rgba(255, 255, 255, 0.1);
}

.artist-info {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 2px;
}

.artist-name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
}

.artist-meta {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 11px;
    color: rgba(255, 255, 255, 0.45);
}

.artist-avatar {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.07);
}

.artist-avatar--sm {
    width: 44px;
    height: 44px;
}

.artist-avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.avatar-fallback {
    display: inline-flex;
    font-size: 20px;
    color: rgba(255, 255, 255, 0.3);
}

.avatar-fallback :deep(svg) {
    width: 20px;
    height: 20px;
}

.artist-item--skeleton {
    cursor: default;
}

.sk {
    display: block;
    border-radius: 8px;
}

.sk-avatar {
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: 999px;
}

.sk-name {
    width: 70%;
    height: 13px;
}

.sk-sub {
    width: 50%;
    height: 10px;
}

/* ==================== 右栏 ==================== */

.artists-main {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    overflow: hidden;
}

.main-empty {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.4);
}

/* 排序图标钮（侧栏小号） */
.icon-btn {
    display: inline-flex;
    width: 28px;
    height: 28px;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.85);
    cursor: pointer;
    transition: background-color 0.15s;
}

.icon-btn:hover {
    background: rgba(255, 255, 255, 0.1);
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
</style>
