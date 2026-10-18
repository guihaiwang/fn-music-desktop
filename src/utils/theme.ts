/**
 * 主题色管理（设置页接入用）
 *
 * 设计：
 * - 全局只有一个主色变量 `--ds-accent-red`（挂在 documentElement 上）；
 *   其 hover / bright 变体由 CSS `color-mix` 从主色自动派生（见 main.css），
 *   设置页只需修改主色一个值，所有深浅变体自动跟随。
 * - 选择持久化到 localStorage（key: fnm.accentColor），启动时由 initTheme() 应用。
 *
 * 用法：
 *   setAccentColor('#2ecc71')   // 设置页保存时调用
 *   getAccentColor()            // 读取当前值（默认 DEFAULT_ACCENT）
 */

const LS_KEY = "fnm.accentColor"

/** 默认主色（当前绿色主题；原版品牌红 #f62c55，可改这里或由设置页覆盖） */
export const DEFAULT_ACCENT = "#2ecc71"

/** 当前主色（localStorage 优先） */
export function getAccentColor(): string {
  try {
    return localStorage.getItem(LS_KEY) || DEFAULT_ACCENT
  } catch {
    return DEFAULT_ACCENT
  }
}

/** 应用主色到 documentElement（hover/bright 由 CSS color-mix 派生，无需分别设置） */
export function applyAccentColor(hex: string): void {
  document.documentElement.style.setProperty("--ds-accent-red", hex)
}

/** 设置主色：应用 + 持久化 */
export function setAccentColor(hex: string): void {
  const value = hex.trim() || DEFAULT_ACCENT
  applyAccentColor(value)
  try {
    localStorage.setItem(LS_KEY, value)
  } catch {
    /* localStorage 不可用时仅本次生效 */
  }
}

/** 启动时应用已保存的主色（main.ts 调用） */
export function initTheme(): void {
  applyAccentColor(getAccentColor())
}
