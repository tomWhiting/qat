import { travel } from './travel.mjs'
const { instance: { exports: g } } = await WebAssembly.instantiate(
  Uint8Array.from(atob('/* wasm */'), (c) => c.charCodeAt(0)),
)
const stage = document.querySelector('section'),
  slider = document.querySelector('#bend'),
  button = document.querySelector('button')
const quiet = matchMedia('(prefers-reduced-motion: reduce)')
let W, H, dpr, surface = document.querySelector('canvas')
/* painter */
// Copy the borrowed pair before making another call. Never save an animation sample.
const snapshot = (ptr) => new Float64Array(g.memory.buffer, ptr, 2).slice()
let edit = snapshot(g.ribbon_initial())
const initial = edit[0]
const op = {
  set: 0,
  up: 1,
  down: 2,
  fineUp: 3,
  fineDown: 4,
  min: 5,
  max: 6,
  straighten: 7,
  restore: 8,
}
const decoder = new TextDecoder()
function text(field) {
  const start = g.ribbon_text(edit[0], field)
  const bytes = new Uint8Array(g.memory.buffer)
  return decoder.decode(bytes.subarray(start, bytes.indexOf(0, start)))
}
slider.ariaLabel = text(0)
slider.setAttribute('aria-description', text(2))
let primary
function describe() {
  primary = g.ribbon_primary(edit[0])
  button.textContent = text(1)
  button.setAttribute('aria-description', text(3))
}
describe()
const motion = travel([(initial + 1) / 2])
let frame, drag, paint = paper(surface)
const current = () => motion.values[0] * 2 - 1
function draw() {
  const { width, height } = stage.getBoundingClientRect()
  W = width
  H = height
  dpr = Math.min(2, devicePixelRatio)
  const ptr = g.ribbon_draw(W, H, current())
  if (!ptr) {
    stage.dataset.error = 'size'
    return
  }
  delete stage.dataset.error
  used = g.ribbon_count()
  strokes.set(new Float32Array(g.memory.buffer, ptr, 8 * used))
  const w = Math.round(W * dpr), h = Math.round(H * dpr)
  if (surface.width !== w || surface.height !== h) {
    surface.width = w
    surface.height = h
  }
  paint()
  const end = (used - 1) * 8
  slider.style.transform = 'translate(' + strokes[end] + 'px,' + strokes[end + 1] + 'px)'
  stage.dataset.vertical = String(W < H)
  slider.setAttribute('aria-orientation', W < H ? 'horizontal' : 'vertical')
  slider.ariaValueNow = String(Math.round(current() * 100))
}
function tick(time) {
  frame = 0
  motion.advance(time, quiet.matches)
  draw()
  if (motion.moving) frame = requestAnimationFrame(tick)
}
function apply(action, input = 0, ms = 360) {
  const next = g.ribbon_action(edit[0], edit[1], action, input)
  if (next) {
    edit = snapshot(next)
    describe()
  }
  if (next || action === op.set) change(edit[0], ms)
}
function change(target, ms = 360) {
  motion.to([(target + 1) / 2], performance.now(), quiet.matches ? 0 : ms)
  if (!frame) frame = requestAnimationFrame(tick)
}
function cancel() {
  if (!drag) return
  const { id } = drag
  drag = null
  if (stage.hasPointerCapture(id)) stage.releasePointerCapture(id)
  change(edit[0])
}
stage.onpointerdown = (e) => {
  if (drag || !e.isPrimary || e.button !== 0) return
  slider.focus({ preventScroll: true })
  stage.setPointerCapture(e.pointerId)
  drag = { id: e.pointerId, x: e.clientX, y: e.clientY, start: current() }
  change(drag.start, 0)
}
const position = (e) => g.ribbon_drag(W, H, drag.start, e.clientX - drag.x, e.clientY - drag.y)
stage.onpointermove = (e) => {
  if (e.pointerId !== drag?.id) return
  change(position(e), 0)
}
stage.onpointerup = (e) => {
  if (e.pointerId !== drag?.id) return
  const value = position(e)
  const moved = value !== drag.start
  drag = null
  if (moved) apply(op.set, value, 0)
  else change(edit[0])
}
stage.onlostpointercapture = stage.onpointercancel = (e) => {
  if (e.pointerId === drag?.id) cancel()
}
globalThis.onblur = cancel
globalThis.addEventListener('lorien:leave', cancel)
slider.onkeydown = (e) => {
  if (e.key === 'Escape') return cancel()
  if (drag) return
  if (e.ctrlKey || e.altKey || e.metaKey) return
  const up = e.shiftKey ? op.fineUp : op.up
  const down = e.shiftKey ? op.fineDown : op.down
  const action = {
    ArrowUp: up,
    ArrowRight: up,
    ArrowDown: down,
    ArrowLeft: down,
    Home: op.min,
    End: op.max,
    '0': op.straighten,
    r: op.restore,
    R: op.restore,
  }[e.key]
  if (action === undefined) return
  e.preventDefault()
  apply(action)
}
slider.onblur = cancel
button.onkeydown = (e) => {
  if (e.repeat && (e.key === 'Enter' || e.key === ' ')) e.preventDefault()
}
button.onclick = () => {
  if (!drag) apply(primary, 0, 680)
}
function install(canvas, painter, kind) {
  if (surface !== canvas) {
    canvas.setAttribute('aria-hidden', 'true')
    surface.replaceWith(canvas)
    surface = canvas
  }
  paint = painter
  stage.dataset.renderer = kind
  draw()
}
install(surface, paint, 'canvas')
new ResizeObserver(() => {
  cancel()
  draw()
}).observe(stage)
accelerate(install).catch(() => {/* Canvas is already live. */})
