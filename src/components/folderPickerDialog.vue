<script setup lang="ts">
/**
 * 选择音乐文件夹弹窗（对齐原版 web「添加音乐库 → 目录路径 → 点击选择」的 filePicker 弹窗）。
 *
 * - 左侧：fnOS 授权给音乐应用的目录（GET /app-center/authed-dir/list），
 *   节点标签用语义路径第二段（原版 NT：getSemanticPathFragments[1].label，如 /vol1 → 存储空间 1）
 * - 右侧：当前目录的子目录（GET /app-center/authed-dir/sub/list，原版 Ze 加载失败静默为空），
 *   点击行=选中（「选择」亮起），点击箭头=进入该目录
 * - 顶部面包屑为语义路径片段（原版 getSemanticPathFragments），可点击回跳
 * - 「授权文件夹」：打开 fnOS 授权页（原版 ot：{origin}/app-auth/pick-shared-file?appName=trim.music&...，
 *   web 端经 postMessage 回传结果；桌面端复用 SSO 窗口，关闭后刷新授权目录）
 * - disabledPaths（已有音乐库路径）在列表中置灰且不可选，避免重复建库
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { invoke } from "@tauri-apps/api/core"
import { listen, type UnlistenFn } from "@tauri-apps/api/event"
import { appCenterApi } from "../api/music"
import type { AuthedSubDir, NasAuthedDir } from "../api/models"
import { useAuthStore } from "../stores/auth"
import { buildUserMap, semanticFragments, sidebarLabel } from "../utils/pathFormat"
import { message } from "./message/message"
import CloseIcon from "../assets/iconfont/close.svg?raw"

const props = defineProps<{
    open: boolean
    /** 打开时定位的目录（编辑模式回填），会逐级下钻并选中 */
    initialPath?: string
    /** 已被占用的路径（置灰不可选） */
    disabledPaths?: string[]
}>()

const emit = defineEmits<{
    close: []
    select: [path: string]
}>()

const auth = useAuthStore()

const FolderFillIcon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="20" height="20" aria-hidden="true"><path fill="#4a9eff" d="M3 6.8C3 5.8 3.8 5 4.8 5h4.3c.5 0 1 .22 1.33.6L12 7.4h7.2c1 0 1.8.8 1.8 1.8v8c0 1-.8 1.8-1.8 1.8H4.8c-1 0-1.8-.8-1.8-1.8V6.8z"/></svg>`
const ChevronRightIcon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 6 6 6-6 6"/></svg>`

/* ==================== 数据 ==================== */
const dirs = ref<NasAuthedDir[]>([])
const dirsLoading = ref(false)
const userMap = computed(() => buildUserMap(dirs.value))

/** 左侧根节点（授权目录），标签为语义路径（/vol1 → 存储空间 1，/vol1/1000 → foolin 的文件） */
const roots = computed(() =>
    dirs.value.map((d) => ({ path: d.path, label: sidebarLabel(d.path, userMap.value) })),
)

/** 当前进入的目录（右侧列表的父目录） */
const currentNode = ref("")
const children = ref<AuthedSubDir[]>([])
const childrenLoading = ref(false)
/** 高亮选中的目录（决定「选择」按钮可用性） */
const selectedPath = ref("")

/** 面包屑：语义路径片段，可点击回跳 */
const crumbs = computed(() => semanticFragments(currentNode.value, userMap.value))

function isDisabled(path: string): boolean {
    return !!props.disabledPaths?.includes(path)
}

const canConfirm = computed(() => !!selectedPath.value && !isDisabled(selectedPath.value))

/* ==================== 加载与导航 ==================== */

async function loadDirs(): Promise<void> {
    dirsLoading.value = true
    try {
        dirs.value = await appCenterApi.authedDirList()
    } catch (e) {
        dirs.value = []
        message.error(e instanceof Error ? e.message : "获取授权目录失败")
    } finally {
        dirsLoading.value = false
    }
}

async function loadChildren(parent: string): Promise<void> {
    childrenLoading.value = true
    try {
        children.value = await appCenterApi.authedDirSubList({ parent })
    } catch {
        /* 原版 Ze：子目录加载失败静默为空 */
        children.value = []
    } finally {
        childrenLoading.value = false
    }
}

