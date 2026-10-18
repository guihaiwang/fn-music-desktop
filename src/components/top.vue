<template>
    <div class="header">
        <div class="left">
            <div class="nav">
                <span class="button" :class="{ 'is-disabled': !canGoBack }" role="button" aria-label="上一页" tabindex="-1"
                    @click="goBack" v-html="Left"></span>
                <span class="button" :class="{ 'is-disabled': !canGoForward }" role="button" aria-label="下一页"
                    tabindex="-1" @click="goForward" v-html="Right"></span>
                <span class="button" role="button" aria-label="刷新" tabindex="-1" @click="refresh"
                    v-html="Refresh"></span>
            </div>
            <div class="search" :class="{ 'is-open': suggestOpen }">
                <form class="search-bar" @submit.prevent="submitSearch()">
                    <span v-html="Search" class="search-icon"></span>
                    <input ref="inputRef" type="text" v-model="searchText" placeholder="搜索" maxlength="100"
                        @focus="onFocus" @blur="focused = false" @keydown="onKeydown"
                        @compositionstart="composing = true" @compositionend="composing = false" />
                    <button v-if="searchText" type="button" class="search-clear" aria-label="清空" tabindex="-1"
                        @click.stop="clearSearch">
                        <span v-html="Close"></span>
                    </button>
                </form>

                <!-- 搜索建议下拉（对齐原版 Kj 弹层：分组建议 + 毛玻璃） -->
                <div v-if="suggestOpen" class="suggest-panel" @mousedown.prevent>
                    <div v-if="suggestLoading" class="suggest-loading">正在搜索“{{ searchText.trim() }}”…</div>
                    <Scrollbar v-else-if="hasSuggestions" :max-height="400">
                        <div class="suggest-groups">
                            <section v-if="suggestions && suggestions.track.items.length" class="suggest-group">
                                <div class="suggest-group-title">歌曲</div>
                                <button v-for="t in suggestions.track.items" :key="t.guid" type="button"
                                    class="suggest-item suggest-item--text" tabindex="-1" @click="goSearch('track')">
                                    <span class="suggest-item-title">{{ t.title }}</span>
                                    <span class="suggest-item-sub">{{ fmtArtists(t.artists) }}</span>
                                </button>
                            </section>
                            <section v-if="suggestions && suggestions.artist.items.length" class="suggest-group">
                                <div class="suggest-group-title">歌手</div>
                                <button v-for="a in suggestions.artist.items" :key="a.guid" type="button"
                                    class="suggest-item" tabindex="-1" @click="goSearch('artist')">
                                    <span class="suggest-avatar" :class="{ 'is-empty': !covers[a.coverId || ''] }">
                                        <img v-if="covers[a.coverId || '']" :src="covers[a.coverId || '']" alt=""
                                            draggable="false" />
                                        <span v-else v-html="UserIcon" class="suggest-cover-fallback"></span>
                                    </span>
                                    <span class="suggest-item-title">{{ a.name }}</span>
                                </button>
                            </section>
                            <section v-if="suggestions && suggestions.album.items.length" class="suggest-group">
                                <div class="suggest-group-title">专辑</div>
                                <button v-for="al in suggestions.album.items" :key="al.guid" type="button"
                                    class="suggest-item" tabindex="-1" @click="goSearch('album')">
                                    <span class="suggest-cover" :class="{ 'is-empty': !covers[al.coverId || ''] }">
                                        <img v-if="covers[al.coverId || '']" :src="covers[al.coverId || '']" alt=""
                                            draggable="false" />
                                        <span v-else v-html="AlbumsIcon" class="suggest-cover-fallback"></span>
                                    </span>
                                    <span class="suggest-item-title">{{ al.name }}</span>
                                </button>
                            </section>
                            <section v-if="suggestions && suggestions.playlist.items.length" class="suggest-group">
                                <div class="suggest-group-title">歌单</div>
                                <button v-for="p in suggestions.playlist.items" :key="p.guid" type="button"
                                    class="suggest-item" tabindex="-1" @click="goSearch('playlist')">
                                    <span class="suggest-cover" :class="{ 'is-empty': !covers[p.coverId || ''] }">
                                        <img v-if="covers[p.coverId || '']" :src="covers[p.coverId || '']" alt=""
                                            draggable="false" />
                                        <span v-else v-html="ListIcon" class="suggest-cover-fallback"></span>
                                    </span>
                                    <span class="suggest-item-title">{{ p.name }}</span>
                                </button>
                            </section>
                        </div>
                    </Scrollbar>
                    <div v-else class="suggest-loading">暂无匹配结果</div>
                </div>
            </div>
        </div>
        <div class="right">
            <section v-if="$router"></section>
            <section v-else></section>
        </div>
    </div>
