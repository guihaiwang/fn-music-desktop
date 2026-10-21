<script setup lang="ts">
/**
 * 应用更新弹窗：发现新版本 → 确认更新 → 下载进度 → 安装中。
 * 状态与动作全部由 updater store 管理。
 */
import { computed, onBeforeUnmount, onMounted } from "vue"
import { useUpdaterStore } from "../stores/updater"

const updater = useUpdaterStore()

/** 根据阶段切换标题 */
const title = computed(() => {
  switch (updater.phase) {
    case "downloading":
      return "正在下载更新"
    case "installing":
      return "正在安装更新"
    case "error":
      return "更新失败"
    default:
      return `发现新版本 v${updater.version}`
  }
})

/** 是否允许关闭（下载/安装中禁止） */
const closable = computed(() => updater.phase === "available" || updater.phase === "error")

/** 字节数格式化 */
function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 B"
  const units = ["B", "KB", "MB", "GB"]
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)))
  return `${(bytes / 1024 ** i).toFixed(i === 0 ? 0 : 1)} ${units[i]}`
}

/** 关闭弹窗 */
function dismiss(): void {
  if (!closable.value) return
  void updater.dismiss()
}

/** 确认立即更新 */
function start(): void {
  void updater.startUpdate()
}

/** 失败重试 */
function retry(): void {
  void updater.retry()
}

/** Esc 关闭 */
function onKeydown(e: KeyboardEvent): void {
  if (e.key === "Escape" && updater.dialogVisible) dismiss()
}

onMounted(() => window.addEventListener("keydown", onKeydown))
onBeforeUnmount(() => window.removeEventListener("keydown", onKeydown))
</script>

<template>
  <Teleport to="body">
    <Transition name="update-modal" appear>
      <div v-if="updater.dialogVisible" class="update-layer" @click.self="dismiss">
        <div class="update-dialog" role="dialog" aria-modal="true" aria-label="应用更新">
          <h2 class="update-title">{{ title }}</h2>

          <!-- 发现新版本：版本对比 + 更新说明 -->
          <template v-if="updater.phase === 'available'">
            <p class="update-version">
              当前版本 {{ updater.currentVersion }} → 新版本 {{ updater.version }}
            </p>
            <div class="update-notes">{{ updater.notes || "本次更新暂无详细说明。" }}</div>
          </template>

          <!-- 下载中：进度条 -->
          <div v-else-if="updater.phase === 'downloading'" class="update-progress">
            <div class="update-progress-bar" :class="{ 'is-indeterminate': !updater.totalBytes }">
              <div class="update-progress-fill" :style="{ width: `${updater.progress}%` }"></div>
            </div>
            <p class="update-progress-text">
              <span>{{ updater.progress }}%</span>
              <span>
                {{ formatBytes(updater.downloaded) }}
                <template v-if="updater.totalBytes"> / {{ formatBytes(updater.totalBytes) }}</template>
              </span>
            </p>
            <p class="update-hint">下载完成后将自动开始安装，请勿关闭应用。</p>
          </div>

          <!-- 安装中 -->
          <div v-else-if="updater.phase === 'installing'" class="update-installing">
            <span class="update-spinner" aria-hidden="true"></span>
            <p>正在安装更新，应用即将自动重启…</p>
          </div>

          <!-- 失败 -->
          <p v-else-if="updater.phase === 'error'" class="update-error">{{ updater.error }}</p>

          <footer class="update-footer">
            <template v-if="updater.phase === 'available'">
              <button type="button" class="update-btn update-btn--ghost" @click="dismiss">稍后</button>
              <button type="button" class="update-btn update-btn--primary" @click="start">立即更新</button>
            </template>
            <template v-else-if="updater.phase === 'error'">
              <button type="button" class="update-btn update-btn--ghost" @click="dismiss">关闭</button>
              <button type="button" class="update-btn update-btn--primary" @click="retry">重试</button>
            </template>
          </footer>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.update-layer {
  position: fixed;
  inset: 0;
  z-index: 2800;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: color-mix(in srgb, #000000b3 42%, transparent);
  -webkit-backdrop-filter: blur(10px);
  backdrop-filter: blur(10px);
}

.update-modal-enter-active {
  transition: opacity 0.24s ease-out;
}

.update-modal-leave-active {
  transition: opacity 0.18s ease-in;
}

.update-modal-enter-from,
.update-modal-leave-to {
  opacity: 0;
}

.update-modal-enter-active .update-dialog {
  transition: transform 0.3s cubic-bezier(0.34, 1.56, 0.64, 1), opacity 0.24s ease-out;
}

.update-modal-leave-active .update-dialog {
  transition: transform 0.18s ease-in, opacity 0.18s ease-in;
}

.update-modal-enter-from .update-dialog {
  transform: scale(0.9) translateY(20px);
  opacity: 0;
}

.update-modal-leave-to .update-dialog {
  transform: scale(0.95) translateY(10px);
  opacity: 0;
}

.update-dialog {
  width: 460px;
  max-width: 100%;
  padding: 28px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 20px;
  background: #141416;
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
}

.update-title {
  margin: 0 0 10px;
  font-size: 18px;
  font-weight: 600;
  color: rgba(255, 255, 255, 0.92);
}

.update-version {
  margin: 0 0 14px;
  font-size: 13px;
  color: rgba(255, 255, 255, 0.56);
}

.update-notes {
  max-height: 240px;
  overflow-y: auto;
  padding: 12px 14px;
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.04);
  font-size: 13px;
  line-height: 1.7;
  color: rgba(255, 255, 255, 0.7);
  white-space: pre-wrap;
  word-break: break-word;
}

