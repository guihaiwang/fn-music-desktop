<script setup lang="ts">
/**
 * 首页入口卡片 WebGL 背景 —— 拔取自原版飞牛音乐 web chunk
 * （d371538581ad9966b984819f9af416a8-DEcpgl61.js，即 paper.design 开源 Paper Shaders
 *   的 MeshGradient 效果 + ShaderMount 运行时；原版为 React 实现，此处改写为 Vue 3）：
 * - WebGL2 全屏两个三角形，shader 原文在 vendor/meshGradientShader.ts
 * - ResizeObserver 按设备像素定分辨率，maxPixelCount 限制总像素（原版 96e3）
 * - speed 驱动 u_time，30fps 限帧 + IntersectionObserver 离屏暂停 + 页面隐藏暂停
 *   （合并原版 Mount.render 与 V 组件的帧率驱动，行为等效）
 */
import { onBeforeUnmount, onMounted, ref } from "vue"
import { MESH_GRADIENT_VERT, MESH_GRADIENT_FRAG } from "../vendor/meshGradientShader"

const props = withDefaults(
  defineProps<{
    /** 渐变颜色（hex，原版每卡 4 色，shader 最多支持 10 色） */
    colors: string[]
    /** 动画速度（原版 likes 1.8 / recent 1.3 / recentlyAdded 1.1） */
    speed?: number
    /** 图形缩放（原版 likes .9 / recent 1.5 / recentlyAdded 1.4） */
    scale?: number
    /** 扭曲强度（原版 .6/.5/.5） */
    distortion?: number
    /** 旋涡强度（原版 .2/.08/.06） */
    swirl?: number
    /** 渲染像素上限（原版 96e3） */
    maxPixelCount?: number
  }>(),
  { speed: 1, scale: 1, distortion: 0.5, swirl: 0.1, maxPixelCount: 96000 },
)

const containerRef = ref<HTMLElement | null>(null)

/* 原版 S()：hex -> [r,g,b,a]（0-1）；项目只用 #rgb/#rrggbb */
function parseColor(hex: string): [number, number, number, number] {
  let h = hex.replace(/^#/, "")
  if (h.length === 3) h = h.split("").map((c) => c + c).join("")
  if (h.length === 6) h += "ff"
  return [
    Number.parseInt(h.slice(0, 2), 16) / 255,
    Number.parseInt(h.slice(2, 4), 16) / 255,
    Number.parseInt(h.slice(4, 6), 16) / 255,
    Number.parseInt(h.slice(6, 8), 16) / 255,
  ]
}

/* 原版 u()：编译单枚 shader，失败返回 null */
function compileShader(gl: WebGL2RenderingContext, type: number, source: string): WebGLShader | null {
  const shader = gl.createShader(type)
  if (!shader) return null
  gl.shaderSource(shader, source)
  gl.compileShader(shader)
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    console.error("MeshGradient shader compile error:", gl.getShaderInfoLog(shader))
    gl.deleteShader(shader)
    return null
  }
  return shader
}

/* 原版 d()：低精度设备自动降级 highp 后链接程序 */
function linkProgram(gl: WebGL2RenderingContext): WebGLProgram | null {
  let fragSource = MESH_GRADIENT_FRAG
  const fmt = gl.getShaderPrecisionFormat(gl.FRAGMENT_SHADER, gl.MEDIUM_FLOAT)
  if (fmt && fmt.precision < 23) {
    fragSource = fragSource.replace(/precision\s+(lowp|mediump)\s+float/g, "precision highp float")
  }
  const vert = compileShader(gl, gl.VERTEX_SHADER, MESH_GRADIENT_VERT)
  const frag = compileShader(gl, gl.FRAGMENT_SHADER, fragSource)
  if (!vert || !frag) return null
  const program = gl.createProgram()
  if (!program) return null
  gl.attachShader(program, vert)
  gl.attachShader(program, frag)
  gl.linkProgram(program)
  gl.detachShader(program, vert)
  gl.deleteShader(vert)
  gl.detachShader(program, frag)
  gl.deleteShader(frag)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    console.error("MeshGradient program link error:", gl.getProgramInfoLog(program))
    gl.deleteProgram(program)
    return null
  }
  return program
}

const FPS = 30 /* 原版 U=30：帧率上限 */

let cleanup: (() => void) | null = null

