<template>
    <div class="settings-view">
        <!-- 左栏：分组导航（复用侧边栏的视觉语言） -->
        <nav class="settings-nav">
            <div class="settings-nav__head">设置</div>
            <div class="settings-nav__list">
                <div v-for="g in groups" :key="g.key" class="settings-nav__item" :class="{ active: active === g.key }"
                    :title="g.title" @click="active = g.key">
                    <span class="settings-nav__icon" v-html="g.icon"></span>
                    <span class="settings-nav__label">{{ g.title }}</span>
                </div>
            </div>
        </nav>

        <!-- 右侧：内容区（自绘滚动条，与其它页面一致） -->
        <div class="settings-main">
            <Scrollbar class="settings-scroll">
                <div class="settings-panel">
                    <!-- ==================== 1. 服务器设置（GET/POST /settings/server） ==================== -->
                    <section v-if="active === 'server'" class="section">
                        <h2 class="section__title">服务器设置</h2>
                        <p class="section__desc">服务器名称与界面语言，保存后对所有客户端生效。</p>

                        <div v-if="denied.server" class="empty">当前账号没有权限查看或修改服务器设置。</div>
                        <div v-else-if="loading.server" class="loading">
                            <div class="skeleton-shimmer skeleton-row"></div>
                            <div class="skeleton-shimmer skeleton-row"></div>
                        </div>
                        <template v-else>
                            <div class="row">
                                <div class="row__info">
                                    <div class="row__title">服务器名称</div>
                                    <div class="row__desc">展示在登录页与服务器列表中</div>
                                </div>
                                <input v-model="serverForm.name" class="input" type="text" maxlength="32"
                                    placeholder="请输入服务器名称" />
                            </div>
                            <div class="row">
                                <div class="row__info">
                                    <div class="row__title">界面语言</div>
                                    <div class="row__desc">服务端默认内容语言（目前仅提供简体中文）</div>
                                </div>
                                <DropdownMenu :items="langItems" placement="bottom-end" :min-width="180"
                                    @select="onLangSelect">
                                    <button type="button" class="select">
                                        <span>{{ langLabel }}</span>
                                        <span class="select__arrow" v-html="DownIcon"></span>
                                    </button>
                                </DropdownMenu>
                            </div>
                            <div class="row">
                                <div class="control">
                                    <button type="button" class="ds-pill" @click="openLibraryDialog(null)">
                                        <span v-html="PlusIcon"></span>添加文件夹</button>
                                    <button type="button" class="ds-pill" :disabled="libBusy" @click="scanAllLibraries">
                                        <span v-html="DashboardIcon"></span>扫描音乐库</button>
                                </div>
                                <div v-if="libLoading" class="loading">
                                    <div class="skeleton-shimmer skeleton-row"></div>
                                    <div class="skeleton-shimmer skeleton-row"></div>
                                </div>
                                <div v-else-if="denied.library" class="empty">当前账号没有权限管理共享库。</div>
                                <div v-else-if="!libraries.length" class="empty">还没有音乐库，点击「添加音乐库」创建。</div>
                                <div v-else class="list">
                                    <div v-for="lib in dirs" :key="lib.path" class="lib-item">
                                        <div class="cover">
                                            <img src="../../assets/img/32dac72d917c1c74b2e013415e46c413-DoXAciVR.png"
                                                alt="" />
                                        </div>
                                        <div class="info">
                                            <div class="title">{{ lib.path.split('/').pop() }}</div>
                                            <div class="path">{{ lib.path }}</div>
                                        </div>
                                        <div class="lib-control"></div>
                                    </div>
                                </div>
                            </div>
                        </template>
                    </section>

                    <!-- ==================== 2. 个人设置（GET/POST /settings/user） ==================== -->
                    <section v-if="active === 'user'" class="section">
                        <h2 class="section__title">个人设置</h2>
                        <p class="section__desc">主题色与密码。</p>

                        <div v-if="loading.user" class="loading">
                            <div class="skeleton-shimmer skeleton-row"></div>
                            <div class="skeleton-shimmer skeleton-row"></div>
                        </div>
                        <div v-else-if="denied.user" class="empty">当前账号没有权限查看用户设置。</div>
                        <template v-else>
                            <div class="row">
                                <div class="row__info">
                                    <div class="row__title">密码</div>
                                </div>
                                <div class="swatches">
                                    <button type="button" class="ds-pill" title="修改密码"
                                        @click="onChangePasswordClick">修改密码</button>
                                </div>
                            </div>
                            <div class="row">
                                <div class="row__info">
                                    <div class="row__title">主题色</div>
                                    <div class="row__desc">全站强调色，点击立即生效并自动记住</div>
                                </div>
                                <div class="swatches">
                                    <button v-for="p in ACCENT_PRESETS" :key="p.color" type="button" class="swatch"
                                        :class="{ 'is-active': p.color === accentColor }"
                                        :style="`background-color: ${p.color}; --swatch: ${p.color}`" :title="p.label"
                                        :aria-label="`主题色：${p.label}`" :aria-pressed="p.color === accentColor"
                                        @click="onAccentSelect(p.color)"></button>
                                </div>
                            </div>
                            <!-- <div class="row">
                                <div class="row__info">
                                    <div class="row__title">默认共享库访问权限</div>
                                    <div class="row__desc">该账号创建的库（或新库）默认可见范围</div>
                                </div>
                                <DropdownMenu :items="accessModeItems" placement="bottom-end" :min-width="180"
                                    @select="onAccessModeSelect">
                                    <button type="button" class="select">
                                        <span>{{ accessModeLabel }}</span>
                                        <span class="select__arrow" v-html="DownIcon"></span>
                                    </button>
                                </DropdownMenu>
                            </div>
                            <div v-if="accessMode === 'partial'" class="row row--stack">
                                <div class="row__info">
                                    <div class="row__title">可访问的音乐库</div>
                                    <div class="row__desc">勾选该账号可访问的共享库（无勾选表示无库可访问）</div>
                                </div>
                                <div class="checks">
                                    <label v-for="lib in accessCandidates" :key="lib.guid" class="check">
                                        <input type="checkbox" :checked="accessGuids.includes(lib.guid)"
                                            @change="toggleAccessGuid(lib.guid)" />
                                        <span class="check__text">{{ lib.name || lib.path }}</span>
                                    </label>
                                    <div v-if="!accessCandidates.length" class="hint">暂无可选音乐库</div>
                                </div>
                            </div> -->
                        </template>
                    </section>

                    <!-- ==================== 3. 共享库与目录（管理员） ==================== -->
                    <section v-if="active === 'library'" class="section">
                        <div class="section__head">
                            <div>
                                <h2 class="section__title">共享库与目录</h2>
                                <p class="section__desc">扫描、重连与增删改音乐库（仅管理员）。</p>
                            </div>
                        </div>

                        <div v-if="libLoading" class="loading">
                            <div class="skeleton-shimmer skeleton-row"></div>
                            <div class="skeleton-shimmer skeleton-row"></div>
                        </div>
                        <div v-else-if="denied.library" class="empty">当前账号没有权限管理共享库。</div>
                        <div v-else-if="!libraries.length" class="empty">还没有音乐库，点击「添加音乐库」创建。</div>
                        <div v-else class="list">
                            <div v-for="lib in libraries" :key="lib.guid" class="item">
                                <div class="item__main">
                                    <div class="item__name">{{ lib.name || lib.path }}</div>
                                    <div class="item__sub">{{ lib.path }}</div>
                                    <div class="item__meta">
                                        <span class="tag" :class="{ 'tag--danger': lib.accessStatus !== 0 }">
                                            {{ lib.accessStatus === 0 ? '正常' : '不可用' }}
                                        </span>
                                        <span class="tag">
                                            {{ lib.metadataPreference === 'CloudPreferred' ? '云端刮削优先' : '仅本地刮削' }}
                                        </span>
                                        <span class="tag">{{ lib.autoDownloadLyric ? '自动下载歌词' : '不自动下载歌词' }}</span>
                                        <span v-if="lib.contentLastChangedAt" class="tag">
                                            内容更新 {{ formatTime(lib.contentLastChangedAt) }}
                                        </span>
                                    </div>
                                </div>
                                <div class="item__ops">
                                    <button type="button" class="ds-pill" :disabled="libBusy" @click="scanLibrary(lib)">
                                        <span class="pill-icon" v-html="RefreshIcon"></span><span>扫描</span>
                                    </button>
                                    <button type="button" class="ds-pill" :disabled="libBusy"
                                        @click="reconnectLibrary(lib)">重连</button>
                                    <button type="button" class="ds-pill ds-pill--icon" title="编辑"
                                        @click="openLibraryDialog(lib)"><span v-html="EditIcon"></span></button>
                                    <button type="button" class="ds-pill ds-pill--icon" title="删除"
                                        @click="askDeleteLibrary(lib)"><span v-html="DeleteIcon"></span></button>
                                </div>
                            </div>
                        </div>
                    </section>

                    <!-- ==================== 4. 用户管理（管理员） ==================== -->
                    <section v-if="active === 'users'" class="section">
                        <div class="section__head">
                            <div>
                                <h2 class="section__title">用户管理</h2>
                                <p class="section__desc">创建、编辑、解禁与删除账号（仅管理员）。</p>
                            </div>
                            <div class="section__tools">
                                <button type="button" class="ds-pill ds-pill--primary" @click="openUserDialog(null)">
                                    <span class="pill-icon" v-html="PlusIcon"></span><span>新建用户</span>
                                </button>
                            </div>
                        </div>

                        <div v-if="usersLoading" class="loading">
                            <div class="skeleton-shimmer skeleton-row"></div>
                            <div class="skeleton-shimmer skeleton-row"></div>
                        </div>
                        <div v-else-if="denied.users" class="empty">当前账号没有权限管理用户。</div>
                        <div v-else-if="!users.length" class="empty">暂无用户。</div>
                        <div v-else class="utable-wrap">
                            <!-- 普通静态表：表头 + 数据行（列均取自 MusicUser 真实字段） -->
                            <div class="utable">
                                <div class="utable__head">
                                    <span>用户名</span>
                                    <span>角色</span>
                                    <span>状态</span>
                                    <span>共享库权限</span>
                                    <span>创建时间</span>
                                    <span>最近访问</span>
                                    <span class="utable__ops-head">操作</span>
                                </div>
                                <div v-for="u in users" :key="u.guid" class="utable__row">
                                    <span class="utable__name">{{ u.name }}</span>
                                    <span>{{ roleLabel(u.role) }}</span>
                                    <span>
                                        <span class="tag" :class="{ 'tag--danger': u.isBanned }">
                                            {{ u.isBanned ? '已禁用' : '正常' }}
                                        </span>
                                    </span>
                                    <span>{{ accessLabel(u.sharedLibraryAccess.mode) }}</span>
                                    <span class="utable__time">{{ formatTime(u.createdAt) }}</span>
                                    <span class="utable__time">
                                        {{ u.lastAccessedAt ? formatTime(u.lastAccessedAt) : '-' }}
                                    </span>
                                    <span class="utable__ops">
                                        <button type="button" class="ds-pill" @click="openUserDialog(u)">
                                            <span class="pill-icon" v-html="EditIcon"></span><span>编辑</span>
                                        </button>
                                        <button v-if="u.isBanned" type="button" class="ds-pill" :disabled="userBusy"
                                            @click="unbanUser(u)">解禁</button>
                                        <button type="button" class="ds-pill ds-pill--icon" title="删除"
                                            @click="askDeleteUser(u)"><span v-html="DeleteIcon"></span></button>
                                    </span>
                                </div>
                            </div>
                        </div>
                    </section>

                    <!-- ==================== 5. 播放与缓存（Tauri 命令） ==================== -->
                    <section v-if="active === 'cache'" class="section">
                        <h2 class="section__title">播放与缓存</h2>
                        <p class="section__desc">播放缓存让重复播放秒开、省带宽；超出上限后按最久未使用淘汰。</p>

                        <div v-if="cacheLoading" class="loading">
                            <div class="skeleton-shimmer skeleton-row"></div>
                            <div class="skeleton-shimmer skeleton-row"></div>
                        </div>
                        <template v-else>
                            <div class="row">
                                <div class="row__info">
                                    <div class="row__title">已占用</div>
                                    <div class="row__desc">{{ cacheStat?.files ?? 0 }} 个缓存文件</div>
                                </div>
                                <div class="row__value">{{ formatBytes(cacheStat?.bytes ?? 0) }}</div>
                            </div>
                            <div class="row">
                                <div class="row__info">
                                    <div class="row__title">缓存上限</div>
                                    <div class="row__desc">可选 1 / 2 / 3 / 4 / 5 GB</div>
                                </div>
                                <DropdownMenu :items="cacheLimitItems" placement="bottom-end" :min-width="140"
                                    @select="onCacheLimitSelect">
                                    <button type="button" class="select" :disabled="cacheSaving">
                                        <span>{{ cacheLimitLabel }}</span>
                                        <span class="select__arrow" v-html="DownIcon"></span>
                                    </button>
                                </DropdownMenu>
                            </div>
                            <div class="actions">
                                <button type="button" class="ds-pill" :disabled="cacheSaving"
                                    @click="askClearCache">清空缓存</button>
                            </div>
                        </template>
                    </section>

                    <!-- ==================== 6. 关于 ==================== -->
                    <section v-if="active === 'about'" class="section">
                        <h2 class="section__title">关于</h2>
                        <p class="section__desc">版本信息、当前连接与网络诊断。</p>

                        <div class="row">
                            <div class="row__info">
                                <div class="row__title">应用版本</div>
                            </div>
                            <div class="row__value">{{ appVersion || '-' }}</div>
                        </div>
                        <div class="row">
                            <div class="row__info">
                                <div class="row__title">服务器名称</div>
                            </div>
                            <div class="row__value">{{ auth.serverName || '-' }}</div>
                        </div>
                        <div class="row">
                            <div class="row__info">
                                <div class="row__title">服务器地址</div>
                            </div>
                            <div class="row__value row__value--path">{{ auth.serverUrl || '-' }}</div>
                        </div>
                        <div class="row">
                            <div class="row__info">
                                <div class="row__title">当前账号</div>
                            </div>
                            <div class="row__value">
                                {{ auth.user?.name || '-' }}（{{ auth.isAdmin ? '管理员' : '普通用户' }}）
                            </div>
                        </div>
                        <div class="row row--stack">
                            <div class="row__info">
                                <div class="row__title">网络诊断</div>
                                <div class="row__desc">在应用进程内探测 DNS / 证书 / 重定向链</div>
                            </div>
                            <div class="probe">
                                <button type="button" class="ds-pill" :disabled="probing" @click="runProbe">
                                    <span class="pill-icon" v-html="RefreshIcon"></span>
                                    <span>{{ probing ? '诊断中…' : '开始诊断' }}</span>
                                </button>
                                <div v-if="probeResult" class="probe__result">
                                    <div>主机：{{ probeResult.host }}:{{ probeResult.port }}</div>
                                    <div>DNS：{{ dnsText }}</div>
                                    <div>严格校验：{{ fmtAttempt(probeResult.strict) }}</div>
                                    <div>跳过校验：{{ fmtAttempt(probeResult.lax) }}</div>
                                </div>
                            </div>
                        </div>

                        <!-- 外部链接：两行设置项，行间分隔线；右侧为带外链图标的按钮 -->
                        <div class="links">
                            <div class="link-row">
                                <div class="row__info">
                                    <div class="row__title">飞牛官网</div>
                                </div>
                                <button type="button" class="ds-pill link-btn"
                                    @click="openExternal('https://fnnas.com/')">
                                    <span class="link-btn__icon" v-html="OutsideIcon"></span><span>前往官网</span>
                                </button>
                            </div>
                            <div class="link-row">
                                <div class="row__info">
                                    <div class="row__title">官方论坛</div>
                                </div>
                                <button type="button" class="ds-pill link-btn"
                                    @click="openExternal('https://club.fnnas.com/')">
                                    <span class="link-btn__icon" v-html="OutsideIcon"></span><span>前往论坛</span>
                                </button>
                            </div>
                        </div>
                    </section>
                </div>
            </Scrollbar>
        </div>

        <!-- 通用表单弹窗：音乐库 / 用户 共用（openDialog 决定内容） -->
        <Teleport to="body">
            <Transition name="smodal">
                <div v-if="dialog.kind" class="smodal-layer" @click.self="closeDialog">
                    <div class="smodal" role="dialog" :aria-label="dialogTitle">
                        <button type="button" class="smodal__close" aria-label="关闭" @click="closeDialog">
                            <span v-html="CloseIcon"></span>
                        </button>
                        <h3 class="smodal__title">{{ dialogTitle }}</h3>

                        <!-- 音乐库表单 -->
                        <template v-if="dialog.kind === 'library'">
                            <label class="field">
                                <span class="field__label">目录路径</span>
                                <input v-model="libForm.path" class="input" type="text" spellcheck="false"
                                    placeholder="NAS 授权目录下的绝对路径，如 /vol1/music" />
                            </label>
                            <label class="field">
                                <span class="field__label">元数据刮削偏好</span>
                                <DropdownMenu class="field__select" stretch :items="metadataItems"
                                    placement="bottom-start" :min-width="240" @select="onMetadataSelect">
                                    <button type="button" class="select select--block">
                                        <span>{{ libForm.metadataPreference === 'CloudPreferred' ? '云端刮削优先' : '仅本地刮削' }}</span>
                                        <span class="select__arrow" v-html="DownIcon"></span>
                                    </button>
                                </DropdownMenu>
                            </label>
                            <label class="field field--inline">
                                <input v-model="libForm.autoDownloadLyric" type="checkbox" />
                                <span>自动下载歌词</span>
                            </label>
                        </template>

                        <!-- 用户表单 -->
                        <template v-else>
                            <label class="field">
                                <span class="field__label">用户名</span>
                                <input v-model="userForm.username" class="input" type="text" autocomplete="off"
                                    spellcheck="false" placeholder="请输入用户名" />
                            </label>
                            <label class="field">
                                <span class="field__label">
                                    密码{{ userForm.guid ? '（留空表示不修改）' : '' }}
                                </span>
                                <input v-model="userForm.password" class="input" type="password"
                                    :placeholder="userForm.guid ? '留空则不修改密码' : '6-127 位密码'" />
                            </label>
                            <label class="field">
                                <span class="field__label">共享库访问权限</span>
                                <DropdownMenu class="field__select" stretch :items="userAccessModeItems"
                                    placement="bottom-start" :min-width="240" @select="onUserAccessModeSelect">
                                    <button type="button" class="select select--block">
                                        <span>{{ userAccessModeLabel }}</span>
                                        <span class="select__arrow" v-html="DownIcon"></span>
                                    </button>
                                </DropdownMenu>
                            </label>
                            <div v-if="userForm.accessMode === 'partial'" class="field">
                                <span class="field__label">可访问的音乐库</span>
                                <div class="checks">
                                    <label v-for="lib in accessCandidates" :key="lib.guid" class="check">
                                        <input type="checkbox" :checked="userForm.accessGuids.includes(lib.guid)"
                                            @change="toggleUserAccessGuid(lib.guid)" />
                                        <span class="check__text">{{ lib.name || lib.path }}</span>
                                    </label>
                                    <div v-if="!accessCandidates.length" class="hint">暂无可选音乐库</div>
                                </div>
                            </div>
                        </template>

                        <div class="smodal__footer">
                            <button type="button" class="sbtn sbtn--secondary" :disabled="dialog.saving"
                                @click="closeDialog">取消</button>
                            <button type="button" class="sbtn sbtn--primary" :disabled="dialog.saving"
                                @click="submitDialog">{{ dialog.saving ? '保存中…' : '保存' }}</button>
                        </div>
                    </div>
                </div>
            </Transition>
        </Teleport>

        <!-- 破坏性操作二次确认（复用公共确认弹窗） -->
        <ConfirmDialog :open="confirmState.open" :title="confirmState.title" :description="confirmState.description"
            :confirm-text="confirmState.confirmText" :loading="confirmState.loading" @cancel="closeConfirm"
            @confirm="runConfirm" />

        <!-- 修改密码弹窗（用户设置「修改密码」按钮） -->
        <ChangePasswordDialog :open="showPasswordDialog" @close="showPasswordDialog = false" />
    </div>
