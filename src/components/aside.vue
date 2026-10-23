<template>
    <div class="aside-content" :class="{ 'is-collapsed': isCollapsed, 'isWindows': isWindows }" data-tauri-drag-region>
        <div class="user-dd">
            <DropdownMenu stretch :items="userItems" placement="bottom-end" @select="onUserSelect">
                <div class="user" :title="auth.serverName || auth.serverUrl || '未连接服务器'">
                    <img src="../assets/logo.png" alt="飞牛音乐" class="user-avatar" />
                    <Transition name="aside">
                        <div class="user-info" v-show="!isCollapsed">
                            <span class="username">{{ auth.user?.name }}</span>
                            <span class="badge" v-if="auth.isAdmin">管理员</span>
                        </div>
                    </Transition>
                </div>
            </DropdownMenu>
        </div>
        <Scrollbar class="aside-scroll">
            <div class="menus">
                <div class="menu-item" :class="{ 'active': $route.name?.toString().startsWith(menu.path) }"
                    v-for="menu in menus" :title="menu.title" :key="menu.path" @click="handleClick(menu.path)">
                    <span v-html="menu.icon" class="icon"></span>
                    <Transition name="aside">
                        <span v-show="!isCollapsed">{{ menu.title }}</span>
                    </Transition>
                </div>
            </div>
            <div class="playlist">
                <div class="add">
                    <Transition name="aside">
                        <span v-show="!isCollapsed">歌单</span>
                    </Transition>
                    <div class="button" @click="handleAddPlaylist">
                        <span v-html="Plus"></span>
                    </div>
                </div>
                <div class="playlist-list">
                    <div class="playlist-item" v-for="pl in playlists" :key="pl.guid" :data-guid="pl.guid"
                        :class="{ 'active': pl.guid == $route.params.playlistId && $route.name == 'home-playlists' }"
                        :title="pl.name" @click="handlePlaylistClick(pl)"
                        @contextmenu.prevent="openPlaylistMenu($event, pl)">
                        <img v-if="pl.coverId && coverUrls[pl.coverId]" class="playlist-cover"
                            :src="coverUrls[pl.coverId]" alt="" loading="lazy" decoding="async" draggable="false" />
                        <Transition name="aside">
                            <span class="playlist-name" v-show="!isCollapsed">{{ pl.name }}</span>
                        </Transition>
                    </div>
                </div>
            </div>
        </Scrollbar>
        <div class="null" data-tauri-drag-region></div>
        <div class="bottom">
            <div class="collapse button" @click="handleCollapse" :title="isCollapsed ? '展开' : '收起'">
                <span v-html="isCollapsed ? Right : Left"></span>
            </div>
            <Transition name="aside">
                <div class="setting button" @click="$router.push({ name: 'home-settings' })" title="设置"
                    v-show="!isCollapsed" :class="{ 'active': $route.name == 'home-settings' }">
                    <svg xmlns="http://www.w3.org/2000/svg" width="1em" height="1em" viewBox="0 0 24 24"
                        fill="currentColor" class="size-4">
                        <path fill-rule="evenodd" clip-rule="evenodd"
                            d="M11.998 8.5a3.5 3.5 0 110 7 3.5 3.5 0 010-7zm0 2a1.5 1.5 0 10.001 3 1.5 1.5 0 000-3z">
                        </path>
                        <path fill-rule="evenodd" clip-rule="evenodd"
                            d="M15.64 2.216c1.3 0 2.503.688 3.162 1.807L22.4 10.14a3.668 3.668 0 010 3.718l-3.598 6.117a3.668 3.668 0 01-3.161 1.807H8.359c-1.3 0-2.503-.688-3.161-1.807L1.6 13.858a3.668 3.668 0 010-3.718l3.598-6.117a3.669 3.669 0 013.16-1.807h7.283zm-7.281 2c-.59 0-1.137.312-1.437.821l-3.598 6.117a1.667 1.667 0 000 1.69l3.598 6.117c.3.509.846.821 1.437.821h7.282c.59 0 1.137-.312 1.436-.821l3.6-6.117a1.667 1.667 0 000-1.69l-3.6-6.117a1.667 1.667 0 00-1.436-.821H8.359z">
                        </path>
                    </svg>
                </div>
            </Transition>
            <Transition name="aside">
                <div class="button pin" @click="handlePinClick" title="置顶" v-show="!isCollapsed"
                    :class="{ 'pin-active': isPinned }">
                    <span v-html="Pin"></span>
                </div>
            </Transition>
            <!-- <Transition name="aside">
                <div class="button minimal" @click="handleMinimalClick" title="极简模式" v-show="!isCollapsed">
                    <span v-html="minimal"></span>
                </div>
            </Transition> -->
        </div>
        <!-- 歌单右键菜单：全列表只渲染这一个实例，右键时按光标定位弹出（避免每行一个菜单组件） -->
        <DropdownMenu ref="plMenuRef" class="pl-menu-singleton" :items="contextItems" @select="onContextSelect">
            <span></span>
        </DropdownMenu>
        <AddPlaylist :open="playlistDialog.open" :edit-playlist="playlistDialog.edit" @close="closePlaylistDialog"
            @created="notifyPlaylistCreated" @saved="notifyPlaylistSaved" />
        <ConfirmDialog :open="showDeleteConfirm" title="删除歌单" :description="deleteDescription" confirm-text="删除"
            :loading="deleting" @cancel="showDeleteConfirm = false" @confirm="onDeleteConfirm" />
        <ChangePasswordDialog :open="showPasswordDialog" @close="showPasswordDialog = false" />
    </div>
