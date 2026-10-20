<script setup lang="ts">
import { computed, ref } from "vue"
import { useRoute } from "vue-router"
import Aside from "../components/aside.vue"
import Play from "../components/play.vue"
import Top from "../components/top.vue"
import TrackInfoDialog from "../components/trackInfoDialog.vue"
import { trackInfoDialog } from "../utils/trackMenu"

const route = useRoute()
/** 顶栏刷新按钮：递增 key 强制重建 main-content（仅内容区重载，非整页刷新） */
const refreshKey = ref(0)
const containerClass = computed(() => {
  switch (route.name) {
    case "home-favorites":
      return "favorites"
    case "home-recent":
      return "recent"
    case "home-genres":
      return "genres"
    case "home-playlists":
      const n = Math.ceil(Math.random() * 4)
      return `event${n}`
    default:
      return "primary"
  }
})
</script>

<template>
  <div class="container" :class="containerClass">
    <Aside />
    <div class="main">
      <div class="top">
        <Top @refresh="refreshKey++" />
      </div>
      <div class="main-content" :key="refreshKey">
        <router-view />
      </div>
      <div class="play" :class="{ 'hidden': route.name == 'home-settings' }">
        <Play />
      </div>
    </div>

    <!-- 「歌曲信息」弹窗：全局单例（曲目菜单 info 动作统一打开），常驻首页布局 -->
    <TrackInfoDialog v-model:open="trackInfoDialog.open" :guid="trackInfoDialog.track?.guid ?? ''"
      :track="trackInfoDialog.track" />
  </div>
</template>

<style scoped>
.container {
  width: 100vw;
  height: 100vh;
  display: flex;
  color: #fff;
  font-size: 14px;
  transition: opacity .6s;

  &.primary {
    background: var(--bg-gradient-primary);

    &::before {
      content: '';
      position: absolute;
      z-index: 0;
      inset: 0;
      background: var(--bg-gradient-overlay);
      backdrop-filter: blur(40px);
      -webkit-backdrop-filter: blur(40px);
      pointer-events: none;
    }
  }

  &.favorites {
    background: var(--bg-gradient-likes);

    &::before {
      content: '';
      position: absolute;
      z-index: 0;
      inset: 0;
      background: var(--bg-gradient-overlay);
      backdrop-filter: blur(40px);
      -webkit-backdrop-filter: blur(40px);
      pointer-events: none;
    }
  }

  &.recent {
    background: var(--bg-gradient-recent);

    &::before {
      content: '';
      position: absolute;
      z-index: 0;
      inset: 0;
      background: var(--bg-gradient-overlay);
      backdrop-filter: blur(40px);
      -webkit-backdrop-filter: blur(40px);
      pointer-events: none;
    }
  }

  &.genres {
    background: var(--bg-gradient-primary);

    &::before {
      content: '';
      position: absolute;
      z-index: 0;
      inset: 0;
      background: var(--bg-gradient-playlists), var(--bg-gradient-genres);
      backdrop-filter: blur(58px);
      -webkit-backdrop-filter: blur(58px);
      opacity: 0.95;
      transition: opacity 1.3s cubic-bezier(0.2, 0.9, 0.22, 1);
      pointer-events: none;
    }
  }

  &.event1 {
    background: var(--bg-gradient-primary);

    &::before {
      content: '';
      position: absolute;
      z-index: 0;
      inset: 0;
      background: var(--bg-gradient-playlists), var(--bg-gradient-event1);
      backdrop-filter: blur(58px);
      -webkit-backdrop-filter: blur(58px);
      opacity: 0.95;
      transition: opacity 1.3s cubic-bezier(0.2, 0.9, 0.22, 1);
      pointer-events: none;
    }
  }

  &.event2 {
    background: var(--bg-gradient-primary);

    &::before {
      content: '';
      position: absolute;
      z-index: 0;
      inset: 0;
      background: var(--bg-gradient-playlists), var(--bg-gradient-event2);
      backdrop-filter: blur(58px);
      -webkit-backdrop-filter: blur(58px);
      opacity: 0.95;
      transition: opacity 1.3s cubic-bezier(0.2, 0.9, 0.22, 1);
      pointer-events: none;
    }
  }

  &.event3 {
    background: var(--bg-gradient-primary);

    &::before {
      content: '';
      position: absolute;
      z-index: 0;
      inset: 0;
      background: var(--bg-gradient-playlists), var(--bg-gradient-event3);
      backdrop-filter: blur(58px);
      -webkit-backdrop-filter: blur(58px);
      opacity: 0.95;
      transition: opacity 1.3s cubic-bezier(0.2, 0.9, 0.22, 1);
      pointer-events: none;
    }
  }

  &.event4 {
    background: var(--bg-gradient-primary);

    &::before {
      content: '';
      position: absolute;
      z-index: 0;
      inset: 0;
      background: var(--bg-gradient-playlists), var(--bg-gradient-event4);
      backdrop-filter: blur(58px);
      -webkit-backdrop-filter: blur(58px);
      opacity: 0.95;
      transition: opacity 1.3s cubic-bezier(0.2, 0.9, 0.22, 1);
      pointer-events: none;
    }
  }

  .main {
    /* 用 flex 基准 0 瓜分剩余宽度，而不是 width:100% 靠 flex-shrink 兜底
       （后者会让 main 与内部元素落在不同小数像素上） */
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    align-items: stretch;

    .top {
      flex: 0 0 56px;
      color: #fff;
      background-color: rgba(0, 0, 0, 0.01);
      border-bottom: 1px solid #ffffff1f;
    }

    .main-content {
      flex: 1 1 auto;
      min-height: 0;
    }

    .play {
      border-top: 1px solid #ffffff1f;
      flex: 0 0 86px;

      &.hidden {
        display: none;
      }
    }
  }
}
</style>
