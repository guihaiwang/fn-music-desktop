/**
 * 数据刷新事件（轻量发布订阅）。
 *
 * 用途：Rust 端常驻轮询 /task/list，发现服务端任务出现 / 全部结束时触发一次数据刷新。
 * 各页面在 setup 中用 useDataRefresh 注册「重新拉取本页数据」的回调（原地重新请求 API
 * 并渲染结果，不重建组件、无闪烁）；已卸载的视图自动退订，因此只有当前页面会响应。
 */
import { onBeforeUnmount } from "vue"

type RefreshHandler = () => unknown

const handlers = new Set<RefreshHandler>()

/** 订阅数据刷新事件；组件卸载时自动退订（须在 setup 中同步调用） */
export function useDataRefresh(handler: RefreshHandler): void {
    handlers.add(handler)
    onBeforeUnmount(() => {
        handlers.delete(handler)
    })
}

/** 触发一次数据刷新（只有当前已挂载并订阅的视图会响应） */
export function emitDataRefresh(): void {
    for (const handler of [...handlers]) {
        void handler()
    }
}
