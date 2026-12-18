import * as rust from './bridge.mjs'
import { names, score } from './score.ts'
import { score as nativeScore } from './rust-score'
import { names as stages, scene } from './handoff.ts'
import { draw } from './svg.ts'
import { group } from './path.ts'
import { glyph } from '../../../ui/glyph.ts'
await rust.init(Uint8Array.from(atob('/* wasm */'), (c) => c.charCodeAt(0)))
const { scene: nativeScene } = await import('./rust-handoff')
const $ = (s) => document.querySelector(s)
const paper = $('#paper'), play = $('#play'), range = $('input')
const tabs = [$('#orbit'), $('#handoff')], backends = [$('#ts'), $('#rust')]
const quiet = matchMedia('(prefers-reduced-motion: reduce)')
const times = [0, 0], labels = [names, stages]
let active = 0, engine = 0, frame = 0, last, goal, steps = [], w, h, reference, native, keep, drag
const time = () => times[active]
const end = () => labels[active].length - 1
function paint(t) {
  times[active] = Math.max(0, Math.min(end(), t))
  const n = Math.floor(time()), f = time() - n
  const u = n + f * f * (3 - 2 * f)
  rust.reset(keep)
  const node = active === 0
    ? group([(engine ? native : reference)(u)], { translate: [w / 2, h / 2] })
    : group([group([(engine ? nativeScene : scene)(u)], { translate: [-600, -360] })], {
      translate: [w / 2, h / 2],
      scale: Math.min(w / 875, h / 470, 1.5),
    })
  if (engine) draw(paper, rust.project(node, devicePixelRatio), rust.flatten)
  else draw(paper, node)
  range.value = String(time())
  const text = labels[active][n] + (f ? ' → ' + labels[active][n + 1] : '')
  range.ariaValueText = paper.ariaLabel = text
  $('#steps').style.setProperty('--position', 100 * time() / end() + '%')
  steps.forEach((b, i) => b.ariaCurrent = i === Math.round(time()) ? 'step' : 'false')
}
function resize() {
  const box = paper.getBoundingClientRect()
  w = box.width
  h = box.height
  if (!w || !h) return
  rust.reset(base)
  reference = score(w, h)
  native = nativeScore(w, h)
  keep = rust.mark()
  paint(time())
}
function icon() {
  play.ariaLabel = frame ? 'Pause' : quiet.matches ? 'Next step' : 'Play'
  play.innerHTML = glyph(frame ? 'pause' : 'resume')
}
function stop() {
  cancelAnimationFrame(frame)
  frame = 0
  icon()
}
function tick(now) {
  const delta = Math.min(64, Math.max(0, now - last)) / 1600
  last = now
  paint(time() + Math.sign(goal - time()) * Math.min(delta, Math.abs(goal - time())))
  if (time() === goal) stop()
  else frame = requestAnimationFrame(tick)
}
function go(t) {
  stop()
  goal = Math.max(0, Math.min(end(), t))
  if (quiet.matches) {
    paint(goal)
    return
  }
  last = performance.now()
  frame = requestAnimationFrame(tick)
  icon()
}
function toggle() {
  if (frame) {
    stop()
    return
  }
  if (time() === end()) paint(0)
  go(quiet.matches ? Math.floor(time()) + 1 : end())
}
function select(i) {
  stop()
  active = i
  tabs.forEach((b, j) => b.ariaPressed = String(i === j))
  steps.forEach((b) => b.remove())
  range.max = String(end())
  steps = labels[i].map((s, j) => {
    const b = document.createElement('button')
    b.textContent = s
    b.style.left = j / end() * 100 + '%'
    b.onclick = () => go(j)
    $('#steps').append(b)
    return b
  })
  resize()
}
tabs.forEach((b, i) => b.onclick = () => select(i))
backends.forEach((b, i) =>
  b.onclick = () => {
    engine = i
    backends.forEach((btn, j) => btn.ariaPressed = String(i === j))
    paint(time())
  }
)
play.onclick = toggle
range.oninput = () => {
  stop()
  paint(+range.value)
}
paper.onpointerdown = (e) => {
  if (!e.isPrimary || e.button !== 0) return
  drag = { id: e.pointerId, at: time(), x: e.clientX }
  paper.setPointerCapture(e.pointerId)
}
paper.onpointermove = (e) => {
  if (drag?.id !== e.pointerId) return
  const dx = e.clientX - drag.x
  if (Math.abs(dx) > 4) drag.moved = true
  if (drag.moved) {
    stop()
    paint(drag.at + dx / Math.min(260, w * .65))
  }
}
paper.onpointerup = (e) => {
  if (drag?.id === e.pointerId) {
    if (!drag.moved) toggle()
    drag = null
  }
}
paper.onpointercancel = paper.onlostpointercapture = () => {
  if (drag?.moved) paint(drag.at)
  drag = null
}
addEventListener('keydown', (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey) return
  if (e.key === 'Escape') {
    stop()
    paper.onpointercancel()
  } else if (e.key === ' ' && !e.target.closest('button')) toggle()
  else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
    const sign = e.key === 'ArrowRight' ? 1 : -1
    if (e.shiftKey) {
      stop()
      paint(time() + .02 * sign)
    } else go(sign > 0 ? Math.floor(time()) + 1 : Math.ceil(time()) - 1)
  } else if (e.key === 'Home' || e.key === 'End') go(e.key === 'Home' ? 0 : end())
  else return
  e.preventDefault()
})
const base = rust.mark()
quiet.onchange = stop
document.onvisibilitychange = () => {
  if (document.hidden) stop()
}
select(0)
new ResizeObserver(resize).observe(paper)
