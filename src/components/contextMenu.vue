<script setup lang="ts">
/**
 * 通用右键菜单（程序化弹出，光标处定位）—— 与 DropdownMenu 弹层同视觉。
 *
 * 用法：
 *   <ContextMenu :open="ctxOpen" :items="items" :position="ctxPos"
 *     @select="onSelect" @close="ctxOpen = false" />
 *   // 目标元素上：@contextmenu.prevent="ctxPos = { x: e.clientX, y: e.clientY }; ctxOpen = true"
 *
 * 行为：
 * - open 为 true 时 Teleport 到 body、fixed 定位到 position（自动夹紧视口）
 * - 点击外部 / Escape / 选中项后关闭（emit close）
 * - items 为空数组时不渲染
 */
import { nextTick, onBeforeUnmount, ref, watch } from 'vue'
import type { DropdownItem } from './DropdownMenu.vue'

const props = defineProps<{
    open: boolean
    items: DropdownItem[]
    /** 弹出锚点（视口坐标，通常为鼠标位置） */
    position: { x: number; y: number }
}>()

const emit = defineEmits<{
    select: [item: DropdownItem]
    close: []
}>()

const popupRef = ref<HTMLElement | null>(null)
const pos = ref({ top: 0, left: 0 })

const EDGE = 8
const GAP = 4

async function updatePosition() {
    const popup = popupRef.value
    if (!popup) return
    const pw = popup.offsetWidth
    const ph = popup.offsetHeight
    pos.value = {
        top: Math.min(Math.max(props.position.y + GAP, EDGE), window.innerHeight - ph - EDGE),
        left: Math.min(Math.max(props.position.x + GAP, EDGE), window.innerWidth - pw - EDGE),
    }
}

function onDocMouseDown(e: MouseEvent) {
    const popup = popupRef.value
    if (popup && e.target instanceof Element && popup.contains(e.target)) return
    emit('close')
}

function onDocKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
        e.stopPropagation()
        emit('close')
    }
}

watch(
    () => props.open,
    (open) => {
        if (open) {
            document.addEventListener('mousedown', onDocMouseDown, true)
            document.addEventListener('keydown', onDocKeydown, true)
            void nextTick(updatePosition)
        } else {
            document.removeEventListener('mousedown', onDocMouseDown, true)
            document.removeEventListener('keydown', onDocKeydown, true)
        }
    },
)

onBeforeUnmount(() => {
    document.removeEventListener('mousedown', onDocMouseDown, true)
    document.removeEventListener('keydown', onDocKeydown, true)
})

/** 当前展开子菜单的 item key（hover 展开，离开延迟关闭） */
const activeSubmenuKey = ref<string | null>(null)
let submenuTimer: ReturnType<typeof setTimeout> | null = null

/** 子菜单弹出方向：靠近窗口右缘翻转到左侧、父项在下半屏时向上展开 */
const submenuFlipX = ref(false)
const submenuFlipY = ref(false)

const SUBMENU_W = 182 // 子菜单宽度（168 min-width + padding/边框）
const EDGE_GAP = 8

function openSubmenu(key: string, e?: MouseEvent) {
    if (submenuTimer) clearTimeout(submenuTimer)
    submenuTimer = null
    // 主项 mouseenter 时按位置计算翻转向；子菜单内 mouseenter（不传 e）保持现有方向
    const el = e?.currentTarget instanceof HTMLElement ? e.currentTarget : null
    if (el) {
        const rect = el.getBoundingClientRect()
        submenuFlipX.value = rect.right + 6 + SUBMENU_W > window.innerWidth - EDGE_GAP
        submenuFlipY.value = rect.top > window.innerHeight / 2
    }
    activeSubmenuKey.value = key
}

function scheduleCloseSubmenu() {
    if (submenuTimer) clearTimeout(submenuTimer)
    submenuTimer = setTimeout(() => {
        activeSubmenuKey.value = null
        submenuTimer = null
    }, 150)
}

function closeSubmenu() {
    if (submenuTimer) clearTimeout(submenuTimer)
    submenuTimer = null
    activeSubmenuKey.value = null
}

function onSelect(item: DropdownItem) {
    if (item.disabled) return
    if (item.children?.length) {
        openSubmenu(item.key)
        return
    }
    closeSubmenu()
    emit('select', item)
    emit('close')
}
</script>

