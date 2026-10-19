/**
 * 播放器 UI 共享小件：播放栏（play.vue）与歌词弹窗（lyricOverlay.vue）共用的
 * 模式图标/文案与内联图标，避免两处重复定义。
 * 图标为 ?raw 内联 SVG（Vite 编译期读取）。
 */
import LoopIcon from '../assets/iconfont/loop.svg?raw'
import SingleIcon from '../assets/iconfont/single.svg?raw'
import RandomIcon from '../assets/iconfont/random.svg?raw'
import SequenceIcon from '../assets/iconfont/sequence.svg?raw'
import type { PlayMode } from '../stores/player'

export interface PlayModeMetaItem {
  icon: string
  label: string
}

/** 四种播放模式的图标与名称（order → loop → single → random 与 PLAY_MODE_CYCLE 一致） */
export const playModeMeta: Record<PlayMode, PlayModeMetaItem> = {
  order: { icon: SequenceIcon, label: '顺序播放' },
  loop: { icon: LoopIcon, label: '列表循环' },
  single: { icon: SingleIcon, label: '单曲循环' },
  random: { icon: RandomIcon, label: '随机播放' },
}

/** 暂停图标（iconfont 无 pause，内联双竖条） */
export const PauseIcon = `<svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor" aria-hidden="true"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>`