</template>

<script setup lang="ts">
/**
 * 设置页（对齐原版 /music/settings 的位置，按本项目已具备的能力实现）。
 *
 * 分组导航 + 右侧内容区，每个分组只提供「有后端依据」的操作：
 *   1. 服务器设置      GET/POST /settings/server（名称、语言）
 *   2. 用户设置        GET/POST /settings/user（默认共享库访问权限）
 *   3. 共享库与目录     /shared-library/*（列表 / 扫描 / 全量扫描 / 重连 / 增删改，仅管理员）
 *   4. 用户管理         /user/*（列表 / 创建 / 编辑 / 解禁 / 删除，仅管理员）
 *   5. 播放与缓存       Tauri 命令 cache_stats / cache_set_limit / cache_clear
 *   6. 关于            应用版本（Tauri getVersion）、连接信息、net_probe 网络诊断
 *
 * 「刮削偏好 MetadataPreference」在本项目数据模型里属于「共享库」字段，不属于用户设置，
 * 因此放在共享库的新建/编辑表单里，未臆造用户级字段。缺后端依据的项一律不做。
 */
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { getVersion } from '@tauri-apps/api/app'
import { openUrl } from '@tauri-apps/plugin-opener'
import { appCenterApi, settingsApi, sharedLibraryApi, userApi } from '../../api/music'
import { ApiError } from '../../api/http'
import { ResCode } from '../../api/resCode'
import type {
    MetadataPreference,
    MusicUser,
    NasAuthedDir,
    ServerSettings,
    SharedLibrary,
    SharedLibraryAccess,
    SharedLibraryAccessRequest,
} from '../../api/models'
import { useAuthStore } from '../../stores/auth'
import { getAccentColor, setAccentColor } from '../../utils/theme'
import { message } from '../../components/message/message'
import Scrollbar from '../../components/Scrollbar.vue'
import DropdownMenu, { type DropdownItem } from '../../components/DropdownMenu.vue'
import ConfirmDialog from '../../components/confirmDialog.vue'
import ChangePasswordDialog from '../../components/changePasswordDialog.vue'