</template>

<script setup lang="ts">
import { useRoute, useRouter } from 'vue-router'
import HomeIcon from '../assets/iconfont/home.svg?raw'
import FavoriteIcon from '../assets/iconfont/unfavorite.svg?raw'
import RecentIcon from '../assets/iconfont/recent.svg?raw'
import AlbumsIcon from '../assets/iconfont/albums.svg?raw'
import ArtistsIcon from '../assets/iconfont/artists.svg?raw'
import GenresIcon from '../assets/iconfont/genres.svg?raw'
import LibraryIcon from '../assets/iconfont/library.svg?raw'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useAuthStore } from '../stores/auth'
import { logout } from '../api/auth'
import { fetchCoverUrl, getCachedPlaylists, invalidatePlaylistCache, playlistApi, playlistList } from '../api/music'
import type { Playlist } from '../api/models'
import { playFirstPagePlaylist, playFirstPagePlaylistShuffle } from '../utils/playAll'
import { usePlayerStore } from '../stores/player'
import { closePlaylistDialog, notifyPlaylistCreated, notifyPlaylistSaved, openPlaylistDialog, playlistDialog } from '../utils/playlistDialog'
import { message } from './message/message'
import DropdownMenu, { type DropdownItem } from './DropdownMenu.vue'
import AddPlaylist from './addPlaylist.vue'
import ConfirmDialog from './confirmDialog.vue'
import ChangePasswordDialog from './changePasswordDialog.vue'
import Scrollbar from './Scrollbar.vue'
import Left from '../assets/iconfont/left.svg?raw'
import Right from '../assets/iconfont/right.svg?raw'
import Plus from '../assets/iconfont/plus.svg?raw'
import Pin from '../assets/iconfont/pin.svg?raw'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { platform } from '@tauri-apps/plugin-os'

const router = useRouter()
const route = useRoute()
const auth = useAuthStore()
const player = usePlayerStore()
/** 置顶 = 窗口 always-on-top（Tauri 窗口能力，非歌单接口）。
 *  注意不能假设默认 false：挂载时必须从窗口 API 读取真实状态，否则已置顶会被误判成未置顶。 */
const isPinned = ref(false)

const LogoutIcon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><path d="m16 17 5-5-5-5"/><path d="M21 12H9"/></svg>`

const PasswordIcon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 2l-2 2m-7.61 7.61a5.5 5.5 0 1 1-7.778 7.778 5.5 5.5 0 0 1 7.777-7.777zm0 0L15.5 7.5m0 0l3 3L22 7l-3-3m-3.5 3.5L19 4"/></svg>`

const userItems: DropdownItem[] = [
    { key: 'change-password', label: '修改密码', icon: PasswordIcon },
    { key: 'logout', label: '退出登录', icon: LogoutIcon, danger: true },
]

/* ==================== 歌单列表 ==================== */
/** 全局单一数据源（响应式 ref）：侧边栏 / 菜单子菜单 / 歌单页读同一份，任一处刷新后自动同步 */
const playlists = playlistList
const playlistsLoading = ref(false)

/** 拉取歌单列表（走全局数据源：已加载则不重复请求，失效后下次调用会重新请求） */
async function loadPlaylists() {
    if (playlistsLoading.value) return
    playlistsLoading.value = true
    try {
        await getCachedPlaylists()
    } catch (e) {
        message.error(e instanceof Error ? e.message : '加载歌单列表失败')
    } finally {
        playlistsLoading.value = false
    }
}

