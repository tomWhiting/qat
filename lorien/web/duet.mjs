import { callouts } from './guide.mjs'
import { fit, noteDrag, pitchStep, separate } from './gesture.mjs'
import { approach, landings, scrollIntent, travel } from './travel.mjs'
import { margin } from './margin.mjs'
import { glyph } from '../../ops-bench/ui/glyph.ts'
import { instrument, pitchName, steps } from './voice.mjs'

const $ = (s) => document.querySelector(s)
const stage = $('main'), tip = $('output'), layer = $('#controls')
const quiet = matchMedia('(prefers-reduced-motion: reduce)')
const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v))
const lerp = (a, b, t) => a + (b - a) * t
const ease = (t) => clamp(t) ** 2 * (3 - 2 * clamp(t))
const percent = (t) => Math.round(t * 100) + '%'
const { instance: { exports: core } } = await WebAssembly.instantiate(
  Uint8Array.from(atob('/* wasm */'), (s) => s.charCodeAt(0)),
)
const wheelLanding = landings(core)
const N = core.lorien_count()
let W, H, dpr, stacked, surface = $('#ink')
/* painter */
let paint = paper(surface)
const wash = $('#paper'), ctx = wash.getContext('2d')
const sound = instrument(N - 1)
let share = 0
const titles = ['Tide', 'Ember']
const palette = [
  { pale: 0xc8fff8, light: 0x64e6e1, mid: 0x299aaf, deep: 0x173e57, wash: '#164b64' },
  { pale: 0xffebc1, light: 0xffba7f, mid: 0xc96a52, deep: 0x633348, wash: '#683643' },
]
const names = [$('#tide'), $('#ember')]
const hub = $('#middle'), ends = [$('#start'), $('#end')]
const curl = $('#curl'),
  play = $('#play'),
  back = $('#back'),
  help = $('#help'),
  guide = $('#guide'),
  undo = $('#undo')
const noteTime = [[.20, .50, .80], [.067, .408, .683]]
const pitches = [[0, 4, 2], [4, 3, 5]]
let state = {
  middle: .54,
  ends: .385,
  curls: [1, .56],
  notes: noteTime.map((times, i) => times.map((time, n) => ({ time, step: pitches[i][n] }))),
}
// Save the score with the draft's lifetime. Never restore a transport or audio permission.
const storageKey = 'lorien.duet.score.1'
function storageWarning() {
  const notice = $('#storage')
  if (!notice.textContent) notice.textContent = 'Some edits last only until reload'
}
let canSaveScore = true
function saveScore() {
  if (!canSaveScore) return
  try {
    sessionStorage.setItem(storageKey, JSON.stringify(state))
  } catch {
    canSaveScore = false
    storageWarning()
  }
}
try {
  const raw = sessionStorage.getItem(storageKey)
  if (raw) {
    if (raw.length > 1500) throw Error()
    const { middle, ends, curls, notes } = JSON.parse(raw)
    const mix = (v) => Number.isFinite(v) && v >= .30 && v <= .70
    if (
      !mix(middle) || !mix(ends) || !Array.isArray(curls) || curls.length !== 2 ||
      !curls.every((v) => Number.isFinite(v) && v >= 0 && v <= 1) ||
      !Array.isArray(notes) || notes.length !== 2 || !notes.every((group) =>
        Array.isArray(group) && group.length === 3 &&
        group.every(({ time, step, level }) =>
          (level === undefined || (Number.isFinite(level) && level >= 0 && level <= 1)) &&
          Number.isFinite(time) && time >= 0 && time <= 1 && Number.isInteger(step) && step >= 0 &&
          step < steps.length
        )
      )
    ) {
      throw Error()
    }
    state = { middle, ends, curls, notes }
  }
} catch {
  canSaveScore = false
  storageWarning()
}
const history = []
const markers = state.notes.map((notes, i) =>
  notes.map((_, j) => {
    const button = document.createElement('button')
    button.className = 'slider'
    button.id = 'note-' + i + '-' + j
    button.dataset.part = i
    button.dataset.index = j
    button.setAttribute('role', 'slider')
    button.setAttribute('aria-label', titles[i] + ' note ' + (j + 1))
    const label = document.createElement('span')
    label.className = 'source-label'
    label.setAttribute('aria-hidden', 'true')
    button.append(label)
    layer.append(button)
    return button
  })
)
for (const name of names) name.insertAdjacentHTML('beforeend', glyph('forward'))
back.innerHTML = glyph('back')
help.innerHTML = glyph('help')
undo.innerHTML = glyph('timeBack')
const levels = ['dot', 'mix', 'voice', 'detail', 'sources']
let mode = 'dot', part = -1, playing = false, starting = false
const camera = travel([0, 0, 0, 0], [0, -1, 0, 0]), curves = travel(state.curls)
const pos = {
  get open() {
    return camera.values[0]
  },
  get entry() {
    return camera.values[1]
  },
  get detail() {
    return camera.values[2]
  },
  get sources() {
    return camera.values[3]
  },
  curls: curves.values,
}
let drag, frame, lanes, dirty = true, valuesChanged = true
let focusAfter = null, tooltip = null, groupedEdit
let examined = -1, address = 0
// The mark used to enter the part can differ from both the inspected
// onset and the last contributor edited. These controls live with the score.
let mixEntry
const place = [0, 0]
stage.addEventListener('focusin', ({ target }) => {
  if (target.dataset.index !== undefined && !feedback.isPicking) {
    place[+target.dataset.part] = +target.dataset.index
    if (mode === 'sources') invalidate()
  }
})
let played = 0
let entryAim, detailAim, lens, returnLeg, afterFold
const projected = Array.from({ length: 3 }, () => new Float64Array(2 * N))
const rawAt = (n, t) => {
  const pointer = core.lorien_anchor(n, t)
  if (!pointer) throw Error('Anchor refused')
  return new Float64Array(core.memory.buffer, pointer, 4)
}
// Project the ink and its live controls together. Leave the borrowed
// geometry untouched, including the waveform used for sound.
function follows(n) {
  return lens && (!pos.detail || n === (pos.entry < 0 ? 1 : 2))
}
function at(n, t) {
  const p = rawAt(n, t)
  if (!follows(n)) return p
  return [p[0] * lens.scale + lens.dx, p[1] * lens.scale + lens.dy, p[2], p[3]]
}
function lane(framePtr, i) {
  const source = new Float64Array(core.memory.buffer, framePtr + i * 16 * N, 2 * N)
  if (!follows(i)) return source
  const row = projected[i]
  for (let k = 0; k < row.length; k += 2) {
    row[k] = source[k] * lens.scale + lens.dx
    row[k + 1] = source[k + 1] * lens.scale + lens.dy
  }
  return row
}
const pins = markers.map((group) => group.map(() => ({})))
const allPins = pins.flat()
function titlePoint(i) {
  const quarter = lanes[0][stacked ? N : Math.min(N - 1, Math.round((N - 1) * 24 / H)) * 2]
  const extent = i ? (stacked ? H : W) - quarter : quarter
  return [
    stacked ? W * .5 : quarter * .5 + i * W * .5,
    stacked ? i * (H - extent) + Math.min(extent * .165, 28) : Math.min(H * .1, 28),
  ]
}
function clearGrips() {
  const zoom = Math.abs(pos.entry)
  const amount = ease((pos.open - .7) / .3) * (1 - ease(pos.detail / .4))
  if (!amount) return
  const weight = amount * ease((Math.abs(zoom - .5) - .35) / .15)
  if (!weight) return
  const grips = zoom > .5 ? pins[Number(pos.entry > 0)] : allPins
  const fixed = []
  if (zoom < .5) {
    const [x, y] = at(0, .5)
    fixed.push([x, y, 0, 36])
    for (let i = 0; i < 2; i++) fixed.push([...endPoint(i), 0, 30], [...titlePoint(i), 39, 29])
  }
  for (const p of grips) {
    p.startU = p.u
    p.startV = p.v
  }
  fit(grips, W, H, fixed)
  for (const p of grips) {
    p.u = lerp(p.startU, p.u, weight)
    p.v = lerp(p.startV, p.v, weight)
  }
}
// All three notes open onto one shared time axis. The onset, line,
// moving playhead and drag inverse use this same frame.
let sourceFrame
function layout() {
  const framePtr = core.lorien_pose(
    W,
    H,
    state.middle,
    state.ends,
    pos.open,
    pos.entry,
    ...pos.curls,
    Number(stacked),
    pos.detail,
    address,
  )
  if (!framePtr) throw Error('Pose refused')
  lens = pos.detail
    ? approach(pos.detail, detailAim, W, H, stacked, rawAt(pos.entry < 0 ? 1 : 2, address))
    : approach(Math.abs(pos.entry), entryAim, W, H, stacked)
  sourceFrame = null
  if (pos.sources > 0 && pos.detail === 1) {
    const p = core.lorien_sources(W, H, address, pos.sources)
    if (!p) throw Error('Source layout refused')
    const view = new Float64Array(core.memory.buffer, p, 7)
    const [left, width, fan, expand, ...rows] = view
    sourceFrame = { left, width, fan, expand, rows, part: Number(pos.entry > 0) }
  }
  const clearance = ease((pos.open - .7) / .3) * (1 - ease(pos.detail))
  for (const [i, group] of pins.entries()) {
    for (const [j, p] of group.entries()) {
      ;[p.x, p.y, p.dx, p.dy] = at(i + 1, state.notes[i][j].time)
      if (sourceFrame?.part === i) {
        p.x = sourceFrame.left + sourceFrame.width * state.notes[i][j].time
        p.y = sourceFrame.rows[j]
        p.dx = 1
        p.dy = 0
      }
    }
    separate(group, clearance)
  }
  const widths = new Float64Array(core.memory.buffer, core.lorien_profile(), N)
  sound.sync(state.notes, widths)
  share = (widths.reduce((sum, w) => sum + w, 0) - (widths[0] + widths[N - 1]) / 2) / (N - 1)
  lanes = Array.from(
    { length: 3 },
    (_, i) => lane(framePtr, i),
  )
  clearGrips()
}
function request() {
  if (!frame) frame = requestAnimationFrame(draw)
}
function invalidate() {
  valuesChanged = true
  dirty = true
  request()
}
function resize() {
  cancel()
  W = stage.clientWidth
  H = stage.clientHeight
  stacked = document.body.clientWidth < H + document.body.clientHeight - $('#work').clientHeight
  dpr = Math.min(devicePixelRatio || 1, 2.5, 8192 / Math.max(W, H))
  for (const canvas of [wash, surface]) {
    canvas.width = Math.round(W * dpr)
    canvas.height = Math.round(H * dpr)
  }
  hideTip()
  invalidate()
}

