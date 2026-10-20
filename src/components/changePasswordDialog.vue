<script setup lang="ts">
/**
 * 修改密码弹窗（对齐原版 web「settings → 账户 → 修改密码」Modal 与原版截图布局）。
 *
 * - 新密码 + 确认密码两个密码框，右侧眼睛按钮切换明文/密文
 * - 校验对齐原版：必填、长度 6~127（原版 qe.user.password.maxLength/minLength）、两次输入一致
 * - 提交与原版一致：password = sha256(明文) hex 后调 userApi.passwdChange（原版 tA=e=>sha256(e)）
 */
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { userApi } from "../api/music"
import { sha256Hex } from "../api/auth"
import { message } from "./message/message"
import Close from "../assets/iconfont/close.svg?raw"

const props = defineProps<{ open: boolean }>()

const emit = defineEmits<{
    close: []
}>()

const PASSWORD_MIN_LENGTH = 6
const PASSWORD_MAX_LENGTH = 127

const passwordInput = ref<HTMLInputElement | null>(null)
const password = ref("")
const confirmPassword = ref("")
const passwordError = ref("")
const confirmError = ref("")
const submitting = ref(false)
/** 眼睛切换：true=密文（与原版初始隐藏一致） */
const passwordVisible = ref(false)
const confirmVisible = ref(false)

const EyeIcon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>`
const EyeOffIcon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24"/><line x1="1" y1="1" x2="23" y2="23"/></svg>`

function validatePassword(value: string): string {
    if (!value) return "请输入密码"
    if (value.length < PASSWORD_MIN_LENGTH) return `密码长度不能少于 ${PASSWORD_MIN_LENGTH} 位`
    if (value.length > PASSWORD_MAX_LENGTH) return `密码长度不能超过 ${PASSWORD_MAX_LENGTH} 位`
    return ""
}

function validateConfirm(value: string, pwd: string): string {
    if (!value) return "请再次输入密码"
    if (value !== pwd) return "两次输入的密码不一致"
    return ""
}

async function submit() {
    if (submitting.value) return
    const pwdError = validatePassword(password.value)
    passwordError.value = pwdError
    if (pwdError) return
    const confError = validateConfirm(confirmPassword.value, password.value)
    confirmError.value = confError
    if (confError) return
    submitting.value = true
    try {
        // 与原版一致：sha256 hex 后提交（原版 passwdChange({password: sha256(明文)})）
        const hashed = await sha256Hex(password.value)
        await userApi.passwdChange({ password: hashed })
        message.success("修改密码成功")
        emit("close")
    } catch (e) {
        message.error(e instanceof Error ? e.message : "修改密码失败，请重试")
    } finally {
        submitting.value = false
    }
}

/* 打开时清空表单并聚焦第一个输入框 */
watch(
    () => props.open,
    (open) => {
        if (!open) return
        password.value = ""
        confirmPassword.value = ""
        passwordError.value = ""
        confirmError.value = ""
        passwordVisible.value = false
        confirmVisible.value = false
        void nextTick(() => passwordInput.value?.focus())
    },
    { immediate: true },
)

function onKeydown(e: KeyboardEvent) {
    if (props.open && e.key === "Escape") emit("close")
}

onMounted(() => {
    window.addEventListener("keydown", onKeydown)
})

onBeforeUnmount(() => {
    window.removeEventListener("keydown", onKeydown)
})
</script>

<template>
    <Teleport to="body">
        <Transition name="passwd-modal" appear>
            <div v-if="open" class="passwd-layer" @click.self="emit('close')">
                <div class="passwd-dialog" role="dialog" aria-label="修改密码">
                    <button type="button" class="passwd-dialog__close" aria-label="关闭" @click="emit('close')">
                        <span v-html="Close"></span>
                    </button>

                    <h2 class="passwd-dialog__title">修改密码</h2>

                    <label class="passwd-dialog__label" for="change-password-new">新密码</label>
                    <div class="passwd-dialog__field">
                        <input id="change-password-new" ref="passwordInput" v-model="password"
                            class="passwd-dialog__input" :type="passwordVisible ? 'text' : 'password'"
                            placeholder="请输入密码" :maxlength="PASSWORD_MAX_LENGTH" autocomplete="new-password"
                            :class="{ 'is-invalid': !!passwordError }" @input="passwordError = ''"
                            @keydown.enter="submit" />
                        <button type="button" class="passwd-dialog__eye" :aria-label="passwordVisible ? '隐藏密码' : '显示密码'"
                            @click="passwordVisible = !passwordVisible">
                            <span v-html="passwordVisible ? EyeIcon : EyeOffIcon"></span>
                        </button>
                    </div>
                    <div class="passwd-dialog__error" :class="{ visible: !!passwordError }">
                        {{ passwordError || "　" }}
                    </div>

                    <label class="passwd-dialog__label" for="change-password-confirm">确认密码</label>
                    <div class="passwd-dialog__field">
                        <input id="change-password-confirm" v-model="confirmPassword" class="passwd-dialog__input"
                            :type="confirmVisible ? 'text' : 'password'" placeholder="请再次输入密码"
                            :maxlength="PASSWORD_MAX_LENGTH" autocomplete="new-password"
                            :class="{ 'is-invalid': !!confirmError }" @input="confirmError = ''"
                            @keydown.enter="submit" />
                        <button type="button" class="passwd-dialog__eye" :aria-label="confirmVisible ? '隐藏密码' : '显示密码'"
                            @click="confirmVisible = !confirmVisible">
                            <span v-html="confirmVisible ? EyeIcon : EyeOffIcon"></span>
                        </button>
                    </div>
                    <div class="passwd-dialog__error" :class="{ visible: !!confirmError }">
                        {{ confirmError || "　" }}
                    </div>

                    <div class="passwd-dialog__footer">
                        <button type="button" class="btn btn--secondary" :disabled="submitting" @click="emit('close')">
                            取消
                        </button>
                        <button type="button" class="btn btn--primary" :disabled="submitting" @click="submit">
                            确定
                        </button>
                    </div>
                </div>
            </div>
        </Transition>
    </Teleport>
