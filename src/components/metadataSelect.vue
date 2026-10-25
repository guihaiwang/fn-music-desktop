<script setup lang="ts">
/**
 * 元数据标签选择下拉（歌曲信息弹窗的歌手/风格选择器，对齐原版 web trackInfo 弹窗）。
 *
 * - 触发器：已选项 chips（歌手带头像，可 × 移除）+ 展开箭头
 * - 弹层（Teleport 到 body，按触发器矩形定位，空间不足自动向上展开）：
 *   搜索框 → 选项列表（点击切换选中）→ 底部「+ 新建」
 * - 点「+ 新建」后切换为行内输入 + 保存（图3 交互）；重名选项直接选中不发请求，
 *   新名字 emit create 交给父组件调接口，成功后父组件追加选项并调 closeCreate()
 */
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue"
import Scrollbar from "./Scrollbar.vue"
import SearchIcon from "../assets/iconfont/search.svg?raw"
import PlusIcon from "../assets/iconfont/plus.svg?raw"
import UserIcon from "../assets/iconfont/user.svg?raw"
import DownIcon from "../assets/iconfont/down.svg?raw"

export interface MetadataSelectOption {
  guid: string
  name: string
  /** 歌手头像（fetchCoverUrl 产物，可为空显示占位图标） */
  avatarUrl?: string | null
}

const props = withDefaults(
  defineProps<{
    options: MetadataSelectOption[]
    /** 已选 guid 列表（多选） */
    selected: string[]
    searchPlaceholder?: string
    /** 底部「+ 新建」文案（如 新建歌手 / 新建风格） */
    createLabel: string
    /** 新建输入框占位（如 输入标签名称..） */
    createPlaceholder: string
    maxCreateLength?: number
    loading?: boolean
    disabled?: boolean
    /** 是否显示新建入口（原版仅管理员） */
    canCreate?: boolean
    /** 选项/选中 chips 是否带头像（歌手 true，风格 false） */
    withAvatar?: boolean
  }>(),
  {
    searchPlaceholder: "",
    maxCreateLength: 30,
    loading: false,
    disabled: false,
    canCreate: false,
    withAvatar: false,
  },
)

const emit = defineEmits<{
  toggle: [guid: string]
  remove: [guid: string]
  create: [name: string]
}>()

const open = ref(false)
const search = ref("")
const creating = ref(false)
const createName = ref("")
const createInput = ref<HTMLInputElement | null>(null)
const triggerRef = ref<HTMLElement | null>(null)
const popRef = ref<HTMLElement | null>(null)

/** 弹层定位（fixed）：below=true 用 top，否则贴底展开 */
const pos = ref({ top: 0, bottom: 0, left: 0, width: 0, below: true })

const selectedOptions = computed(() =>
  props.selected
    .map((guid) => props.options.find((o) => o.guid === guid))
    .filter((o): o is MetadataSelectOption => !!o),
)

const filtered = computed(() => {
  const q = search.value.trim().toLowerCase()
  if (!q) return props.options
  return props.options.filter((o) => o.name.toLowerCase().includes(q))
})

function syncPos(): void {
  const el = triggerRef.value
  if (!el) return
  const r = el.getBoundingClientRect()
  const below = window.innerHeight - r.bottom > 340
  pos.value = {
    top: r.bottom + 6,
    bottom: window.innerHeight - r.top + 6,
    left: Math.max(8, Math.min(r.right - 300, window.innerWidth - 308)),
    width: Math.max(r.width, 300),
    below,
  }
}

function toggleOpen(): void {
  if (props.disabled) return
  open.value = !open.value
}

watch(open, (o) => {
  if (o) {
    syncPos()
    search.value = ""
    creating.value = false
    createName.value = ""
    document.addEventListener("mousedown", onDocMousedown, true)
    // 捕获阶段监听所有滚动：弹层/触发器内部滚动（如选项列表）不关闭，
    // 外部滚动（弹窗内容、页面）会使 fixed 定位失效，需关闭
    window.addEventListener("scroll", onDocScroll, true)
  } else {
    document.removeEventListener("mousedown", onDocMousedown, true)
    window.removeEventListener("scroll", onDocScroll, true)
    creating.value = false
    createName.value = ""
  }
})

function onDocMousedown(e: MouseEvent): void {
  const t = e.target as Node | null
  if (!t) return
  if (popRef.value?.contains(t) || triggerRef.value?.contains(t)) return
  open.value = false
}

/** 外部滚动关闭弹层；弹层/触发器内部的滚动（选项列表选择）忽略 */
function onDocScroll(e: Event): void {
  const t = e.target as Node | null
  if (t && (popRef.value?.contains(t) || triggerRef.value?.contains(t))) return
  close()
}