</template>

<script setup lang="ts">
/**
 * 顶栏 —— 导航按钮 + 搜索框（按原版 web Yj 组件 topbar 变体还原）：
 * - 上一页/下一页：router history 导航，按 history.state 判定禁用态
 * - 刷新：重新加载当前路由（router.go(0)）
 * - 搜索框：44px 高、285px 宽、全圆角、玻璃底 hover 叠白（原版 D + surfaceStyle）；
 *   输入防抖 180ms 拉取建议（中文输入法 composition 期间不发请求，原版一致）；
 *   建议弹层分「歌曲/歌手/专辑/歌单」四组（rounded-32 毛玻璃、max-h 400 内滚动），
 *   点击外部（input 失焦）或按 Escape 关闭；点击条目或回车 → 跳 /search?q=&tab=
 *   （搜索页占位，复刻为后续任务）；清空按钮随输入出现
 */
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { searchApi, fetchCoverUrl, COVER_SIZE } from '../api/music'
import type { EntityRef, SearchSuggestResponse } from '../api/models'
import Scrollbar from './Scrollbar.vue'
import Left from '../assets/iconfont/left.svg?raw'
import Right from '../assets/iconfont/right.svg?raw'
import Search from '../assets/iconfont/search.svg?raw'
import Refresh from '../assets/iconfont/refresh.svg?raw'
import Close from '../assets/iconfont/close.svg?raw'
import UserIcon from '../assets/iconfont/user.svg?raw'
import AlbumsIcon from '../assets/iconfont/albums.svg?raw'
import ListIcon from '../assets/iconfont/list.svg?raw'

const route = useRoute()
const router = useRouter()

/** 点击刷新：由父级（HomeView）重建 main-content 区域 */
const emit = defineEmits<{
    refresh: []
}>()

/* ==================== 上一页 / 下一页 / 刷新 ==================== */

/* vue-router 在 history.state 里维护 back/forward 指针，可精确判定可导航性。
   window.history.state 非响应式，需读 route.fullPath 让路由变化触发重算 */
const canGoBack = computed(() => {
    void route.fullPath
    return !!(window.history.state?.back ?? false)
})

const canGoForward = computed(() => {
    void route.fullPath
    return !!(window.history.state?.forward ?? false)
})

function goBack() {
    if (canGoBack.value) router.back()
}

function goForward() {
    if (canGoForward.value) router.forward()
}

function refresh() {
    emit('refresh')
}

/* ==================== 搜索框（原版 Yj topbar 变体） ==================== */

const inputRef = ref<HTMLInputElement | null>(null)
const searchText = ref('')
const focused = ref(false)
const composing = ref(false)
const suggestLoading = ref(false)
const suggestions = ref<SearchSuggestResponse | null>(null)

/** 是否已在 /search 页（原版 l：此时提交走 replace 而非 push） */
const onSearchPage = computed(() => route.name === 'home-search')

const suggestOpen = computed(() => focused.value && searchText.value.trim().length > 0)

const hasSuggestions = computed(() => {
    const s = suggestions.value
    return !!s && (s.track.items.length > 0 || s.artist.items.length > 0 ||
        s.album.items.length > 0 || s.playlist.items.length > 0)
})

function onFocus() {
    focused.value = true
}