/* ==================== 图标（全部取自 src/assets/iconfont，?raw 内联 + v-html） ==================== */
import DashboardIcon from '../../assets/iconfont/dashboard.svg?raw'
import UserIcon from '../../assets/iconfont/user.svg?raw'
import LibraryIcon from '../../assets/iconfont/library.svg?raw'
import UsersIcon from '../../assets/iconfont/list1.svg?raw'
import SoundIcon from '../../assets/iconfont/sound.svg?raw'
import InfoIcon from '../../assets/iconfont/info.svg?raw'
import RefreshIcon from '../../assets/iconfont/refresh.svg?raw'
import PlusIcon from '../../assets/iconfont/plus.svg?raw'
import EditIcon from '../../assets/iconfont/edit.svg?raw'
import DeleteIcon from '../../assets/iconfont/delete.svg?raw'
import DownIcon from '../../assets/iconfont/down.svg?raw'
import CloseIcon from '../../assets/iconfont/close.svg?raw'
import OutsideIcon from '../../assets/iconfont/outside.svg?raw'

/* 菜单勾选/占位标记（与库页排序菜单同款：未选中项用透明度 0 的占位对齐） */
const CheckIcon = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12.5l5 5L20 6.5"/></svg>`
const CheckIconGhost = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="opacity: 0"><path d="M4 12.5l5 5L20 6.5"/></svg>`

const auth = useAuthStore()

/* ==================== 分组导航 ==================== */
type GroupKey = 'server' | 'user' | 'library' | 'users' | 'cache' | 'about'

const active = ref<GroupKey>('user')

/** 左侧分组：共享库 / 用户管理明确为管理员能力，非管理员直接隐藏（避免死入口） */
const groups = computed<{ key: GroupKey; title: string; icon: string }[]>(() => {
    const list: { key: GroupKey; title: string; icon: string }[] = [
        { key: 'user', title: '个人设置', icon: UserIcon },
    ]
    if (auth.isAdmin) {
        list.push({ key: 'server', title: '服务器设置', icon: DashboardIcon })
        list.push({ key: 'library', title: '共享库与目录', icon: LibraryIcon })
        list.push({ key: 'users', title: '用户管理', icon: UsersIcon })
    }
    list.push({ key: 'cache', title: '播放与缓存', icon: SoundIcon })
    list.push({ key: 'about', title: '关于', icon: InfoIcon })
    return list
})

/* ==================== 加载/保存/无权限状态 ==================== */
const loading = reactive({ server: false, user: false })
// const saving = reactive({ server: false, user: false })
const denied = reactive({ server: false, user: false, library: false, users: false })
/** 各分组是否已成功加载过（切回时不重复请求） */
const loaded = reactive({ server: false, user: false, library: false, users: false, cache: false })

/** 权限类错误判定（仅管理员 / 无权限 / HTTP 403） */
function isPermissionError(e: unknown): boolean {
    return (
        e instanceof ApiError &&
        (e.code === ResCode.AdminRequired || e.code === ResCode.Forbidden || e.code === 403)
    )
}

/** 字节数格式化（KiB/MiB/GiB） */
function formatBytes(n: number): string {
    if (!Number.isFinite(n) || n <= 0) return '0 B'
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB']
    let value = n
    let i = 0
    while (value >= 1024 && i < units.length - 1) {
        value /= 1024
        i++
    }
    return `${i === 0 ? value.toFixed(0) : value.toFixed(2)} ${units[i]}`
}

/** 时间戳格式化（毫秒） */
function formatTime(ms: number | null | undefined): string {
    if (ms == null) return '-'
    const d = new Date(ms)
    return Number.isNaN(d.getTime()) ? '-' : d.toLocaleString('zh-CN')
}

/** 共享库访问模式中文名 */
function accessLabel(mode: SharedLibraryAccess['mode']): string {
    return mode === 'all' ? '可访问全部库' : mode === 'partial' ? '仅部分库' : '不可访问'
}

/** 用户角色中文名（MusicUser.role：admin / member） */
function roleLabel(role: MusicUser['role']): string {
    return role === 'admin' ? '管理员' : '普通用户'
}

/* ==================== 1. 服务器设置 ==================== */
const serverForm = reactive<ServerSettings>({ name: '', lang: '' })

/** 语言候选：服务端目前仅提供简体中文，故下拉只保留这一项（控件仍可点开） */
const LANG_OPTIONS: { key: string; label: string }[] = [{ key: 'zh-CN', label: '简体中文' }]

const langLabel = computed(
    () => LANG_OPTIONS.find((o) => o.key === serverForm.lang)?.label ?? LANG_OPTIONS[0].label,
)

const langItems = computed<DropdownItem[]>(() =>
    LANG_OPTIONS.map((o) => ({
        key: o.key,
        label: o.label,
        icon: o.key === serverForm.lang ? CheckIcon : CheckIconGhost,
    })),
)

/** 加载服务器设置（GET /settings/server） */
async function loadServer(): Promise<void> {
    if (loaded.server || loading.server) return
    loading.server = true
    denied.server = false
    try {
        const s = await settingsApi.serverDetail()
        serverForm.name = s.name ?? ''
        serverForm.lang = s.lang ?? ''
        loaded.server = true
    } catch (e) {
        denied.server = isPermissionError(e)
        if (!denied.server) message.error(e instanceof Error ? e.message : '加载服务器设置失败')
    } finally {
        loading.server = false
    }
}

/** 选择语言（仅改本地表单，保存时提交） */
function onLangSelect(item: DropdownItem): void {
    serverForm.lang = item.key
}

// /** 保存服务器设置（POST /settings/server） */
// async function saveServer(): Promise<void> {
//     if (saving.server) return
//     if (!serverForm.name.trim()) {
//         message.error('服务器名称不能为空')
//         return
//     }
//     saving.server = true
//     try {
//         await settingsApi.serverUpdate({ name: serverForm.name.trim(), lang: serverForm.lang })
//         message.success('服务器设置已保存')
//         auth.setServerName(serverForm.name.trim())
//     } catch (e) {
//         message.error(e instanceof Error ? e.message : '保存服务器设置失败')
//     } finally {
//         saving.server = false
//     }
// }

/* ==================== 2. 用户设置 ==================== */
const accessMode = ref<SharedLibraryAccess['mode']>('all')
const accessGuids = ref<string[]>([])
/** partial 模式下可选库的候选列表（来自响应或 /shared-library/list 兜底） */
const accessCandidates = ref<SharedLibrary[]>([])

/**
 * 可选主题色板（近似参考图配色，末档绿色沿用项目当前默认主色 #6bab45，
 * 这样未设置过时默认即选中该档、默认观感不变）。
 */
const ACCENT_PRESETS: { color: string; label: string }[] = [
    { color: '#f62c55', label: '玫红' },
    { color: '#f05672', label: '珊瑚红' },
    { color: '#c934e1', label: '洋红' },
    { color: '#1b73fb', label: '蓝' },
    { color: '#6bab45', label: '绿' },
]

/** 当前主题色（localStorage 优先，见 utils/theme.ts） */
const accentColor = ref(getAccentColor())

/** 选择主题色：立即覆盖全局 CSS 变量并写入 localStorage（hover/bright 由 color-mix 派生） */
function onAccentSelect(color: string): void {
    accentColor.value = color
    setAccentColor(color)
}

/* ==================== 修改密码（弹窗见 changePasswordDialog.vue） ==================== */
const showPasswordDialog = ref(false)

/** 用户设置「修改密码」按钮：打开修改密码弹窗 */
function onChangePasswordClick(): void {
    showPasswordDialog.value = true
}

const ACCESS_MODE_OPTIONS: { key: SharedLibraryAccess['mode']; label: string }[] = [
    { key: 'all', label: '可访问全部库' },
    { key: 'partial', label: '仅部分库' },
    { key: 'none', label: '不可访问' },
]

// const accessModeLabel = computed(
//     () => ACCESS_MODE_OPTIONS.find((o) => o.key === accessMode.value)?.label ?? accessMode.value,
// )

// const accessModeItems = computed<DropdownItem[]>(() =>
//     ACCESS_MODE_OPTIONS.map((o) => ({
//         key: o.key,
//         label: o.label,
//         icon: o.key === accessMode.value ? CheckIcon : CheckIconGhost,
//     })),
// )

/** 拉取可访问库候选（响应未带 sharedLibraries 时用库列表兜底；失败仅表示无候选） */
async function ensureAccessCandidates(): Promise<void> {
    if (accessCandidates.value.length) return
    try {
        accessCandidates.value = await sharedLibraryApi.list()
    } catch {
        /* 无权限 / 无库：保持空候选，界面给出提示 */
    }
}

/** 加载用户设置（GET /settings/user） */
async function loadUserSettings(): Promise<void> {
    if (loaded.user || loading.user) return
    loading.user = true
    denied.user = false
    try {
        const s = await settingsApi.userDetail()
        const access = s.defaultSharedLibraryAccess
        accessMode.value = access.mode ?? 'all'
        const libs = access.sharedLibraries ?? []
        if (libs.length) accessCandidates.value = libs
        accessGuids.value = libs.length ? libs.map((l) => l.guid) : [...(access.guids ?? [])]
        if (accessMode.value === 'partial') void ensureAccessCandidates()
        loaded.user = true
    } catch (e) {
        denied.user = isPermissionError(e)
        if (!denied.user) message.error(e instanceof Error ? e.message : '加载用户设置失败')
    } finally {
        loading.user = false
    }
}

// /** 切换默认访问模式（切到 partial 时补拉候选库列表） */
// function onAccessModeSelect(item: DropdownItem): void {
//     accessMode.value = item.key as SharedLibraryAccess['mode']
//     if (accessMode.value === 'partial') void ensureAccessCandidates()
// }

// /** 勾选/取消某个可访问库 */
// function toggleAccessGuid(guid: string): void {
//     const next = [...accessGuids.value]
//     const idx = next.indexOf(guid)
//     if (idx === -1) next.push(guid)
//     else next.splice(idx, 1)
//     accessGuids.value = next
// }

// /** 保存用户设置（POST /settings/user） */
// async function saveUserSettings(): Promise<void> {
//     if (saving.user) return
//     if (accessMode.value === 'partial' && accessGuids.value.length === 0) {
//         message.warning('「仅部分库」模式下请至少勾选一个音乐库')
//         return
//     }
//     saving.user = true
//     try {
//         await settingsApi.userUpdate({
//             defaultSharedLibraryAccess: {
//                 mode: accessMode.value,
//                 guids: accessMode.value === 'partial' ? accessGuids.value : [],
//             },
//         })
//         message.success('用户设置已保存')
//     } catch (e) {
//         message.error(e instanceof Error ? e.message : '保存用户设置失败')
//     } finally {
//         saving.user = false
//     }
// }

/* ==================== 3. 共享库与目录（管理员） ==================== */
const libraries = ref<SharedLibrary[]>([])
const libLoading = ref(false)
const libBusy = ref(false)
const dirs = ref<NasAuthedDir[]>([])

/** 加载音乐库列表（GET /shared-library/list） */
async function loadLibraries(force = false): Promise<void> {
    if (libLoading.value) return
    if (loaded.library && !force) return
    libLoading.value = true
    denied.library = false
    try {
        libraries.value = await sharedLibraryApi.list()
        const res = await appCenterApi.authedDirList()
        dirs.value = res.map(o => {
            return {
                ...o,
                path: o.path.split('/').map((s, i) => {
                    if (i == 1) {
                        return s.replace('vol', '储存空间')
                    }
                    if (i == 2) {
                        return o.uname
                    }
                    return s
                }).join('/'),
            }
        })
        loaded.library = true
    } catch (e) {
        denied.library = isPermissionError(e)
        if (!denied.library) message.error(e instanceof Error ? e.message : '加载共享库失败')
    } finally {
        libLoading.value = false
    }
}

/** 扫描指定库（POST /shared-library/scan） */
async function scanLibrary(lib: SharedLibrary): Promise<void> {
    if (libBusy.value) return
    libBusy.value = true
    try {
        await sharedLibraryApi.scan({ guid: lib.guid })
        message.success(`已开始扫描「${lib.name || lib.path}」`)
    } catch (e) {
        message.error(e instanceof Error ? e.message : '触发扫描失败')
    } finally {
        libBusy.value = false
    }
}

/** 全量扫描（POST /shared-library/scan-all） */
async function scanAllLibraries(): Promise<void> {
    if (libBusy.value) return
    libBusy.value = true
    try {
        await sharedLibraryApi.scanAll()
        message.success('已开始全量扫描')
    } catch (e) {
        message.error(e instanceof Error ? e.message : '触发全量扫描失败')
    } finally {
        libBusy.value = false
    }
}

/** 重连库路径（POST /shared-library/reconnect，返回 reconnected） */
async function reconnectLibrary(lib: SharedLibrary): Promise<void> {
    if (libBusy.value) return
    libBusy.value = true
    try {
        const res = await sharedLibraryApi.reconnect({ guid: lib.guid, path: lib.path })
        if (res.reconnected) message.success(`「${lib.name || lib.path}」重连成功`)
        else message.warning(`「${lib.name || lib.path}」暂时无法重连，请检查目录`)
        void loadLibraries(true)
    } catch (e) {
        message.error(e instanceof Error ? e.message : '重连失败')
    } finally {
        libBusy.value = false
    }
}

/* ==================== 通用表单弹窗 ==================== */
const dialog = reactive<{ kind: '' | 'library' | 'user'; saving: boolean }>({ kind: '', saving: false })

const libForm = reactive<{
    guid: string
    path: string
    autoDownloadLyric: boolean
    metadataPreference: MetadataPreference
}>({ guid: '', path: '', autoDownloadLyric: false, metadataPreference: 'CloudPreferred' })

const userForm = reactive<{
    guid: string
    username: string
    password: string
    accessMode: SharedLibraryAccess['mode']
    accessGuids: string[]
}>({ guid: '', username: '', password: '', accessMode: 'all', accessGuids: [] })

const dialogTitle = computed(() => {
    if (dialog.kind === 'library') return libForm.guid ? '编辑音乐库' : '添加音乐库'
    return userForm.guid ? '编辑用户' : '新建用户'
})

const metadataItems = computed<DropdownItem[]>(() => [
    {
        key: 'CloudPreferred',
        label: '云端刮削优先',
        icon: libForm.metadataPreference === 'CloudPreferred' ? CheckIcon : CheckIconGhost,
    },
    {
        key: 'LocalOnly',
        label: '仅本地刮削',
        icon: libForm.metadataPreference === 'LocalOnly' ? CheckIcon : CheckIconGhost,
    },
])

const userAccessModeItems = computed<DropdownItem[]>(() =>
    ACCESS_MODE_OPTIONS.map((o) => ({
        key: o.key,
        label: o.label,
        icon: o.key === userForm.accessMode ? CheckIcon : CheckIconGhost,
    })),
)

const userAccessModeLabel = computed(
    () => ACCESS_MODE_OPTIONS.find((o) => o.key === userForm.accessMode)?.label ?? userForm.accessMode,
)

function onMetadataSelect(item: DropdownItem): void {
    libForm.metadataPreference = item.key as MetadataPreference
}

function onUserAccessModeSelect(item: DropdownItem): void {
    userForm.accessMode = item.key as SharedLibraryAccess['mode']
    if (userForm.accessMode === 'partial') void ensureAccessCandidates()
}

function toggleUserAccessGuid(guid: string): void {
    const next = [...userForm.accessGuids]
    const idx = next.indexOf(guid)
    if (idx === -1) next.push(guid)
    else next.splice(idx, 1)
    userForm.accessGuids = next
}

function closeDialog(): void {
    if (dialog.saving) return
    dialog.kind = ''
}

/** 打开音乐库表单弹窗（传 null 为新建，传库对象为编辑） */
function openLibraryDialog(lib: SharedLibrary | null): void {
    libForm.guid = lib?.guid ?? ''
    libForm.path = lib?.path ?? ''
    libForm.autoDownloadLyric = lib?.autoDownloadLyric ?? false
    libForm.metadataPreference = lib?.metadataPreference ?? 'CloudPreferred'
    dialog.kind = 'library'
}

/** 提交当前弹窗（按 kind 分派到音乐库 / 用户） */
async function submitDialog(): Promise<void> {
    if (dialog.saving) return
    if (dialog.kind === 'library') await submitLibraryForm()
    else if (dialog.kind === 'user') await submitUserForm()
}

/** 新建 / 编辑音乐库（POST /shared-library/create | edit） */
async function submitLibraryForm(): Promise<void> {
    if (!libForm.path.trim()) {
        message.error('请输入音乐库目录路径')
        return
    }
    dialog.saving = true
    try {
        const req = {
            path: libForm.path.trim(),
            autoDownloadLyric: libForm.autoDownloadLyric,
            metadataPreference: libForm.metadataPreference as string,
        }
        if (libForm.guid) {
            await sharedLibraryApi.edit({ guid: libForm.guid, ...req })
            message.success('音乐库已更新')
        } else {
            await sharedLibraryApi.create(req)
            message.success('音乐库已添加')
        }
        dialog.kind = ''
        await loadLibraries(true)
    } catch (e) {
        message.error(e instanceof Error ? e.message : '保存音乐库失败')
    } finally {
        dialog.saving = false
    }
}

/* ==================== 4. 用户管理（管理员） ==================== */
const users = ref<MusicUser[]>([])
const usersLoading = ref(false)
const userBusy = ref(false)

/** 加载用户列表（GET /user/list） */
async function loadUsers(force = false): Promise<void> {
    if (usersLoading.value) return
    if (loaded.users && !force) return
    usersLoading.value = true
    denied.users = false
    try {
        users.value = await userApi.list()
        loaded.users = true
    } catch (e) {
        denied.users = isPermissionError(e)
        if (!denied.users) message.error(e instanceof Error ? e.message : '加载用户列表失败')
    } finally {
        usersLoading.value = false
    }
}

/** 打开用户表单弹窗（传 null 为新建，传用户为编辑） */
function openUserDialog(u: MusicUser | null): void {
    userForm.guid = u?.guid ?? ''
    userForm.username = u?.name ?? ''
    userForm.password = ''
    userForm.accessMode = u?.sharedLibraryAccess?.mode ?? 'all'
    const libs = u?.sharedLibraryAccess?.sharedLibraries ?? []
    userForm.accessGuids = libs.length ? libs.map((l) => l.guid) : [...(u?.sharedLibraryAccess?.guids ?? [])]
    if (userForm.accessMode === 'partial') void ensureAccessCandidates()
    dialog.kind = 'user'
}

/** 新建 / 编辑用户（POST /user/create | edit） */
async function submitUserForm(): Promise<void> {
    const username = userForm.username.trim()
    if (!username) {
        message.error('请输入用户名')
        return
    }
    if (!userForm.guid && userForm.password.length < 6) {
        message.error('密码长度不能少于 6 位')
        return
    }
    if (userForm.password.length > 127) {
        message.error('密码长度不能超过 127 位')
        return
    }
    if (userForm.accessMode === 'partial' && userForm.accessGuids.length === 0) {
        message.warning('「仅部分库」模式下请至少勾选一个音乐库')
        return
    }
    const access: SharedLibraryAccessRequest = {
        mode: userForm.accessMode,
        guids: userForm.accessMode === 'partial' ? userForm.accessGuids : [],
    }
    dialog.saving = true
    try {
        if (userForm.guid) {
            await userApi.edit({
                guid: userForm.guid,
                username,
                ...(userForm.password ? { password: userForm.password } : {}),
                sharedLibraryAccess: access,
            })
            message.success('用户已更新')
        } else {
            await userApi.create({ username, password: userForm.password, sharedLibraryAccess: access })
            message.success('用户已创建')
        }
        dialog.kind = ''
        await loadUsers(true)
    } catch (e) {
        message.error(e instanceof Error ? e.message : '保存用户失败')
    } finally {
        dialog.saving = false
    }
}

/** 解禁用户（POST /user/unbanned） */
async function unbanUser(u: MusicUser): Promise<void> {
    if (userBusy.value) return
    userBusy.value = true
    try {
        await userApi.unbanned({ guid: u.guid })
        message.success(`已解禁「${u.name}」`)
        await loadUsers(true)
    } catch (e) {
        message.error(e instanceof Error ? e.message : '解禁失败')
    } finally {
        userBusy.value = false
    }
}

/* ==================== 5. 播放与缓存（Tauri 命令） ==================== */
interface CacheStats {
    bytes: number
    files: number
    limit_bytes: number
}

/** 1 GiB 字节数（档位换算用） */
const GIB = 1024 ** 3

/** 缓存上限可选档位（GiB） */
const CACHE_LIMIT_OPTIONS = [1, 2, 3, 4, 5]

const cacheStat = ref<CacheStats | null>(null)
const cacheLoading = ref(false)
const cacheSaving = ref(false)
/** 当前上限（字节，取 cache_stats；不在档位内时如实显示，不吸附） */
const cacheLimitBytes = ref<number>(0)

/** 当前上限文案（按字节格式化，非整档时呈现真实值如 2.50 GiB） */
const cacheLimitLabel = computed(() => formatBytes(cacheLimitBytes.value))

/** 上限下拉项：仅 1–5 GB 五档；当前值恰好等于某档时才打勾 */
const cacheLimitItems = computed<DropdownItem[]>(() =>
    CACHE_LIMIT_OPTIONS.map((g) => ({
        key: String(g),
        label: `${g} GB`,
        icon: cacheLimitBytes.value === g * GIB ? CheckIcon : CheckIconGhost,
    })),
)

/** 加载缓存统计（Tauri cache_stats） */
async function loadCache(force = false): Promise<void> {
    if (cacheLoading.value) return
    if (loaded.cache && !force) return
    cacheLoading.value = true
    try {
        const s = await invoke<CacheStats>('cache_stats')
        cacheStat.value = s
        cacheLimitBytes.value = s.limit_bytes ?? 0
        loaded.cache = true
    } catch (e) {
        message.error(e instanceof Error ? e.message : '读取缓存信息失败')
    } finally {
        cacheLoading.value = false
    }
}

/** 选择缓存上限档位：按档位换算为字节写入（Tauri cache_set_limit，参数名仍为 limitBytes） */
async function onCacheLimitSelect(item: DropdownItem): Promise<void> {
    if (cacheSaving.value) return
    const bytes = Number(item.key) * GIB
    if (!Number.isFinite(bytes) || bytes <= 0) return
    cacheSaving.value = true
    try {
        await invoke('cache_set_limit', { limitBytes: bytes })
        message.success(`缓存上限已设为 ${item.key} GB`)
        await loadCache(true)
    } catch (e) {
        message.error(e instanceof Error ? e.message : '保存缓存上限失败')
    } finally {
        cacheSaving.value = false
    }
}

/* ==================== 6. 关于 ==================== */
const appVersion = ref('')
const probing = ref(false)

interface ProbeAttempt {
    status: number | null
    final_url: string | null
    hops: string[]
    errors: string[]
}

interface NetProbeResult {
    host: string
    port: number
    ips: string[]
    resolve_error: string | null
    strict: ProbeAttempt
    lax: ProbeAttempt
}

const probeResult = ref<NetProbeResult | null>(null)

/** DNS 结论文案（解析成功列出 IP，失败给出原因） */
const dnsText = computed(() => {
    const p = probeResult.value
    if (!p) return ''
    return p.ips.length ? p.ips.join(', ') : `解析失败（${p.resolve_error || '未知'}）`
})

/** 诊断结论格式化（与 api/http.ts 中同名逻辑保持一致） */
function fmtAttempt(a: ProbeAttempt): string {
    if (a.status != null) {
        const chain = a.hops.length ? `（重定向 ${a.hops.join(' → ')}）` : ''
        return `HTTP ${a.status} → ${a.final_url ?? ''}${chain}`
    }
    return `失败[${a.errors.slice(0, 3).join(' | ')}]`
}

/** 用系统默认浏览器打开外部链接（Tauri opener 插件 openUrl） */
async function openExternal(url: string): Promise<void> {
    try {
        await openUrl(url)
    } catch (e) {
        message.error(e instanceof Error ? e.message : '打开链接失败')
    }
}

/** 加载「关于」信息：应用版本（Tauri getVersion） */
async function loadAbout(): Promise<void> {
    if (appVersion.value) return
    try {
        appVersion.value = await getVersion()
    } catch {
        appVersion.value = ''
    }
}

/** 网络诊断：应用进程内探测 DNS / 证书 / 重定向链（Tauri net_probe） */
async function runProbe(): Promise<void> {
    if (probing.value) return
    if (!auth.serverUrl) {
        message.warning('尚未配置服务器地址')
        return
    }
    probing.value = true
    try {
        probeResult.value = await invoke<NetProbeResult>('net_probe', { url: auth.serverUrl })
    } catch (e) {
        message.error(e instanceof Error ? e.message : '网络诊断失败')
    } finally {
        probing.value = false
    }
}

/* ==================== 破坏性操作确认 ==================== */
const confirmState = reactive<{
    open: boolean
    title: string
    description: string
    confirmText: string
    loading: boolean
    action: (() => Promise<void>) | null
}>({ open: false, title: '', description: '', confirmText: '确定', loading: false, action: null })

/** 打开确认弹窗：登记标题/描述与确认后执行的动作 */
function askConfirm(title: string, description: string, confirmText: string, action: () => Promise<void>): void {
    confirmState.open = true
    confirmState.title = title
    confirmState.description = description
    confirmState.confirmText = confirmText
    confirmState.loading = false
    confirmState.action = action
}

function closeConfirm(): void {
    if (confirmState.loading) return
    confirmState.open = false
    confirmState.action = null
}

/** 确认执行：动作执行期间禁用按钮 */
async function runConfirm(): Promise<void> {
    const action = confirmState.action
    if (!action || confirmState.loading) return
    confirmState.loading = true
    try {
        await action()
        confirmState.open = false
        confirmState.action = null
    } finally {
        confirmState.loading = false
    }
}

/** 删除音乐库：二次确认后调用 delete */
function askDeleteLibrary(lib: SharedLibrary): void {
    askConfirm(
        '删除音乐库',
        `确认删除「${lib.name || lib.path}」？该库下的曲目将从音乐库中移除，此操作无法恢复。`,
        '删除',
        async () => {
            try {
                await sharedLibraryApi.delete({ guid: lib.guid })
                message.success('音乐库已删除')
                await loadLibraries(true)
            } catch (e) {
                message.error(e instanceof Error ? e.message : '删除音乐库失败')
            }
        },
    )
}

/** 删除用户：二次确认后调用 delete */
function askDeleteUser(u: MusicUser): void {
    askConfirm(
        '删除用户',
        `确认删除用户「${u.name}」？该账号将无法再登录，此操作无法恢复。`,
        '删除',
        async () => {
            try {
                await userApi.delete({ guid: u.guid })
                message.success('用户已删除')
                await loadUsers(true)
            } catch (e) {
                message.error(e instanceof Error ? e.message : '删除用户失败')
            }
        },
    )
}

/** 清空播放缓存：二次确认后调用 Tauri cache_clear */
function askClearCache(): void {
    askConfirm('清空缓存', '确认清空全部播放缓存？下次播放会重新下载，不影响音乐库文件。', '清空', async () => {
        try {
            await invoke('cache_clear')
            message.success('播放缓存已清空')
            await loadCache(true)
        } catch (e) {
            message.error(e instanceof Error ? e.message : '清空缓存失败')
        }
    })
}

/* ==================== 分组切换：按需加载 ==================== */
/** 切到某分组时按需加载其数据（已加载过则跳过） */
function ensureLoaded(key: GroupKey): void {
    switch (key) {
        case 'server':
            void loadServer()
            void loadLibraries()
            break
        case 'user':
            void loadUserSettings()
            break
        case 'library':
            void loadLibraries()
            break
        case 'users':
            void loadUsers()
            break
        case 'cache':
            void loadCache()
            break
        case 'about':
            void loadAbout()
            break
    }
}

watch(active, (key) => ensureLoaded(key))

onMounted(() => {
    // 非管理员进来时默认落在服务器设置；管理员分组由 groups 决定
    if (!groups.value.some((g) => g.key === active.value)) active.value = 'server'
    ensureLoaded(active.value)
})
</script>

<style scoped>
.settings-view {
    display: flex;
    width: 100%;
    height: 100%;
    overflow: hidden;
}

/* ==================== 左栏分组导航 ==================== */
.settings-nav {
    flex: none;
    width: 200px;
    height: 100%;
    padding: 20px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow: hidden;
}

.settings-nav__head {
    padding: 0 11px 8px;
    font-size: 12px;
    letter-spacing: 0.06em;
    color: rgba(255, 255, 255, 0.4);
}

.settings-nav__list {
    display: flex;
    flex-direction: column;
    gap: 2px;
}

.settings-nav__item {
    height: 36px;
    padding: 0 11px;
    display: flex;
    align-items: center;
    gap: 10px;
    border-radius: var(--radius);
    font-size: 13px;
    color: rgba(255, 255, 255, 0.78);
    cursor: default;
    user-select: none;
    -webkit-user-select: none;
    overflow: hidden;
    transition: background-color 0.15s, color 0.15s;
}

.settings-nav__item:hover {
    background-color: #ffffff0d;
}

.settings-nav__item.active {
    background-color: #ffffff14;
    color: #fff;
}

.settings-nav__icon {
    display: inline-flex;
    flex: none;
    width: 16px;
    height: 16px;
}

.settings-nav__icon :deep(svg) {
    width: 100%;
    height: 100%;
}

.settings-nav__label {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

/* ==================== 右侧内容区 ==================== */
.settings-main {
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
}

.settings-scroll {
    height: 100%;
}

.settings-scroll :deep(.fnm-scrollbar__wrap) {
    padding-right: 10px;
}

.settings-panel {
    padding: 20px 24px 32px 8px;
}

.section {
    display: flex;
    flex-direction: column;
    gap: 14px;
}

.section__head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
}

.section__tools {
    display: flex;
    align-items: center;
    gap: 10px;
    padding-bottom: 2px;
}

.section__title {
    margin: 0;
    font-size: 22px;
    font-weight: 600;
    color: #fff;
}

.section__desc {
    margin: 4px 0 0;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.55);
}

/* ==================== 设置项行 ==================== */
.row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    padding: 14px 16px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: var(--radius);
    background: rgba(255, 255, 255, 0.03);

    .control {
        width: 100%;
        flex: 0 0 auto;
        justify-content: flex-end;
        display: flex;
        gap: 10px;
    }
}

.row--stack {
    flex-direction: column;
    align-items: stretch;
}

.row__info {
    min-width: 0;
    flex: 1 1 auto;
}

.row__title {
    font-size: 14px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.92);
}

.row__desc {
    margin-top: 2px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.45);
}

.row__value {
    flex: none;
    max-width: 55%;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.8);
    text-align: right;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.row__value--path {
    font-family: ui-monospace, Menlo, Consolas, monospace;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.6);
}

/* ==================== 主题色色板（选中项带环形描边，环与色块间留间隙） ==================== */
.swatches {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: none;
}

.swatch {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    cursor: pointer;
    transition: transform 0.12s;
}

.swatch:hover {
    transform: scale(1.12);
}

.swatch:active {
    transform: scale(0.96);
}

/* 选中态：outline 沿色块形状绘制，offset 形成「色块 — 间隙 — 外圈」的 ring 观感 */
.swatch.is-active {
    outline: 2px solid var(--swatch, currentColor);
    outline-offset: 3px;
}

/* ==================== 关于：外部链接行（两行 + 分隔线，沿用 row 视觉） ==================== */
.links {
    display: flex;
    flex-direction: column;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: var(--radius);
    background: rgba(255, 255, 255, 0.03);
    overflow: hidden;
}

.link-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    padding: 14px 16px;
}

/* 行间分隔线 */
.link-row+.link-row {
    border-top: 1px solid rgba(255, 255, 255, 0.06);
}

.link-btn {
    flex: none;
    padding: 0 14px;
}

.link-btn__icon {
    display: inline-flex;
    width: 14px;
    height: 14px;
    color: rgba(255, 255, 255, 0.7);
}

.link-btn__icon :deep(svg) {
    width: 100%;
    height: 100%;
}

/* ==================== 表单控件 ==================== */
.input {
    width: 260px;
    height: 38px;
    padding: 0 12px;
    border: 1px solid transparent;
    border-radius: 10px;
    outline: none;
    background: rgba(255, 255, 255, 0.07);
    color: rgba(255, 255, 255, 0.92);
    font-size: 13px;
    transition: background-color 0.2s, border-color 0.2s;
}

.input::placeholder {
    color: rgba(255, 255, 255, 0.35);
}

.input:focus {
    background: rgba(255, 255, 255, 0.1);
    border-color: rgba(255, 255, 255, 0.16);
}

.select {
    height: 38px;
    min-width: 160px;
    padding: 0 12px;
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    border: 1px solid transparent;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.07);
    color: rgba(255, 255, 255, 0.92);
    font-size: 13px;
    cursor: pointer;
    transition: background-color 0.15s, border-color 0.15s;
}

.select:hover {
    background: rgba(255, 255, 255, 0.12);
}

.select--block {
    width: 100%;
}

.select__arrow {
    display: inline-flex;
    flex: none;
    width: 12px;
    height: 12px;
    color: rgba(255, 255, 255, 0.5);
}

.select__arrow :deep(svg) {
    width: 100%;
    height: 100%;
}

.field {
    display: flex;
    flex-direction: column;
    gap: 8px;
}

.field+.field {
    margin-top: 14px;
}

.field--inline {
    flex-direction: row;
    align-items: center;
    gap: 10px;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.8);
}

.field__label {
    font-size: 13px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.8);
}

.field .input {
    width: 100%;
}

/* 复选：多选库列表 */
.checks {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 18px;
}

.check {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.85);
    cursor: pointer;
}

.check input[type='checkbox'],
.field--inline input[type='checkbox'] {
    width: 15px;
    height: 15px;
    accent-color: var(--ds-accent-red);
    cursor: pointer;
}

.check__text {
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.hint {
    font-size: 12px;
    color: rgba(255, 255, 255, 0.4);
}

.actions {
    display: flex;
    gap: 10px;
    padding-top: 2px;
}

/* ==================== 列表（库 / 用户） ==================== */
.list {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 100%;

    .lib-item {
        display: flex;
        gap: 15px;
        padding: 10px;
        width: 100%;

        .cover {
            width: 44px;
            height: 44px;

            img {
                width: 100%;
                height: 100%;
                object-fit: cover;
            }
        }

        .info {
            display: flex;
            flex-direction: column;

            .title {
                font-size: 14px;
            }

            .path {
                font-size: 12px;
                color: rgba(255, 255, 255, 0.5);
                overflow: hidden;
                text-overflow: ellipsis;
                white-space: nowrap;
                user-select: auto;
                -webkit-user-select: auto;
            }
        }
    }
}

.item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 20px;
    padding: 14px 16px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: var(--radius);
    background: rgba(255, 255, 255, 0.03);

}

.item__main {
    min-width: 0;
    flex: 1 1 auto;
}

.item__name {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.92);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.item__sub {
    margin-top: 3px;
    font-family: ui-monospace, Menlo, Consolas, monospace;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.5);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.item__meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
}

.tag {
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    font-size: 11px;
    color: rgba(255, 255, 255, 0.7);
}

.tag--danger {
    background: color-mix(in srgb, var(--ds-danger) 18%, transparent);
    color: var(--ds-danger);
}

.item__ops {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
}

/* ==================== 用户管理表格（静态表，无虚拟滚动；观感对齐 trackTable） ==================== */
.utable-wrap {
    overflow-x: auto;
}

.utable {
    display: flex;
    flex-direction: column;
    min-width: 880px;
}

.utable__head,
.utable__row {
    display: grid;
    grid-template-columns: minmax(140px, 1.6fr) 80px 90px minmax(110px, 1.2fr) 150px 150px 148px;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
}

.utable__head {
    height: 40px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.45);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
}

.utable__row {
    height: 52px;
    border-radius: 10px;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.7);
    transition: background-color 0.15s;
}

.utable__row:hover {
    background: rgba(255, 255, 255, 0.06);
}

/* 单元格统一省略，避免长用户名 / 长权限文案撑破列宽 */
.utable__row>span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.utable__name {
    font-size: 14px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.92);
}

.utable__time {
    font-variant-numeric: tabular-nums;
}

.utable__ops-head {
    text-align: right;
}

.utable__ops {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
}

/* ==================== 空/加载态 ==================== */
.empty {
    padding: 28px 16px;
    border: 1px dashed rgba(255, 255, 255, 0.12);
    border-radius: var(--radius);
    text-align: center;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.5);
}

.loading {
    display: flex;
    flex-direction: column;
    gap: 10px;
}

.skeleton-row {
    height: 62px;
    border-radius: var(--radius);
}

/* ==================== 网络诊断结果 ==================== */
.probe {
    display: flex;
    flex-direction: column;
    gap: 12px;
    align-items: flex-start;
}

.probe__result {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    padding: 12px 14px;
    border-radius: 10px;
    background: rgba(0, 0, 0, 0.25);
    font-family: ui-monospace, Menlo, Consolas, monospace;
    font-size: 12px;
    line-height: 1.6;
    color: rgba(255, 255, 255, 0.7);
    word-break: break-all;
}

/* ==================== 表单弹窗 ==================== */
.smodal-layer {
    position: fixed;
    inset: 0;
    z-index: 2600;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: color-mix(in srgb, #000000b3 42%, transparent);
    -webkit-backdrop-filter: blur(10px);
    backdrop-filter: blur(10px);
}

.smodal-enter-active {
    transition: opacity 0.24s ease-out;
}

.smodal-leave-active {
    transition: opacity 0.18s ease-in;
}

.smodal-enter-from,
.smodal-leave-to {
    opacity: 0;
}

.smodal {
    position: relative;
    width: 480px;
    max-width: 100%;
    max-height: calc(100vh - 48px);
    overflow-y: auto;
    padding: 24px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 20px;
    background: #141416;
    box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
}

.smodal__close {
    position: absolute;
    top: 18px;
    right: 18px;
    width: 32px;
    height: 32px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: rgba(255, 255, 255, 0.6);
    transition: background-color 0.15s, color 0.15s;
}

.smodal__close:hover {
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.92);
}

.smodal__close :deep(svg) {
    width: 14px;
    height: 14px;
}

.smodal__title {
    margin: 0 0 16px;
    font-size: 18px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
}

.smodal__footer {
    display: flex;
    justify-content: center;
    gap: 14px;
    margin-top: 22px;
}

.sbtn {
    min-width: 160px;
    height: 44px;
    padding: 0 24px;
    border: 0;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 14px;
    font-weight: 600;
    transition: background-color 0.18s, transform 0.16s, opacity 0.18s;
}

.sbtn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
}

.sbtn:not(:disabled):active {
    transform: scale(0.98);
}

.sbtn--secondary {
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.92);
}

.sbtn--secondary:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.14);
}

.sbtn--primary {
    background: var(--ds-accent-red);
    color: #fff;
}

.sbtn--primary:hover:not(:disabled) {
    background: var(--ds-accent-red-hover);
}

/* 弹窗内下拉触发器铺满 */
.field__select {
    width: 100%;
}
</style>