function handlePlaylistClick(pl: Playlist) {
    // TODO: 歌单详情路由就绪后携带 guid 跳转，暂先进入歌单页
    router.push({ name: 'home-playlists', params: { playlistId: pl.guid } })
}

/* ==================== 歌单右键菜单 ==================== */
import playIcon from '../assets/iconfont/play.svg?raw'
import randomIcon from '../assets/iconfont/random.svg?raw'
import listIcon from '../assets/iconfont/list.svg?raw'
import editIcon from '../assets/iconfont/edit.svg?raw'
import deleteIcon from '../assets/iconfont/delete.svg?raw'

/** 右键目标歌单与其歌曲数（null=获取中，前三项禁用） */
const contextPlaylist = ref<Playlist | null>(null)
const contextCount = ref<number | null>(null)

const contextItems = computed<DropdownItem[]>(() => {
    const disabled = contextCount.value === null || contextCount.value === 0
    return [
        { key: 'play', label: '播放', icon: playIcon, disabled },
        { key: 'random', label: '随机播放', icon: randomIcon, disabled },
        { key: 'purge', label: '清除失效歌曲', icon: listIcon, divider: true, disabled },
        { key: 'edit', label: '编辑', icon: editIcon },
        { key: 'delete', label: '删除', icon: deleteIcon },
    ]
})

/** 单例菜单实例：整个歌单列表共用一个，右键时按光标坐标弹出 */
const plMenuRef = ref<InstanceType<typeof DropdownMenu> | null>(null)

/** 右键打开菜单前：记录目标并拉取歌曲数量 */
function onMenuBeforeOpen(pl: Playlist) {
    contextPlaylist.value = pl
    contextCount.value = null
    void (async () => {
        try {
            const resp = await playlistApi.batchDetail({ guids: pl.guid })
            if (contextPlaylist.value?.guid === pl.guid) {
                contextCount.value = resp.list[0]?.trackCount ?? 0
            }
        } catch {
            if (contextPlaylist.value?.guid === pl.guid) contextCount.value = 0
        }
    })()
}

/**
 * 右键某个歌单：先记录目标并把菜单项切到该歌单（同时异步拉歌曲数决定前三项是否禁用），
 * 再用同一个菜单实例在光标处弹出（openAt 内部 nextTick 后定位，能拿到更新后的菜单尺寸）。
 */
function openPlaylistMenu(e: MouseEvent, pl: Playlist) {
    onMenuBeforeOpen(pl)
    plMenuRef.value?.openAt(e.clientX, e.clientY)
}

function onContextSelect(item: DropdownItem) {
    const pl = contextPlaylist.value
    if (!pl) return
    switch (item.key) {
        case 'play':
            // 顺序模式播放该歌单：侧边栏属快捷入口，曲目取第一页（与首页歌单卡同款）
            player.setPlayMode('order')
            void playFirstPagePlaylist(pl.guid)
            break
        case 'random':
            // 随机模式播放该歌单：同样取第一页，且首曲随机（与收藏页随机播放一致）
            player.setPlayMode('random')
            void playFirstPagePlaylistShuffle(pl.guid)
            break
        case 'purge':
            void purgeInvalidTracks(pl)
            break
        case 'edit':
            openPlaylistDialog({ edit: pl })
            break
        case 'delete':
            deleteTarget.value = pl
            showDeleteConfirm.value = true
            break
    }
}

/** 清除失效歌曲：先取数量再清除（原版文案带数量）；成功后失效歌单数据源（曲目数会变） */
async function purgeInvalidTracks(pl: Playlist) {
    try {
        const count = (await playlistApi.purgeTrackCount({ guid: pl.guid }))?.total ?? 0
        await playlistApi.purgeTrack({ guid: pl.guid })
        message.success(count > 0 ? `已清除 ${count} 首失效歌曲` : '没有需要清除的失效歌曲')
        invalidatePlaylistCache()
        void loadPlaylists()
    } catch (e) {
        message.error(e instanceof Error ? e.message : '清除失效歌曲失败，请重试')
    }
}

/* ==================== 删除歌单 ==================== */
const showDeleteConfirm = ref(false)
const deleteTarget = ref<Playlist | null>(null)
const deleting = ref(false)

const deleteDescription = computed(() =>
    deleteTarget.value ? `确认删除歌单${deleteTarget.value.name}？此操作将无法恢复。` : '',
)