/** 进入目录：清空子级选中态并加载子列表 */
function enter(path: string): void {
    if (!path || path === currentNode.value) return
    currentNode.value = path
    selectedPath.value = ""
    void loadChildren(path)
}

/** 侧栏点击：进入该根目录并选中它（整目录授权的库可直接选择根） */
function selectRoot(path: string): void {
    currentNode.value = path
    selectedPath.value = path
    void loadChildren(path)
}

/** 子目录行点击：仅选中（再次点箭头才进入） */
function selectChild(path: string): void {
    if (isDisabled(path)) return
    selectedPath.value = path
}

function confirmSelect(): void {
    if (!canConfirm.value) return
    emit("select", selectedPath.value)
    emit("close")
}

/**
 * 打开时初始化：加载授权目录 → 定位初始节点（与 initialPath 最长前缀匹配的授权目录）
 * → 逐级下钻到 initialPath（能完整走通才选中，避免误选半途目录）
 */
watch(
    () => props.open,
    async (open) => {
        if (!open) return
        currentNode.value = ""
        selectedPath.value = ""
        children.value = []
        await loadDirs()
        if (!dirs.value.length) return

        const target = props.initialPath?.trim()
        let node = ""
        if (target) {
            // 最长前缀匹配授权目录
            let best = ""
            for (const d of dirs.value) {
                const p = d.path.endsWith("/") ? d.path.slice(0, -1) : d.path
                if ((target === p || target.startsWith(`${p}/`)) && p.length > best.length) best = p
            }
            node = best
        }
        if (!node) node = roots.value[0]?.path ?? ""
        if (!node) return
        currentNode.value = node
        await loadChildren(node)
        if (!target) return
        if (target === node) {
            selectedPath.value = node
            return
        }
        if (!target.startsWith(`${node}/`)) return
        // 逐级下钻剩余段
        const segs = target.slice(node.length + 1).split("/")
        let cur = node
        for (const seg of segs) {
            const next = children.value.find((c) => c.path === `${cur}/${seg}` || c.name === seg)
            if (!next) return
            cur = next.path
            currentNode.value = cur
            await loadChildren(cur)
        }
        if (cur === target) selectedPath.value = cur
    },
    { immediate: true },
)

/* ==================== 授权文件夹（原版 ot：fnOS 授权页 + 关闭后刷新） ==================== */
const ssoWaiting = ref(false)
let unlistenClosed: UnlistenFn | null = null

async function authorizeFolder(): Promise<void> {
    if (ssoWaiting.value) return
    try {
        const origin = new URL(auth.serverUrl).origin
        const state = crypto.randomUUID()
        // 原版授权页路径与参数（7a29 chunk：Ge/X/He + sidebarGroup）
        const u = new URL("/app-auth/pick-shared-file", origin)
        u.searchParams.set("appName", "trim.music")
        u.searchParams.set("redirectUri", `${origin}/app-auth-pick-file`)
        u.searchParams.set("state", state)
        u.searchParams.set("sidebarGroup", "myFiles,team,external,remote,storage")
        if (props.disabledPaths?.length) {
            u.searchParams.set("disabledPaths", props.disabledPaths.join(","))
        }
        await invoke("open_sso_login", { url: u.toString() })
        ssoWaiting.value = true
    } catch (e) {
        message.error(e instanceof Error ? e.message : "打开授权窗口失败")
    }
}

async function onSsoClosed(): Promise<void> {
    if (!ssoWaiting.value) return
    ssoWaiting.value = false
    // web 端授权结果经 postMessage 回传；桌面端以窗口关闭事件近似：关闭后刷新授权目录
    await loadDirs()
}

onMounted(async () => {
    try {
        unlistenClosed = await listen("sso:closed", () => {
            void onSsoClosed()
        })
    } catch {
        unlistenClosed = null
    }
})

onBeforeUnmount(() => {
    unlistenClosed?.()
    if (ssoWaiting.value) {
        void invoke("close_sso_login").catch(() => { })
    }
})

function onKeydown(e: KeyboardEvent): void {
    if (props.open && e.key === "Escape") emit("close")
}

