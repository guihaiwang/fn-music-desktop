/**
 * 登录服务器地址解析工具。
 *
 * 支持的输入类型：
 * - IPv4 / IPv6 字面量（可带端口，IPv6 可带方括号）
 * - 域名（可带端口）
 * - FN ID（不含点号/冒号的裸标识，如 foolin）
 *
 * 规则：
 * - 统一去掉用户输入中的 http://、https:// 前缀和尾部路径；
 * - IP / 域名按「使用https安全登录」开关拼接协议，未写端口时使用协议默认端口；
 * - FN ID 通过 fnos.net 接口查询公网地址，按 publicIpv6 → publicIpv4 → fn 的顺序生成候选。
 */
import { fetch } from "@tauri-apps/plugin-http"
import { buildAuthx } from "../api/authx"

/** FN ID 解析接口 */
const FN_CON_URL = "https://fnos.net/api/v1/fn/con"
/** 门户接口专用 apiKey（fnos.net 前端 HttpClient 内置） */
const FN_API_KEY = "zIGtkc3dqZnJpd29qZXJqa2w7c"

/** SHA-256 十六进制摘要（Web Crypto；用于 fnos.net 的 fn-sign 头） */
async function sha256Hex(input: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(input))
  return Array.from(new Uint8Array(digest))
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("")
}

/** FN ID 解析接口响应（仅声明本模块用到的字段） */
interface FnConResponse {
  code: number
  msg?: string
  data?: {
    ipv4?: string[] | null
    ipv6?: string[] | null
    publicIpv4?: string[] | null
    publicIpv6?: string[] | null
    fn?: string[] | null
    port?: {
      httpsPort?: number | string
      httpPort?: number | string
    } | null
  }
}

/** 是否为 IPv6 字面量（传入前已剥离端口） */
function isIpv6(host: string): boolean {
  return host.includes(":")
}

/**
 * 拆分主机与端口。
 * 支持 `[::1]:5667`、`::1`、`192.168.1.1:5666`、`example.com` 等形式；
 * 裸 IPv6 含多个冒号，整体视为主机。
 */
function splitHostPort(value: string): { host: string; port?: string } {
  if (value.startsWith("[")) {
    const end = value.indexOf("]")
    if (end > 0) {
      const host = value.slice(1, end)
      const rest = value.slice(end + 1)
      return { host, port: rest.startsWith(":") ? rest.slice(1) : undefined }
    }
  }
  const colonCount = (value.match(/:/g) ?? []).length
  if (colonCount > 1) return { host: value }
  const idx = value.lastIndexOf(":")
  if (idx > 0 && /^\d+$/.test(value.slice(idx + 1))) {
    return { host: value.slice(0, idx), port: value.slice(idx + 1) }
  }
  return { host: value }
}

/**
 * 归一化用户输入：去掉协议前缀、路径、查询串与尾部斜杠。
 * 例：`https://192.168.1.125:5667/music/login` → `192.168.1.125:5667`
 */