function blend(a, b, t) {
  const r = lerp(a >> 16, b >> 16, t),
    g = lerp((a >> 8) & 255, (b >> 8) & 255, t),
    k = lerp(a & 255, b & 255, t)
  return (Math.round(r) << 16) | (Math.round(g) << 8) | Math.round(k)
}
function point(x, y, width, color) {
  stroke(x, y, x, y, width, color)
}
function path(row, width, color) {
  for (let k = 2; k < row.length; k += 2) {
    stroke(row[k - 2], row[k - 1], row[k], row[k + 1], width, color)
  }
}
// Both rims are already the measured musical paths. Opposite anchors
// give the centre of a coiled path without adding a second source of poses.
function coil(i) {
  const row = lanes[i + 1]
  return [(row[0] + row[N - 1]) / 2, (row[1] + row[N]) / 2]
}
const unfold = () => ease((pos.open - .30) / .70)
const speak = () => ease((pos.open - .43) / .57)
function backdrop() {
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
  ctx.clearRect(0, 0, W, H)
  const seam = lanes[0]
  const tall = stacked
  const open = unfold()
  if (!open) return
  for (let i = 0; i < 2; i++) {
    const x = seam[(N - 1) + Number(tall)]
    const size = i ? (tall ? H : W) - x : x
    const mid = i ? x + size * .5 : size * .5
    const [a, b] = coil(i)
    const cx = lerp(a, tall ? W / 2 : mid, open), cy = lerp(b, tall ? mid : H / 2, open)
    // The colour field travels with its rim and occupies more space.
    // Intensity at its centre is constant, even on the return trip.
    const r = Math.max(W, H) * .72 * open
    ctx.beginPath()
    ctx.moveTo(seam[0], seam[1])
    for (let k = 2; k < seam.length; k += 2) ctx.lineTo(seam[k], seam[k + 1])
    const side = (tall ? H : W) * i
    if (tall) {
      ctx.lineTo(W, seam.at(-1))
      ctx.lineTo(W, side)
      ctx.lineTo(0, side)
      ctx.lineTo(0, seam[1])
    } else {
      ctx.lineTo(seam.at(-2), H)
      ctx.lineTo(side, H)
      ctx.lineTo(side, 0)
      ctx.lineTo(seam[0], 0)
    }
    ctx.closePath()
    const gradient = ctx.createRadialGradient(cx, cy, 0, cx, cy, r)
    gradient.addColorStop(0, palette[i].wash + '80')
    gradient.addColorStop(1, palette[i].wash + '00')
    ctx.fillStyle = gradient
    ctx.fill()
  }
  const feather = ctx.createLinearGradient(0, 0, 0, H)
  feather.addColorStop(0, 'transparent')
  feather.addColorStop(.20, 'black')
  feather.addColorStop(.80, 'black')
  feather.addColorStop(1, 'transparent')
  ctx.globalCompositeOperation = 'destination-in'
  ctx.fillStyle = feather
  ctx.fillRect(0, 0, W, H)
  ctx.globalCompositeOperation = 'source-over'
}
// Each visible piece of the straight line subdivides into sample positions.
// The displacement is zero at the hand-off. No replacement view or fade.
function oscillation(row, i, amount, excursion, colour) {
  const x0 = row[0], x1 = row[row.length - 2], y0 = row[1], y1 = row[row.length - 1]
  // The lens includes audio from the neighbouring turn at the seam.
  const from = Math.max(0, x0) * (1 - amount), to = lerp(Math.min(W, x1), W, amount)
  const samples = sound.tracks[i].wave
  const sub = Math.min(2380, Math.ceil((to - from) * 2.4))
  let lastX = from, lastY = 0
  for (let j = 0; j <= sub; j++) {
    const x = lerp(from, to, j / sub), t = (x - x0) / (x1 - x0)
    const sample = (t - Math.floor(t)) * samples.length, k = Math.floor(sample)
    const value = lerp(samples[k % samples.length], samples[(k + 1) % samples.length], sample - k)
    const y = lerp(y0, y1, t) - value * excursion
    if (j) stroke(lastX, lastY, x, y, 1.5, colour)
    lastX = x
    lastY = y
  }
}
// Each copy is initially the very same trace. As they part, remove
// the other two contributions. Pull back to show each note's peaks
// across the phrase. Two strokes per bin keep three rows under 4096.
function strands(i, excursion) {
  const { fan, width, left, expand } = sourceFrame
  const track = sound.tracks[i], p = palette[i]
  const selected = place[i]
  const from = Math.max(0, left) * expand, to = lerp(W, Math.min(W, left + width), expand)
  for (let j = 0; j < 3; j++) {
    const y = sourceFrame.rows[j], row = track.sources[j]
    const ink = blend(p.light, selected === j ? p.light : p.mid, fan)
    const bin = (to - from) / row.length
    let lastX, lastY
    for (let k = 0; k <= row.length * 2; k++) {
      const x = from + bin * k / 2, time = (x - left) / width
      const f = (time - Math.floor(time)) * track.wave.length,
        a = Math.floor(f) % track.wave.length,
        b = (a + 1) % track.wave.length
      const r = f - Math.floor(f)
      const combined = lerp(track.wave[a], track.wave[b], r)
      const single = lerp(track.source(j, a), track.source(j, b), r)
      const value = lerp(combined * excursion, single * H * .35, fan)
      const peak = row[Math.min(row.length - 1, Math.floor(clamp(time) * row.length))]
      const v = y - lerp(value, (k % 2 ? 1 : -1) * peak * H * .34, expand)
      if (k) stroke(lastX, lastY, x, v, lerp(1.5, 1.1, expand), ink)
      lastX = x
      lastY = v
    }
  }
}
function inkVoice(i, spread) {
  const p = palette[i], row = lanes[i + 1], notes = state.notes[i]

  let distance = 0
  for (let k = 2; k < row.length; k += 2) {
    distance += Math.hypot(row[k] - row[k - 2], row[k + 1] - row[k - 1])
  }
  const unit = clamp(distance / 900, .12, 1.45) * spread
  const reach = Math.min(68, Math.min(W, H) * .15) * unit
  const z = Math.min(pos.detail, i === 0 ? -pos.entry : pos.entry)
  const close = ease((z - .52) / .48)
  const excursion = close > 0
    ? close ** 3 * H * .84 / Math.max(1, Math.max(...sound.tracks[i].peaks) * 1.85)
    : 0
  const split = sourceFrame?.part === i
  const fan = split ? sourceFrame.fan : 0
  if (split) strands(i, excursion)
  else if (close > 0) oscillation(row, i, close ** 3, excursion, blend(p.mid, p.light, close))
  else {
    const tint = blend(0xb5dfff, p.light, ease((pos.open - .06) / .28))
    path(row, rim(), blend(tint, p.mid, spread))
  }
  if (!spread) return
  // Each bar folds onto the displaced waveform rather than dissolving
  // against an empty baseline as the view enters the sound.
  const samples = sound.tracks[i].wave
  let travelled = 0
  for (let j = 0; j < N && close < 1; j++) {
    const x = row[2 * j], baseY = row[2 * j + 1]
    if (j) travelled += Math.hypot(x - row[2 * j - 2], baseY - row[2 * j - 1])
    const t = distance ? travelled / distance : 0
    const y = baseY - excursion * samples[Math.round(t * samples.length) % samples.length]
    const a = Math.max(0, j - 1), b = Math.min(N - 1, j + 1)
    const dx = row[b * 2] - row[a * 2],
      dy = row[b * 2 + 1] - row[a * 2 + 1],
      len = Math.hypot(dx, dy) || 1
    const nx = dy / len, ny = -dx / len
    const energy = sound.tracks[i].peaks[Math.floor(t * (N - 1)) % (N - 1)] * 2.85
    const d = playing && !quiet.matches ? (played - t + 1) % 1 : 1
    const live = Math.exp(-12 * d)
    const peak = reach * (.10 + Math.min(energy, 1) * .77)
    const base = reach * (.09 + energy * .23)
    const tint = blend(p.deep, p.light, clamp(energy * 1.22 + live * .78))
    const width = Math.min(2.5, Math.max(.75, distance / 330))
    stroke(
      x + nx * peak * (1 - close),
      y + ny * peak * (1 - close),
      x - nx * base * (1 - close),
      y - ny * base * (1 - close),
      width,
      blend(p.light, tint, spread),
    )
    if (j % 8 === 0) {
      const inset = reach * .54 * (1 - close)
      const radius = (j % 32 === 0 ? 3.3 : 1.65) * spread * (1 - close)
      point(x - nx * inset, y - ny * inset, radius, p.mid)
    }
  }
  for (const [j, note] of notes.entries()) {
    const { x, y, dx, dy, u, v } = pins[i][j]
    const selected = (split && j === place[i]) || markers[i][j].matches(':focus-visible,:hover') ||
      drag?.el === markers[i][j]
    const flash = playing && !quiet.matches ? Math.exp(-22 * ((played - note.time + 1) % 1)) : 0
    const scale = spread * (1 + .24 * flash)
    const radius = lerp(
      reach * (.46 + .035 * note.step) + 8 * spread + close * .24 * H,
      H * (.045 + .004 * note.step),
      fan,
    )
    stroke(x, y, x + dy * radius, y - dx * radius, 1.1 * spread, p.pale)
    point(x + dy * radius, y - dx * radius, 3.8 * spread, p.pale)
    if (drag?.el === markers[i][j] && drag.axis === 'pitch') {
      const [nx, ny] = drag.normal
      const orig = drag.before.notes[i][j].step
      const lo = Math.max(0, note.step - 3), hi = Math.min(steps.length - 1, note.step + 3)
      const start = 18 * (lo - orig), end = 18 * (hi - orig)
      stroke(u + nx * start, v + ny * start, u + nx * end, v + ny * end, 1, p.mid)
      for (let k = lo; k <= hi; k++) {
        const t = 18 * (k - orig), size = k === note.step ? 7 : 3
        const a = u + nx * t, b = v + ny * t
        stroke(
          a - ny * size,
          b + nx * size,
          a + ny * size,
          b - nx * size,
          k === note.step ? 3 : 1.5,
          k === note.step ? 0xffffff : p.light,
        )
      }
    }
    if (x !== u || y !== v) stroke(x, y, u, v, 1.25 * spread, p.pale)
    point(u, v, (selected ? 25 : 18) * scale, p.light)
    point(u, v, (selected ? 22 : 15) * scale, 0x0d1726)
    point(u, v, (selected ? 12 : 9) * scale, blend(p.light, p.pale, flash))
  }
  if (!quiet.matches && (playing || played > 0)) {
    if (split) {
      const x = sourceFrame.left + played * sourceFrame.width
      const h = reach * .5 + 10 * spread
      stroke(x, sourceFrame.rows[0] - h, x, sourceFrame.rows[2] + h, 1.5, 0xffffff)
      for (let j = 0; j < 3; j++) point(x, sourceFrame.rows[j], 7, 0xffffff)
      return
    }
    const [x, y, dx, dy] = at(i + 1, played)
    const h = reach * .5 + 10 * spread
    stroke(x + dy * h, y - dx * h, x - dy * h, y + dx * h, 1.5 * spread, 0xffffff)
    point(x, y, 7 * spread, 0xffffff)
  }
}
// The end handles track a fixed transverse address. Arc length would slide
// them along the edge as the bend changes under the pointer.
const endPoint = (i) =>
  lanes[0].subarray((i ? 11 : 1) * (N - 1) / 6, (i ? 11 : 1) * (N - 1) / 6 + 2)