async function onDeleteConfirm() {
    const pl = deleteTarget.value
    if (!pl || deleting.value) return
    deleting.value = true
    try {
        await playlistApi.delete({ guid: pl.guid })
        message.success('删除歌单成功')
        showDeleteConfirm.value = false
        deleteTarget.value = null
        // 删歌单后失效数据源（其余消费方下次读取会重新请求），并立刻刷新侧边栏
        invalidatePlaylistCache()
        void loadPlaylists()
        // 删除的是当前打开的歌单时，退回首页
        if (route.params.playlistId === pl.guid) {
            router.push({ name: 'home-index' })
        }
    } catch (e) {
        message.error(e instanceof Error ? e.message : '删除歌单失败，请重试')
    } finally {
        deleting.value = false
    }
}

/* ==================== 新建 / 编辑歌单（公共弹窗入口，见 utils/playlistDialog） ==================== */

/** 「+」新建歌单：走公共入口；创建成功后（数据源刷新由入口统一负责）跳转到新歌单 */
function handleAddPlaylist() {
    openPlaylistDialog({
        onCreated: (playlist: Playlist) => {
            router.push({ name: 'home-playlists', params: { playlistId: playlist.guid } })
        },
    })
}

/** 封面 blob URL 缓存：coverId → objectURL（fetchCoverUrl 内部也有缓存，此处驱动响应式更新） */
const coverUrls = ref<Record<string, string>>({})

/* 歌单就绪后按需拉取封面（无 coverId 或拉取失败时回退占位图标） */
watch(
    playlists,
    (list) => {
        for (const pl of list) {
            const coverId = pl.coverId
            if (!coverId || coverUrls.value[coverId]) continue
            void fetchCoverUrl(coverId).then((url) => {
                if (url) coverUrls.value[coverId] = url
            })
        }
    },
    { immediate: true },
)

onMounted(() => {
    void loadPlaylists()
    // 置顶状态以服务端（窗口 API）为准：挂载时同步一次，避免默认 false 造成误判
    void syncPinState()
    void initPinStateWatcher()
})

onBeforeUnmount(() => {
    // 卸载时注销窗口事件监听 + 清除回读定时器，避免泄漏
    unlistenFocus?.()
    unlistenBlur?.()
    unlistenFocus = null
    unlistenBlur = null
    stopPinPolling()
})

/* ==================== 修改密码 ==================== */
const showPasswordDialog = ref(false)

async function onUserSelect(item: DropdownItem) {
    if (item.key === 'change-password') {
        showPasswordDialog.value = true
        return
    }
    if (item.key !== 'logout') return
    try {
        await logout()
    } catch {
        /* 服务端登出失败不阻塞本地清理 */
    }
    auth.clearSession()
    router.replace({ name: 'login' })
}

const menus = [
    { title: "首页", path: 'home-index', icon: HomeIcon },
    { title: "收藏", path: 'home-favorites', icon: FavoriteIcon },
    { title: "最近", path: 'home-recent', icon: RecentIcon },
    { title: '专辑', path: 'home-albums', icon: AlbumsIcon },
    { title: '歌手', path: 'home-artists', icon: ArtistsIcon },
    { title: '风格', path: 'home-genres', icon: GenresIcon },
    { title: "音乐库", path: 'home-library', icon: LibraryIcon },
]
const isCollapsed = ref(false)
/** 当前平台是否为 Windows（与 App.vue 同源：Tauri OS 插件 platform()），供侧栏样式类 isWindows 使用 */
const isWindows = computed(() => platform() === 'windows')
const width = ref('220px')

function handleClick(path: string) {
    router.push({ name: path })
}

function handleCollapse() {
    isCollapsed.value = !isCollapsed.value
    if (isCollapsed.value) {
        width.value = '66px'
    } else {
        width.value = '220px'
    }
}

/** 置顶按钮点击：切换窗口置顶，并以窗口 API 返回的真实状态回写 isPinned（不靠本地标记猜） */
async function handlePinClick() {
    if (isPinned.value) {
        await cancelWindowTop()
    } else {
        await setWindowTop()
    }
    isPinned.value = await checkIsTop()
}

/** 从窗口 API 同步一次置顶状态（挂载时调用；窗口被外部改变时也可复用） */
async function syncPinState() {
    isPinned.value = await checkIsTop()
}

// 开启置顶
async function setWindowTop() {
    const win = getCurrentWindow()
    await win.setAlwaysOnTop(true)
}