onMounted(() => {
    window.addEventListener("keydown", onKeydown)
})
onBeforeUnmount(() => {
    window.removeEventListener("keydown", onKeydown)
})
</script>

<template>
    <Teleport to="body">
        <Transition name="fmodal" appear>
            <div v-if="open" class="fp-layer" @click.self="emit('close')">
                <div class="fp-dialog" role="dialog" aria-label="选择音乐文件夹">
                    <button type="button" class="fp-dialog__close" aria-label="关闭" @click="emit('close')">
                        <span v-html="CloseIcon"></span>
                    </button>
                    <h3 class="fp-dialog__title">选择音乐文件夹</h3>

                    <!-- 主体：面包屑 + 左侧根节点 / 右侧子目录 -->
                    <div class="fp-body">
                        <div class="fp-crumbs">
                            <template v-if="crumbs.length">
                                <template v-for="(c, i) in crumbs" :key="c.path">
                                    <span v-if="i" class="fp-crumbs__sep">/</span>
                                    <span class="fp-crumbs__item" :class="{ 'is-current': i === crumbs.length - 1 }"
                                        :title="c.path" @click="enter(c.path)">{{ c.label }}</span>
                                </template>
                            </template>
                            <span v-else class="fp-crumbs__item is-current">选择音乐文件夹</span>
                        </div>

                        <div class="fp-main">
                            <div class="fp-side">
                                <div v-if="dirsLoading" class="fp-empty">加载中…</div>
                                <div v-else-if="!roots.length" class="fp-empty">暂无授权目录</div>
                                <template v-else>
                                    <button v-for="r in roots" :key="r.path" type="button" class="fp-side__item"
                                        :class="{ 'is-active': r.path === currentNode }" :title="r.path"
                                        @click="selectRoot(r.path)">
                                        {{ r.label }}
                                    </button>
                                </template>
                            </div>

                            <div class="fp-list">
                                <div v-if="childrenLoading" class="fp-empty">加载中…</div>
                                <div v-else-if="!children.length" class="fp-empty">此目录下没有子文件夹</div>
                                <template v-else>
                                    <div v-for="c in children" :key="c.path" class="fp-row"
                                        :class="{ 'is-selected': c.path === selectedPath, 'is-disabled': isDisabled(c.path) }"
                                        @click="selectChild(c.path)">
                                        <span class="fp-row__arrow" title="进入该文件夹"
                                            @click.stop="!isDisabled(c.path) && enter(c.path)"
                                            v-html="ChevronRightIcon"></span>
                                        <span class="fp-row__icon" v-html="FolderFillIcon"></span>
                                        <span class="fp-row__name">{{ c.name }}</span>
                                    </div>
                                </template>
                            </div>
                        </div>
                    </div>

                    <div class="fp-footer">
                        <button type="button" class="fbtn fbtn--secondary" :disabled="ssoWaiting"
                            @click="authorizeFolder">
                            授权文件夹
                        </button>
                        <div class="fp-footer__right">
                            <button type="button" class="fbtn fbtn--secondary" @click="emit('close')">取消</button>
                            <button type="button" class="fbtn fbtn--primary" :disabled="!canConfirm"
                                @click="confirmSelect">选择</button>
                        </div>
                    </div>
                </div>
            </div>
        </Transition>
    </Teleport>
</template>

<style scoped>
/* ==================== 弹层与出入场（与项目其它弹窗同款） ==================== */
.fp-layer {
    position: fixed;
    inset: 0;
    z-index: 2600;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: color-mix(in srgb, #000000b3 42%, transparent);
    -webkit-backdrop-filter: blur(10px);
    backdrop-filter: blur(10px);
}

.fmodal-enter-active {
    transition: opacity 0.28s ease-out;
}

.fmodal-leave-active {
    transition: opacity 0.22s ease-in;
}

.fmodal-enter-from,
.fmodal-leave-to {
    opacity: 0;
}

.fmodal-enter-active .fp-dialog {
    transition: transform 0.38s cubic-bezier(0.34, 1.56, 0.64, 1), opacity 0.28s ease-out;
}

.fmodal-leave-active .fp-dialog {
    transition: transform 0.2s ease-in, opacity 0.2s ease-in;
}

.fmodal-enter-from .fp-dialog {
    transform: scale(0.9) translateY(24px);
    opacity: 0;
}

.fmodal-leave-to .fp-dialog {
    transform: scale(0.95) translateY(12px);
    opacity: 0;
}

/* ==================== 面板 ==================== */
.fp-dialog {
    position: relative;
    width: min(920px, calc(100vw - 48px));
    padding: 24px 28px 20px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 20px;
    background: #141416;
    box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
}

.fp-dialog__close {
    position: absolute;
    top: 18px;
    right: 18px;
    width: 32px;
    height: 32px;
    padding: 0;
    z-index: 10;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: rgba(255, 255, 255, 0.6);
    transition: background-color 0.18s, color 0.18s;
}

.fp-dialog__close:hover {
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.92);
}