const rim = () => lerp(21 - 9 * ease(pos.open / .34), 1.4, ease((pos.open - .19) / .40))
// Fit a waist to the actual two rims. At its contact with each circle,
// y² = waist² + slope*x² has the same value and tangent as that circle.
// After the pinch, both halves draw back into their rims.
function neck() {
  if (pos.open >= .34) return
  const [x, y] = coil(0), [u, v] = coil(1)
  const distance = Math.hypot(u - x, v - y) / 2
  if (distance < .01) return
  const radius = Math.hypot(lanes[1][0] - x, lanes[1][1] - y) + rim() / 2
  const waist = 10.5 * (1 - ease((pos.open - .07) / .18))
  const contact = distance - (radius ** 2 - waist ** 2) / distance
  if (contact <= 0) return
  const slope = (distance - contact) / contact
  const start = contact * ease((pos.open - .25) / .09)
  const n = Math.max(1, Math.ceil((contact - start) * 2))
  const tint = ease((pos.open - .06) / .28)
  for (let j = 0; j <= n; j++) {
    const offset = lerp(start, contact, j / n)
    const cross = Math.sqrt(waist ** 2 + slope * offset ** 2)
    const width = Math.min(1.4, 2 * cross)
    const h = cross - width / 2
    for (const side of [0, 1]) {
      const t = .5 + (side - .5) * offset / distance
      const a = lerp(x, u, t), b = lerp(y, v, t)
      const dx = stacked ? h : 0, dy = stacked ? 0 : h
      stroke(
        a - dx,
        b - dy,
        a + dx,
        b + dy,
        width,
        blend(0xb5dfff, palette[side].light, tint * offset / contact),
      )
    }
  }
}
function drawGeometry() {
  used = 0
  const spread = speak()
  if (pos.open === 0) {
    point(W / 2, H / 2, 21, 0xb5dfff)
    paint()
    return
  }
  neck()
  inkVoice(0, spread)
  inkVoice(1, spread)
  const seam = lanes[0]
  const zoom = Math.abs(pos.entry)
  const [x, y] = at(0, .5)
  const c = 0xb5dfff
  if (pos.open > .25) {
    path(seam, 1.2 * (1 - zoom), c)
    for (const i of [0, 1]) {
      const [u, v] = endPoint(i)
      point(u, v, 12 * spread * (1 - zoom), c)
      point(u, v, 9 * spread * (1 - zoom), 0x152438)
    }
  }
  const scale = 1 - zoom
  const seed = ease((pos.open - .21) / .10)
  const coreSize = lerp(3.5, 29, unfold()) * seed * scale
  if (spread) point(x, y, coreSize + 8 * spread * scale, 0x112337)
  point(x, y, coreSize, c)
  const grip = spread * scale
  const ix = stacked ? 0 : 1, iy = 1 - ix
  for (const j of [-1, 1]) {
    const u = x + ix * j * 2.2 * grip, v = y + iy * j * 2.2 * grip
    for (const side of [-1, 1]) {
      const tailX = u + side * iy * 4 * grip, tailY = v + side * ix * 4 * grip
      stroke(tailX, tailY, u + ix * j * 4 * grip, v + iy * j * 4 * grip, 1.6 * grip, 0x1b4766)
    }
  }
  paint()
}
function position(el, x, y, s = 1) {
  el.style.transform = 'translate3d(' + x + 'px,' + y + 'px,0) translate(-50%,-50%) scale(' + s +
    ')'
}
function sliders() {
  const tall = stacked
  for (const el of [hub, ...ends]) {
    const centre = el === hub, val = centre ? state.middle : state.ends
    el.dataset.dot = mode === 'dot'
    if (centre && mode === 'dot') {
      el.removeAttribute('role')
      el.setAttribute('aria-label', 'Open Duet')
      for (const property of ['valuemin', 'valuemax', 'valuenow', 'valuetext', 'orientation']) {
        el.removeAttribute('aria-' + property)
      }
    } else {
      el.setAttribute('role', 'slider')
      el.setAttribute('aria-orientation', tall ? 'vertical' : 'horizontal')
      el.setAttribute('aria-label', centre ? 'Mix at centre' : 'Mix at both ends')
      el.setAttribute('aria-valuemin', '30')
      el.setAttribute('aria-valuemax', '70')
      el.setAttribute('aria-valuenow', Math.round(val * 100))
      el.setAttribute('aria-valuetext', percent(val) + ' Tide')
    }
  }
  for (const [i, group] of markers.entries()) {
    for (const [j, el] of group.entries()) {
      const note = state.notes[i][j], [low, high] = bounds(i, j)
      el.setAttribute('aria-valuemin', Math.round(low * 1000))
      el.setAttribute('aria-valuemax', Math.round(high * 1000))
      el.setAttribute('aria-valuenow', Math.round(note.time * 1000))
      el.setAttribute('aria-valuetext', describeNote(i, j))
    }
  }
  const fine = mode === 'detail'
  if (mode === 'sources') {
    const j = place[part], level = state.notes[part][j].level ?? 1
    curl.dataset.fine = 'level'
    $('#flat').textContent = 'Mute'
    $('#round').textContent = 'Full'
    curl.min = 0
    curl.max = 100
    curl.value = Math.round(level * 100)
    curl.setAttribute('aria-label', titles[part] + ' note ' + (j + 1) + ' level')
    curl.setAttribute('aria-valuetext', percent(level))
    return
  }
  const low = $('#flat'), high = $('#round')
  if (curl.dataset.fine !== String(fine)) {
    curl.dataset.fine = fine
    low.textContent = fine ? '−1 ms' : 'Line'
    high.textContent = fine ? '+1 ms' : 'Loop'
  }
  if (fine) {
    const [a, b] = bounds(part, examined)
    curl.min = Math.ceil(a * 4000 - 1e-8)
    curl.max = Math.floor(b * 4000 + 1e-8)
    curl.value = Math.round(state.notes[part][examined].time * 4000)
    curl.setAttribute('aria-label', 'Note onset in milliseconds')
    curl.setAttribute('aria-valuetext', describeNote(part, examined))
    return
  }
  curl.min = 0
  curl.max = 100
  const c = part < 0 ? (state.curls[0] + state.curls[1]) / 2 : state.curls[part]
  curl.value = Math.round(c * 100)
  curl.setAttribute('aria-label', part < 0 ? 'Bend both paths' : 'Bend ' + titles[part])
  curl.setAttribute('aria-valuetext', percent(c) + ' of a turn')
}
function describeNote(i, j) {
  const n = state.notes[i][j]
  return pitchName(n.step, i) + (mode === 'sources' ? ' · ' + percent(n.level ?? 1) : '') +
    '  ·  ' +
    (n.time * 4).toFixed(mode === 'detail' || Math.round(n.time * 4000) % 10 ? 3 : 2) + ' s'
}
function controls() {
  const spread = speak()
  const [x, y] = at(0, .5)
  const scale = 1 - Math.abs(pos.entry)
  position(hub, x, y, scale)
  for (const [i, el] of ends.entries()) {
    const [u, v] = endPoint(i)
    position(el, u, v, scale * spread)
  }
  for (let i = 0; i < 2; i++) {
    const [mx, my] = titlePoint(i)
    const departing = Math.max(0, i ? -pos.entry : pos.entry)
    const label = names[i].querySelector('span')
    const next = mode === 'sources' && part === i
      ? '3 notes · 4 s'
      : mode === 'detail' && part === i
      ? describeNote(i, examined)
      : percent(i ? 1 - share : share)
    if (label.textContent !== next) label.textContent = next
    const [cx, cy] = coil(i)
    const labelTravel = ease((pos.open - .4) / .6)
    // The name travels beyond the edge with the other part at full size.
    const leaveX = stacked ? mx : lerp(mx, i ? W + 90 : -90, departing)
    const leaveY = stacked ? lerp(my, i ? H + 32 : -32, departing) : my
    position(names[i], lerp(cx, leaveX, labelTravel), lerp(cy, leaveY, labelTravel), labelTravel)
    for (const [j, button] of markers[i].entries()) {
      const { u, v } = pins[i][j]
      position(button, u, v, spread)
      const label = button.firstElementChild
      const fan = sourceFrame?.part === i ? sourceFrame.fan : 0
      if (fan) {
        const n = state.notes[i][j]
        const caption = pitchName(n.step, i) + ' · ' + percent(n.level ?? 1)
        if (label.textContent !== caption) label.textContent = caption
        const dx = clamp(clamp(u - 44, 42, W - 42) - u, -44, 20)
        label.style.transform = 'translateX(' + dx + 'px) scale(' + fan + ')'
      } else if (label.style.transform) label.style.transform = ''
    }
  }
  if (valuesChanged) {
    sliders()
    valuesChanged = false
  }
  const display = ease((pos.open - .25) / .75)
  for (const strip of [document.querySelector('header'), document.querySelector('footer')]) {
    strip.inert = mode === 'dot'
    if (display !== 1) {
      const centre = stage.offsetTop + H / 2 - strip.offsetTop
      strip.style.transformOrigin = '50% ' + centre + 'px'
    }
    strip.style.transform = display === 1 ? 'none' : 'scale(' + display + ')'
  }
  if (guide.dataset.open === 'true') explain()
  if (tooltip) showTip(tooltip)
}
function draw(time) {
  // Resize and focus changes below belong to this frame. Keep it reserved
  // until the last geometry is drawn so they cannot schedule a spare frame.
  if (camera.advance(time, quiet.matches)) dirty = true
  if (!camera.moving && afterFold) {
    const { target, duration } = afterFold
    afterFold = null
    camera.to(target, time, quiet.matches ? 0 : duration)
    dirty = true
  }
  if (curves.advance(time, quiet.matches)) dirty = true
  const motion = camera.moving || curves.moving
  const moving = feedback.sync(time, unfold())
  if (dirty) {
    layout()
    backdrop()
    controls()
    feedback.updateTarget()
    dirty = false
  }
  if (playing) played = sound.now()
  if (!motion && !roll && !drag?.journey) {
    if (stage.dataset.settled !== 'true') stage.dataset.settled = 'true'
    if (focusAfter) {
      if (document.activeElement === stage) focusAfter.focus({ preventScroll: true })
      focusAfter = null
    }
  }
  drawGeometry()
  frame = 0
  if (motion || (playing && !quiet.matches) || moving) request()
}
function bend(duration) {
  curves.to(state.curls, performance.now(), quiet.matches ? 0 : duration)
  stage.dataset.settled = 'false'
  invalidate()
}
function magnify(index, x, y) {
  if (mode !== 'voice' || camera.moving || drag) return
  detailAim = aim(part, index, x, y)
  examined = index
  address = state.notes[part][index].time
  go('detail', part, true, 940)
}
function go(next, which = -1, focus = true, duration = 700) {
  if ((next === 'dot' || mode === 'dot') && duration === 700) duration = 1350
  if (drag || roll) cancel()
  if (next === 'dot') {
    pause()
    feedback.close(false)
  }
  hideTip()
  showGuide(false)
  const step = levels.indexOf(next) - levels.indexOf(mode)
  returnLeg = Math.abs(step) === 1 ? { mode, part, step } : null
  const previous = part, wasDetail = mode === 'detail'
  mode = next
  part = which
  stage.dataset.mode = mode
  stage.dataset.part = part
  back.dataset.dot = mode === 'dot'
  back.setAttribute(
    'aria-label',
    mode === 'dot'
      ? 'Open Duet'
      : part < 0
      ? 'Gather to a point'
      : mode === 'sources'
      ? 'Return to the waveform'
      : mode === 'detail'
      ? 'Return to ' + titles[part]
      : 'Return to duet',
  )
  stage.setAttribute(
    'aria-label',
    mode === 'dot'
      ? 'Lorien point'
      : part < 0
      ? 'Duet'
      : titles[part] + (mode === 'sources' ? ' · three source notes' : ''),
  )
  hub.inert = part >= 0
  for (const el of ends) el.inert = mode !== 'mix'
  for (let i = 0; i < 2; i++) {
    names[i].inert = mode !== 'mix'
    for (const [j, b] of markers[i].entries()) {
      b.inert = mode !== 'mix' && (part !== i || (mode === 'detail' && j !== examined))
    }
  }
  for (const b of [play, curl, $('#flat'), $('#round')]) b.disabled = mode === 'dot'
  const focusTarget = part >= 0
    ? markers[part][(mode === 'detail' || wasDetail) && part === previous ? examined : place[part]]
    : previous >= 0 && mode === 'mix'
    ? mixEntry
    : hub
  focusAfter = focus ? focusTarget : null
  if (focus) stage.focus({ preventScroll: true })
  stage.dataset.settled = 'false'
  const target = pose(mode, part)
  afterFold = null
  if (pos.sources > 0 && target[2] === 0 && !quiet.matches) {
    // Home and feedback links may cross several levels in one action.
    // Join the rows before moving the waveform that carries them.
    afterFold = { target, duration: duration * .7 }
    camera.to([1, Math.sign(pos.entry), 1, 0], performance.now(), duration * .3)
  } else camera.to(target, performance.now(), quiet.matches ? 0 : duration)
  invalidate()
}
function leave() {
  if (drag || roll) {
    cancel()
    return
  }
  if (guide.dataset.open === 'true') {
    showGuide(false)
    help.focus()
    return
  }
  if (feedback.visible) {
    feedback.close()
    return
  }
  if (mode === 'sources') go('detail', part)
  else if (mode === 'detail') go('voice', part, true, 940)
  else if (part >= 0) go('mix')
  else if (mode === 'mix') go('dot')
  else go('mix')
}
const annotate = callouts(guide)
function explain() {
  const items = []
  const marks = [
    ...stage.querySelectorAll('.slider:not([inert])'),
    ...names,
    back,
    help,
    undo,
    play,
    curl,
    $('#launcher'),
    $('h1'),
  ]
  const add = (el, title, how) => {
    const r = el.getBoundingClientRect()
    items.push([el.id, title, how, r.x + r.width / 2, r.y + r.height / 2])
  }
  const i = part < 0 ? 0 : part
  const note = markers[i][part < 0 ? 1 : place[i]]
  const detail = mode === 'detail'
  const compact = H < 340 || W < 360
  if (mode === 'dot') {
    add(hub, 'Open Duet', 'Drag up, click or Enter')
  } else {
    if (mode === 'sources') {
      add(markers[part][place[part]], 'Source note', 'Drag along for time, across for pitch')
      add(curl, 'Note level', 'Select a note to change its level')
    } else if (detail) {
      add(markers[part][examined], 'Note start · 160 ms view', 'Enter to separate the notes')
      add(curl, 'Fine timing', '← → one millisecond')
    } else {
      add(
        note,
        compact ? 'Time · drag along' : 'Note · drag along for time',
        compact ? '← → to move' : '← → 100 ms · Shift 20 ms',
      )
      const pitch = markers[part < 0 ? 1 : i][part < 0 ? 1 : (place[i] + 1) % 3]
      add(
        pitch,
        compact ? 'Pitch · pull across' : 'Pitch · pull across the path',
        compact ? 'Shift + drag ↑ ↓' : 'Shift + drag vertically or ↑ ↓',
      )
      if (part < 0) {
        add(hub, 'Mix', 'Drag the centre')
        add(ends[0], 'Bend the mix', 'Drag either end')
      }
      add(curl, 'Line ↔ loop', compact ? '4 seconds' : 'Same four seconds')
    }
    add(
      names[i],
      mode === 'sources' ? 'Source notes' : detail ? 'Waveform' : 'Click or scroll in',
      detail || mode === 'sources'
        ? 'Drag down to return'
        : compact
        ? 'Drag space ↑ ↓'
        : 'Drag empty space ↑ in ↓ out',
    )
    if (!compact) {
      add(back, 'Back · Esc', 'Home to gather')
      add(play, 'Play or pause', 'Space')
      if (!feedback.visible) add($('#launcher'), 'Comment', '⌘ / Ctrl + Enter to keep')
      if (!detail && mode !== 'sources') {
        const [x, y] = at(i + 1, (state.notes[i][0].time + .055) % 1)
        items.push(['peaks', 'Bars · sound peaks', 'Stem length · pitch', x, stage.offsetTop + y])
      }
    }
  }
  annotate(items, marks)
}
function showGuide(on) {
  if (on) explain()
  guide.dataset.open = on
  guide.inert = !on
  help.setAttribute('aria-expanded', on)
  help.setAttribute('aria-label', on ? 'Hide controls' : 'Show controls')
  hideTip()
}
function showTip(el) {
  if (mode === 'sources' && el.dataset.index !== undefined && drag?.el !== el) {
    hideTip()
    return
  }
  if (
    mode === 'detail' && el.dataset.index !== undefined && drag?.el !== el &&
    !bounds(part, examined).includes(state.notes[part][examined].time)
  ) {
    hideTip()
    return
  }
  if (
    el.inert || el.disabled || guide.dataset.open === 'true' || el.closest('[inert]') ||
    mode === 'dot' && el === hub && !el.matches(':hover')
  ) return
  let text = el.getAttribute('aria-label')
  if (el.dataset.part !== undefined) {
    const i = +el.dataset.part, j = +el.dataset.index
    const { step, time } = state.notes[i][j]
    text = describeNote(i, j)
    if (drag?.el === el && drag.axis === 'pitch') {
      text = pitchName(step, i) +
        (step === 0 ? ' · lowest' : step === steps.length - 1 ? ' · highest' : ' · pitch')
    } else if (time === 0 || time === 1) text += ' · loop seam'
    else if (mode === 'detail' && bounds(i, j).includes(time)) text += ' · Esc for full phrase'
  } else if (el === hub && mode !== 'dot') text = 'Mix · ' + percent(state.middle) + ' Tide'
  else if (ends.includes(el)) text = 'Bend · ' + percent(state.ends) + ' Tide'
  else if (el === curl) text = curl.getAttribute('aria-valuetext')
  if (!text) return
  tooltip = el
  tip.textContent = text
  const r = el.getBoundingClientRect(), pad = tip.offsetWidth / 2 + 5
  let x = r.x + r.width / 2, y = r.top > 48 ? r.top - 15 : r.bottom + 15
  if (drag?.axis === 'pitch' && drag.el === el) {
    const [nx, ny] = drag.normal
    const d = 18 *
      (state.notes[+el.dataset.part][+el.dataset.index].step -
        drag.before.notes[+el.dataset.part][+el.dataset.index].step)
    x += d * nx
    y = r.y + r.height / 2 + d * ny
    if (Math.abs(ny) > .55) x += x + 2 * pad + 26 < innerWidth ? pad + 24 : -pad - 24
    else y += y > 55 ? -36 : 36
  }
  tip.style.left = clamp(x, pad, innerWidth - pad) + 'px'
  tip.style.top = clamp(y, 19, innerHeight - 19) + 'px'
  tip.dataset.open = true
}
function hideTip() {
  tooltip = null
  tip.dataset.open = false
}
let departure = 0
function pressPlay() {
  if (starting) return
  if (playing) {
    pause()
    return
  }
  starting = true
  const visit = departure
  sound.play().then((ok) => {
    if (!ok || mode === 'dot' || document.hidden || visit !== departure) {
      sound.pause()
      return
    }
    playing = true
    transport()
    request()
  }).catch(() => {
    sound.pause()
    playing = false
    transport()
    play.setAttribute('aria-label', 'Audio unavailable · try again')
    showTip(play)
  }).finally(() => {
    starting = false
  })
}
function transport() {
  const label = playing ? 'Pause' : 'Play'
  play.setAttribute('aria-label', label)
  play.innerHTML = glyph(playing ? 'pause' : 'resume') + '<span>' + label + '</span>'
}
function pause() {
  if (!playing) return
  sound.pause()
  playing = false
  played = sound.now()
  transport()
  invalidate()
}
function remember(before) {
  if (JSON.stringify(before) === JSON.stringify(state)) return
  if (history.length === 32) history.shift()
  // Only committing a moved onset in the four-second view relocates
  // the inspection window. Pitch, other contributors and previews leave it alone.
  const saved = { score: before }
  if (
    mode === 'sources' && before.notes[part][examined].time !== state.notes[part][examined].time
  ) {
    saved.aim = detailAim
    saved.address = address
    address = state.notes[part][examined].time
  }
  history.push(saved)
  undo.disabled = false
  saveScore()
}
function restore(saved) {
  state = saved.score
  if (mode === 'detail' || mode === 'sources') {
    const time = state.notes[part][examined].time
    // Undo from another visit must not restore its camera. Keep the
    // current window unless the restored onset would be out of reach.
    if (saved.aim && saved.aim === detailAim) address = saved.address
    else if (clamp(time, ...inspectionBounds()) !== time) address = time
  }
  saveScore()
  bend(340)
}
function undoEdit() {
  if (drag) {
    cancel()
    return
  }
  const saved = history.pop()
  if (saved) restore(saved)
  undo.disabled = !history.length
  if (undo.disabled && document.activeElement === undo) back.focus()
}
function changeCurl(value, move) {
  for (let i = 0; i < 2; i++) if (part === -1 || part === i) state.curls[i] = value
  bend(move ? 760 : 0)
}
function changeLevel(value) {
  const n = state.notes[part][place[part]]
  if (value === 1) delete n.level
  else n.level = value
  invalidate()
}
function preset(value) {
  const before = structuredClone(state)
  if (mode === 'sources') changeLevel(value)
  else if (mode === 'detail') {
    const note = state.notes[part][examined]
    moveNote(part, examined, note.time + (value ? 1 : -1) / 4000, note.step)
  } else changeCurl(value, true)
  remember(before)
}
function inspectionBounds() {
  return [Math.max(0, address - .009), Math.min(1, address + .023)]
}
function bounds(i, j) {
  if (mode === 'detail' && part === i && j === examined) {
    return inspectionBounds()
  }
  return [0, 1]
}
function setMix(el, value) {
  const key = el === hub ? 'middle' : 'ends'
  state[key] = clamp(value, .30, .70)
  invalidate()
}
function moveNote(i, j, time, step) {
  const note = state.notes[i][j]
  time = clamp(time, ...bounds(i, j))
  step = clamp(step, 0, steps.length - 1)
  if (time === note.time && step === note.step) return
  note.time = time
  note.step = step
  invalidate()
}
function release() {
  const current = drag
  drag = null
  if (stage.hasPointerCapture(current.id)) stage.releasePointerCapture(current.id)
  if (current.type !== 'mouse' || current.axis) hideTip()
  return current
}
function cancel() {
  if (roll) {
    clearTimeout(roll.timer)
    landing = wheelLanding(roll.sign, roll.last, roll.peak, true)
    rewind(roll)
    roll = null
  }
  if (!drag) return
  const { before, journey } = release()
  if (journey) rewind(journey)
  state = before
  invalidate()
}
function here(event) {
  const r = stage.getBoundingClientRect()
  return [event.clientX - r.x, event.clientY - r.y]
}
function sideAt(x, y) {
  const q = clamp(stacked ? x / W : y / H) * (N - 1), j = Math.min(N - 2, Math.floor(q))
  const off = 2 * j + Number(stacked)
  const border = lerp(lanes[0][off], lanes[0][off + 2], q - j)
  return Number((stacked ? y : x) > border)
}
function nearestNote(i, x, y) {
  const dist = (p) => Math.hypot(p.u - x, p.v - y)
  return pins[i].reduce((best, p, j) => dist(p) < dist(pins[i][best]) ? j : best, 0)
}
// Remember the aim once, in viewport fractions. The surface can move
// beneath a stationary hand without changing which part or beat it chose.
function aim(i, j, x, y) {
  const p = pins[i][j]
  return {
    x: (x ?? p.x) / W,
    y: (y ?? p.y) / H,
    ax: p.x / W,
    ay: p.y / H,
    shift: i ? -state.middle / 2 : (1 - state.middle) / 2,
  }
}
function enterPart(i, through, x, y) {
  mixEntry = through
  if (through.dataset.index !== undefined) place[i] = +through.dataset.index
  if (mode === 'mix' && !pos.entry) {
    entryAim = aim(i, place[i], x, y)
  }
  go('voice', i)
}
function enterNote(el, x, y) {
  const i = +el.dataset.part, j = +el.dataset.index
  if (mode === 'mix') {
    enterPart(i, el, x, y)
  } else if (mode === 'detail' && !camera.moving) go('sources', part)
  else magnify(j, x, y)
}
function journey(x, y, note) {
  const side = part >= 0 ? part : note ? +note.dataset.part : sideAt(x, y)
  const nearest = note ? +note.dataset.index : nearestNote(side, x, y)
  return {
    from: camera.values.slice(),
    address,
    examined,
    sideAtGrab: side,
    through: note ?? names[side],
    nearest,
    aim: aim(side, nearest, x, y),
  }
}
// Both gestures borrow the camera until release. Neither commits a
// destination, focus change or edit while exploring.
function preview(j, progress, duration) {
  const amount = Math.abs(progress), inward = progress > 0
  const side = j.sideAtGrab
  const next = levels[clamp(levels.indexOf(mode) + (inward ? 1 : -1), 0, levels.length - 1)]
  if (mode === 'mix' && inward) entryAim = j.aim
  if (mode === 'voice' && inward) {
    detailAim = j.aim
    examined = j.nearest
    address = state.notes[part][examined].time
  }
  j.next = next
  j.side = next === 'dot' || next === 'mix' ? -1 : side
  j.amount = amount
  if (duration && quiet.matches) return
  const to = pose(next, j.side)
  stage.dataset.settled = 'false'
  const now = performance.now()
  // A wheel event can precede *every* paint. Carry forward the elapsed
  // travel before replacing the target, even if no frame got to draw it.
  if (duration) camera.advance(now)
  camera.to(j.from.map((v, i) => lerp(v, to[i], amount)), now, duration)
  invalidate()
}
function glide(x, y, dy) {
  if (!drag.journey) {
    if (mode === 'dot' && document.activeElement === hub) stage.focus({ preventScroll: true })
    drag.journey = journey(x, y)
    drag.journey.focus = drag.focus
  }
  preview(drag.journey, clamp(dy / Math.min(H * .34, 210), -1, 1), 0)
}
function arrive(j) {
  if (mode === 'mix' && j.next === 'voice') {
    place[j.side] = j.nearest
    mixEntry = j.through
  }
  go(j.next, j.side, true, 460)
}
function rewind(j) {
  returnLeg = null
  // Keep the preview's address until its waveform has rolled back up.
  if (mode !== 'voice') address = j.address
  examined = j.examined
  if (document.activeElement === stage) focusAfter = mode === 'dot' ? hub : j.focus ?? null
  camera.to(j.from, performance.now(), quiet.matches ? 0 : 360)
  stage.dataset.settled = 'false'
  invalidate()
}
function pose(view, side) {
  return [
    view === 'dot' ? 0 : 1,
    side < 0 ? 0 : side ? 1 : -1,
    view === 'detail' || view === 'sources' ? 1 : 0,
    view === 'sources' ? 1 : 0,
  ]
}
let roll, landing
stage.addEventListener('wheel', (event) => {
  if (
    drag || feedback.isPicking || event.ctrlKey || event.metaKey || event.altKey ||
    Math.abs(event.deltaY) <= Math.abs(event.deltaX)
  ) return
  event.preventDefault()
  const delta = -event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? H : 1)
  turnWheel(delta, event)
}, { passive: false })

