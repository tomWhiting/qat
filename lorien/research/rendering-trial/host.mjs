import { layers } from './gpu.mjs'
const { instance: { exports: g } } = await WebAssembly.instantiate(
  Uint8Array.from(atob('/* wasm */'), (c) => c.charCodeAt(0)),
)
let W, H, dpr, surface = document.querySelector('canvas')
/* painter */
const gpu = layers(), notice = document.querySelector('output')
const decode = new TextDecoder()
function text(at) {
  const bytes = new Uint8Array(g.memory.buffer)
  return decode.decode(bytes.subarray(at, bytes.indexOf(0, at)))
}
const extra = Number('/* labels */')
let grab, dx = 0, dy = 0
let state = -4, phase = 0, request = 0, last, paint
const quiet = matchMedia('(prefers-reduced-motion: reduce)')
const goal = (n = state) => extra ? g.trial_goal(n) : Number(n > 0)
function present(time) {
  request = 0
  const width = innerWidth, height = innerHeight
  const step = quiet.matches ? 1 : Math.max(0, time - (last ?? time)) / 1000
  const t = grab ? phase : g.trial_step(state, phase, step)
  const ptr = extra
    ? g.trial_view(width, height, t, state, dx, dy)
    : g.trial_draw(width, height, t, state, 512)
  if (!ptr) {
    notice.textContent = width < 280 || height < 280 || width > 4096 || height > 4096
      ? 'Resize to 280–4096 pixels per side.'
      : 'Frame refused. Resize or select another block to retry.'
    return
  }
  notice.textContent = ''
  W = width
  H = height
  phase = t
  last = time
  dpr = Math.min(2, devicePixelRatio)
  if (surface.width !== Math.round(W * dpr)) surface.width = Math.round(W * dpr)
  if (surface.height !== Math.round(H * dpr)) surface.height = Math.round(H * dpr)
  const [n, m] = new Uint32Array(g.memory.buffer, ptr, 2)
  const [x, y, size] = new Float32Array(g.memory.buffer, ptr + 8, 3)
  const label = text(ptr + 76)
  const points = new Float32Array(g.memory.buffer, ptr + 140, 2 * m)
  used = n
  strokes.set(new Float32Array(g.memory.buffer, ptr + 2228, 8 * n))
  gpu.begin(W, H, 0)
  gpu.region(W / 2, H / 2, points, 0x13202e)
  gpu.text(label, x, y, size, surface.matches(':focus-visible') ? 0xffcd70 : 0xe1edfb)
  for (let i = 0; i < extra; i++) {
    const addr = ptr + 18612 + i * 56
    const [cx, cy, font, red, green, blue] = new Float32Array(g.memory.buffer, addr, 6)
    if (font > 0) {
      gpu.text(
        text(addr + 24),
        cx,
        cy,
        font,
        Math.round(red * 255) << 16 | Math.round(green * 255) << 8 | Math.round(blue * 255),
      )
    }
  }
  paint()
  surface.ariaValueText = extra ? text(g.trial_description()) : label
  surface.ariaValueNow = String(Math.abs(state))
  surface.dataset.phase = String(phase)
  surface.dataset.state = String(state)
  if (!grab && phase !== goal()) schedule()
}
function schedule() {
  if (!surface.inert && !request) request = requestAnimationFrame(present)
}
function act(op) {
  const next = g.trial_action(state, op)
  if (next === state) return
  if (goal(next) !== goal()) last = performance.now()
  state = next
  schedule()
}
gpu.unavailable = () => {
  cancelAnimationFrame(request)
  surface.inert = true
  notice.textContent = 'WebGPU unavailable. Reload with a working adapter.'
}
function install(canvas, painter) {
  surface.replaceWith(canvas)
  surface = canvas
  paint = painter
  canvas.tabIndex = 0
  canvas.role = 'slider'
  canvas.ariaLabel = extra ? 'Harbour to Museum' : 'Playback'
  canvas.ariaDescription = text(g.trial_help())
  canvas.ariaValueMin = '1'
  canvas.ariaValueMax = '7'
  canvas.onfocus = canvas.onblur = () => schedule()
  canvas.onkeydown = (e) => {
    if (grab) {
      if (e.key === 'Escape') {
        e.preventDefault()
        cancelGrab()
      }
      return
    }
    if (extra && e.key === 'Home') {
      e.preventDefault()
      dx = dy = 0
      schedule()
      return
    }
    const op = {
      ArrowLeft: -4,
      ArrowDown: -4,
      ArrowUp: -3,
      ArrowRight: -3,
      Escape: -2,
      Enter: -1,
      ' ': -1,
    }[e.key]
    if (!op || e.altKey || e.ctrlKey || e.metaKey) return
    e.preventDefault()
    if (op !== -1 || !e.repeat) act(op)
  }
  canvas.onclick = (e) => {
    if (extra && e.detail) return // Lines commits a press on pointerup.
    const r = canvas.getBoundingClientRect()
    act(
      e.detail === 0
        ? -1
        : g.trial_pick((e.clientX - r.left) * W / r.width, (e.clientY - r.top) * H / r.height),
    )
  }
  function finishGrab() {
    const id = grab.id
    grab = null
    canvas.style.cursor = 'grab'
    if (canvas.hasPointerCapture(id)) canvas.releasePointerCapture(id)
    last = performance.now()
    schedule()
  }
  function cancelGrab() {
    if (!grab) return
    dx = grab.dx
    dy = grab.dy
    finishGrab()
  }
  if (extra) {
    canvas.style.touchAction = 'none'
    canvas.style.cursor = 'grab'
    canvas.onpointerdown = (e) => {
      if (grab || !e.isPrimary || e.button !== 0) return
      canvas.focus({ preventScroll: true })
      canvas.setPointerCapture(e.pointerId)
      grab = {
        id: e.pointerId,
        x: e.clientX,
        y: e.clientY,
        dx,
        dy,
        op: g.trial_pick(e.clientX, e.clientY),
      }
      canvas.style.cursor = 'grabbing'
    }
    canvas.onpointermove = (e) => {
      if (e.pointerId !== grab?.id) return
      const x = e.clientX - grab.x, y = e.clientY - grab.y
      if (!grab.moved && Math.hypot(x, y) < 3) return
      grab.moved = true
      dx = grab.dx + x
      dy = grab.dy + y
      schedule()
    }
    canvas.onpointerup = (e) => {
      if (e.pointerId !== grab?.id) return
      canvas.onpointermove(e)
      const { op, moved } = grab
      finishGrab()
      if (!moved && op) act(op)
    }
    canvas.onpointercancel = canvas.onlostpointercapture = (e) => {
      if (e.pointerId === grab?.id) cancelGrab()
    }
    addEventListener('blur', cancelGrab)
    addEventListener('lorien:leave', cancelGrab)
    canvas.onwheel = (e) => {
      if (e.ctrlKey || !e.deltaY || grab) return
      e.preventDefault()
      if (e.deltaY > 0 && state > 0) act(-2)
      else if (e.deltaY < 0 && state < 0) {
        const next = g.trial_pick(e.clientX, e.clientY)
        if (next) act(next)
      }
    }
  }
  onresize = () => schedule()
  schedule()
}
accelerate(install, gpu).catch((e) => {
  console.error(e)
  gpu.unavailable()
})
