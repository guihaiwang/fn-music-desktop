<script setup lang="ts">
/**
 * 通用「按钮 + 下拉弹窗」组件（对齐原版 web 的 Semi Dropdown 暗色弹层观感）。
 *
 * 用法一（内置圆形 ··· 触发按钮，对应歌单页「更多操作」）：
 *   <DropdownMenu :items="items" @select="onSelect" />
 *
 * 用法二（自定义触发器，通过默认插槽）：
 *   <DropdownMenu :items="items" placement="bottom-start" @select="onSelect">
 *     <button class="my-btn">操作</button>
 *   </DropdownMenu>
 *
 * 弹出位置 placement：
 *   bottom-start  下左（左对齐触发器）
 *   bottom-center 下中（相对触发器居中）
 *   bottom-end    下右（右对齐触发器，默认）
 *
 * 行为：
 * - 点击触发器开合弹层；选中菜单项、点击外部或按 Esc 后关闭
 * - 弹层 Teleport 到 body，按触发器矩形定位，滚动 / 窗口尺寸变化自动重算
 * - 超出视口自动夹紧；底部空间不足时自动向上翻转
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";

export interface DropdownItem {
  /** 唯一标识，select 事件原样回传 */
  key: string;
  label: string;
  /** 菜单图标：原始 SVG 字符串（与 iconfont `?raw` 引入产物一致） */
  icon?: string;
  /** 危险操作，红色文本 */
  danger?: boolean;
  disabled?: boolean;
  /** 在该项上方渲染分割线 */
  divider?: boolean;
  /** 子菜单（hover 展开，选择子项时以子项触发 select） */
  children?: DropdownItem[];
}

const props = withDefaults(
  defineProps<{
    items: DropdownItem[];
    /**
     * 弹层位置（相对触发器）：
     * - bottom-start：下左（左对齐触发器）
     * - bottom-center：下中（相对触发器水平居中）
     * - bottom-end：下右（右对齐触发器，默认）
     * 超出视口时自动夹紧；底部空间不足自动向上翻转。
     */
    placement?: "bottom-start" | "bottom-center" | "bottom-end";
    /** 触发方式：click 左键开合；contextmenu 右键在光标处弹出（触发器上点击不响应） */
    trigger?: "click" | "contextmenu";
    disabled?: boolean;
    /** 触发器撑满父容器宽度（如侧边栏用户区等通栏场景） */
    stretch?: boolean;
    /** 弹层最小宽度（px） */
    minWidth?: number;
    zIndex?: number;
  }>(),
  {
    placement: "bottom-end",
    trigger: "click",
    disabled: false,
    stretch: false,
    minWidth: 148,
    zIndex: 2000,
  },
);

const emit = defineEmits<{
  select: [item: DropdownItem];
  visibleChange: [visible: boolean];
  /** 弹层即将打开（右键菜单在打开前拉取数据 / 更新 items 用） */
  beforeOpen: [];
}>();

const triggerRef = ref<HTMLElement | null>(null);
const popupRef = ref<HTMLElement | null>(null);

/** 当前展开子菜单的 item key（hover 展开，离开延迟关闭） */
const activeSubmenuKey = ref<string | null>(null);
let submenuTimer: ReturnType<typeof setTimeout> | null = null;

/** 子菜单弹出方向：靠近窗口右缘翻转到左侧、父项在下半屏时向上展开 */
const submenuFlipX = ref(false);
const submenuFlipY = ref(false);

const SUBMENU_W = 182; // 子菜单宽度（168 min-width + padding/边框）
const EDGE_GAP = 8;

function openSubmenu(key: string, e?: MouseEvent) {
  if (submenuTimer) clearTimeout(submenuTimer);
  submenuTimer = null;
  // 主项 mouseenter 时按位置计算翻转向；子菜单内 mouseenter（不传 e）保持现有方向
  const el = e?.currentTarget instanceof HTMLElement ? e.currentTarget : null;
  if (el) {
    const rect = el.getBoundingClientRect();
    submenuFlipX.value = rect.right + 6 + SUBMENU_W > window.innerWidth - EDGE_GAP;
    submenuFlipY.value = rect.top > window.innerHeight / 2;
  }
  activeSubmenuKey.value = key;
}

