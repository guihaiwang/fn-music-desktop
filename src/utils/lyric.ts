/**
 * 歌词文本解析：LRC（带时间轴）与纯文本两种形态。
 * 供歌词弹窗（lyricOverlay.vue）使用，独立成 util 便于测试。
 */

export interface LyricLine {
  /** 行时间戳（秒）；纯文本歌词为 null */
  time: number | null
  text: string
}

/**
 * 解析歌词全文：
 * - LRC：支持一行多时间戳、`[offset:毫秒]` 全局偏移（正值整体提前）；
 *   `[ti:][ar:]` 等元数据标签与空行跳过，结果按时间升序
 * - 纯文本：无任何时间戳时按原文逐行展示（time 为 null，不可 seek）
 *
 * @param content  LRC 或纯文本歌词全文
 * @param offsetMs 服务端歌词偏移（毫秒），正值表示歌词整体提前
 */
export function parseLyric(content: string, offsetMs = 0): LyricLine[] {
  const shift = offsetMs / 1000
  const out: LyricLine[] = []
  let sawStamp = false
  for (const raw of content.split(/\r?\n/)) {
    const stamps = [...raw.matchAll(/\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]/g)]
    const text = raw.replace(/\[[^\]]*\]/g, '').trim()
    if (stamps.length > 0) {
      sawStamp = true
      for (const m of stamps) {
        const frac = m[3] ? Number(`0.${m[3]}`) : 0
        const time = Number(m[1]) * 60 + Number(m[2]) + frac - shift
        out.push({ time: Math.max(0, time), text })
      }
    } else if (text && !/^\[[a-zA-Z]+:/.test(raw)) {
      // 无时间戳的正文行（纯文本歌词）；[ti:][ar:] 等元数据标签跳过
      out.push({ time: null, text })
    }
  }
  if (!sawStamp) return out
  return out
    .filter((l) => l.time != null && l.text)
    .sort((a, b) => (a.time ?? 0) - (b.time ?? 0))
}