function close(): void {
  open.value = false
}

/** 点「+ 新建」：进入行内输入模式（图3） */
async function startCreate(): Promise<void> {
  creating.value = true
  await nextTick(() => createInput.value?.focus())
}

function exitCreate(): void {
  creating.value = false
  createName.value = ""
}

/** 保存新建：重名直接选中；新名字交给父组件调接口（失败保持输入便于重试） */
function submitCreate(): void {
  const name = createName.value.trim()
  if (!name) return
  const exist = props.options.find((o) => o.name.toLowerCase() === name.toLowerCase())
  if (exist) {
    if (!props.selected.includes(exist.guid)) emit("toggle", exist.guid)
    exitCreate()
    return
  }
  emit("create", name)
}

/** 选中项 chips 的移除（触发器内，不冒泡到开关） */
function onChipRemove(guid: string): void {
  if (props.disabled) return
  emit("remove", guid)
}

onBeforeUnmount(() => {
  document.removeEventListener("mousedown", onDocMousedown, true)
  window.removeEventListener("scroll", onDocScroll, true)
})

defineExpose({ closeCreate: exitCreate })
</script>

<template>
  <div ref="triggerRef" class="ms">
    <div class="ms__field" :class="{ 'is-open': open, 'is-disabled': disabled }" @click="toggleOpen">
      <div v-if="selectedOptions.length" class="ms__chips">
        <span v-for="o in selectedOptions" :key="o.guid" class="ms__chip">
          <template v-if="withAvatar">
            <img v-if="o.avatarUrl" class="ms__chip-avatar" :src="o.avatarUrl" alt="" draggable="false" />
            <span v-else class="ms__chip-avatar ms__chip-avatar--fallback" v-html="UserIcon"></span>
          </template>
          <span class="ms__chip-name">{{ o.name }}</span>
          <button type="button" class="ms__chip-x" aria-label="移除" @click.stop="onChipRemove(o.guid)">
            ×
          </button>
        </span>
      </div>
      <span v-else class="ms__placeholder"></span>
      <span class="ms__arrow" :class="{ 'is-open': open }" v-html="DownIcon"></span>
    </div>

    <Teleport to="body">
      <div v-if="open" ref="popRef" class="ms__pop" :style="pos.below
        ? { top: `${pos.top}px`, left: `${pos.left}px`, width: `${pos.width}px` }
        : { bottom: `${pos.bottom}px`, left: `${pos.left}px`, width: `${pos.width}px` }">
        <div class="ms__search">
          <span class="ms__search-icon" v-html="SearchIcon"></span>
          <input v-model="search" :placeholder="searchPlaceholder" spellcheck="false" />
        </div>

        <Scrollbar class="ms__list" :max-height="240">
          <div v-if="loading" class="ms__empty">加载中…</div>
          <div v-else-if="!filtered.length" class="ms__empty">无匹配结果</div>
          <button v-else v-for="o in filtered" :key="o.guid" type="button" class="ms__item"
            :class="{ 'is-selected': selected.includes(o.guid) }" @click="emit('toggle', o.guid)">
            <template v-if="withAvatar">
              <img v-if="o.avatarUrl" class="ms__avatar" :src="o.avatarUrl" alt="" draggable="false" />
              <span v-else class="ms__avatar ms__avatar--fallback" v-html="UserIcon"></span>
            </template>
            <span class="ms__item-name">{{ o.name }}</span>
          </button>
        </Scrollbar>

        <div v-if="canCreate && !disabled" class="ms__create">
          <template v-if="creating">
            <input ref="createInput" v-model="createName" class="ms__create-input" :placeholder="createPlaceholder"
              :maxlength="maxCreateLength" spellcheck="false" @keydown.enter.prevent="submitCreate" />
            <button type="button" class="ms__create-save" @click="submitCreate">保存</button>
          </template>
          <button v-else type="button" class="ms__create-btn" @click="startCreate">
            <span class="ms__plus" v-html="PlusIcon"></span>{{ createLabel }}
          </button>
        </div>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.ms {
  min-width: 0;
}

/* 触发器：右侧控件区整体可点 */
.ms__field {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  min-height: 32px;
  cursor: pointer;
  border-radius: 8px;
  transition: background-color 0.15s;
}

.ms__field:hover:not(.is-disabled) {
  background: rgba(255, 255, 255, 0.05);
}

.ms__field.is-disabled {
  cursor: default;
}

.ms__chips {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  flex-wrap: wrap;
  gap: 6px;
  min-width: 0;
}

.ms__chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 160px;
  padding: 3px 8px 3px 4px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.1);
  font-size: 12px;
  color: rgba(255, 255, 255, 0.92);
}

