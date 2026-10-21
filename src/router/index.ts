import { createRouter, createWebHistory } from "vue-router"
import { useAuthStore } from "../stores/auth"
import { getCurrentUser } from "../api/auth"
import { ApiError } from "../api/http"
import { message } from "../components/message/message"
import LoginView from "../views/LoginView.vue"
import HomeView from "../views/HomeView.vue"

const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: "/", redirect: "/login" },
    { path: "/login", name: "login", component: LoginView },
    {
      path: "/home",
      name: "home",
      component: HomeView,
      meta: { requiresAuth: true },
      redirect: { name: "home-index" },
      children: [
        { path: "index", name: "home-index", component: () => import("../views/home/indexView.vue") },
        { path: 'favorites', name: 'home-favorites', component: () => import("../views/home/favoriteView.vue") },
        { path: 'recent', name: 'home-recent', component: () => import("../views/home/recentView.vue") },
        { path: 'albums', name: 'home-albums', component: () => import("../views/home/albumsView.vue") },
        {
          path: 'albums/:albumId',
          name: 'home-albums-detail',
          component: () => import("../views/home/albumDetailView.vue"),
          props: true,
        },
        { path: 'artists', name: 'home-artists', component: () => import("../views/home/artistsView.vue") },
        { path: 'artists/:artistId', name: 'home-artists-detail', component: () => import("../views/home/artistDetailView.vue"), props: true },
        { path: 'genres', name: 'home-genres', component: () => import("../views/home/genresView.vue") },
        { path: 'library', name: 'home-library', component: () => import("../views/home/libraryView.vue") },
        { path: 'playlists/:playlistId', name: 'home-playlists', component: () => import("../views/home/playlistsView.vue"), props: true },
        { path: 'settings', name: 'home-settings', component: () => import("../views/home/settingsView.vue") },
        {
          path: "search",
          name: "home-search",
          component: () => import("../views/home/searchView.vue"),
        },
      ]
    },
    { path: "/:pathMatch(.*)*", redirect: "/" },
  ],
})

/** 本次启动是否已校验过 token 有效性（只校验一次，避免每次导航都请求） */
let sessionChecked = false

/**
 * 进入主界面前校验本地 token 是否仍有效（GET /user/me）。
 *
 * 关键：必须区分「鉴权失败」与「网络失败」——
 * - 有效：刷新用户信息，放行
 * - 明确的鉴权失败（HTTP 401 / 服务端 120001 Unauthorized）：清会话 → 回登录页
 * - 其他失败（DNS 抖动、中继超时、离线等）：**保留登录态放行**，
 *   否则一次网络抖动就会把用户莫名踢下线
 *
 * @returns 是否可以进入需要登录的页面
 */
async function ensureSessionValid(): Promise<boolean> {
  const auth = useAuthStore()
  if (!auth.isLoggedIn) return false
  if (sessionChecked) return true
  sessionChecked = true
  try {
    const me = await getCurrentUser()
    if (me) auth.setSession(auth.token, me)
    return true
  } catch (e) {
    // 登录态失效（HTTP 401 / 120001 / 网关 INVALID TOKEN）：http 层已清会话并提示过，这里只拦导航
    if (e instanceof ApiError && e.unauthorized) {
      auth.clearSession()
      return false
    }
    // 网络类失败：保留登录态，交给各页面自己的错误提示
    return true
  }
}

/** 是否已注册全局「鉴权失效」处理器（首次导航时注册，那时 Pinia 已激活） */
let unauthorizedHandlerRegistered = false

router.beforeEach(async (to) => {
  const auth = useAuthStore()
  // 运行中 token 过期（HTTP 401 / 服务端 120001）时，由 http 层通知到这里统一处理
  if (!unauthorizedHandlerRegistered) {
    unauthorizedHandlerRegistered = true
    auth.setUnauthorizedHandler(() => {
      message.warning("登录状态已失效，请重新登录")
      // 已在登录页则不重复跳转，避免冗余导航告警
      if (router.currentRoute.value.name !== "login") {
        void router.replace({ name: "login" })
      }
    })
  }
  if (to.meta.requiresAuth && auth.isLoggedIn) {
    // 有 token 但可能已失效：进主界面前校验一次
    const valid = await ensureSessionValid()
    if (!valid) return { name: "login" }
    return true
  }
  if (to.meta.requiresAuth && !auth.isLoggedIn) {
    // 设置页属于登录后功能：未登录直接访问时给出明确提示（含托盘「设置」跳转场景）
    if (to.name === "home-settings") message.warning("请登录后访问")
    return { name: "login" }
  }
  if (to.name === "login" && auth.isLoggedIn) {
    return { name: "home" }
  }
  return true
})

export default router