</template>

<style scoped>
/* ==================== 弹层与出入场动画（与新建歌单弹窗同款） ==================== */
.passwd-layer {
    position: fixed;
    inset: 0;
    z-index: 2500;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: color-mix(in srgb, #000000b3 42%, transparent);
    -webkit-backdrop-filter: blur(10px);
    backdrop-filter: blur(10px);
}

.passwd-modal-enter-active {
    transition: opacity 0.28s ease-out;
}

.passwd-modal-leave-active {
    transition: opacity 0.22s ease-in;
}

.passwd-modal-enter-from,
.passwd-modal-leave-to {
    opacity: 0;
}

.passwd-modal-enter-active .passwd-dialog {
    transition: transform 0.38s cubic-bezier(0.34, 1.56, 0.64, 1), opacity 0.28s ease-out;
}

.passwd-modal-leave-active .passwd-dialog {
    transition: transform 0.2s ease-in, opacity 0.2s ease-in;
}

.passwd-modal-enter-from .passwd-dialog {
    transform: scale(0.88) translateY(28px);
    opacity: 0;
}

.passwd-modal-leave-to .passwd-dialog {
    transform: scale(0.94) translateY(12px);
    opacity: 0;
}

/* ==================== 面板 ==================== */
.passwd-dialog {
    position: relative;
    width: 440px;
    max-width: 100%;
    padding: 26px 32px 20px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 20px;
    background: #141416;
    box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
}

/* 关闭按钮：红色圆圈 + 红 X（对齐原版截图） */
.passwd-dialog__close {
    position: absolute;
    top: 16px;
    right: 16px;
    /* width: 36px;
    height: 36px; */
    padding: 10px;
    border: 1px solid var(--ds-accent-red);
    border-radius: 50%;
    background: transparent;
    color: var(--ds-accent-red);
    font-size: 18px;
    transition: background-color 0.18s, transform 0.16s;
}

.passwd-dialog__close:hover {
    background: color-mix(in srgb, var(--ds-accent-red) 14%, transparent);
}

.passwd-dialog__close:active {
    transform: scale(0.94);
}

.passwd-dialog__title {
    margin: 0 0 24px;
    font-size: 20px;
    font-weight: 700;
    color: rgba(255, 255, 255, 0.92);
}

/* ==================== 密码输入 ==================== */
.passwd-dialog__label {
    display: block;
    margin-bottom: 8px;
    font-size: 14px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
}

.passwd-dialog__field {
    position: relative;
}

.passwd-dialog__input {
    width: 100%;
    height: 44px;
    padding: 0 44px 0 14px;
    border: 1px solid transparent;
    border-radius: 10px;
    outline: none;
    background: rgba(255, 255, 255, 0.07);
    color: rgba(255, 255, 255, 0.92);
    font-size: 14px;
    transition: background-color 0.2s, border-color 0.2s;
}

.passwd-dialog__input::placeholder {
    color: rgba(255, 255, 255, 0.35);
}

.passwd-dialog__input:focus {
    background: rgba(255, 255, 255, 0.1);
    border-color: rgba(255, 255, 255, 0.16);
}

.passwd-dialog__input.is-invalid {
    border-color: var(--ds-danger);
}

/* 眼睛切换按钮：贴输入框右侧 */
.passwd-dialog__eye {
    position: absolute;
    top: 50%;
    right: 8px;
    transform: translateY(-50%);
    width: 32px;
    height: 32px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: rgba(255, 255, 255, 0.5);
    transition: color 0.18s, background-color 0.18s;
}

.passwd-dialog__eye:hover {
    color: rgba(255, 255, 255, 0.85);
    background: rgba(255, 255, 255, 0.06);
}

/* 错误提示：占位一行，避免出现/消失时跳动 */
.passwd-dialog__error {
    height: 18px;
    margin-top: 6px;
    font-size: 12px;
    color: var(--ds-danger);
    opacity: 0;
    transition: opacity 0.15s;
}

.passwd-dialog__error.visible {
    opacity: 1;
}

/* ==================== 底部按钮（居中双胶囊，对齐截图） ==================== */
.passwd-dialog__footer {
    display: flex;
    justify-content: center;
    gap: 14px;
    margin-top: 16px;
}

.btn {
    min-width: 150px;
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

.btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
}

.btn--secondary {
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.92);
}

.btn--secondary:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.14);
}

/* 品牌红（对齐原版确定按钮） */
.btn--primary {
    background: var(--ds-accent-red);
    color: #fff;
}

.btn--primary:hover:not(:disabled) {
    background: var(--ds-accent-red-hover);
}

.btn:not(:disabled):active {
    transform: scale(0.98);
}
</style>
