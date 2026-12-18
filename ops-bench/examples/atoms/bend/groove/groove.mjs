import { lens, peaks } from './peaks.mjs'
import * as path from '../bridge.mjs'
import { rate, render, score } from '../../field/sounds.ts'
import { glyph } from '../../../../ui/glyph.ts'

const $ = (s) => document.querySelector(s)
const main = $('main'),
  hint = $('#hint'),
  cursor = $('#cursor'),
  play = $('#play'),
  clock = $('#time')
const pen = cursor.getContext('2d')
const quiet = matchMedia('(prefers-reduced-motion: reduce)')
const clamp = (n, lo = 0, hi = 1) => Math.max(lo, Math.min(hi, n))
const lerp = (a, b, t) => a + (b - a) * t
let W, H, dpr, surface = $('canvas')
/* painter */
let paint = paper(surface)
await path.init(Uint8Array.from(atob('/* wasm */'), (s) => s.charCodeAt(0)))

// Keep sample indices independent of screen coordinates and playback.
const N = 2049
const clips = score(1)
const { left, right } = render(clips)
const seconds = left.length / rate
const ink = [0xffcc81, 0x58dfd7, 0x97baff, 0xf09bc5]
const shade = [0xbb8548, 0x2d888f, 0x597fbf, 0xab598a]
const light = [0xffe3ab, 0x94f5eb, 0xbcd7ff, 0xffcbe5]
const starts = [0]
for (const clip of clips) starts.push(starts.at(-1) + (clip.end - clip.start) * clip.repeats)
function track(i) {
  let j = 0
  while (j + 1 < clips.length && i >= starts[j + 1]) j++
  return j
}
const duration = (j) => starts[j + 1] - starts[j]
const spectra = clips.map((_, j) => peaks(left, right, starts[j], starts[j + 1]))
const inspect = $('#inspect')
inspect.innerHTML = glyph('search')
let anchor = 0, power = 0, inspectOn = false
const times = Float64Array.from({ length: N }, (_, i) => i / (N - 1))
const points = new Float64Array(4 * N)
const offsets = [0]
function sampleAt(t) {
  let a = 0, b = left.length
  for (let i = 0; i < 22; i++) {
    const mid = (a + b) * .5
    if (fractionAt(mid) < t) a = mid
    else b = mid
  }
  return Math.round((a + b) * .5)
}
function rawFraction(i) {
  const j = track(i)
  return clamp(offsets[j] + widths[j] * (i - starts[j]) / duration(j))
}
function fractionAt(i) {
  return lens(rawFraction(i), rawFraction(anchor), power)
}
// The same small screen mesh drives ink, pointer hits and the playhead.
const pose = new Float64Array(4)
function poseAt(t) {
  const u = clamp(t) * (N - 1), k = Math.min(N - 2, Math.floor(u))
  for (let j = 0; j < 4; j++) pose[j] = lerp(points[4 * k + j], points[4 * k + j + 4], u - k)
  return pose
}
const proportions = clips.map((_, j) => duration(j) / left.length)
const widths = proportions.slice()
let position = 0, focus = -1, bookmark = 0, straight = 0, drawn = 0, form = 'loop'
let loop, line, custom, keep = 0, knots = [], drawing = false, gesture = null
let motion = null, request = 0, dirty = false
let ctx, source, recording, origin, stopAt, attempt = 0
const buttons = clips.map(({ name }, j) => {
  const b = document.createElement('button')
  b.append(document.createElement('i'), name)
  b.style.setProperty('--c', '#' + ink[j].toString(16))
  b.style.setProperty('--duration', proportions[j])
  b.ariaLabel = 'Focus on ' + name
  b.ariaPressed = 'false'
  b.onclick = () => focusOn(focus === j ? -1 : j)
  $('#clips').append(b)
  return b
})
const lastSample = () => (focus < 0 ? left.length : starts[focus + 1]) - Number(inspectOn)
function controls() {
  play.innerHTML = glyph(source ? 'pause' : 'resume')
  play.ariaLabel = (source ? 'Pause ' : 'Play ') + (focus < 0 ? 'Harbour' : clips[focus].name)
  for (const b of document.querySelectorAll('nav button')) {
    b.ariaPressed = String(b.id === (drawing ? 'draw' : form))
  }
  buttons.forEach((b, j) => {
    b.ariaPressed = String(j === focus)
    b.ariaLabel = j === focus ? clips[j].name + ', return to Harbour' : 'Focus on ' + clips[j].name
  })
  main.ariaValueMin = String(focus < 0 ? 0 : starts[focus] / rate)
  main.ariaValueMax = String(lastSample() / rate)
  inspect.ariaPressed = String(inspectOn)
  main.dataset.inspect = String(inspectOn)
  inspect.ariaLabel = inspectOn ? 'Keep this sample and zoom out' : 'Inspect stereo samples'
  main.dataset.focus = String(focus)
  main.dataset.view = form
  main.dataset.drawing = String(drawing)
}
function wake() {
  if (!request) request = requestAnimationFrame(frame)
}
function resize() {
  W = main.clientWidth
  H = main.clientHeight
  dpr = Math.min(devicePixelRatio, 3)
  for (const c of [surface, cursor]) {
    if (c.width !== Math.round(W * dpr)) c.width = Math.round(W * dpr)
    if (c.height !== Math.round(H * dpr)) c.height = Math.round(H * dpr)
  }
  path.reset()
  const radius = Math.min(W, H) * .316
  loop = path.arc([W / 2, H / 2], radius, 92, 448)
  line = path.line([W * .08, H * .5], [W * .92, H * .5])
  if (knots.length) custom = path.path(knots.map(([x, y]) => [x * W, y * H]), { smooth: true })
  keep = path.mark()
  dirty = true
  axisChanged = true
  wake()
}