function scheduleCloseSubmenu() {
  if (submenuTimer) clearTimeout(submenuTimer);
  submenuTimer = setTimeout(() => {
    activeSubmenuKey.value = null;
    submenuTimer = null;
  }, 150);
}

function closeSubmenu() {
  if (submenuTimer) clearTimeout(submenuTimer);
  submenuTimer = null;
  activeSubmenuKey.value = null;
}

/** 有子菜单的项：点击不触发 select（由子项触发） */
function onSelect(item: DropdownItem) {
  if (item.disabled) return;
  if (item.children?.length) {
    openSubmenu(item.key);
    return;
  }
  closeSubmenu();
  close();
  emit('select', item);
}

const visible = ref(false);
const pos = ref({ top: 0, left: 0 });
/** contextmenu 触发时的光标坐标（非空时弹层定位于光标处） */
const cursor = ref<{ x: number; y: number; align?: "left" | "right" } | null>(null);

const GAP = 8; // 弹层与触发器的间距
const EDGE = 8; // 距视口边缘的最小留白

const transformOrigin = computed(() => {
  if (cursor.value) return "top left";
  switch (props.placement) {
    case "bottom-start":
      return "top left";
    case "bottom-center":
      return "top center";
    default:
      return "top right";
  }
});

async function updatePosition() {
  const popup = popupRef.value;
  if (!popup) return;
  const pw = popup.offsetWidth;
  const ph = popup.offsetHeight;
  if (cursor.value) {
    // 光标/命令式定位：align=right 时菜单右缘对齐 x（用于行尾「更多」按钮）
    const rawLeft = cursor.value.align === "right" ? cursor.value.x - pw : cursor.value.x;
    pos.value = {
      top: clamp(cursor.value.y, EDGE, window.innerHeight - ph - EDGE),
      left: clamp(rawLeft, EDGE, window.innerWidth - pw - EDGE),
    };
    return;
  }
  const trigger = triggerRef.value;
  if (!trigger) return;
  const rect = trigger.getBoundingClientRect();
  let left: number;
  switch (props.placement) {
    case "bottom-start":
      left = rect.left;
      break;
    case "bottom-center":
      left = rect.left + rect.width / 2 - pw / 2;
      break;
    default:
      left = rect.right - pw;
  }
  left = Math.min(Math.max(left, EDGE), window.innerWidth - pw - EDGE);
  let top = rect.bottom + GAP;
  if (top + ph > window.innerHeight - EDGE && rect.top - ph - GAP >= EDGE) {
    top = rect.top - ph - GAP;
  }
  pos.value = { top, left };
}

function clamp(v: number, min: number, max: number): number {
  return Math.min(Math.max(v, min), max);
}

function open() {
  if (props.disabled || visible.value) return;
  emit("beforeOpen");
  visible.value = true;
  emit("visibleChange", true);
  void nextTick(updatePosition);
}

function close() {
  if (!visible.value) return;
  visible.value = false;
  cursor.value = null;
  closeSubmenu();
  emit("visibleChange", false);
}

function toggle() {
  visible.value ? close() : open();
}

/** 命令式打开：在指定视口坐标弹出（表格行「更多」等场景复用单个实例，避免每行渲染一个菜单） */
function openAt(x: number, y: number, align: "left" | "right" = "left") {
  cursor.value = { x, y, align };
  visible.value = true;
  emit("visibleChange", true);
  void nextTick(updatePosition);
}

/** contextmenu 触发：记录光标位置并弹出 */
function onContextMenu(e: MouseEvent) {
  if (props.trigger !== "contextmenu" || props.disabled) return;
  e.preventDefault();
  cursor.value = { x: e.clientX, y: e.clientY };
  open();
}