export function normalizeServerInput(raw: string): string {
  let value = raw.trim()
  value = value.replace(/^https?:\/\//i, "")
  value = value.split(/[/?#]/)[0]
  return value.replace(/\/+$/, "")
}

/**
 * 构造 IP / 域名的直连地址。
 * IPv6 自动补方括号；未显式写端口时使用协议默认端口（https 443 / http 80）。
 */
export function buildDirectUrl(hostPart: string, useHttps: boolean): string {
  const { host, port } = splitHostPort(hostPart)
  const scheme = useHttps ? "https" : "http"
  const address = isIpv6(host) ? `[${host}]` : host
  return `${scheme}://${address}${port ? `:${port}` : ""}`
}

/**
 * 判断输入是否为 FN ID：
 * 不含点号/冒号、不含协议与路径的裸标识（如 foolin）。
 * localhost 属本机域名，排除在外。
 */
export function isFnId(input: string): boolean {
  if (!input || input === "localhost") return false
  return /^[A-Za-z0-9_-]+$/.test(input)
}

/**
 * 请求 fnos.net 解析 FN ID，生成按优先级排列的候选地址：
 * 1. publicIpv6：公网 IPv6，按 https 开关拼接 httpsPort / httpPort；
 * 2. publicIpv4：公网 IPv4，同上；
 * 3. fn：FN Connect 域名（形如 foolin.fnos.net:443）。中继网关实测只开放 443，
 *    httpPort 不可达，因此固定使用 https + 条目自带端口。
 */
export async function resolveFnIdCandidates(fnId: string, useHttps: boolean): Promise<string[]> {
  const body = { fnId }
  const timestamp = Date.now()
  // fnos.net 前端 genSign：SHA256("trim_connect`<fnId>`<timestamp>`anna")
  const fnSign = await sha256Hex(`trim_connect\`${fnId}\`${timestamp}\`anna`)
  // 门户接口还会校验通用 authx 头（与 NAS 接口同算法，apiKey 换为门户专用 key）
  const authx = buildAuthx("POST", FN_CON_URL, body, FN_API_KEY)

  let resp: Response
  try {
    resp = await fetch(FN_CON_URL, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "fn-sign": fnSign,
        authx,
      },
      body: JSON.stringify(body),
      connectTimeout: 8000,
    })
  } catch (e) {
    throw new Error(`FN ID 解析失败：${e instanceof Error ? e.message : String(e)}`)
  }
  if (!resp.ok) throw new Error(`FN ID 解析失败（HTTP ${resp.status}）`)

  let json: FnConResponse
  try {
    json = (await resp.json()) as FnConResponse
    console.log(json.data)
  } catch {
    throw new Error("FN ID 解析失败：响应不是合法 JSON")
  }
  if (Number(json.code) !== 0 || !json.data) {
    throw new Error(json.msg?.trim() || `FN ID 解析失败（code ${json.code}）`)
  }

  // 接口数组字段可能为 null（如 ddns），统一兜底为空数组
  const ipv4 = json.data.ipv4 ?? []
  const ipv6 = json.data.ipv6 ?? []
  const publicIpv6 = json.data.publicIpv6 ?? []
  const publicIpv4 = json.data.publicIpv4 ?? []
  const fn = json.data.fn ?? []
  const port = json.data.port
  const scheme = useHttps ? "https" : "http"
  const directPort = useHttps ? port?.httpsPort : port?.httpPort
  const portSuffix = directPort ? `:${directPort}` : ""
  const candidates: string[] = []

  // 0. 局域网ip
  for (const v4 of ipv4) {
    const host = v4.trim()
    if (host) candidates.push(`${scheme}://${host}${portSuffix}`)
  }
  for (const ip of ipv6) {
    const host = ip.trim()
    if (host) candidates.push(`${scheme}://[${host}]${portSuffix}`)
  }
  // 1. 公网 IPv6（可能自带方括号，统一剥离后重新包裹）
  for (const raw of publicIpv6) {
    const host = raw.trim().replace(/^\[|\]$/g, "")
    if (host) candidates.push(`${scheme}://[${host}]${portSuffix}`)
  }
  // 2. 公网 IPv4
  for (const ip of publicIpv4) {
    const host = ip.trim()
    if (host) candidates.push(`${scheme}://${host}${portSuffix}`)
  }
  // 3. FN Connect 域名：中继网关实测只开放 443（httpPort 不可达），固定用 https
  for (const entry of fn) {
    const { host, port: entryPort } = splitHostPort(entry.trim())
    if (!host) continue
    candidates.push(`https://${host}:${entryPort ?? 443}`)
  }
  console.log(candidates)
  // 去重，保持优先级顺序
  return Array.from(new Set(candidates))
}

/** 服务器连接信息的来源：用户输入 / 局域网发现 / FN ID 解析 */
export type ServerConfigSource = "input" | "discovery" | "fnid"

/**
 * 登录服务器连接信息（供持久化存储）。
 *
 * 表单显示的是「用户输入的不带 http(s) 的内容」作为 display 键，
 * 而实际建立连接用的是 scheme / host / port 组合出的 backendUrl。
 * display 为 FN ID 时，本结构同时保存该 FN ID 解析出的实际连接信息，
 * 保证重启登录页后无需重新解析即可连接。
 */
export interface ServerConfig {
  /** 表单显示用：用户输入去协议后的文本；FN ID 时为裸 FN ID；发现设备时为设备名称 */
  display: string
  /** 数据来源，决定失焦/提交时如何生成实际连接地址 */
  source: ServerConfigSource
  /** 给用户看的名称：发现设备取设备名，其余取 /sys/config 的 serverName */
  name?: string
  /** 实际连接的协议 */
  scheme: "http" | "https"
  /** 实际连接的主机（IPv6 不带方括号） */
  host: string
  /** 实际连接的端口 */
  port: number | null
  /** 完整后端地址（scheme://host:port） */
  backendUrl: string
  /** FN ID 来源时：用户输入的 FN ID */
  fnId?: string
  /** FN ID 来源时：接口解析出的全部候选地址（公网 IPv6 / IPv4 / fn 中继） */
  candidates?: string[]
}

const LS_SERVER_CONFIG = "fnm.serverConfig"

/** 读取本地保存的连接信息 */
export function readServerConfig(): ServerConfig | null {
  try {
    const raw = localStorage.getItem(LS_SERVER_CONFIG)
    return raw ? (JSON.parse(raw) as ServerConfig) : null
  } catch {
    return null
  }
}

/** 保存连接信息到本地 */
export function saveServerConfig(cfg: ServerConfig): void {
  localStorage.setItem(LS_SERVER_CONFIG, JSON.stringify(cfg))
}

/**
 * 由后端地址 + 表单显示文本拼装连接信息。
 * param: display 表单显示文本；url 实际后端地址；source 数据来源；name 展示名称
 */
export function makeServerConfig(
  display: string,
  url: string,
  source: ServerConfigSource,
  name?: string,
): ServerConfig {
  const parsed = new URL(url)
  return {
    display,
    source,
    name,
    scheme: parsed.protocol === "https:" ? "https" : "http",
    host: parsed.hostname.replace(/^\[|\]$/g, ""),
    port: parsed.port ? Number(parsed.port) : null,
    backendUrl: url,
  }
}

/**
 * 将用户输入解析为按尝试顺序排列的服务器 URL 候选。
 * IP / 域名只产生一个直连候选；FN ID 可能出现多个公网候选。
 */
export async function buildServerCandidates(raw: string, useHttps: boolean): Promise<string[]> {
  const input = normalizeServerInput(raw)
  if (!input) throw new Error("请输入 NAS 服务器地址")
  if (isFnId(input)) {
    const candidates = await resolveFnIdCandidates(input, useHttps)
    if (candidates.length === 0) throw new Error("FN ID 未解析到可用地址")
    return candidates
  }
  return [buildDirectUrl(input, useHttps)]
}