function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
        e.preventDefault()
        suggestLoading.value = false
        inputRef.value?.blur()
        return
    }
    if (e.key === 'Enter' && !composing.value) {
        submitSearch()
    }
}

/**
 * 提交/点击建议 → /search?q=&tab=（已在搜索页时 replace，对齐原版）。
 * 查询词始终用输入框当前值（原版 T() 用 p.trim()）——建议条目只决定 tab，
 * 点击建议不改写搜索框文本
 */
function goSearch(tab: string) {
    const q = searchText.value.trim()
    if (!q) return
    inputRef.value?.blur()
    router[onSearchPage.value ? 'replace' : 'push']({
        name: 'home-search',
        query: { q, tab },
    })
}

function submitSearch() {
    goSearch('track')
}

function clearSearch() {
    searchText.value = ''
    suggestions.value = null
    inputRef.value?.focus()
}

/* 输入防抖 180ms 拉取建议；composition（IME 组词）期间不发请求、不显示旧建议 */
let suggestTimer: ReturnType<typeof setTimeout> | null = null
let suggestAbort: AbortController | null = null

/** 拉取建议（可中断；abort 后旧响应不落地） */
function requestSuggestions(q: string) {
    if (suggestTimer) clearTimeout(suggestTimer)
    suggestTimer = null
    if (suggestAbort) suggestAbort.abort()
    suggestAbort = null
    if (!q) {
        suggestions.value = null
        suggestLoading.value = false
        return
    }
    suggestLoading.value = true
    suggestTimer = setTimeout(() => {
        const controller = new AbortController()
        suggestAbort = controller
        searchApi
            .suggest({ q })
            .then((resp) => {
                if (controller.signal.aborted) return
                suggestions.value = resp
                suggestLoading.value = false
                loadSuggestCovers(resp)
            })
            .catch(() => {
                if (controller.signal.aborted) return
                suggestions.value = null
                suggestLoading.value = false
            })
    }, 180)
}

watch(searchText, (value) => {
    const q = value.trim()
    if (composing.value) return
    requestSuggestions(q)
})

/* IME 组词结束且仍有输入时立即补一次拉取（组词期间的输入变化被跳过了） */
watch(composing, (composingNow) => {
    if (!composingNow && searchText.value.trim()) {
        requestSuggestions(searchText.value.trim())
    }
})

/* ==================== 建议封面（blob URL 缓存） ==================== */

const covers = ref<Record<string, string>>({})

function loadSuggestCovers(resp: SearchSuggestResponse) {
    const ids = [
        ...resp.artist.items.map((i) => i.coverId),
        ...resp.album.items.map((i) => i.coverId),
        ...resp.playlist.items.map((i) => i.coverId),
    ]
    for (const coverId of ids) {
        if (!coverId || covers.value[coverId]) continue
        void fetchCoverUrl(coverId, COVER_SIZE.Small).then((url) => {
            if (url) covers.value[coverId] = url
        })
    }
}

function fmtArtists(artists?: EntityRef[]): string {
    const names = (artists ?? []).map((a) => a.name).filter(Boolean)
    return names.length ? names.join(' / ') : '未知歌手'
}

/* 路由变化时（如点进搜索页）URL 的 q 同步回输入框（原版 useEffect [s] 行为） */
watch(
    () => route.query.q,
    (q) => {
        const value = typeof q === 'string' ? q : ''
        if (value !== searchText.value) searchText.value = value
    },
)

onBeforeUnmount(() => {
    if (suggestTimer) clearTimeout(suggestTimer)
    if (suggestAbort) suggestAbort.abort()
})
</script>

<style scoped>
.header {
    width: 100%;
    height: 100%;
    padding-right: 120px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 16px;
}

.left {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 36px;
}

.nav {
    display: flex;
    font-size: 20px;
}

.button {
    cursor: pointer;
    padding: 10px;
    border-radius: var(--radius, 10px);
    transition: background-color 0.15s, opacity 0.15s;
}

.button:hover {
    background-color: rgba(255, 255, 255, 0.12);
}

.button:active {
    transform: scale(0.96);
}