// 取消置顶
async function cancelWindowTop() {
    const win = getCurrentWindow()
    await win.setAlwaysOnTop(false)
}

// 查询当前是否已经置顶（窗口 always-on-top 的真实状态）
async function checkIsTop() {
    const win = getCurrentWindow()
    return await win.isAlwaysOnTop()
}

/* ==================== 置顶状态的实时跟随 ====================
 * Tauri / 操作系统没有「always-on-top 改变」事件，无法直接订阅该状态。
 * 因此组合两种手段近似实时：
 *   1) 窗口事件监听 tauri://focus / tauri://blur —— 每次重新聚焦时立刻回读一次；
 *   2) 聚焦期间的低频定时器（2s）—— 捕获「窗口在前台时被外部程序改动置顶」的情况。
 */

/** 置顶状态回读间隔（毫秒）：低频，仅窗口聚焦时运行 */
const PIN_POLL_INTERVAL = 2000
/** 聚焦期回读定时器句柄（null 表示未运行） */
let pinPollTimer: number | null = null
/** 窗口事件解绑函数（组件卸载时调用，防止监听泄漏） */
let unlistenFocus: UnlistenFn | null = null
let unlistenBlur: UnlistenFn | null = null

/** 启动聚焦期回读定时器（幂等：已在运行则不再创建） */
function startPinPolling() {
    if (pinPollTimer !== null) return
    pinPollTimer = window.setInterval(() => {
        void syncPinState()
    }, PIN_POLL_INTERVAL)
}

/** 停止并清除回读定时器（窗口失焦或组件卸载时调用） */
function stopPinPolling() {
    if (pinPollTimer === null) return
    window.clearInterval(pinPollTimer)
    pinPollTimer = null
}

/**
 * 注册置顶状态观察：窗口获得焦点时立即同步并启动低频回读，失去焦点时停止回读。
 * 挂载时若窗口已处于聚焦态（不会再有 focus 事件），也直接启动回读。
 */
async function initPinStateWatcher() {
    const win = getCurrentWindow()
    unlistenFocus = await win.listen('tauri://focus', () => {
        void syncPinState()
        startPinPolling()
    })
    unlistenBlur = await win.listen('tauri://blur', () => {
        stopPinPolling()
    })
    // 挂载瞬间窗口通常已聚焦，此时不会有新的 focus 事件，需主动判断一次
    if (await win.isFocused()) {
        startPinPolling()
    }
}
// /** 极简模式切换按钮 */
// function handleMinimalClick() {
// }
</script>

<style scoped>
/* 歌单右键菜单（单例）：触发器只是定位锚点，必须完全不可见（弹层 Teleport 到 body 由 openAt 定位）。
   position:absolute 让它脱离 flex 流，不会在侧边栏底部多占一个 gap */
.pl-menu-singleton {
    position: absolute;
    width: 0;
    height: 0;
    overflow: hidden;
    pointer-events: none;
}

/* 滚动区：撑满侧边栏内容宽度（父级 align-items:flex-start 会让它收缩） */
.aside-scroll {
    width: 100%;
}

/* 高度跟随内容（覆盖组件默认 height:100%，双类选择器保证优先级）：
   列表不满一屏时滚动区收缩到内容高度，剩余空白留给 .null 拖拽区；
   列表超长时由 flex 自动压缩出滚动视口，滑块照常工作 */
.aside-content .aside-scroll {
    height: auto;
    flex: 0 1 auto;
    min-height: 0;
}

/* 滑块更细一点，贴合侧边栏的窄场景 */
.aside-content .aside-scroll {
    --fnm-scrollbar-thickness: 6px;
}

/* 关键：给内容预留滑块宽度，滑块只落在预留的留白里，不再压住菜单/歌单/"+"按钮 */
.aside-content :deep(.fnm-scrollbar__wrap) {
    padding-right: 10px;
}

/* 侧边栏不需要横向滑块 */
.aside-content :deep(.fnm-scrollbar__bar.is-horizontal) {
    display: none;
}

/* 收起态：内容本来就窄，直接隐藏滑块（滚轮/触控板照样能滚），并撤掉预留留白 */
.aside-content.is-collapsed :deep(.fnm-scrollbar__bar) {
    display: none;
}

.aside-content.is-collapsed :deep(.fnm-scrollbar__wrap) {
    padding-right: 0;
}

