/**
 * 语义路径格式化（移植自原版 web 016b chunk 的 pathFormatter：
 * et（$ 授权目录分发）→ Za（存储空间）→ Xa（用户文件）/ qa（团队文件）/ Q（应用文件）。
 *
 * 文案取自原版 zh-CN pathFormatter 语言包：
 *   storage:   `存储空间 {id}`     teamFiles: `团队文件`
 *   userFiles: `{username} 的文件`  noUsername: `用户 {uid}`
 *   appShare:  `应用文件`          otherShareFiles: `{username} 的共享`
 *
 * 格式化规则（对齐原版 getSemanticPath，omitStartSlash=true）：
 *   /vol1              → 存储空间 1
 *   /vol1/1000/coder   → 存储空间 1/foolin 的文件/coder（uid 经 userMap 换用户名，缺省「用户 1000」）
 *   /vol1/@team/xx     → 团队文件/xx（原版 qa 的 fullPath 无默认值，不带存储前缀）
 *   /vol1/@appshare/xx → 应用文件/xx（同上）
 *   /vol1/xx/yy        → 存储空间 1/xx/yy（Za 通用分支）
 *   非 /volN/...       → 原样返回（原版授权目录格式化不匹配时回退原始路径）
 */

/** pathFormatter.storage：`存储空间 {id}` */
const STORAGE_LABEL = "存储空间"
/** pathFormatter.teamFiles */
const TEAM_LABEL = "团队文件"
/** pathFormatter.appShare */
const APP_SHARE_LABEL = "应用文件"
/** pathFormatter.userFiles：`{username} 的文件` */
const USER_FILES_SUFFIX = " 的文件"
/** pathFormatter.noUsername：`用户 {uid}` */
const NO_USERNAME_PREFIX = "用户"
/** pathFormatter.otherShare：`他人共享` */
const OTHER_SHARE_LABEL = "他人共享"
/** pathFormatter.otherShareFiles：`{username} 的共享` */
const OTHER_SHARE_FILES_SUFFIX = " 的共享"
/** 原版 vol 前缀枚举（mt）：vol00=外接存储 / vol01=他人共享 / vol02=远程挂载（无法取设备名时仅给通用标签） */
const VOL_PREFIX_LABELS: Record<string, string> = {
  vol00: "外接存储",
  vol02: "远程挂载",
}

export interface SemanticFragment {
  /** 该片段对应的真实路径（带起始 /），可作面包屑跳转目标 */
  path: string
  label: string
}

/** 原版 Z：首段 `/^vol(\d+)$/` 提取卷号（"vol1" → "1"） */
function volOf(firstSeg: string): string | null {
  const m = /^vol(\d+)$/.exec(firstSeg)
  return m ? m[1] : null
}

function storageLabel(vol: string): string {
  return `${STORAGE_LABEL} ${vol}`
}

/** 第二段是否为数字 uid（原版 Xa canHandle：/^\/vol([1-9]\d*)\/[0-9]+/） */
function isUidSeg(seg: string | undefined): boolean {
  return !!seg && /^\d+$/.test(seg)
}

/** 原版 Xa.getSecondFragmentLabel：uid → 「{username} 的文件」，缺省「用户 {uid}」，非数字原样 */
function userSegLabel(second: string, userMap: Map<number, string> | undefined): string {
  if (!isUidSeg(second)) return second
  const name = userMap?.get(Number(second))
  return name ? `${name}${USER_FILES_SUFFIX}` : `${NO_USERNAME_PREFIX} ${second}`
}

/**
 * 从授权目录列表构建 uid→用户名 映射。
 * 原版在格式化时用「路径前缀匹配到的授权目录项」的 uname 填 userMap（$ 类 getUsername → uname）。
 */
