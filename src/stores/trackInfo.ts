/**
 * 「歌曲信息」弹窗的全局状态（Pinia store）。
 *
 * 为什么用 store 而不是模块级 reactive 对象：
 * 模块级导出在 Vite HMR 重新求值、或存在多份模块副本时会产生多个实例，
 * 导致「菜单写入 A 实例、弹窗读取 B 实例」——表现为点击菜单毫无反应且无报错。
 * Pinia store 按 store id 在 pinia 实例内缓存，跨模块副本始终是同一个 store。
 */
import { defineStore } from "pinia"
import { ref } from "vue"
import type { Track } from "../api/models"

export const useTrackInfoStore = defineStore("trackInfo", () => {
    /** 弹窗显隐 */
    const open = ref(false)
    /** 当前查看的曲目 */
    const track = ref<Track | null>(null)

    /** 打开「歌曲信息」弹窗（菜单 info 动作 / 任何需要展示歌曲信息处调用） */
    function show(t: Track): void {
        track.value = t
        open.value = true
    }

    return { open, track, show }
})
