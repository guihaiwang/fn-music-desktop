<script setup lang="ts">
/**
 * 局域网服务器发现弹窗。
 *
 * - 由登录页常驻挂载，open 控制显隐
 * - 打开时调用 Rust 命令 discover_servers（mDNS 浏览 `_trim_music._tcp`）
 * - 搜索中展示封面图 + 省略号动画；搜索完成展示设备列表
 * - 点击设备后向外抛出建议的服务器地址，由登录页回填地址栏
 */
import { onBeforeUnmount, onMounted, ref, watch } from "vue"
import { invoke } from "@tauri-apps/api/core"
import coverUrl from "../assets/img/Bbv9gbFAoN9Jwls2.png"

/** Rust discover_servers 命令返回的设备结构 */
interface DiscoveredServer {
  name: string
  host: string
  url: string
  port: number
}

const props = defineProps<{
  open: boolean
}>()

const emit = defineEmits<{
  close: []
  select: [url: string, name: string]
}>()

/** 是否正在搜索 */
const loading = ref(false)
/** 搜索到的设备列表 */
const servers = ref<DiscoveredServer[]>([])
/** 搜索失败信息 */
const error = ref("")

/** 本次搜索序号：关闭弹窗后丢弃迟到的返回结果 */
let runId = 0

/**
 * 执行一次局域网发现。
 * Tauri 命令内部用 mDNS 浏览 `_trim_music._tcp`，超时后返回已解析的设备。
 */
async function discover(): Promise<void> {
  const current = ++runId
  loading.value = true
  servers.value = []
  error.value = ""
  try {
    const list = await invoke<DiscoveredServer[]>("discover_servers", { timeoutMs: 5000 })
    if (current !== runId) return
    servers.value = list
  } catch (e) {
    if (current !== runId) return
    // 纯浏览器预览（无 Tauri runtime）时 invoke 不可用，给出可读提示
    const inTauri =
      typeof window !== "undefined" &&
      Boolean((window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__)
    error.value = inTauri
      ? e instanceof Error
        ? e.message
        : String(e)
      : "浏览器预览无法使用局域网发现，请在桌面客户端内使用"
  } finally {
    if (current === runId) loading.value = false
  }
}

/** 点击设备：把地址与设备名抛给父组件并关闭弹窗 */
function choose(server: DiscoveredServer): void {
  emit("select", server.url, server.name)
  emit("close")
}

/** Esc 关闭弹窗 */
function onKeydown(e: KeyboardEvent): void {
  if (props.open && e.key === "Escape") emit("close")
}

watch(
  () => props.open,
  (open) => {
    if (open) {
      void discover()
    } else {
      // 关闭后让在途请求的结果失效
      runId++
    }
  },
  { immediate: true },
)

onMounted(() => window.addEventListener("keydown", onKeydown))
onBeforeUnmount(() => {
  runId++
  window.removeEventListener("keydown", onKeydown)
})
</script>

<template>
  <Teleport to="body">
    <Transition name="discover-modal" appear>
      <div v-if="open" class="discover-layer" @click.self="emit('close')">
        <div class="discover-dialog" role="dialog" aria-modal="true" aria-label="发现局域网服务器">
          <header class="discover-header">
            <div class="discover-heading">
              <h2 class="discover-title">发现局域网服务器</h2>
              <p class="discover-subtitle">自动查找同一网络下运行飞牛音乐服务的设备</p>
            </div>
            <button type="button" class="discover-close" aria-label="关闭" @click="emit('close')">
              <svg viewBox="0 0 16 16" width="14" height="14" fill="none" aria-hidden="true">
                <path d="M3.5 3.5 L12.5 12.5 M12.5 3.5 L3.5 12.5" stroke="currentColor" stroke-width="1.6"
                  stroke-linecap="round" />
              </svg>
            </button>
          </header>

          <!-- 搜索中：封面图 + 省略号动画 -->
          <div v-if="loading" class="discover-loading">
            <img :src="coverUrl" class="discover-hero" alt="" />
            <p class="discover-loading-text">
              正在搜索局域网设备
              <span class="discover-dots" aria-hidden="true">
                <i>.</i><i>.</i><i>.</i>
              </span>
            </p>
          </div>

          <!-- 搜索结果 -->
          <div v-else-if="servers.length" class="discover-list">
            <button v-for="s in servers" :key="`${s.url}`" type="button" class="discover-item" @click="choose(s)">
              <img :src="coverUrl" class="discover-item-cover" alt="" />
              <span class="discover-item-meta">
                <span class="discover-item-name">{{ s.name || s.host }}</span>
                <span class="discover-item-url">{{ s.url }}</span>
              </span>
              <svg class="discover-item-arrow" viewBox="0 0 16 16" width="16" height="16" fill="none"
                aria-hidden="true">
                <path d="M6 3.5 L10.5 8 L6 12.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"
                  stroke-linejoin="round" />
              </svg>
            </button>
          </div>

          <!-- 空结果 / 失败 -->
          <div v-else class="discover-empty">
            <img :src="coverUrl" class="discover-hero discover-hero--muted" alt="" />
            <p class="discover-empty-text">{{ error || "未发现局域网内的服务器" }}</p>
            <p class="discover-empty-hint">请确认 NAS 与本机处于同一局域网，且飞牛音乐服务正在运行</p>
            <button type="button" class="discover-retry" @click="discover">重新搜索</button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.discover-layer {
  position: fixed;
  inset: 0;
  z-index: 2700;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: color-mix(in srgb, #000000b3 42%, transparent);
  -webkit-backdrop-filter: blur(10px);
  backdrop-filter: blur(10px);
}

/* 出入场动画（与确认弹窗同款） */
.discover-modal-enter-active {
  transition: opacity 0.24s ease-out;
}

.discover-modal-leave-active {
  transition: opacity 0.18s ease-in;
}

.discover-modal-enter-from,
.discover-modal-leave-to {
  opacity: 0;
}

.discover-modal-enter-active .discover-dialog {
  transition: transform 0.3s cubic-bezier(0.34, 1.56, 0.64, 1), opacity 0.24s ease-out;
}

.discover-modal-leave-active .discover-dialog {
  transition: transform 0.18s ease-in, opacity 0.18s ease-in;
}

.discover-modal-enter-from .discover-dialog {
  transform: scale(0.9) translateY(20px);
  opacity: 0;
}

.discover-modal-leave-to .discover-dialog {
  transform: scale(0.95) translateY(10px);
  opacity: 0;
}

.discover-dialog {
  width: 520px;
  max-width: 100%;
  max-height: 78vh;
  display: flex;
  flex-direction: column;
  padding: 24px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 20px;
  background: #141416;
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
}

.discover-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 20px;
}

.discover-heading {
  min-width: 0;
}

.discover-title {
  margin: 0 0 6px;
  font-size: 18px;
  font-weight: 600;
  color: rgba(255, 255, 255, 0.92);
}

.discover-subtitle {
  margin: 0;
  font-size: 13px;
  line-height: 1.5;
  color: rgba(255, 255, 255, 0.52);
}

.discover-close {
  flex: none;
  width: 30px;
  height: 30px;
  border: 0;
  border-radius: 50%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: rgba(255, 255, 255, 0.06);
  color: rgba(255, 255, 255, 0.7);
  transition: background-color 0.18s, color 0.18s;
}

.discover-close:hover {
  background: rgba(255, 255, 255, 0.12);
  color: rgba(255, 255, 255, 0.95);
}

/* 搜索中 / 空状态的插图 */
.discover-loading,
.discover-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 28px 8px 20px;
  text-align: center;
}

