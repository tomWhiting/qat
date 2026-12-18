// The host owns three scalar choices. Rust supplies every drawn and picked position.
import { travel } from './travel.mjs'
const { instance: { exports: g } } = await WebAssembly.instantiate(
  Uint8Array.from(atob('/* wasm */'), (c) => c.charCodeAt(0)),
)
const canvas = document.querySelector('canvas'), ctx = canvas.getContext('2d')
const controls = [...document.querySelectorAll('[role=slider]')]
const label = document.querySelector('span')
const original = [.62, .58, .54]
const quiet = matchMedia('(prefers-reduced-motion: reduce)')
const motion = travel(original)
const values = motion.values
let target = original, drag, frame, active
const n = g.weave_count(), rows = g.weave_rows()
const clamp = (i, x) =>
  Math.max(+controls[i].ariaValueMin / 100, Math.min(+controls[i].ariaValueMax / 100, x))

function describe() {
  label.textContent = active === undefined
    ? 'Drag a point'
    : ['Bend', 'Branch', 'Fork'][active] + ' · ' + Math.round(values[active] * 100) + '%'
}
function paint() {
  const { width: w, height: h } = canvas.getBoundingClientRect()
  const ptr = g.weave_draw(w, h, ...values)
  if (!ptr) {
    label.textContent = 'Unable to draw at this size'
    return
  }
  const ink = new Float64Array(g.memory.buffer, ptr, 2 * n * rows)
  const scale = Math.min(2, devicePixelRatio)
  const x = Math.round(w * scale), y = Math.round(h * scale)
  if (canvas.width !== x || canvas.height !== y) {
    canvas.width = x
    canvas.height = y
  }
  ctx.setTransform(x / w, 0, 0, y / h, 0, 0)
  ctx.clearRect(0, 0, w, h)
  const css = getComputedStyle(canvas)
  const colours = ['--blue', '--gold', '--rose', '--sea'].map((name) => css.getPropertyValue(name))
  ctx.lineJoin = 'round'
  for (let r = rows - 1; r >= 0; r--) {
    const start = r * n * 2
    ctx.beginPath()
    for (let i = start; i < start + n * 2; i += 2) ctx.lineTo(ink[i], ink[i + 1])
    ctx.strokeStyle = r < 3 ? css.color : colours[Math.floor((r - 3) * 4 / (rows - 3))]
    ctx.lineWidth = r < 3 ? 1.7 : 1.1
    ctx.stroke()
  }
  controls.forEach((el, i) => {
    const k = [0, 2 * n - 1, 2 * n][i] * 2
    el.style.transform = 'translate(' + ink[k] + 'px,' + ink[k + 1] + 'px)'
    el.ariaValueNow = String(Math.round(values[i] * 1000) / 10)
  })
  describe()
}
function tick(t) {
  frame = 0
  motion.advance(t, quiet.matches)
  for (let i = 0; i < values.length; i++) values[i] = clamp(i, values[i])
  paint()
  if (motion.moving) frame = requestAnimationFrame(tick)
}
function change(next, ms = 350) {
  target = next
  motion.to(next, performance.now(), quiet.matches ? 0 : ms)
  if (!frame) frame = requestAnimationFrame(tick)
}
function cancel() {
  if (!drag) return
  const { el, id, before } = drag
  drag = null
  if (el.hasPointerCapture(id)) el.releasePointerCapture(id)
  change(before)
}
controls.forEach((el, i) => {
  el.onpointerenter = el.onfocus = () => {
    active = i
    describe()
  }
  el.onpointerleave = el.onblur = () => {
    if (!drag) {
      active = undefined
      describe()
    }
  }
  el.onkeydown = (e) => {
    if (drag) return
    const step = e.shiftKey ? .002 : .02
    const next = {
      ArrowLeft: -step,
      ArrowRight: step,
      ArrowUp: i === 1 ? -step : step,
      ArrowDown: i === 1 ? step : -step,
      Home: -1,
      End: 1,
    }[e.key]
    if (next === undefined) return
    e.preventDefault()
    change(target.with(i, clamp(i, target[i] + next)))
  }
  el.onpointerdown = (e) => {
    if (drag || e.button !== 0 || !e.isPrimary) return
    el.focus({ preventScroll: true })
    el.setPointerCapture(e.pointerId)
    const r = el.getBoundingClientRect()
    const before = values.slice()
    change(before, 0)
    drag = {
      el,
      id: e.pointerId,
      before,
      startX: e.clientX,
      startY: e.clientY,
      dx: r.x + r.width / 2 - e.clientX,
      dy: r.y + r.height / 2 - e.clientY,
    }
  }
  el.onpointermove = (e) => {
    if (drag?.id !== e.pointerId) return
    if (e.clientX === drag.startX && e.clientY === drag.startY) {
      change(drag.before, 0)
      return
    }
    const r = canvas.getBoundingClientRect()
    const v = g.weave_place(
      r.width,
      r.height,
      ...drag.before,
      i,
      e.clientX - r.x + drag.dx,
      e.clientY - r.y + drag.dy,
    )
    if (v >= 0) change(drag.before.with(i, clamp(i, v)), 0)
  }
  el.onpointerup = (e) => {
    if (drag?.id !== e.pointerId) return
    el.onpointermove(e)
    drag = null
  }
  el.onpointercancel = el.onlostpointercapture = (e) => {
    if (drag?.id === e.pointerId) cancel()
  }
})
document.onkeydown = (e) => {
  if (e.key === 'Escape') cancel()
}
globalThis.onblur = cancel
document.querySelector('button').onclick = () => {
  cancel()
  change(original, 760)
}
for (const mode of ['prefers-color-scheme: dark', 'forced-colors: active']) {
  matchMedia('(' + mode + ')').onchange = paint
}
new ResizeObserver(() => {
  cancel()
  paint()
}).observe(canvas)