function releaseWheel() {
  const j = roll
  clearTimeout(j.timer)
  roll = null
  if (j.amount < .2) return rewind(j)
  landing = wheelLanding(j.sign, j.last, j.peak)
  arrive(j)
}

function turnWheel(delta, event) {
  if (!Number.isFinite(delta) || !delta) return
  const sign = Math.sign(delta), now = event.timeStamp
  if (!roll) {
    if (landing) {
      delta = landing(delta, now, camera.moving)
      if (!delta) return
      landing = null
    }
    if ((mode === 'dot' && sign < 0) || (mode === 'sources' && sign > 0)) return
    if (camera.moving) {
      if (returnLeg?.step === -sign) {
        landing = wheelLanding(sign, now, Math.abs(delta))
        go(returnLeg.mode, returnLeg.part)
      }
      return
    }
    // The hit belongs to this frame, even if the browser is still
    // delivering wheel events to the element from the previous level.
    hideTip()
    const hit = document.elementFromPoint(event.clientX, event.clientY)
    if (!stage.contains(hit)) return
    roll = journey(...here(event), hit.closest('[data-index]'))
    roll.scroll = scrollIntent()
  }
  roll.last = now
  const progress = roll.scroll(delta)
  // A final small recoil can reduce distance without turning the trip around.
  const heading = Math.sign(progress) || sign
  if (heading === sign) {
    roll.peak = roll.sign === sign ? Math.max(roll.peak, Math.abs(delta)) : Math.abs(delta)
  }
  roll.sign = heading
  preview(roll, progress, 235)
  if (roll.amount === 1) return releaseWheel()
  clearTimeout(roll.timer)
  roll.timer = setTimeout(releaseWheel, 125)
}
document.addEventListener('pointerdown', () => {
  if (roll) cancel()
}, true)
stage.addEventListener('pointerdown', (event) => {
  if (event.button !== 0 || drag || !event.isPrimary) return
  showGuide(false)
  const el = event.target.closest('button')
  if (el?.classList.contains('name')) return
  if (camera.moving || curves.moving) {
    if (mode === 'dot') go('mix')
    return
  }
  hideTip()
  const [x, y] = here(event)
  const slider = mode !== 'dot' && el?.classList.contains('slider')
  drag = {
    x,
    y,
    focus: layer.contains(document.activeElement) ? document.activeElement : null,
    id: event.pointerId,
    type: event.pointerType,
    el: slider ? el : null,
    before: structuredClone(state),
    moved: false,
  }
  stage.setPointerCapture(event.pointerId)
  if (slider) {
    el.focus({ preventScroll: true })
    showTip(el)
    if (el.dataset.part !== undefined) {
      const i = +el.dataset.part, j = +el.dataset.index
      const { x: ax, y: ay, dx, dy } = pins[i][j]
      drag.offset = [ax - x, ay - y]
      drag.intent = noteDrag(dx, dy, event.shiftKey)
      drag.normal = event.shiftKey ? [0, -1] : [dy, -dx]
    }
  }
})
function track(event) {
  if (event.pointerId !== drag?.id) return
  const { x, y, el, before } = drag
  const [u, v] = here(event)
  if (!drag.moved && Math.hypot(u - x, v - y) < (drag.intent ? 5 : 3)) return
  drag.moved = true
  if (!el) {
    glide(x, y, y - v)
    return
  }
  if (el.dataset.part !== undefined) {
    const i = +el.dataset.part, j = +el.dataset.index
    const initial = before.notes[i][j]
    const { axis, across } = drag.intent(u - x, v - y)
    if (!drag.axis) {
      drag.axis = axis
      invalidate()
    }
    if (axis === 'pitch') {
      moveNote(i, j, initial.time, pitchStep(initial.step, state.notes[i][j].step, across))
    } else {
      const time = sourceFrame
        ? clamp((u + drag.offset[0] - sourceFrame.left) / sourceFrame.width)
        : core.lorien_nearest(i + 1, u + drag.offset[0], v + drag.offset[1])
      if (time >= 0) moveNote(i, j, time, initial.step)
    }
  } else {
    const delta = stacked ? (v - y) / H : (u - x) / W
    setMix(el, el === hub ? before.middle + delta : before.ends + delta * 36 / 25)
  }
}
stage.addEventListener('pointermove', track)
stage.addEventListener('pointerup', (event) => {
  if (drag?.id !== event.pointerId) return
  track(event)
  const { before, moved, el, x, y, journey } = release()
  if (el) {
    remember(before)
    if (!moved && el.dataset.part !== undefined) enterNote(el, x, y)
    else invalidate()
  } else if (journey) {
    if (journey.amount >= .5) arrive(journey)
    else rewind(journey)
  } else if (!moved && mode === 'dot') go('mix')
  else if (!moved && mode === 'mix') {
    const i = sideAt(x, y)
    place[i] = nearestNote(i, x, y)
    enterPart(i, names[i], x, y)
  } else if (!moved && mode === 'detail') go('sources', part)
  else if (!moved && mode === 'voice') magnify(nearestNote(part, x, y), x, y)
})
for (const type of ['pointercancel', 'lostpointercapture']) {
  stage.addEventListener(type, (e) => {
    if (e.pointerId === drag?.id) cancel()
  })
}
function keyEdit(event, el) {
  const key = event.key
  const end = key === 'End', home = key === 'Home'
  const sign = ['ArrowRight', 'ArrowUp'].includes(key)
    ? 1
    : ['ArrowLeft', 'ArrowDown'].includes(key)
    ? -1
    : 0
  if (!(sign || end || home) || drag) return
  event.preventDefault()
  const before = structuredClone(state)
  if (el.dataset.part !== undefined) {
    const i = +el.dataset.part, j = +el.dataset.index
    const note = state.notes[i][j]
    const pitch = key === 'ArrowUp' || key === 'ArrowDown'
    moveNote(
      i,
      j,
      home
        ? 0
        : end
        ? 1
        : note.time + (pitch
          ? 0
          : sign * (mode === 'detail'
            ? (event.shiftKey ? .0025 : .00025)
            : event.shiftKey
            ? .005
            : .025)),
      note.step + (pitch ? sign : 0),
    )
  } else {
    const axis = stacked && (key === 'ArrowDown' || key === 'ArrowUp') ? -1 : 1
    const step = axis * sign * (event.shiftKey ? .01 : .025)
    setMix(el, home ? 0 : end ? 1 : (el === hub ? state.middle : state.ends) + step)
  }
  remember(before)
  showTip(el)
}
document.addEventListener('keydown', (e) => {
  if (roll) {
    cancel()
    if (e.key === 'Escape') {
      e.preventDefault()
      return
    }
  }
  if (e.altKey || e.metaKey || e.ctrlKey) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && !e.shiftKey) {
      e.preventDefault()
      undoEdit()
    }
    return
  }
  const el = e.target
  if (
    e.key === 'Enter' && el.dataset.part !== undefined && el.classList.contains('slider') &&
    (mode === 'voice' || mode === 'mix' || mode === 'detail')
  ) {
    e.preventDefault()
    if (!e.repeat && !drag) enterNote(el)
  } else if (e.key === 'Escape') {
    e.preventDefault()
    if (!e.repeat && (drag || mode !== 'dot' || guide.dataset.open === 'true')) leave()
  } else if (e.key === '?') showGuide(guide.dataset.open !== 'true')
  else if (el.classList.contains('slider') && mode !== 'dot' && /^(Arrow|Home|End)/.test(e.key)) {
    keyEdit(e, el)
  } else if (e.key === 'Home' && el !== curl) {
    e.preventDefault()
    go('dot')
  } else if (e.key === ' ' && !el.closest('button:not(.slider)') && mode !== 'dot') {
    e.preventDefault()
    if (!e.repeat) pressPlay()
  } else if (e.key === 'Enter' && mode === 'dot' && (el === stage || el === document.body)) {
    go('mix')
  }
})
for (const el of document.querySelectorAll('#work button,#work input')) {
  el.addEventListener('focus', () => {
    if (el.matches(':focus-visible')) showTip(el)
    request()
  })
  el.addEventListener('blur', () => {
    if (tooltip === el) hideTip()
    request()
  })
  el.addEventListener('pointerenter', (e) => {
    if (e.pointerType === 'mouse' && !drag && !camera.moving && !curves.moving) showTip(el)
    request()
  })
  el.addEventListener('pointerleave', () => {
    if (tooltip === el && !drag) hideTip()
    request()
  })
}
hub.addEventListener('click', (e) => {
  if (mode === 'dot' && e.detail === 0) go('mix')
})
names.forEach((el, i) =>
  el.onclick = (event) => enterPart(i, el, ...(event.detail ? here(event) : []))
)
curl.addEventListener('input', () => {
  groupedEdit ??= structuredClone(state)
  if (mode === 'sources') changeLevel(curl.valueAsNumber / 100)
  else if (mode === 'detail') {
    moveNote(part, examined, curl.valueAsNumber / 4000, state.notes[part][examined].step)
  } else changeCurl(curl.valueAsNumber / 100, false)
  showTip(curl)
})
curl.addEventListener('change', () => {
  if (groupedEdit) remember(groupedEdit)
  groupedEdit = null
})
$('#flat').onclick = () => preset(0)
$('#round').onclick = () => preset(1)
play.onclick = pressPlay
back.onclick = leave
help.onclick = () => showGuide(guide.dataset.open !== 'true')
undo.onclick = undoEdit
globalThis.addEventListener('blur', cancel)
globalThis.addEventListener('resize', resize)
function leaveView() {
  departure++
  cancel()
  pause()
}
globalThis.addEventListener('lorien:leave', leaveView)
document.addEventListener('visibilitychange', () => {
  if (document.hidden) leaveView()
})
quiet.addEventListener('change', () => {
  request()
})
const feedback = margin({
  core,
  glyph,
  quiet,
  travel,
  request,
  resize,
  storageWarning,
  tip: showTip,
  hideTip,
  describe(id) {
    const node = document.getElementById(id)
    if (id === 'duet') return 'Duet'
    if (id === 'tide' || id === 'ember') return id === 'tide' ? 'Tide' : 'Ember'
    if (id === 'middle') return 'Centre mix'
    if (id === 'start' || id === 'end') return 'Bend'
    return titles[+node.dataset.part] + ' · ' +
      describeNote(+node.dataset.part, +node.dataset.index)
  },
  locate(id) {
    if (id === 'tide' || id === 'ember') {
      const i = Number(id === 'ember')
      enterPart(i, names[i])
    } else if (id.startsWith('note-')) {
      const note = document.getElementById(id)
      enterPart(+note.dataset.part, note)
      focusAfter = note
    } else {
      go('mix')
      focusAfter = id === 'duet' ? hub : document.getElementById(id)
    }
  },
})
transport()
resize()
go('dot', -1, false, 0)
if (location.hash !== '#dot') go('mix', -1, false)
if (!new URLSearchParams(location.search).has('canvas')) {
  accelerate((canvas, painter, kind) => {
    canvas.id = 'ink'
    canvas.setAttribute('aria-hidden', 'true')
    surface.replaceWith(canvas)
    surface = canvas
    paint = painter
    stage.dataset.renderer = kind
    canvas.width = wash.width
    canvas.height = wash.height
    invalidate()
  }).catch(() => {
    stage.dataset.renderer = 'canvas'
  })
}
stage.dataset.renderer ??= 'canvas'