function onDocPointerDown(e: PointerEvent) {
  if (!visible.value) return;
  const target = e.target as Node;
  if (popupRef.value?.contains(target)) return;
  if (triggerRef.value?.contains(target)) return;
  close();
}

function onKeydown(e: KeyboardEvent) {
  if (e.key === "Escape") close();
}

function reposition() {
  if (visible.value) void updatePosition();
}

onMounted(() => {
  window.addEventListener("pointerdown", onDocPointerDown, true);
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("resize", reposition);
  window.addEventListener("scroll", reposition, { capture: true, passive: true });
});

onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", onDocPointerDown, true);
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("resize", reposition);
  window.removeEventListener("scroll", reposition, { capture: true });
});

defineExpose({ open, close, toggle, openAt });

</script>

<template>
  <span
    ref="triggerRef"
    class="fnm-dropdown"
    :class="{ 'is-disabled': disabled, 'is-stretch': stretch }"
    :role="trigger === 'contextmenu' ? undefined : 'button'"
    aria-haspopup="menu"
    :aria-expanded="trigger === 'click' ? visible : undefined"
    @click="trigger === 'click' && toggle()"
    @contextmenu="onContextMenu"
  >
    <slot>
      <!-- 默认触发器：圆形 ··· 按钮（对齐原版歌单页「更多」按钮） -->
      <button type="button" class="fnm-dropdown__more" :disabled="disabled" tabindex="-1" aria-label="更多操作">
        <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true">
          <circle cx="5" cy="12" r="1.9" />
          <circle cx="12" cy="12" r="1.9" />
          <circle cx="19" cy="12" r="1.9" />
        </svg>
      </button>
    </slot>

    <!-- 弹层放在触发器内部：Teleport 会把真实 DOM 搬到 body，不影响布局，
         但这样组件根节点是「单一元素」而非 Fragment——外部传入的 class / style
         才能正常继承到触发器上（Fragment 根会被 Vue 丢弃 attrs，单例菜单的
         隐藏样式就失效），父级 scoped 作用域 id 也会一并带上 -->
    <Teleport to="body">
      <div
      v-if="visible"
        ref="popupRef"
        class="fnm-dropdown__popup"
        role="menu"
        :style="{
          top: `${pos.top}px`,
          left: `${pos.left}px`,
          minWidth: `${minWidth}px`,
          zIndex,
          transformOrigin,
        }"
      >
        <template v-for="item in items" :key="item.key">
          <div v-if="item.divider" class="fnm-dropdown__divider" role="separator" />
          <!-- divider:true 表示「在该项上方渲染分割线」，item 本身仍需渲染（label 为空才是纯分割线） -->
          <div
            v-if="!item.divider || !!item.label"
            class="fnm-dropdown__item"
            role="menuitem"
            :class="{
              'is-danger': item.danger,
              'is-disabled': item.disabled,
              'has-submenu': item.children?.length,
              'is-submenu-open': item.children?.length && activeSubmenuKey === item.key,
            }"
            :aria-disabled="item.disabled || undefined"
            :aria-haspopup="item.children?.length ? 'menu' : undefined"
            @click.stop="onSelect(item)"
            @mouseenter="item.children?.length && openSubmenu(item.key, $event)"
            @mouseleave="item.children?.length && scheduleCloseSubmenu()"
          >
            <span v-if="item.icon" class="fnm-dropdown__icon" v-html="item.icon" />
            <span class="fnm-dropdown__label">{{ item.label }}</span>
            <svg v-if="item.children?.length" class="fnm-dropdown__chevron" viewBox="0 0 24 24" width="14"
              height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"
              stroke-linejoin="round" aria-hidden="true">
              <path d="M9 6l6 6-6 6" />
            </svg>
            <!-- 子菜单：hover 展开（右侧弹出） -->
            <div v-if="item.children?.length && activeSubmenuKey === item.key" class="fnm-dropdown__submenu"
              :class="{ 'is-flip-x': submenuFlipX, 'is-flip-y': submenuFlipY }" role="menu"
              @mouseenter="openSubmenu(item.key)" @mouseleave="scheduleCloseSubmenu()">
              <template v-for="child in item.children" :key="child.key">
                <div v-if="child.divider" class="fnm-dropdown__divider" role="separator" />
                <div v-if="!child.divider || !!child.label" class="fnm-dropdown__item" role="menuitem"
                  :class="{ 'is-danger': child.danger, 'is-disabled': child.disabled }"
                  :aria-disabled="child.disabled || undefined" @click.stop="onSelect(child)">
                  <span v-if="child.icon" class="fnm-dropdown__icon" v-html="child.icon" />
                  <span class="fnm-dropdown__label">{{ child.label }}</span>
                </div>
              </template>
            </div>
          </div>
        </template>
    </div>
    </Teleport>
  </span>