export function buildUserMap(dirs: { path: string; uname: string }[]): Map<number, string> {
  const map = new Map<number, string>()
  for (const d of dirs) {
    if (!d.uname) continue
    const second = d.path.split("/").filter(Boolean)[1]
    if (isUidSeg(second)) map.set(Number(second), d.uname)
  }
  return map
}

/**
 * 语义路径 → 展示文案（原版 getSemanticPath，omitStartSlash=true）。
 * @param userMap uid→用户名 映射（buildUserMap 的产物，可缺省）
 */
export function formatSemanticPath(path: string, userMap?: Map<number, string>): string {
  const segs = path.split("/").filter(Boolean)
  const [first, second, ...rest] = segs
  if (!first) return path
  const vol = volOf(first)
  if (!vol) return path
  // 卷根：/vol1 → 存储空间 1
  if (!second) return storageLabel(vol)
  // 团队文件 / 应用文件：原版 qa/Q 的 fullPath 无默认值 → 不带存储前缀
  if (second === "@team") return [TEAM_LABEL, ...rest].join("/")
  if (second === "@appshare") return [APP_SHARE_LABEL, ...rest].join("/")
  // 他人共享（vol01）：/vol01/1000/x → 他人共享/{username} 的共享/x
  if (first === "vol01") {
    const name = isUidSeg(second) ? userMap?.get(Number(second)) : undefined
    const label = isUidSeg(second)
      ? `${name ?? `${NO_USERNAME_PREFIX} ${second}`}${OTHER_SHARE_FILES_SUFFIX}`
      : second
    return [OTHER_SHARE_LABEL, label, ...rest].join("/")
  }
  // 外接存储 / 远程挂载（vol00 / vol02）：无法解析设备名，仅替换卷前缀
  const prefix = VOL_PREFIX_LABELS[first]
  if (prefix) return [prefix, second, ...rest].join("/")
  // 用户文件 / 普通目录：带存储前缀（原版 Xa fullPath 默认 true）
  return [storageLabel(vol), userSegLabel(second, userMap), ...rest].join("/")
}

/**
 * 语义路径 → 片段列表（原版 getSemanticPathFragments，omitStartSlash=true），
 * 用于面包屑与侧栏节点标签；片段 path 为可跳转的真实路径前缀。
 */
export function semanticFragments(path: string, userMap?: Map<number, string>): SemanticFragment[] {
  const segs = path.split("/").filter(Boolean)
  const [first, second, ...rest] = segs
  if (!first) return []
  const vol = volOf(first)
  if (!vol) return []

  const frags: SemanticFragment[] = []
  // @team / @appshare 段不带存储前缀（原版 fullPath 缺省），其余带
  const withStorage = second !== "@team" && second !== "@appshare" && !VOL_PREFIX_LABELS[first] && first !== "vol01"
  if (withStorage) {
    frags.push({ path: `/${first}`, label: storageLabel(vol) })
  }
  if (second) {
    let label: string
    if (second === "@team") label = TEAM_LABEL
    else if (second === "@appshare") label = APP_SHARE_LABEL
    else if (first === "vol01") {
      const name = isUidSeg(second) ? userMap?.get(Number(second)) : undefined
      label = isUidSeg(second)
        ? `${name ?? `${NO_USERNAME_PREFIX} ${second}`}${OTHER_SHARE_FILES_SUFFIX}`
        : second
    } else label = userSegLabel(second, userMap)
    frags.push({ path: `/${first}/${second}`, label })
  }
  let prev = `/${first}${second ? `/${second}` : ""}`
  for (const seg of rest) {
    prev = `${prev}/${seg}`
    frags.push({ path: prev, label: seg })
  }
  return frags
}

/** 侧栏节点标签（原版 NT：getSemanticPathFragments(path)[1]?.label，无第二段时回退首段）：/vol1 → 存储空间 1 */
export function sidebarLabel(path: string, userMap?: Map<number, string>): string {
  const frags = semanticFragments(path, userMap)
  return frags[1]?.label ?? frags[0]?.label ?? path
}