/* 无历史可导航时置灰（上一页/下一页） */
.button.is-disabled {
    opacity: 0.35;
    cursor: default;
    pointer-events: none;
}

/* ==================== 搜索框（原版 Yj topbar 变体） ==================== */

.search {
    position: relative;
}

/* 原版 D：h-11 w-[285px] rounded-[44px] px-4 gap-2，玻璃底 hover 叠白 6% */
.search-bar {
    display: flex;
    height: 30px;
    width: 285px;
    align-items: center;
    gap: 8px;
    overflow: hidden;
    padding: 0 16px;
    border-radius: 44px;
    background: rgba(255, 255, 255, 0.06);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    transition: background-color 0.2s, box-shadow 0.2s;
}

.search:hover .search-bar,
.search.is-open .search-bar {
    background: rgba(255, 255, 255, 0.12);
}

.search-icon {
    display: inline-flex;
    flex-shrink: 0;
    color: rgba(255, 255, 255, 0.55);
    font-size: 16px;
}

.search-icon :deep(svg) {
    width: 16px;
    height: 16px;
}

.search-bar input {
    min-width: 0;
    flex: 1;
    border: 0;
    outline: none;
    background: transparent;
    font-size: 14px;
    color: rgba(255, 255, 255, 0.92);
    caret-color: rgba(255, 255, 255, 0.92);
}

.search-bar input::placeholder {
    color: rgba(255, 255, 255, 0.4);
}

.search-clear {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: rgba(255, 255, 255, 0.5);
    cursor: pointer;
    transition: color 0.15s, background-color 0.15s;
}

.search-clear:hover {
    color: rgba(255, 255, 255, 0.9);
    background: rgba(255, 255, 255, 0.1);
}

.search-clear :deep(svg) {
    width: 12px;
    height: 12px;
}

/* ==================== 建议下拉（原版 Kj：rounded-32 毛玻璃、max-h 460） ==================== */

.suggest-panel {
    position: absolute;
    top: calc(100% + 8px);
    left: 0;
    z-index: 2600;
    width: 360px;
    overflow: hidden;
    border-radius: 32px;
    border: 1px solid rgba(255, 255, 255, 0.08);
    background: rgba(30, 30, 32, 0.96);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    box-shadow: 0 16px 48px rgba(0, 0, 0, 0.5);
}

.suggest-loading {
    padding: 24px 20px;
    font-size: 14px;
    color: rgba(255, 255, 255, 0.55);
}

/* 弹层内容滚动由 Scrollbar 组件接管（max-height=460），此处只保留内边距 */
.suggest-groups {
    padding: 20px 0;
}

.suggest-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
}

.suggest-group+.suggest-group {
    margin-top: 20px;
}

/* 原版 Wj：px-5 12px semibold 三级字色 */
.suggest-group-title {
    padding: 0 20px;
    font-size: 12px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.45);
}

/* 原版条目：h-9 rounded-8 px-2 hover 填充色 */
.suggest-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: calc(100% - 24px);
    margin: 0 12px;
    padding: 4px 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: rgba(255, 255, 255, 0.92);
    text-align: left;
    cursor: pointer;
    transition: background-color 0.15s;
}

.suggest-item:hover,
.suggest-item:focus-visible {
    background: rgba(255, 255, 255, 0.08);
}

.suggest-item--text {
    min-height: 36px;
}

.suggest-item-title {
    min-width: 0;
    flex: 1;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 400;
    line-height: 32px;
}

.suggest-item-sub {
    flex-shrink: 0;
    max-width: 45%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.45);
}

/* 歌手圆头像 / 专辑歌单方封面（原版 32px，Vr 组件带占位） */
.suggest-avatar,
.suggest-cover {
    display: flex;
    width: 32px;
    height: 32px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.35);
}

.suggest-cover {
    border-radius: 8px;
}

.suggest-avatar img,
.suggest-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.suggest-cover-fallback {
    display: inline-flex;
    font-size: 16px;
}

.suggest-cover-fallback :deep(svg) {
    width: 16px;
    height: 16px;
}
</style>