</template>

<style scoped>
.fnm-dropdown {
  display: inline-flex;
  flex: none;
}

/* 通栏触发器：撑满父容器（用组件自身作用域样式，避免跨组件 :deep 在嵌套 SCSS 下失效） */
.fnm-dropdown.is-stretch {
  width: 100%;
}

.fnm-dropdown.is-disabled {
  opacity: 0.45;
  pointer-events: none;
}

/* 内置触发器：圆形 ··· 按钮 */
.fnm-dropdown__more {
  width: 46px;
  height: 46px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: rgba(255, 255, 255, 0.1);
  color: rgba(255, 255, 255, 0.92);
  transition: background-color 0.18s, transform 0.16s;
}

.fnm-dropdown__more:hover {
  background: rgba(255, 255, 255, 0.16);
}

.fnm-dropdown__more:active {
  transform: scale(0.95);
}

/* 弹层 */
.fnm-dropdown__popup {
  position: fixed;
  padding: 8px;
  border-radius: 10px;
  background: #2a2a2f;
  border: 1px solid rgba(255, 255, 255, 0.08);
  box-shadow: 0 12px 36px rgba(0, 0, 0, 0.45);
}

.fnm-dropdown__item {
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

/* 子菜单：默认右侧弹出（对齐原版「添加到歌单 >」）；靠近窗口边缘时翻转，超高内部滚动 */
.fnm-dropdown__submenu {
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

.fnm-dropdown__submenu.is-flip-x {
  left: auto;
  right: calc(100% + 6px);
}

.fnm-dropdown__submenu.is-flip-y {
  top: auto;
  bottom: -9px;
}

.fnm-dropdown__chevron {
  flex: none;
  margin-left: auto;
  color: rgba(255, 255, 255, 0.5);
}

.fnm-dropdown__item.has-submenu .fnm-dropdown__label {
  margin-right: auto;
}

.fnm-dropdown__item:hover {
  background: rgba(255, 255, 255, 0.08);
}

.fnm-dropdown__item:active {
  background: rgba(255, 255, 255, 0.12);
}

.fnm-dropdown__item.is-danger {
  color: var(--ds-danger);
}

.fnm-dropdown__item.is-disabled {
  opacity: 0.4;
  pointer-events: none;
}

.fnm-dropdown__icon {
  display: inline-flex;
  flex: none;
  width: 16px;
  height: 16px;
  color: rgba(255, 255, 255, 0.85);
}

.fnm-dropdown__item.is-danger .fnm-dropdown__icon {
  color: inherit;
}

/* v-html 注入的 svg 不携带 scoped 属性，需 deep 穿透 */
.fnm-dropdown__icon :deep(svg) {
  width: 100%;
  height: 100%;
}

.fnm-dropdown__divider {
  height: 1px;
  margin: 6px 4px;
  background: rgba(255, 255, 255, 0.08);
}

/* 弹出动画用 CSS animation（合成器驱动，不依赖 JS 帧，避免后台/快速操作时过渡卡死） */
.fnm-dropdown__popup {
  animation: fnm-dropdown-pop-in 0.16s cubic-bezier(0.2, 0.9, 0.3, 1.15);
}

@keyframes fnm-dropdown-pop-in {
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
