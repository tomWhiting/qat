import { group } from './path.ts'
import { draw } from './svg.ts'
import { score } from './score.ts'
import { glyph } from '../../../ui/glyph.ts'

const paper = document.querySelector('#paper'), steps = document.querySelector('#steps')
const slider = steps.querySelector('input'), play = document.querySelector('#play')
const quiet = matchMedia('(prefers-reduced-motion: reduce)')
const names = ['Ring', 'Time', 'Rings', 'Move', 'Split', 'Dot', 'Return']
const descriptions = [
  'Eight segments in one ring',
  'Eight segments in order along a timeline',
  'Five on the left ring, three on the right',
  'The heavier gold segment moves right. Four on each ring',
  'The gold segment divides into three',
  'All segments meet in a single pale blue dot',
  'The original eight segments in their starting positions',
]
const buttons = names.map((name, i) => {
  const b = document.createElement('button')
  b.style.left = i / 6 * 100 + '%'
  b.textContent = name
  b.ariaLabel = descriptions[i]
  b.title = descriptions[i]
  b.onclick = () => go(i)
  steps.append(b)
  return b
})
let sample, centre, frame, position = 0, goal = 0, clock, playing = false
const smooth = (t) => t * t * (3 - 2 * t)
function show(t) {
  position = Math.max(0, Math.min(6, t))
  const n = Math.floor(position), u = position - n
  draw(paper, group(sample(n + smooth(u)), { translate: centre }))
  const label = u === 0 ? descriptions[n] : names[n] + ' → ' + names[n + 1]
  slider.value = String(position)
  slider.ariaValueText = paper.ariaLabel = label
  steps.style.setProperty('--position', position / 6 * 100 + '%')
  buttons.forEach((b, i) => b.ariaCurrent = i === Math.round(position) ? 'step' : 'false')
}
function resize() {
  const { width, height } = paper.getBoundingClientRect()
  sample = score(width, height)
  centre = [width / 2, height / 2]
  show(position)
}
function transport() {
  const icon = playing ? 'pause' : 'resume'
  if (!play.querySelector('[data-glyph="' + icon + '"]')) play.innerHTML = glyph(icon)
  play.title = play.ariaLabel = playing ? 'Pause' : quiet.matches ? 'Next step' : 'Play'
}
function stop() {
  cancelAnimationFrame(frame)
  frame = 0
  playing = false
  goal = position
  transport()
}
function tick(now) {
  const dt = Math.max(0, Math.min(64, now - clock))
  clock = now
  const left = goal - position, step = dt / (playing ? 1550 : 950)
  show(Math.abs(left) <= step ? goal : position + Math.sign(left) * step)
  if (position === goal) stop()
  else frame = requestAnimationFrame(tick)
}
function go(t, run = false) {
  stop()
  goal = Math.max(0, Math.min(6, t))
  if (quiet.matches) {
    show(goal)
    return
  }
  playing = run
  transport()
  clock = performance.now()
  frame = requestAnimationFrame(tick)
}
function toggle() {
  if (frame) {
    stop()
    return
  }
  if (position === 6) show(0)
  go(quiet.matches ? Math.floor(position) + 1 : 6, true)
}
play.onclick = toggle
slider.oninput = () => {
  stop()
  show(Number(slider.value))
}
addEventListener('keydown', (e) => {
  if (e.altKey || e.ctrlKey || e.metaKey || e.defaultPrevented) return
  if (e.key === 'Escape') stop()
  else if (e.key === ' ' && !e.target.closest('button,a')) toggle()
  else if (['ArrowRight', 'ArrowLeft'].includes(e.key)) {
    const dir = e.key === 'ArrowRight' ? 1 : -1
    if (e.shiftKey) {
      stop()
      show(position + dir * .02)
    } else go(dir > 0 ? Math.floor(position) + 1 : Math.ceil(position) - 1)
  } else if (e.key === 'Home' || e.key === 'End') go(e.key === 'Home' ? 0 : 6)
  else return
  e.preventDefault()
})
let drag
paper.onpointerdown = (e) => {
  if (!e.isPrimary || e.button !== 0) return
  stop()
  drag = { id: e.pointerId, x: e.clientX, at: position }
  paper.setPointerCapture(e.pointerId)
}
paper.onpointermove = (e) => {
  if (e.pointerId !== drag?.id) return
  const distance = e.clientX - drag.x
  if (Math.abs(distance) > 4) drag.moved = true
  if (drag.moved) show(drag.at + distance / Math.min(260, paper.clientWidth * .65))
}
paper.onpointerup = (e) => {
  if (e.pointerId !== drag?.id) return
  if (!drag.moved) toggle()
  drag = null
}
paper.onpointercancel = paper.onlostpointercapture = (e) => {
  if (e.pointerId === drag?.id) {
    show(drag.at)
    drag = null
  }
}
quiet.onchange = () => {
  stop()
  transport()
}
document.onvisibilitychange = () => {
  if (document.hidden) stop()
}
document.querySelector('header a').insertAdjacentHTML('beforeend', glyph('back'))
resize()
transport()
new ResizeObserver(resize).observe(paper)
