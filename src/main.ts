import { createApp } from "vue"
import { createPinia } from "pinia"
import App from "./App.vue"
import router from "./router"

import "./assets/original/02-main.css"
import "./assets/main.css"
import { initTheme } from "./utils/theme"

// 应用深色主题：原版 web 的变量体系（02-main.css）按 html.dark 切换暗色，
// 未挂该类时 body 背景为白色（--background 默认 #fff）
document.documentElement.classList.add("dark")

// 应用已保存的主题主色（设置页通过 utils/theme.ts 修改）
initTheme()

const app = createApp(App)
app.use(createPinia())
app.use(router)
app.mount("#app")