let axisChanged = true
function measureAxis(from, travel) {
  // Take one bounded snapshot when a freehand path is replaced or a
  // move is interrupted. Reuse it until the next frame size or gesture.
  // Opposing traces turn through 180 degrees instead of collapsing.
  if (from && from.frame !== loop) {
    path.reset(keep)
    from.path = path.path(from.knots.map(([x, y]) => [x * W, y * H]), { smooth: true })
    from.frame = loop
  }
  path.reset(keep + Number(!!from))
  const target = form === 'loop' ? loop : form === 'line' ? line : custom
  const axis = from
    ? path.between(from.path, target, travel)
    : drawn === 1
    ? custom
    : straight === 0
    ? loop
    : straight === 1
    ? line
    : path.between(loop, line, straight)
  path.alongMany(axis, times, dpr, points)
  // Fit the actual unrolling arc, including its changing endpoints.
  let xmin = W, xmax = 0, ymin = H, ymax = 0
  for (let i = 0; i < points.length; i += 4) {
    xmin = Math.min(xmin, points[i])
    xmax = Math.max(xmax, points[i])
    ymin = Math.min(ymin, points[i + 1])
    ymax = Math.max(ymax, points[i + 1])
  }
  const fit = Math.min(1, W * .84 / Math.max(1, xmax - xmin), H * .65 / Math.max(1, ymax - ymin))
  const cx = clamp(
    lerp((xmin + xmax) / 2, W * .5, drawn),
    xmax - W * .42 / fit,
    xmin + W * .42 / fit,
  )
  const cy = clamp(
    lerp((ymin + ymax) / 2, H * .5, drawn),
    ymax - H * .325 / fit,
    ymin + H * .325 / fit,
  )
  for (let i = 0; i < points.length; i += 4) {
    points[i] = (points[i] - cx) * fit + W * .5
    points[i + 1] = (points[i + 1] - cy) * fit + H * .5
  }
}
// A bounded screen-length sampling avoids building a chain of blends.
function snapshot() {
  const knots = []
  for (let i = 0; i < N; i += 8) knots.push([points[4 * i] / W, points[4 * i + 1] / H])
  return { knots }
}
// Reserve space for splitting peaks. The peak checks exercise the
// painter's 4096-instance limit across shapes of the magnifying lens.
function waveform(from, travel) {
  if (axisChanged) {
    measureAxis(from, travel)
    axisChanged = false
  }
  const height = Math.min(W, H) * lerp(.29, .53, straight) * (1 - drawn * .66)
  const room = clamp(Math.min(W, H) * .89, 192, 510)
  let lastX, lastY
  used = 0
  for (let j = 0; j < clips.length; j++) offsets[j + 1] = offsets[j] + widths[j]
  for (let j = 0; j < clips.length; j++) {
    const weight = 1.05 + 1.1 * widths[j]
    spectra[j](room, fractionAt, (fraction, l, r) => {
      const p = poseAt(fraction)
      const x = p[0], y = p[1], dx = p[3], dy = -p[2]
      const a = 1.3 + height * l, b = 1.3 + height * r
      if (lastX !== undefined) stroke(lastX, lastY, x, y, 1.05, shade[j])
      stroke(x, y, x + dx * a, y + dy * a, weight, ink[j])
      stroke(x, y, x - dx * b, y - dy * b, weight, shade[j])
      if (a > 6) {
        stroke(x + dx * (a - 1.7), y + dy * (a - 1.7), x + dx * a, y + dy * a, weight, light[j])
      }
      lastX = x
      lastY = y
    })
  }
  paint()
  main.dataset.strokes = String(used)
}
let shownSample, shownFocus, shownMode
function marker() {
  pen.setTransform(dpr, 0, 0, dpr, 0, 0)
  pen.clearRect(0, 0, W, H)
  const p = poseAt(fractionAt(position)), x = p[0], y = p[1]
  const u = p[3], v = -p[2]
  const radius = Math.min(26, Math.min(W, H) * .065)
  pen.strokeStyle = '#fff'
  pen.fillStyle = '#fff'
  pen.lineWidth = 1.5
  pen.lineCap = 'round'
  pen.beginPath()
  pen.moveTo(x - u * radius, y - v * radius)
  pen.lineTo(x + u * radius, y + v * radius)
  pen.stroke()
  pen.beginPath()
  pen.arc(x, y, 5, 0, 2 * Math.PI)
  pen.fill()
  pen.strokeStyle = '#152437'
  pen.stroke()
  if (drawing && gesture?.trace) {
    pen.beginPath()
    pen.strokeStyle = '#edf6ff'
    for (const [s, t] of gesture.trace) pen.lineTo(W * s, H * t)
    pen.stroke()
    const [s, t] = gesture.trace.at(-1)
    pen.beginPath()
    pen.arc(s * W, t * H, 3, 0, Math.PI * 2)
    pen.fill()
  }
  if (position === shownSample && focus === shownFocus && inspectOn === shownMode) return
  shownSample = position
  shownFocus = focus
  shownMode = inspectOn
  const clip = focus < 0 ? track(position) : focus
  const at = (position / rate).toFixed(2)
  if (inspectOn) {
    const i = position
    clock.firstChild.data = 'Sample ' + i + ' '
    clock.lastChild.textContent = 'L ' + left[i].toFixed(3) + '  R ' + right[i].toFixed(3)
  } else {
    clock.firstChild.data = at + ' '
    clock.lastChild.textContent = '/ ' + seconds.toFixed(2) + ' s'
  }
  main.ariaValueNow = String(position / rate)
  main.ariaValueText = clips[clip].name + ', ' + (inspectOn ? clock.textContent : at + ' seconds')
  buttons.forEach((b, j) => {
    b.style.setProperty('--played', 100 * clamp((position - starts[j]) / duration(j)) + '%')
    b.ariaCurrent = String(clip === j)
  })
}
function frame(now) {
  request = 0
  const from = motion?.from
  let travel = 1
  if (motion) {
    const m = motion
    const a = quiet.matches ? 1 : clamp((now - m.start) / m.ms)
    const t = a * a * (3 - 2 * a)
    travel = t
    axisChanged ||= !!from || straight !== Number(form !== 'loop') ||
      drawn !== Number(form === 'draw')
    power = 2 ** lerp(m.level, inspectOn ? 12 : 0, t) - 1
    straight = lerp(m.straight, Number(form !== 'loop'), t)
    drawn = lerp(m.drawn, Number(form === 'draw'), t)
    widths.forEach((_, j) => widths[j] = lerp(m.widths[j], m.target[j], t))
    if (a === 1) motion = null
    dirty = true
  }
  if (dirty) {
    waveform(from, travel)
    dirty = false
  }
  if (source) position = Math.min(stopAt, Math.round((ctx.currentTime - origin) * rate))
  marker()
  main.dataset.settled = String(!motion)
  if (motion || source) wake()
}
function move(ms = 730, replace = false) {
  const from = replace || motion?.from || (drawn > 0 && form !== 'draw') ? snapshot() : null
  const target = focus < 0
    ? proportions
    : proportions.map((p, j) => j === focus ? .78 : .22 * p / (1 - proportions[focus]))
  motion = {
    level: Math.log2(1 + power),
    from,
    start: performance.now(),
    ms,
    straight,
    drawn,
    widths: widths.slice(),
    target,
  }
  main.dataset.settled = 'false'
  controls()
  wake()
}
function pause() {
  attempt++
  if (!source) return
  position = clamp(Math.round((ctx.currentTime - origin) * rate), 0, stopAt)
  source.onended = null
  source.stop()
  source.disconnect()
  source = null
  controls()
  wake()
}
async function listen() {
  if (source) {
    pause()
    return
  }
  if (drawing) cancelDraw()
  if (inspectOn) examine()
  const id = ++attempt
  try {
    if (!ctx) {
      ctx = new AudioContext()
      recording = ctx.createBuffer(2, left.length, rate)
      recording.copyToChannel(left, 0)
      recording.copyToChannel(right, 1)
    }
    await ctx.resume()
    if (id !== attempt) return
    stopAt = focus < 0 ? left.length : starts[focus + 1]
    if (position >= stopAt) position = focus < 0 ? 0 : starts[focus]
    const next = ctx.createBufferSource()
    next.buffer = recording
    next.connect(ctx.destination)
    next.onended = () => {
      next.disconnect()
      if (next !== source) return
      source = null
      position = stopAt
      controls()
      wake()
    }
    origin = ctx.currentTime - position / rate
    next.start(0, position / rate, (stopAt - position) / rate)
    source = next
    hint.textContent = ''
    controls()
    wake()
  } catch {
    if (id === attempt) hint.textContent = 'Audio unavailable. Try Play again.'
  }
}
function examine(restore = false) {
  if (drawing) cancelDraw()
  pause()
  inspectOn = !inspectOn
  if (inspectOn) {
    anchor = position
    position = Math.min(position, lastSample())
  } else if (restore) position = anchor
  const label = document.createElement(inspectOn ? 'small' : 'span')
  shownSample = undefined
  clock.replaceChildren(document.createTextNode(''), label)
  move(820)
}
function focusOn(j) {
  if (inspectOn) examine()
  pause()
  if (drawing) cancelDraw()
  if (focus < 0) bookmark = position
  if (j < 0) position = bookmark
  else if (track(position) !== j || position === left.length) position = starts[j]
  focus = j
  move(520)
}
function seek(sample) {
  pause()
  position = Math.round(clamp(sample, 0, left.length - Number(inspectOn)))
  if (focus >= 0 && (position < starts[focus] || position > lastSample())) {
    focus = -1
    move(460)
  }
  wake()
}
function choose(id) {
  drawing = false
  gesture = null
  hint.textContent = ''
  form = id
  move(730, id === 'draw')
}
function cancelDraw() {
  drawing = false
  gesture = null
  hint.textContent = ''
  controls()
  wake()
}
function beginDraw() {
  if (drawing) return cancelDraw()
  if (inspectOn) examine()
  if (knots.length && form !== 'draw') choose('draw')
  drawing = true
  hint.textContent = 'Trace a path or use arrows and Enter'
  controls()
  main.focus({ preventScroll: true })
}
function finishDraw() {
  const trace = gesture?.trace
  if (!trace || trace.length < 2) return cancelDraw()
  knots = trace
  resize()
  choose('draw')
}
function append(x, y) {
  const a = gesture.trace
  const p = [clamp(x, .09, .91), clamp(y, .16, .84)]
  const b = a.at(-1)
  if (b && Math.hypot((b[0] - p[0]) * W, (b[1] - p[1]) * H) < 4) return
  if (a.length >= 192) gesture.trace = a.filter((_, i) => i % 2 === 0)
  gesture.trace.push(p)
  wake()
}
function follow(e) {
  const box = main.getBoundingClientRect()
  const x = e.clientX - box.left, y = e.clientY - box.top
  if (drawing) return append(x / W, y / H)
  let best = Infinity, nearest = 0
  for (let i = 0; i < N - 1; i++) {
    const k = i * 4, u = x - points[k], v = y - points[k + 1]
    const dx = points[k + 4] - points[k], dy = points[k + 5] - points[k + 1]
    const t = clamp((u * dx + v * dy) / (dx * dx + dy * dy || 1))
    const dist = (u - t * dx) ** 2 + (v - t * dy) ** 2
    if (dist < best) {
      best = dist
      nearest = (i + t) / (N - 1)
    }
  }
  if (best < Math.max(40, Math.min(W, H) * .27) ** 2) seek(sampleAt(nearest))
}
main.onpointerdown = (e) => {
  if (e.button !== 0 || !e.isPrimary) return
  main.setPointerCapture(e.pointerId)
  gesture = { id: e.pointerId, trace: [], position, focus }
  follow(e)
}
main.onpointermove = (e) => {
  if (e.pointerId === gesture?.id) follow(e)
}
main.onpointerup = (e) => {
  if (e.pointerId !== gesture?.id) return
  follow(e)
  if (drawing) finishDraw()
  gesture = null
}
function cancelGesture() {
  if (drawing) return cancelDraw()
  if (!gesture) return
  position = gesture.position
  focus = gesture.focus
  gesture = null
  move(360)
}
main.onlostpointercapture = main.onpointercancel = (e) => {
  if (e.pointerId === gesture?.id) cancelGesture()
}
document.addEventListener('keydown', (e) => {
  if (e.altKey || e.ctrlKey || e.metaKey) return
  if (e.key === 'Escape') {
    if (gesture || drawing) cancelGesture()
    else if (inspectOn) examine(true)
    else if (focus >= 0) focusOn(-1)
    else if (form !== 'loop') choose('loop')
    else pause()
  } else if (e.key.toLowerCase() === 'i' && !drawing) {
    if (!e.repeat) examine()
  } else if (e.key === ' ' && e.target.tagName !== 'BUTTON') {
    if (!e.repeat) listen()
  } else if (e.target === main || (e.target === inspect && e.key.startsWith('Arrow'))) {
    const delta =
      { ArrowUp: [0, -1], ArrowDown: [0, 1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] }[e.key]
    if (drawing) {
      if (e.key === 'Enter') finishDraw()
      else if (delta) {
        gesture ??= { trace: [[.1, .5]] }
        const [x, y] = gesture.trace.at(-1)
        append(x + .05 * delta[0], y + .05 * delta[1])
      } else return
    } else if (e.key === 'Enter') focusOn(focus < 0 ? track(position) : -1)
    else if (e.key === 'Home') seek(focus < 0 ? 0 : starts[focus])
    else if (e.key === 'End') seek(lastSample())
    else if (delta) {
      seek(
        clamp(
          position +
            (delta[0] - delta[1]) *
              (inspectOn ? (e.shiftKey ? 10 : 1) : rate * (e.shiftKey ? .5 : .05)),
          focus < 0 ? 0 : starts[focus],
          lastSample(),
        ),
      )
    } else return
  } else return
  e.preventDefault()
})
document.addEventListener('visibilitychange', () => {
  if (document.hidden) {
    pause()
    cancelGesture()
  }
})
$('#loop').onclick = () => choose('loop')
$('#line').onclick = () => choose('line')
$('#draw').onclick = beginDraw
play.onclick = listen
inspect.onclick = () => examine()
clock.innerHTML = '0.00 <span>/ ' + seconds.toFixed(2) + ' s</span>'
controls()
resize()
new ResizeObserver(resize).observe(main)
main.dataset.backend = 'canvas'
if (!new URLSearchParams(location.search).has('canvas')) {
  accelerate((next, render, backend) => {
    surface.replaceWith(next)
    surface = next
    paint = render
    main.dataset.backend = backend
    resize()
  }).catch(() => {})
}