onMounted(() => {
  const container = containerRef.value
  if (!container) return

  const canvas = document.createElement("canvas")
  canvas.className = "mesh-gradient__canvas"
  container.prepend(canvas)
  const gl = canvas.getContext("webgl2")
  const program = gl ? linkProgram(gl) : null
  if (!gl || !program) {
    console.warn("MeshGradient: WebGL2 unavailable, fallback to transparent")
    canvas.remove()
    return
  }

  /* 原版 setupPositionAttribute：全屏两个三角形 */
  const attrib = gl.getAttribLocation(program, "a_position")
  const buffer = gl.createBuffer()
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer)
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, -1, 1, 1, -1, 1, 1]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(attrib)
  gl.vertexAttribPointer(attrib, 2, gl.FLOAT, false, 0, 0)

  const loc = (name: string) => gl.getUniformLocation(program, name)
  const uniforms = {
    u_time: loc("u_time"),
    u_resolution: loc("u_resolution"),
    u_pixelRatio: loc("u_pixelRatio"),
    u_colors: loc("u_colors"),
    u_colorsCount: loc("u_colorsCount"),
    u_distortion: loc("u_distortion"),
    u_swirl: loc("u_swirl"),
    u_grainMixer: loc("u_grainMixer"),
    u_grainOverlay: loc("u_grainOverlay"),
    u_fit: loc("u_fit"),
    u_rotation: loc("u_rotation"),
    u_scale: loc("u_scale"),
    u_offsetX: loc("u_offsetX"),
    u_offsetY: loc("u_offsetY"),
    u_originX: loc("u_originX"),
    u_originY: loc("u_originY"),
    u_worldWidth: loc("u_worldWidth"),
    u_worldHeight: loc("u_worldHeight"),
  }

  /* 原版 L 组件默认值（卡片场景）：fit=none、无旋转/偏移、中心原点、世界尺寸 0 */
  gl.useProgram(program)
  const colorData = new Float32Array(40) /* vec4[10]，未用位默认 0 */
  props.colors.slice(0, 10).forEach((hex, i) => colorData.set(parseColor(hex), i * 4))
  if (uniforms.u_colors) gl.uniform4fv(uniforms.u_colors, colorData)
  if (uniforms.u_colorsCount) gl.uniform1f(uniforms.u_colorsCount, Math.min(props.colors.length, 10))
  if (uniforms.u_distortion) gl.uniform1f(uniforms.u_distortion, props.distortion)
  if (uniforms.u_swirl) gl.uniform1f(uniforms.u_swirl, props.swirl)
  if (uniforms.u_grainMixer) gl.uniform1f(uniforms.u_grainMixer, 0)
  if (uniforms.u_grainOverlay) gl.uniform1f(uniforms.u_grainOverlay, 0)
  if (uniforms.u_fit) gl.uniform1f(uniforms.u_fit, 0)
  if (uniforms.u_rotation) gl.uniform1f(uniforms.u_rotation, 0)
  if (uniforms.u_scale) gl.uniform1f(uniforms.u_scale, props.scale)
  if (uniforms.u_offsetX) gl.uniform1f(uniforms.u_offsetX, 0)
  if (uniforms.u_offsetY) gl.uniform1f(uniforms.u_offsetY, 0)
  if (uniforms.u_originX) gl.uniform1f(uniforms.u_originX, 0.5)
  if (uniforms.u_originY) gl.uniform1f(uniforms.u_originY, 0.5)
  if (uniforms.u_worldWidth) gl.uniform1f(uniforms.u_worldWidth, 0)
  if (uniforms.u_worldHeight) gl.uniform1f(uniforms.u_worldHeight, 0)

  /* 原版 handleResize：设备像素优先，maxPixelCount 限制总像素 */
  let parentWidth = 0
  let parentHeight = 0
  let deviceWidth = 0
  let deviceHeight = 0
  let devicePixelsSupported = false
  const handleResize = (entry?: ResizeObserverEntry) => {
    if (entry?.borderBoxSize[0]) {
      const dpr = entry.devicePixelContentBoxSize?.[0]
      if (dpr !== undefined) {
        devicePixelsSupported = true
        deviceWidth = dpr.inlineSize
        deviceHeight = dpr.blockSize
      }
      parentWidth = entry.borderBoxSize[0].inlineSize
      parentHeight = entry.borderBoxSize[0].blockSize
    }
    const windowDpr = Math.max(1, window.devicePixelRatio)
    const vpScale = window.visualViewport?.scale ?? 1
    let pixelWidth: number
    let pixelHeight: number
    if (devicePixelsSupported) {
      pixelWidth = deviceWidth * vpScale
      pixelHeight = deviceHeight * vpScale
    } else {
      pixelWidth = Math.round(parentWidth) * windowDpr * vpScale
      pixelHeight = Math.round(parentHeight) * windowDpr * vpScale
    }
    const shrink = Math.min(1, Math.sqrt(props.maxPixelCount) / Math.sqrt(pixelWidth * pixelHeight))
    const canvasWidth = Math.max(1, Math.round(pixelWidth * shrink))
    const canvasHeight = Math.max(1, Math.round(pixelHeight * shrink))
    if (canvas.width !== canvasWidth || canvas.height !== canvasHeight) {
      canvas.width = canvasWidth
      canvas.height = canvasHeight
      gl.viewport(0, 0, canvas.width, canvas.height)
      render(performance.now())
    }
  }

  const resizeObserver = new ResizeObserver((entries) => handleResize(entries[0]))
  resizeObserver.observe(container)

  /* 原版 render：speed 累进 currentFrame，u_time = currentFrame * 0.001 */
  let currentFrame = 0
  let lastRenderTime = 0
  let lastDrawTime = 0
  let rafId: number | null = null
  let visible = true

  const render = (now: number) => {
    const dt = now - lastRenderTime
    lastRenderTime = now
    currentFrame += dt * props.speed
    gl.clear(gl.COLOR_BUFFER_BIT)
    gl.useProgram(program)
    if (uniforms.u_time) gl.uniform1f(uniforms.u_time, currentFrame * 0.001)
    if (uniforms.u_resolution) gl.uniform2f(uniforms.u_resolution, canvas.width, canvas.height)
    if (uniforms.u_pixelRatio) gl.uniform1f(uniforms.u_pixelRatio, canvas.width / Math.max(1, parentWidth))
    gl.drawArrays(gl.TRIANGLES, 0, 6)
    lastDrawTime = now
  }

  /* 原版 V 组件：raf 驱动 + 30fps 限帧；隐藏/离屏时停帧 */
  const loop = (now: number) => {
    rafId = window.requestAnimationFrame(loop)
    if (now - lastDrawTime < 1000 / FPS - 1) return
    render(now)
  }
  const updateRunning = () => {
    const shouldRun = visible && !document.hidden
    if (shouldRun && rafId === null) {
      lastRenderTime = performance.now()
      rafId = window.requestAnimationFrame(loop)
    } else if (!shouldRun && rafId !== null) {
      window.cancelAnimationFrame(rafId)
      rafId = null
    }
  }
  const intersectionObserver = new IntersectionObserver(([entry]) => {
    visible = entry?.isIntersecting ?? false
    updateRunning()
  })
  intersectionObserver.observe(container)
  const onVisibilityChange = () => updateRunning()
  document.addEventListener("visibilitychange", onVisibilityChange)

  handleResize()
  updateRunning()

  cleanup = () => {
    if (rafId !== null) window.cancelAnimationFrame(rafId)
    rafId = null
    resizeObserver.disconnect()
    intersectionObserver.disconnect()
    document.removeEventListener("visibilitychange", onVisibilityChange)
    gl.deleteProgram(program)
    gl.deleteBuffer(buffer)
    canvas.remove()
  }
})

onBeforeUnmount(() => {
  cleanup?.()
  cleanup = null
})
</script>

<template>
  <div ref="containerRef" class="mesh-gradient" aria-hidden="true"></div>
</template>

<style scoped>
.mesh-gradient {
  /* 对齐原版 ShaderMount：absolute inset-0 铺满调用方容器（不参与 flex 布局，
     否则会与中央 glyph 一起被 flex 收缩） */
  position: absolute;
  inset: 0;
  overflow: hidden;
}

/* canvas 由 JS 动态创建（无 scope 属性），须用顶层 :deep 命中 */
.mesh-gradient :deep(canvas) {
  contain: strict;
  display: block;
  position: absolute;
  inset: 0;
  z-index: 0;
  width: 100%;
  height: 100%;
  border-radius: inherit;
}
</style>
