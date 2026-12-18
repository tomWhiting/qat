import { along, circle, group, ink, path } from './path.ts'
import { draw } from './svg.ts'
import { drawGPU, start } from './gpu.js'
import { descriptions, names, score } from './score.ts'
import { description, guest, name } from './guest.ts'
import { glyph } from '../../../ui/glyph.ts'
const $ = (s) => document.querySelector(s)
const paper = $('#paper'),
  steps = $('#steps'),
  slider = steps.querySelector('input'),
  play = $('#play')
const quiet = matchMedia('(prefers-reduced-motion: reduce)')
const blend = $('#blend'), backend = $('#backend'), hint = $('#hint')
const tabs = [...document.querySelectorAll('nav button')]
const stops = [names, ['1×', '10×', '100×', '1,000×'], ['Notes', 'Flight']]
const saved = [0, 0, 0]
let active = 0,
  mode = 'bend',
  gpu,
  preferGPU = true,
  buttons = [],
  frame = 0,
  clock,
  goal = 0,
  running = false
let width, height, sample, drag, free = []
const last = () => stops[active].length - 1
const position = () => saved[active]
const smooth = (x) => x * x * (3 - 2 * x)
const radius = () => Math.min(width * .4, height * .37, 202)
function sheet(t) {
  const r = radius(), outer = circle([0, 0], r), zoom = 10 ** t
  const samples = free.length > 2 ? free : drag?.restore ?? free
  const knots = samples.length > 2
    ? samples
    : [[.16, -.58], [.60, -.28], [.24, .06], [-.05, .55], [-.59, .19], [-.37, -.29]]
  const cut = path([...knots, knots[0]].map(([x, y]) => [x * r, y * r]), { smooth: true })
  const hole = circle([.56 * r, .39 * r], r * .119)
  const plate = path(outer, { holes: [cut, hole], id: 'paper' })
  const [x, y] = along(outer, .875).point
  // Magnification tracks the same point of the rim towards the centre.
  const move = -1 + .48 / zoom + .52 / (zoom * zoom)
  return group([ink(plate, { fill: '#244958', stroke: '#8fe5d1', width: 2.5 })], {
    scale: zoom,
    translate: [width / 2 + x * (move * zoom), height / 2 + y * (move * zoom)],
  })
}
function show(t) {
  const pos = saved[active] = Math.max(0, Math.min(last(), t))
  const n = Math.floor(pos), u = pos - n
  const scene = active === 2
    ? guest(width, height, pos)
    : active === 1
    ? sheet(pos)
    : group([sample(n + smooth(u))], { translate: [width / 2, height / 2] })
  const accelerated = active === 0 && preferGPU && gpu && drawGPU(scene, width, height)
  if (!accelerated) draw(paper, scene)
  if (gpu) gpu.hidden = !accelerated
  paper.classList.toggle('gpu', !!accelerated)
  paper.classList.toggle('free', active === 1 && pos === 0)
  document.body.dataset.renderer = accelerated ? 'webgpu' : 'svg'
  backend.textContent = accelerated ? 'WebGPU' : 'SVG'
  backend.hidden = active !== 0
  backend.disabled = !gpu
  backend.title = !gpu ? 'SVG · WebGPU unavailable' : accelerated ? 'Use SVG' : 'Use WebGPU'
  blend.hidden = active === 2
  blend.textContent = active === 1 ? 'Reset' : mode === 'bend' ? 'Bend' : 'Straight'
  blend.title = active === 1
    ? 'Reset the cutout and zoom'
    : mode === 'bend'
    ? 'Switch to straight interpolation'
    : 'Switch to bending'
  hint.textContent = active === 1
    ? (pos === 0
      ? 'Draw a cutout inside the circle'
      : (10 ** pos).toLocaleString('en', { maximumFractionDigits: 1 }) + '×')
    : ''
  const label = active === 2
    ? description
    : active === 1
    ? 'Magnification ' + (10 ** pos).toFixed(1)
    : u === 0
    ? descriptions[n]
    : names[n] + ' → ' + names[n + 1]
  slider.value = String(pos)
  slider.ariaValueText = paper.ariaLabel = label
  steps.style.setProperty('--position', pos / last() * 100 + '%')
  buttons.forEach((b, i) => b.ariaCurrent = i === Math.round(pos) ? 'step' : 'false')
}
function resize() {
  const box = paper.getBoundingClientRect()
  width = box.width
  height = box.height
  if (!width || !height) return
  sample = score(width, height, mode)
  show(position())
}
function transport() {
  const icon = frame ? 'pause' : 'resume'
  if (!play.querySelector('[data-glyph="' + icon + '"]')) play.innerHTML = glyph(icon)
  play.title = play.ariaLabel = frame ? 'Pause' : quiet.matches ? 'Next step' : 'Play'
}
function stop() {
  cancelAnimationFrame(frame)
  frame = 0
  running = false
  transport()
}
function tick(now) {
  const dt = Math.max(0, Math.min(64, now - clock))
  clock = now
  const left = goal - position(), step = dt / (active === 2 ? 5500 : running ? 1550 : 950)
  show(Math.abs(left) <= step ? goal : position() + Math.sign(left) * step)
  if (position() === goal) stop()
  else frame = requestAnimationFrame(tick)
}
function go(t, run = false) {
  stop()
  goal = Math.max(0, Math.min(last(), t))
  if (quiet.matches) {
    show(goal)
    return
  }
  running = run
  clock = performance.now()
  frame = requestAnimationFrame(tick)
  transport()
}
function toggle() {
  if (frame) {
    stop()
    return
  }
  if (position() === last()) {
    if (active !== 0) {
      go(0, true)
      return
    }
    show(0)
  }
  go(quiet.matches ? Math.floor(position()) + 1 : last(), true)
}
function select(i) {
  stop()
  active = i
  tabs.forEach((tab, j) => tab.ariaPressed = String(i === j))
  for (const b of buttons) b.remove()
  slider.max = String(last())
  buttons = stops[i].map((text, j) => {
    const b = document.createElement('button')
    b.style.left = j / last() * 100 + '%'
    b.textContent = text
    if (i === 0) b.ariaLabel = b.title = descriptions[j]
    b.onclick = () => go(j)
    steps.append(b)
    return b
  })
  resize()
}
tabs.forEach((b, i) => b.onclick = () => select(i))
tabs[2].title = name
play.onclick = toggle
slider.oninput = () => {
  stop()
  show(Number(slider.value))
}
backend.onclick = () => {
  preferGPU = !preferGPU
  show(position())
}
blend.onclick = () => {
  stop()
  if (active === 1) {
    free = []
    show(0)
    return
  }
  mode = mode === 'bend' ? 'straight' : 'bend'
  resize()
}
addEventListener('keydown', (e) => {
  if (e.altKey || e.ctrlKey || e.metaKey || e.defaultPrevented) return
  if (e.key === 'Escape') {
    stop()
    cancel()
  } else if (e.key === ' ' && !e.target.closest('button,a')) toggle()
  else if (['ArrowRight', 'ArrowLeft'].includes(e.key)) {
    const dir = e.key === 'ArrowRight' ? 1 : -1
    if (e.shiftKey) {
      stop()
      show(position() + dir * .02)
    } else go(dir > 0 ? Math.floor(position()) + 1 : Math.ceil(position()) - 1)
  } else if (e.key === 'Home' || e.key === 'End') go(e.key === 'Home' ? 0 : last())
  else return
  e.preventDefault()
})
function record(e) {
  const rect = paper.getBoundingClientRect(), r = radius()
  const x = (e.clientX - rect.left - width / 2) / r, y = (e.clientY - rect.top - height / 2) / r
  const p = free.at(-1)
  if (Math.hypot(x, y) > .93 || free.length >= 512 || p && Math.hypot(x - p[0], y - p[1]) * r < 4) {
    return
  }
  free.push([x, y])
  show(0)
}
paper.onpointerdown = (e) => {
  if (!e.isPrimary || e.button !== 0) return
  stop()
  drag = { id: e.pointerId, x: e.clientX, at: position() }
  paper.setPointerCapture(e.pointerId)
  if (active === 1 && position() === 0) {
    drag.restore = free
    free = []
    record(e)
  }
}
paper.onpointermove = (e) => {
  if (e.pointerId !== drag?.id) return
  if (drag.restore) {
    record(e)
    return
  }
  const distance = e.clientX - drag.x
  if (Math.abs(distance) > 4) drag.moved = true
  if (drag.moved) show(drag.at + distance / Math.min(260, paper.clientWidth * .65))
}
paper.onpointerup = (e) => {
  if (e.pointerId !== drag?.id) return
  if (drag.restore) {
    if (free.length < 3) {
      free = drag.restore
      show(0)
    }
  } else if (!drag.moved) toggle()
  drag = null
}
function cancel() {
  if (!drag) return
  if (drag.restore) free = drag.restore
  show(drag.at)
  drag = null
}
paper.onpointercancel = paper.onlostpointercapture = (e) => {
  if (e.pointerId === drag?.id) cancel()
}
quiet.onchange = stop
document.onvisibilitychange = () => {
  if (document.hidden) stop()
}
$('header a').insertAdjacentHTML('beforeend', glyph('back'))
select(0)
new ResizeObserver(resize).observe(paper)
start((canvas) => {
  gpu?.remove()
  gpu = canvas
  if (gpu) paper.before(gpu)
  resize()
}).catch(() => {
  backend.title = 'WebGPU unavailable · using SVG'
})