<template>
    <Teleport to="body">
        <div v-if="open && items.length" ref="popupRef" class="fnm-context-menu" role="menu"
            :style="{ top: `${pos.top}px`, left: `${pos.left}px` }" @contextmenu.prevent>
                <template v-for="item in items" :key="item.key">
                    <div v-if="item.divider" class="ctx-divider" role="separator" />
                    <!-- divider:true 表示「在该项上方渲染分割线」，item 本身仍需渲染（label 为空才是纯分割线） -->
                    <div v-if="!item.divider || !!item.label" class="ctx-item" role="menuitem" :class="{
                        'is-danger': item.danger, 'is-disabled': item.disabled,
                        'is-submenu-open': item.children?.length && activeSubmenuKey === item.key,
                    }" :aria-disabled="item.disabled || undefined"
                        @click="!item.disabled && onSelect(item)"
                        @mouseenter="item.children?.length && openSubmenu(item.key, $event)"
                        @mouseleave="item.children?.length && scheduleCloseSubmenu()">
                        <span v-if="item.icon" class="ctx-icon" v-html="item.icon"></span>
                        <span class="ctx-label">{{ item.label }}</span>
                        <svg v-if="item.children?.length" class="ctx-chevron" viewBox="0 0 24 24" width="14" height="14"
                            fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"
                            stroke-linejoin="round" aria-hidden="true">
                            <path d="M9 6l6 6-6 6" />
                        </svg>
                        <!-- 子菜单：hover 展开（右侧弹出） -->
                        <div v-if="item.children?.length && activeSubmenuKey === item.key" class="ctx-submenu" role="menu"
                            :class="{ 'is-flip-x': submenuFlipX, 'is-flip-y': submenuFlipY }"
                            @mouseenter="openSubmenu(item.key)" @mouseleave="scheduleCloseSubmenu()">
                            <template v-for="child in item.children" :key="child.key">
                                <div v-if="child.divider" class="ctx-divider" role="separator" />
                                <div v-if="!child.divider || !!child.label" class="ctx-item" role="menuitem"
                                    :class="{ 'is-danger': child.danger, 'is-disabled': child.disabled }"
                                    :aria-disabled="child.disabled || undefined"
                                    @click="!child.disabled && onSelect(child)">
                                    <span v-if="child.icon" class="ctx-icon" v-html="child.icon"></span>
                                    <span class="ctx-label">{{ child.label }}</span>
                                </div>
                            </template>
                        </div>
                    </div>
                </template>
        </div>
    </Teleport>
</template>

<style scoped>
/* 视觉对齐 DropdownMenu 弹层（#2a2a2f 圆角面板 + item hover 填充） */
.fnm-context-menu {
    position: fixed;
    z-index: 2600;
    min-width: 180px;
    padding: 8px;
    border-radius: 10px;
    background: #2a2a2f;
    border: 1px solid rgba(255, 255, 255, 0.08);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.45);
}

.ctx-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 38px;
    padding: 0 12px;
    border-radius: 8px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.92);
    white-space: nowrap;
    cursor: default;
    user-select: none;
    -webkit-user-select: none;
    transition: background-color 0.15s;
}

/* 子菜单：默认右侧弹出；靠近窗口边缘时翻转（水平翻到左侧、垂直向上展开），超高内部滚动 */
.ctx-submenu {
    position: absolute;
    left: calc(100% + 6px);
    top: -9px;
    min-width: 168px;
    max-height: 320px;
    overflow-y: auto;
    padding: 8px;
    border-radius: 10px;
    background: #2a2a2f;
    border: 1px solid rgba(255, 255, 255, 0.08);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.45);
}

.ctx-submenu.is-flip-x {
    left: auto;
    right: calc(100% + 6px);
}

.ctx-submenu.is-flip-y {
    top: auto;
    bottom: -9px;
}

.ctx-chevron {
    flex: none;
    margin-left: auto;
    color: rgba(255, 255, 255, 0.5);
}

.ctx-item:hover {
    background: rgba(255, 255, 255, 0.08);
}

.ctx-item:active {
    background: rgba(255, 255, 255, 0.12);
}

.ctx-item.is-danger {
    color: var(--ds-danger);
}

.ctx-item.is-disabled {
    opacity: 0.4;
    pointer-events: none;
}

.ctx-icon {
    display: inline-flex;
    flex-shrink: 0;
    font-size: 16px;
    color: rgba(255, 255, 255, 0.6);
}

.ctx-icon :deep(svg) {
    width: 16px;
    height: 16px;
}

.ctx-item.is-danger .ctx-icon {
    color: inherit;
}

.ctx-label {
    flex: 1;
}

.ctx-divider {
    height: 1px;
    margin: 6px 4px;
    background: rgba(255, 255, 255, 0.08);
}

/* 弹出动画用 CSS animation（合成器驱动，不依赖 JS 帧，避免后台/快速操作时过渡卡死） */
.fnm-context-menu {
    animation: fnm-context-pop-in 0.16s cubic-bezier(0.2, 0.9, 0.3, 1.15);
}

@keyframes fnm-context-pop-in {
    from {
        opacity: 0;
        transform: translateY(-6px) scale(0.97);
    }

    to {
        opacity: 1;
        transform: none;
    }
}
</style>
