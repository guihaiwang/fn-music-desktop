/**
 * 原生播放引擎（Rust symphonia + rodio）的 IPC 封装。
 *
 * 音频完全在主进程解码/输出，webview 只发命令、收事件：
 * - 命令：player_load / play / pause / toggle / stop / seek / set_volume / status
 * - 事件：`player-state`（loading/playing/paused/stopped/ended/error）
 *         `player-progress`（约 400ms 一帧，仅播放中）
 */
import { invoke } from "@tauri-apps/api/core"
import { listen, type UnlistenFn } from "@tauri-apps/api/event"

/** 传给 Rust 的曲目信息（凭据每次携带，转码/流地址都要用） */
export interface PlayerLoadTrack {
  guid: string
  /** audioSpec.format（小写扩展名），判定 ape 等冷门格式是否走服务端转码 */
  format?: string
  title?: string
  artist?: string
  album?: string
  /** 专辑封面标识（Rust 侧带鉴权下载后用于系统媒体会话） */
  coverId?: string
  /** 毫秒（转码流时长可能不准，优先用列表里的 duration） */
  durationMs?: number
}

export type PlayerState =
  | "loading"
  | "playing"
  | "paused"
  | "stopped"
  | "ended"
  | "error"

export interface PlayerStateEvent {
  state: PlayerState
  guid: string
  title: string
  artist: string
  album: string
  /** 秒 */
  position: number
  duration: number
  message?: string
}

export interface PlayerProgressEvent {
  guid: string
  position: number
  duration: number
  buffered: number
}

export interface PlayerStatus {
  state: PlayerState
  guid: string
  title: string
  artist: string
  album: string
  position: number
  duration: number
  volume: number
}

export function playerLoad(
  serverUrl: string,
  token: string,
  track: PlayerLoadTrack,
): Promise<void> {
  return invoke("player_load", { req: { serverUrl, token, ...track } })
}

/**
 * 仅把当前曲目登记到系统媒体面板（不加载音频）。
 * 启动时恢复播放队列后调用，让面板直接显示上次的曲目。
 */
export function playerPreview(
  serverUrl: string,
  token: string,
  track: PlayerLoadTrack,
): Promise<void> {
  return invoke("player_preview", { req: { serverUrl, token, ...track } })
}

export function playerPlay(): Promise<void> {
  return invoke("player_play")
}

export function playerPause(): Promise<void> {
  return invoke("player_pause")
}

export function playerToggle(): Promise<void> {
  return invoke("player_toggle")
}

export function playerStop(): Promise<void> {
  return invoke("player_stop")
}

/** position 单位秒 */
export function playerSeek(position: number): Promise<void> {
  return invoke("player_seek", { position })
}

/** volume 0~1 */
export function playerSetVolume(volume: number): Promise<void> {
  return invoke("player_set_volume", { volume })
}

export function playerStatus(): Promise<PlayerStatus> {
  return invoke("player_status")
}

export function onPlayerState(
  handler: (payload: PlayerStateEvent) => void,
): Promise<UnlistenFn> {
  return listen<PlayerStateEvent>("player-state", (e) => handler(e.payload))
}

export function onPlayerProgress(
  handler: (payload: PlayerProgressEvent) => void,
): Promise<UnlistenFn> {
  return listen<PlayerProgressEvent>("player-progress", (e) => handler(e.payload))
}

/** 系统媒体面板「下一首」（由 Rust 侧 souvlaki 事件转发） */
export function onMediaNext(handler: () => void): Promise<UnlistenFn> {
  return listen("media-next", () => handler())
}

/** 系统媒体面板「上一首」（由 Rust 侧 souvlaki 事件转发） */
export function onMediaPrevious(handler: () => void): Promise<UnlistenFn> {
  return listen("media-previous", () => handler())
}

/**
 * 系统媒体面板「播放」：Rust 侧没有已加载音源时发出，
 * 由前端按当前队列加载曲目（启动恢复队列后的首次播放）。
 */
export function onMediaPlay(handler: () => void): Promise<UnlistenFn> {
  return listen("media-play", () => handler())
}