.aside-content {
    width: v-bind(width);
    /* 禁止被 flex 压缩：.main 的 width:100% 基准巨大，会把 aside 挤成小数宽度，
       导致行背景右边缘落在半个设备像素上，WKWebView 的 backdrop-filter 光栅
       在该列错位 1px，透过 active/hover 行的半透明背景显示为一条会漂移的竖线 */
    flex: none;
    /* 强独占一层合成，稳定 backdrop-filter 的光栅化 */
    transform: translateZ(0);
    height: 100%;
    padding: 30px 15px 15px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-start;
    gap: 10px;
    /* box-shadow: inset 0 0 0 1px #ffffff1f; */
    border-right: 1px solid #ffffff1f;
    transition: width 0.5s cubic-bezier(.4, 0, .2, 1);
    backdrop-filter: blur(44px);
    -webkit-backdrop-filter: blur(44px);

    &.isWindows {
        padding-top: 15px;
    }

    .null {
        flex: 1 1 auto;
        min-height: 10px;
        width: calc(100% + 30px);
        margin: -10px -15px;
    }

    .user-dd {
        width: 100%;
    }

    .user {
        width: 100%;
        height: 46px;
        display: flex;
        align-items: center;
        justify-content: flex-start;
        padding: 0 3px;
        gap: 10px;
        overflow: hidden;
        cursor: default;
        border-radius: var(--radius);

        &:hover {
            background-color: #ffffff0d;
        }

        .user-avatar {
            width: 30px;
            height: 30px;
            border-radius: var(--radius);
            box-shadow: 0 0 3px 0 #ffffff1f;
        }

        .user-info {
            display: flex;
            align-items: flex-start;
            justify-content: flex-start;
            gap: 5px;

            .username {
                font-size: 16px;
                max-width: 110px;
                overflow: hidden;
                text-overflow: ellipsis;
                white-space: nowrap;
            }

            .badge {
                padding: 2px 6px;
                width: 50px;
                border-radius: var(--radius);
                background-color: #ffffff1a;
                color: #ffffffcc;
                font-size: 12px;
            }
        }
    }

    .menus {
        width: 100%;
        display: flex;
        flex-direction: column;
        gap: 2px;
        overflow: hidden;

        .menu-item {
            width: 100%;
            height: 36px;
            padding: 0 11px;
            overflow: hidden;
            border-radius: var(--radius);
            display: flex;
            align-items: center;
            justify-content: flex-start;
            gap: 10px;
            cursor: default;
            user-select: none;
            -webkit-user-select: none;

            &.active {
                background-color: #ffffff14;
            }

            &:hover {
                background-color: #ffffff14;
            }
        }
    }

    .playlist {
        width: 100%;
        min-height: 0;
        display: flex;
        flex-direction: column;

        .add {
            font-size: 12px;
            height: 36px;
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 4px;
            overflow: hidden;
        }
    }

    .playlist-list {
        width: 100%;
        display: flex;
        flex-direction: column;
        gap: 2px;
    }

    .playlist-item {
        width: 100%;
        height: 32px;
        flex: none;
        padding: 0 8px;
        display: flex;
        align-items: center;
        justify-content: flex-start;
        gap: 10px;
        overflow: hidden;
        border-radius: var(--radius);
        cursor: default;
        user-select: none;
        -webkit-user-select: none;

        &.active {
            background-color: #ffffff14;
        }

        &:hover {
            background-color: #ffffff14;
        }

        .playlist-cover {
            width: 20px;
            height: 20px;
            flex: none;
            border-radius: 4px;
            object-fit: cover;
        }

        .playlist-name {
            font-size: 12px;
            flex: 1 1 auto;
            min-width: 0;
            overflow: hidden;
            text-overflow: ellipsis;
            white-space: nowrap;
        }
    }

    .bottom {
        display: flex;
        justify-content: flex-start;
        align-items: center;
        width: 100%;
        border-top: 1px solid #ffffff1f;
        padding-top: 10px;
        gap: 10px;
        font-size: 16px;
    }

    .button {
        cursor: pointer;
        padding: 10px;
        border-radius: var(--radius);

        &.active {
            background-color: #ffffff14;
        }

        &:hover {
            background-color: #ffffff1f;
        }

        &.pin-active {
            /* background-color: #ffffff14; */
            color: #6bab45;
        }
    }

    .aside-enter-active {
        transition: opacity 0.3s ease;
        transition-delay: 0.15s;
    }

    .aside-leave-active {
        transition: opacity 0.3s ease;
    }

    .aside-enter-from,
    .aside-leave-to {
        opacity: 0;
    }
}
</style>