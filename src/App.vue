<script setup lang="ts">
import { platform } from '@tauri-apps/plugin-os'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { listen } from '@tauri-apps/api/event'
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useTaskPollStore } from './stores/taskPoll'
import { useUpdaterStore } from './stores/updater'
import UpdateDialog from './components/updateDialog.vue'
import TrackInfoDialog from './components/trackInfoDialog.vue'
import { useTrackInfoStore } from './stores/trackInfo'

// 实例化任务列表轮询 store：注册 task-list-update 事件监听 + 按登录态联动启停 Rust 端轮询
useTaskPollStore()
// 应用更新 store：启动静默检查 + 托盘/菜单手动检查
const updater = useUpdaterStore()

const router = useRouter()
/** 「歌曲信息」弹窗全局状态（Pinia store：跨模块副本共享同一实例） */
const trackInfo = useTrackInfoStore()
const currentPlatform = ref('')
const isMaximized = ref(false)
const appWindow = ref()
/** 启动后延迟检查更新的定时器 */
let updateTimer: number | undefined

/** 取消启动后的自动检查（手动检查后不再重复弹窗） */
function cancelAutoUpdateCheck(): void {
  if (updateTimer !== undefined) {
    window.clearTimeout(updateTimer)
    updateTimer = undefined
  }
}


onMounted(async () => {
  // 托盘「设置」菜单 → 跳转设置页（事件由 Rust 侧 tray 的 on_menu_event 发出）
  try {
    await listen('open_setting', () => {
      void router.push({ name: 'home-settings' })
    })
  } catch (error) {
    console.error('[tray] 注册 open_setting 监听失败:', error)
  }

  // 托盘/菜单「检查更新」→ 手动检查（有更新时由 UpdateDialog 询问）
  try {
    await listen('check_update', () => {
      cancelAutoUpdateCheck()
      void updater.checkForUpdates(true)
    })
  } catch (error) {
    console.error('[updater] 注册 check_update 监听失败:', error)
  }

  // 启动 1 分钟后静默检查一次更新；不做定时轮询
  updateTimer = window.setTimeout(() => {
    void updater.checkForUpdates(false)
  }, 60_000)

  try {
    appWindow.value = getCurrentWindow()
    isMaximized.value = await appWindow.value.isMaximized()
    currentPlatform.value = platform()
    await appWindow.value.show()

    if (currentPlatform.value == 'windows') {
      appWindow.value.listen('tauri://resize', async () => {
        isMaximized.value = await appWindow.value.isMaximized()
      })
    }
  } catch (error) {
    currentPlatform.value = ''
  }
})

onBeforeUnmount(() => {
  cancelAutoUpdateCheck()
})
</script>

<template>
  <div class="titlebar" v-if="currentPlatform == 'windows'">
    <div data-tauri-drag-region v-if="$route.name == 'login'"></div>
    <div v-else class="null"></div>
    <div class="controls">
      <button @click="appWindow.minimize()" title="最小化">
        <svg width="16" height="16" viewBox="0 0 16 16" xmlns="http://www.w3.org/2000/svg">
          <path d="M 3 8 H13" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none" />
        </svg>
      </button>
      <button id="snap-btn" title="最大化">
        <template v-if="!isMaximized">
          <svg width="16" height="16" viewBox="0 0 16 16" xmlns="http://www.w3.org/2000/svg">
            <rect x="3" y="3" width="10" height="10" rx="1" stroke="currentColor" stroke-width="1.5" fill="none" />
          </svg>
        </template>
        <template v-else>
          <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" width="16" height="16">
            <rect x="2" y="5" width="8" height="8" rx="1" stroke="currentColor" stroke-width="1.5" fill="none" />
            <path d="M6 2 H12 A1 1 0 0 1 13 3 V9" stroke="currentColor" stroke-width="1.5" fill="none"
              stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </template>
      </button>
      <button ref="titlebar-close" title="关闭" @click="appWindow.hide()">
        <svg width="16" height="16" viewBox="0 0 16 16" xmlns="http://www.w3.org/2000/svg">
          <path d="M4.2 4.2 L11.8 11.8 M11.8 4.2 L4.2 11.8" stroke="currentColor" stroke-width="1.5"
            stroke-linecap="round" fill="none" />
        </svg>
      </button>
    </div>
  </div>
  <router-view />
  <!-- 「歌曲信息」弹窗：全局单例（曲目菜单 info 动作统一打开），挂在应用根层，
       任何路由页面（首页各子页 / 搜索 / 详情）都能打开，不依赖具体页面是否挂载 -->
  <TrackInfoDialog v-model:open="trackInfo.open" :guid="trackInfo.track?.guid ?? ''"
    :track="trackInfo.track" />
  <UpdateDialog />
</template>

<style scoped>
.titlebar {
  height: 40px;
  background: transparent;
  user-select: none;
  -webkit-user-select: none;
  display: grid;
  /* 第一列必须撑满剩余宽度，否则空的拖拽区宽度为 0，无法命中鼠标事件 */
  grid-template-columns: 1fr max-content;
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  z-index: 1000;
  pointer-events: none;
}

/* 拖拽区：父级 pointer-events:none 会向下继承，需显式恢复才能接收 mousedown */
.titlebar>[data-tauri-drag-region] {
  grid-column: 1;
  height: 100%;
  pointer-events: auto;
}

.titlebar>.controls {
  display: flex;
  grid-column: 2;
  pointer-events: auto;
}

.titlebar button {
  cursor: default;
  appearance: none;
  padding: 0;
  margin: 0;
  border: none;
  display: inline-flex;
  justify-content: center;
  align-items: center;
  width: 40px;
  background-color: transparent;
  color: #fff;
}

.titlebar button:hover {
  background: rgba(255, 255, 255, 0.1);
}

#snap-btn:hover,
#snap-btn.is-hovered {
  background: rgba(255, 255, 255, 0.1);
}
</style>