.ms__chip-avatar {
  width: 20px;
  height: 20px;
  border-radius: 50%;
  object-fit: cover;
  flex: none;
}

.ms__chip-avatar--fallback {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: rgba(255, 255, 255, 0.14);
  color: rgba(255, 255, 255, 0.6);
  font-size: 12px;
}

.ms__chip-avatar--fallback :deep(svg) {
  width: 12px;
  height: 12px;
}

.ms__chip-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ms__chip-x {
  flex: none;
  width: 16px;
  height: 16px;
  padding: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.14);
  color: rgba(255, 255, 255, 0.7);
  font-size: 12px;
  line-height: 1;
  cursor: pointer;
  transition: background-color 0.15s, color 0.15s;
}

.ms__chip-x:hover {
  background: rgba(255, 255, 255, 0.26);
  color: #fff;
}

.ms__placeholder {
  min-height: 20px;
}

.ms__arrow {
  flex: none;
  width: 14px;
  height: 14px;
  display: inline-flex;
  color: rgba(255, 255, 255, 0.5);
  transition: transform 0.18s;
}

.ms__arrow.is-open {
  transform: rotate(180deg);
}

.ms__arrow :deep(svg) {
  width: 14px;
  height: 14px;
}

/* ==================== 弹层 ==================== */
.ms__pop {
  position: fixed;
  z-index: 2700;
  display: flex;
  flex-direction: column;
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 12px;
  background: #1b1b1e;
  box-shadow: 0 12px 36px rgba(0, 0, 0, 0.55);
  overflow: hidden;
}

.ms__search {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.06);
}

.ms__search-icon {
  flex: none;
  display: inline-flex;
  color: rgba(255, 255, 255, 0.45);
}

.ms__search-icon :deep(svg) {
  width: 15px;
  height: 15px;
}

.ms__search input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: none;
  background: transparent;
  color: rgba(255, 255, 255, 0.92);
  font-size: 13px;
}

.ms__search input::placeholder {
  color: rgba(255, 255, 255, 0.35);
}

/* 选项列表：统一滚动条组件（Scrollbar 根默认 height:100%，此处按内容收缩） */
.ms__pop .ms__list {
  height: auto;
  flex: none;
}

.ms__list :deep(.fnm-scrollbar__view) {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 6px;
}

.ms__item {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 10px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: rgba(255, 255, 255, 0.88);
  font-size: 13px;
  text-align: left;
  cursor: pointer;
  transition: background-color 0.14s;
}

.ms__item:hover {
  background: rgba(255, 255, 255, 0.07);
}

.ms__item.is-selected {
  background: rgba(255, 255, 255, 0.12);
}

.ms__avatar {
  width: 26px;
  height: 26px;
  border-radius: 50%;
  object-fit: cover;
  flex: none;
}

.ms__avatar--fallback {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: rgba(255, 255, 255, 0.1);
  color: rgba(255, 255, 255, 0.55);
}

.ms__avatar--fallback :deep(svg) {
  width: 13px;
  height: 13px;
}

.ms__item-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ms__empty {
  padding: 18px 10px;
  text-align: center;
  font-size: 12px;
  color: rgba(255, 255, 255, 0.4);
}

/* 新建区：默认「+ 新建」；点击后为 行内输入 + 保存（图3） */
.ms__create {
  border-top: 1px solid rgba(255, 255, 255, 0.06);
  padding: 6px;
}

.ms__create-btn {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 10px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: rgba(255, 255, 255, 0.85);
  font-size: 13px;
  cursor: pointer;
  transition: background-color 0.14s;
}

.ms__create-btn:hover {
  background: rgba(255, 255, 255, 0.07);
}

.ms__plus {
  display: inline-flex;
  color: rgba(255, 255, 255, 0.6);
}

.ms__plus :deep(svg) {
  width: 14px;
  height: 14px;
}

.ms__create-input {
  flex: 1;
  min-width: 0;
  height: 32px;
  padding: 0 10px;
  border: 0;
  border-radius: 8px;
  outline: none;
  background: rgba(255, 255, 255, 0.08);
  color: rgba(255, 255, 255, 0.92);
  font-size: 13px;
}

.ms__create-input::placeholder {
  color: rgba(255, 255, 255, 0.35);
}

.ms__create input,
.ms__create button {
  font-family: inherit;
}

/* 行内输入 + 保存 的组合行 */
.ms__create {
  display: flex;
  align-items: center;
  gap: 8px;
}

.ms__create-save {
  flex: none;
  padding: 0 14px;
  height: 32px;
  border: 0;
  border-radius: 8px;
  background: var(--ds-accent-red);
  color: #fff;
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  transition: background-color 0.15s;
}

.ms__create-save:hover {
  background: var(--ds-accent-red-hover);
}
</style>