.discover-hero {
  width: 112px;
  height: 112px;
  object-fit: contain;
  animation: discover-breathe 1.8s ease-in-out infinite;
}

.discover-hero--muted {
  opacity: 0.45;
  animation: none;
}

@keyframes discover-breathe {

  0%,
  100% {
    transform: scale(0.96);
    opacity: 0.8;
  }

  50% {
    transform: scale(1.04);
    opacity: 1;
  }
}

.discover-loading-text {
  margin: 16px 0 0;
  font-size: 14px;
  font-weight: 500;
  color: rgba(255, 255, 255, 0.82);
}

.discover-dots {
  display: inline-flex;
  margin-left: 2px;
}

.discover-dots i {
  font-style: normal;
  animation: discover-dot 1.2s ease-in-out infinite;
}

.discover-dots i:nth-child(2) {
  animation-delay: 0.2s;
}

.discover-dots i:nth-child(3) {
  animation-delay: 0.4s;
}

@keyframes discover-dot {

  0%,
  60%,
  100% {
    opacity: 0.2;
    transform: translateY(0);
  }

  30% {
    opacity: 1;
    transform: translateY(-3px);
  }
}

/* 设备列表 */
.discover-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
  /* 允许在弹窗最大高度内收缩，超出时列表自身滚动 */
  min-height: 0;
  overflow-y: auto;
  padding-right: 2px;
}

.discover-item {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 10px 12px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 14px;
  background: rgba(255, 255, 255, 0.04);
  text-align: left;
  transition: background-color 0.18s, border-color 0.18s, transform 0.16s;
}

.discover-item:hover {
  background: rgba(255, 255, 255, 0.08);
  border-color: rgba(255, 255, 255, 0.12);
}

.discover-item:active {
  transform: scale(0.99);
}

.discover-item-cover {
  flex: none;
  width: 56px;
  height: 56px;
  border-radius: 10px;
  object-fit: cover;
  background: rgba(255, 255, 255, 0.04);
}

.discover-item-meta {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.discover-item-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 15px;
  font-weight: 600;
  color: rgba(255, 255, 255, 0.92);
}

.discover-item-url {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
  color: rgba(255, 255, 255, 0.48);
}

.discover-item-arrow {
  flex: none;
  color: rgba(255, 255, 255, 0.38);
}

.discover-empty-text {
  margin: 16px 0 0;
  font-size: 14px;
  font-weight: 500;
  color: rgba(255, 255, 255, 0.82);
}

.discover-empty-hint {
  margin: 8px 0 0;
  font-size: 12px;
  line-height: 1.6;
  color: rgba(255, 255, 255, 0.42);
}

.discover-retry {
  margin-top: 20px;
  height: 40px;
  padding: 0 24px;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: 999px;
  background: transparent;
  color: rgba(255, 255, 255, 0.88);
  font-size: 13px;
  font-weight: 600;
  transition: background-color 0.18s, border-color 0.18s;
}

.discover-retry:hover {
  background: rgba(255, 255, 255, 0.08);
  border-color: rgba(255, 255, 255, 0.26);
}
</style>