.update-progress {
  margin-top: 4px;
}

.update-progress-bar {
  position: relative;
  height: 8px;
  overflow: hidden;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.08);
}

.update-progress-fill {
  height: 100%;
  border-radius: 999px;
  background: var(--ds-accent-red, #e5484d);
  transition: width 0.18s ease-out;
}

.update-progress-bar.is-indeterminate .update-progress-fill {
  width: 35% !important;
  animation: update-indeterminate 1.1s ease-in-out infinite;
}

@keyframes update-indeterminate {
  0% {
    transform: translateX(-100%);
  }

  100% {
    transform: translateX(300%);
  }
}

.update-progress-text {
  display: flex;
  justify-content: space-between;
  margin: 10px 0 0;
  font-size: 12px;
  color: rgba(255, 255, 255, 0.6);
}

.update-hint {
  margin: 10px 0 0;
  font-size: 12px;
  line-height: 1.6;
  color: rgba(255, 255, 255, 0.42);
}

.update-installing {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 14px;
  padding: 18px 0 8px;
  color: rgba(255, 255, 255, 0.8);
  font-size: 14px;
}

.update-installing p {
  margin: 0;
}

.update-spinner {
  width: 28px;
  height: 28px;
  border: 2px solid rgba(255, 255, 255, 0.18);
  border-top-color: rgba(255, 255, 255, 0.85);
  border-radius: 50%;
  animation: update-spin 0.8s linear infinite;
}

@keyframes update-spin {
  to {
    transform: rotate(360deg);
  }
}

.update-error {
  margin: 8px 0 0;
  padding: 12px 14px;
  border-radius: 12px;
  background: color-mix(in srgb, var(--ds-accent-red, #e5484d) 10%, transparent);
  font-size: 13px;
  line-height: 1.6;
  color: rgba(255, 255, 255, 0.78);
  word-break: break-word;
}

.update-footer {
  display: flex;
  justify-content: flex-end;
  gap: 12px;
  margin-top: 24px;
}

.update-btn {
  min-width: 96px;
  height: 40px;
  padding: 0 20px;
  border-radius: 999px;
  border: 1px solid transparent;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 13px;
  font-weight: 600;
  transition: background-color 0.18s, border-color 0.18s, opacity 0.18s, transform 0.16s;
}

.update-btn:active {
  transform: scale(0.98);
}

.update-btn--ghost {
  border-color: rgba(255, 255, 255, 0.16);
  background: transparent;
  color: rgba(255, 255, 255, 0.82);
}

.update-btn--ghost:hover {
  background: rgba(255, 255, 255, 0.08);
}

.update-btn--primary {
  background: var(--ds-accent-red, #e5484d);
  color: #fff;
}

.update-btn--primary:hover {
  background: var(--ds-accent-red-hover, #f2555a);
}
</style>
