<script setup lang="ts">
/**
 * 歌曲右键菜单（独立组件，多处复用）
 *
 * 受控用法：页面维护 { open, position, track } 状态，右键行时设置后交给本组件；
 * 组件内部构建菜单项（含歌单子菜单，歌单列表走全局缓存），并在打开时刷新缓存。
 *
 * - 内置动作：收藏切换、加入歌单（真实 API + toast）
 * - 其余动作（play/playNext/addToQueue/createPlaylist/viewAlbum/viewArtist/info）
 *   通过 @action 上抛，由页面接入播放器/路由
 */
import { computed, ref, watch } from 'vue'
import ContextMenu from './contextMenu.vue'
import type { DropdownItem } from './DropdownMenu.vue'
import { getCachedPlaylists } from '../api/music'
import type { Playlist, Track } from '../api/models'
import { buildTrackMenuItems, handleTrackMenuAction } from '../utils/trackMenu'

const props = defineProps<{
    open: boolean
    /** 视口坐标（鼠标位置） */
    position: { x: number; y: number }
    track: Track | null
    /**
     * 收藏页语义：true 时「取消收藏」不内部 toggle，而是 emit action（action='favorite'），
     * 由页面执行「取消收藏并从列表移除」
     */
    unfavoriteAsAction?: boolean
}>()

const emit = defineEmits<{
    close: []
    /** 需要页面处理的菜单动作（已处理收藏/加入歌单后不会触发） */
    action: [payload: { action: string; track: Track }]
}>()

const playlists = ref<Playlist[]>([])

async function loadPlaylists() {
    try {
        playlists.value = await getCachedPlaylists()
    } catch (e) {
        console.error('[track-context-menu] load playlists failed:', e)
    }
}

watch(
    () => props.open,
    (open) => {
        if (open) void loadPlaylists()
    },
)

const items = computed<DropdownItem[]>(() =>
    props.track ? buildTrackMenuItems(props.track, playlists.value) : [],
)

async function onSelect(item: DropdownItem) {
    const track = props.track
    if (!track) return
    if (props.unfavoriteAsAction && item.key === 'favorite') {
        emit('action', { action: 'favorite', track })
        return
    }
    const handled = await handleTrackMenuAction(item, track)
    if (!handled) emit('action', { action: item.key, track })
}
</script>

<template>
    <ContextMenu :open="open" :items="items" :position="position" @select="onSelect" @close="emit('close')" />
</template>