.fp-dialog__title {
    margin: 0 0 16px;
    font-size: 18px;
    font-weight: 700;
    color: rgba(255, 255, 255, 0.92);
}

/* ==================== 主体面板（面包屑 + 双栏） ==================== */
.fp-body {
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 14px;
    background: #101012;
    overflow: hidden;
}

.fp-crumbs {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 13px 16px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    font-size: 13px;
    color: rgba(255, 255, 255, 0.85);
    overflow-x: auto;
    white-space: nowrap;
}

.fp-crumbs__sep {
    color: rgba(255, 255, 255, 0.35);
}

.fp-crumbs__item {
    cursor: pointer;
}

.fp-crumbs__item:hover {
    color: #fff;
}

.fp-crumbs__item.is-current {
    color: rgba(255, 255, 255, 0.92);
    font-weight: 600;
    cursor: default;
}

.fp-main {
    display: flex;
    height: 420px;
}

/* 左侧：根节点列表 */
.fp-side {
    flex: 0 0 220px;
    padding: 10px;
    border-right: 1px solid rgba(255, 255, 255, 0.06);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
}

.fp-side__item {
    padding: 10px 12px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: rgba(255, 255, 255, 0.85);
    font-size: 13px;
    text-align: left;
    cursor: pointer;
    transition: background-color 0.16s, color 0.16s;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.fp-side__item:hover {
    background: rgba(255, 255, 255, 0.06);
}

.fp-side__item.is-active {
    background: #1b73fb;
    color: #fff;
}

/* 右侧：子目录列表 */
.fp-list {
    flex: 1 1 auto;
    min-width: 0;
    padding: 10px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
}

.fp-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 10px;
    border-radius: 8px;
    cursor: pointer;
    user-select: none;
    -webkit-user-select: none;
    transition: background-color 0.16s;
}

.fp-row:hover {
    background: rgba(255, 255, 255, 0.05);
}

.fp-row.is-selected {
    background: rgba(255, 255, 255, 0.1);
}

.fp-row.is-disabled {
    opacity: 0.4;
    cursor: not-allowed;
}

.fp-row__arrow {
    flex: none;
    width: 22px;
    height: 22px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    color: rgba(255, 255, 255, 0.45);
    transition: background-color 0.16s, color 0.16s;
}

.fp-row:not(.is-disabled) .fp-row__arrow:hover {
    background: rgba(255, 255, 255, 0.1);
    color: rgba(255, 255, 255, 0.92);
}

.fp-row__icon {
    flex: none;
    display: inline-flex;
}

.fp-row__name {
    flex: 1 1 auto;
    min-width: 0;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.88);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.fp-empty {
    padding: 24px 12px;
    text-align: center;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.4);
}

/* ==================== 底部按钮 ==================== */
.fp-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    margin-top: 16px;
}

.fp-footer__right {
    display: flex;
    align-items: center;
    gap: 14px;
}

.fbtn {
    min-width: 140px;
    height: 42px;
    padding: 0 22px;
    border: 0;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 14px;
    font-weight: 600;
    transition: background-color 0.18s, transform 0.16s, opacity 0.18s;
}

.fbtn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
}

.fbtn:not(:disabled):active {
    transform: scale(0.98);
}

.fbtn--secondary {
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.92);
}

.fbtn--secondary:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.14);
}

.fbtn--primary {
    background: var(--ds-accent-red);
    color: #fff;
}

.fbtn--primary:hover:not(:disabled) {
    background: var(--ds-accent-red-hover);
}
</style>
