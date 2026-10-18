/**
 * 列表分页 / 「触底加载下一页」公共逻辑。
 *
 * 背景：各列表页（收藏、最近、音乐库、专辑、专辑详情、风格、歌手、搜索）原实现都是
 * 一次性拉取「足够大」的一页冒充全量，数据量大时首屏很慢。这里统一改成真分页：
 * - 首屏只拉第 1 页（loading 骨架）
 * - 列表虚拟滚动/容器滚动到距底部 200px 内时触发 loadMore()（loadingMore 期间不重复触发）
 * - items.length >= total 时 hasMore 为 false（即「已全部获取」，不会再请求）
 * - 排序 / 切换数据源（歌手、风格、专辑、搜索词）时 reload()：页码归 1、旧数据保留到新数据到达
 *   之前不闪骨架；用 token 丢弃过期响应，避免快速切换时旧请求覆盖新列表
 */
import { computed, ref, type Ref } from "vue";

/** 每页条数（触底加载的步长） */
export const PAGE_SIZE = 100;

/** 距列表底部多少像素内触发加载下一页 */
export const SCROLL_THRESHOLD = 200;

export interface PageResponse<T> {
  list?: T[] | null;
  total?: number | null;
}

export interface UsePagedListOptions<T> {
  /** 拉取第 page 页（page 从 1 开始） */
  fetchPage: (page: number, size: number) => Promise<PageResponse<T> | null | undefined>;
  pageSize?: number;
  /** 去重键（默认取 guid），用于追加时过滤重复项 */
  getId?: (item: T) => string;
  /** 请求失败回调（首屏失败会清空列表并置 total=0） */
  onError?: (e: unknown) => void;
}

export function usePagedList<T>(options: UsePagedListOptions<T>) {
  const size = options.pageSize ?? PAGE_SIZE;
  const getId =
    options.getId ?? ((item: T) => String((item as { guid?: string }).guid ?? ""));

  const items = ref([]) as Ref<T[]>;
  const total = ref<number | null>(null);
  /** 首屏 / 空列表重载中（骨架屏） */
  const loading = ref(false);
  /** 触底加载下一页中 */
  const loadingMore = ref(false);

  /** 服务端未返回 total 时的兜底：上一页是否满页（满页认为可能还有） */
  const lastPageFull = ref(false);
  let page = 0;
  /** 竞态令牌：reload 后自增，旧请求的响应直接丢弃 */
  let token = 0;
  /** 首屏重载中（此时禁止 loadMore，否则可能拿旧页码追加到新结果上） */
  let reloading = false;

  const hasMore = computed(() => {
    if (total.value != null) return items.value.length < total.value;
    return lastPageFull.value;
  });

  /** 重载第一页（排序变化 / 数据源切换 / 手动刷新） */
  async function reload(): Promise<void> {
    const t = ++token;
    page = 1;
    reloading = true;
    loadingMore.value = false;
    // 已有数据时不闪骨架（排序重查保持旧列表到新数据到达）
    loading.value = items.value.length === 0;
    try {
      const resp = await options.fetchPage(1, size);
      if (t !== token) return;
      const list = resp?.list ?? [];
      items.value = list;
      total.value = resp?.total ?? null;
      lastPageFull.value = list.length >= size;
    } catch (e) {
      if (t !== token) return;
      items.value = [];
      total.value = 0;
      lastPageFull.value = false;
      options.onError?.(e);
    } finally {
      if (t === token) {
        loading.value = false;
        reloading = false;
      }
    }
  }

  /** 追加下一页（触底调用；不满足条件时静默返回） */
  async function loadMore(): Promise<void> {
    if (reloading || loading.value || loadingMore.value || !hasMore.value) return;
    const t = token;
    const next = page + 1;
    loadingMore.value = true;
    try {
      const resp = await options.fetchPage(next, size);
      if (t !== token) return;
      const list = resp?.list ?? [];
      page = next;
      lastPageFull.value = list.length >= size;
      if (resp?.total != null) total.value = resp.total;
      const seen = new Set(items.value.map(getId));
      const fresh = list.filter((item) => !seen.has(getId(item)));
      if (fresh.length) items.value = [...items.value, ...fresh];
      else if (!lastPageFull.value) total.value = items.value.length;
    } catch (e) {
      if (t !== token) return;
      options.onError?.(e);
    } finally {
      if (t === token) loadingMore.value = false;
    }
  }

  return { items, total, loading, loadingMore, hasMore, reload, loadMore };
}

/**
 * 从 Scrollbar 组件根节点（或任意祖先）取内部真正的滚动容器。
 * 用封装滚动条时，scrollHeight/clientHeight 都在 `.fnm-scrollbar__wrap` 上，
 * 直接对组件根节点取值会拿到 0（根是 overflow:hidden）。
 */
export function scrollWrapOf(el: HTMLElement | null | undefined): HTMLElement | null {
  if (!el) return null;
  if (el.classList.contains("fnm-scrollbar__wrap")) return el;
  return el.querySelector<HTMLElement>(".fnm-scrollbar__wrap");
}

/**
 * 非虚拟滚动容器（普通 DOM 滚动区）的触底检测：
 * 返回是否已进入「距底部 threshold 像素」范围。
 */
export function isNearBottom(
  el: { scrollTop: number; clientHeight: number; scrollHeight: number } | null | undefined,
  threshold = SCROLL_THRESHOLD,
): boolean {
  if (!el) return false;
  return el.scrollHeight - el.scrollTop - el.clientHeight <= threshold;
}
