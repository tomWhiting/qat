// Sound and time share the dot at zero. Each drawing runs in both directions.
const main = document.querySelector('main')
const reading = document.querySelector('output')
const ticks = [...document.querySelectorAll('small')]
const hint = document.querySelector('p')
const calm = matchMedia('(prefers-reduced-motion: reduce)')
const clamp = (t, lo = 0, hi = 1) => Math.max(lo, Math.min(hi, t))
const mix = (a, b, k) => a + (b - a) * k
function ease(t) {
  const u = clamp(t)
  return u * u * (3 - 2 * u)
}
const blue = 0xb5d3ee, mint = 0x66deca, peach = 0xffb487, white = 0xf7fbff
const tint = (a, b, t) =>
  [16, 8, 0].reduce((c, s) => c + (Math.round(mix(a >> s & 255, b >> s & 255, t)) << s), 0)
let surface = document.querySelector('canvas'), paint = paper(surface)
let W, H, dpr, x, y, span
let sign = 1, depth = 0, goal = 1, frame = 0, last = 0
let sample = 21, minute = 30
function label(el, value, px, py, scale) {
  if (el.textContent !== value) el.textContent = value
  el.style.transform = 'translate(' + px + 'px,' + py + 'px) translateX(-50%) scale(' + scale + ')'
  el.ariaHidden = String(scale === 0)
}

// Synthetic peaks in 10 ms windows. At glyph size their four maxima are 4,18,12,6.
// deno-fmt-ignore
const peaks = [
  1,1,2,3,4,3,2,1,1,2,4,3,2,1,1,2,
  5,11,16,14,17,18,15,12,8,9,6,4,3,2,1,1,
  2,3,5,9,12,10,9,11,7,6,4,3,5,4,2,1,
  1,1,2,4,5,6,4,5,3,2,3,2,1,1,1,1
]
const levels = [peaks]
for (let n = 0; n < 4; n++) {
  const finer = levels[n]
  levels.push(
    Array.from({ length: finer.length / 2 }, (_, i) => Math.max(finer[i * 2], finer[i * 2 + 1])),
  )
}
function sound(g, zoom) {
  // Each child starts at its parent's centre, with exactly its parent's height.
  const step = Math.min(3, Math.floor(zoom * 4))
  const open = ease(zoom * 4 - step)
  const group = 16 >> step, count = 64 / group
  const width = (n) => 36 * g + (span - 36) * ((n - 4) / 60) ** .78
  const wide = mix(width(count), width(count * 2), open)
  const height = g * mix(72, Math.min(232, .38 * H), ease(zoom))
  const weight = mix(12, mix(6, clamp(span / 64 * .57, 2.2, 7), zoom), g)
  const detail = ease((zoom - .75) / .25)
  const px = (i, n, w) => x + (i / (n - 1) - .5) * w
  for (let i = 0; i < count; i++) {
    const start = i * group
    const h = levels[4 - step][i]
    for (let side = 0; side < 2; side++) {
      const k = start + side * group / 2
      const at = mix(px(i, count, wide), px(2 * i + side, count * 2, wide), open)
      const r = mix(h, levels[3 - step][2 * i + side], open) * height / 36
      const colour = tint(blue, mint, g)
      stroke(at, y - r, at, y + r, weight, tint(colour, white, k === sample ? detail : 0))
      if (!open) break
    }
  }
  const sx = px(sample, 64, span)
  const foot = y + height / 2 + 26
  label(
    reading,
    sample * 10 + ' ms  ·  ' + Math.round(peaks[sample] / 18 * 100) + '% peak',
    clamp(sx, 78, W - 78),
    mix(y + peaks[sample] * height / 36, foot, detail),
    detail,
  )
  for (const el of ticks) label(el, '', x, y, 0)
}

const tau = 2 * Math.PI
const stamp = (i) =>
  '0' + Math.floor((210 + i) / 60) + ':' + String((210 + i) % 60).padStart(2, '0')
function clock(g, zoom) {
  const dial = ease(zoom * 2.35), flat = ease((zoom - .33) / .67)
  const ink = tint(blue, peach, g)
  const radius = mix(36, Math.min(span / tau, 112, H * .22), dial) * g
  const thick = mix(12, mix(5.8, 2, dial), g)
  // Split at six o'clock. Keep twelve in the middle and relax the curvature to zero.
  const arc = tau * (1 - flat), length = mix(tau * radius, span, flat)
  function point(f, inset = 0) {
    const a = (f - .5) * arc
    if (!arc) return [x + (f - .5) * length, y + inset]
    const r = length / arc
    return [
      x + (r - inset) * Math.sin(a),
      y + r * (2 * Math.sin(a / 2) ** 2 - Math.sin(arc / 4) ** 2) + inset * Math.cos(a),
    ]
  }
  const gap = .072 * (1 - dial)
  // Two halves of the open history rim meet at its index.
  for (const [lo, hi] of [[0, .5 - gap], [.5 + gap, 1]]) {
    let p = point(lo)
    for (let i = 1; i <= 72; i++) {
      const next = point(mix(lo, hi, i / 72))
      stroke(...p, ...next, thick, tint(ink, 0x8594aa, flat))
      p = next
    }
  }
  for (let i = 0; i <= 60; i++) {
    const h = i === 30 ? mix(8 * g, 22, dial) : dial * (i % 15 === 0 ? 22 : i % 5 === 0 ? 14 : 6)
    if (h) stroke(...point(i / 60), ...point(i / 60, h), i === 30 ? thick : 1.7 * dial, ink)
  }
  // The short hand folds along the minute hand. Both end in the reading tick.
  const f = minute / 60
  const hand = (210 + minute) / 720
  const bearing = mix(hand, f - .5 + Math.round(hand - (f - .5)), ease(zoom * 2))
  const hub = point(f, mix(radius, 32, flat))
  const tip = point(f, mix(radius * .37, 0, dial))
  const size = radius * .5 * (1 - ease(zoom * 2))
  stroke(
    ...hub,
    hub[0] + Math.sin(bearing * tau) * size,
    hub[1] - Math.cos(bearing * tau) * size,
    thick,
    ink,
  )
  stroke(...hub, ...tip, thick, tint(ink, white, dial))
  const detail = ease((flat - .56) / .44)
  label(reading, stamp(minute), tip[0], tip[1] - 36 * detail, detail)
  ticks.forEach((el, i) => {
    const p = point(i / 2, 36)
    label(el, stamp(i * 30), p[0], p[1], detail)
  })
}
function draw() {
  used = 0
  const d = Math.abs(depth)
  const g = ease(d), zoom = clamp(d - 1)
  if (depth >= 0) sound(g, zoom)
  else clock(g, zoom)
  hint.style.transform = 'scale(' + (1 - ease(zoom * 2)) + ')'
  main.style.cursor = zoom === 1 ? 'ew-resize' : 'default'
  main.dataset.zoom = d.toFixed(4)
  main.dataset.study = depth < 0 ? 'time' : 'sound'
  paint()
}
function resize() {
  W = innerWidth
  H = innerHeight
  dpr = Math.min(devicePixelRatio, 2)
  x = W / 2
  y = H * .455
  span = Math.min(820, W * .79, W - 60)
  surface.width = Math.round(W * dpr)
  surface.height = Math.round(H * dpr)
  draw()
}
function install(canvas, painter, renderer) {
  surface.replaceWith(canvas)
  surface = canvas
  paint = painter
  document.body.dataset.renderer = renderer
  resize()
}
function tick(now) {
  const dt = Math.min(48, now - last)
  last = now
  const distance = goal - depth
  const move = Math.min(.0037 * dt, Math.abs(distance) * (1 - Math.exp(-dt / 75)))
  const next = depth + Math.sign(distance) * move
  depth = calm.matches || Math.abs(distance) < .001 ? goal : depth * next < 0 ? 0 : next
  draw()
  frame = depth === goal ? 0 : requestAnimationFrame(tick)
}
function go(z) {
  goal = sign * clamp(z, 0, 2)
  if (!frame) {
    last = performance.now()
    frame = requestAnimationFrame(tick)
  }
}
function choose(s) {
  if (sign === s) return
  sign = s
  document.querySelector('#wave').ariaPressed = String(s === 1)
  document.querySelector('#time').ariaPressed = String(s === -1)
  go(1)
}
document.querySelector('#wave').onclick = () => choose(1)
document.querySelector('#time').onclick = () => choose(-1)
const closer = () => go(Math.floor(Math.abs(goal) + .001) + 1)
const back = () => go(Math.ceil(Math.abs(goal) - .001) - 1)
document.querySelector('#in').onclick = closer
document.querySelector('#out').onclick = back
addEventListener('keydown', (e) => {
  if (e.metaKey || e.ctrlKey || e.altKey) return
  if (['+', '=', 'ArrowUp'].includes(e.key)) closer()
  else if (['-', 'ArrowDown', 'Escape'].includes(e.key)) back()
  else if (['ArrowLeft', 'ArrowRight'].includes(e.key)) {
    const step = e.key === 'ArrowLeft' ? -1 : 1
    if (Math.abs(depth) < 2) choose(-step)
    else {
      if (depth > 0) sample = clamp(sample + step, 0, 63)
      else minute = clamp(minute + step, 0, 60)
      draw()
    }
  } else return
  e.preventDefault()
})
main.addEventListener('wheel', (e) => {
  e.preventDefault()
  const k = e.ctrlKey ? .018 : e.deltaMode === 1 ? .06 : .0026
  go(Math.abs(goal) - e.deltaY * k)
}, { passive: false })
function inspect(px) {
  if (Math.abs(depth) !== 2) return
  const f = clamp((px - x) / span + .5)
  const next = Math.round(f * (depth > 0 ? 63 : 60))
  if (next === (depth > 0 ? sample : minute)) return
  if (depth > 0) sample = next
  else minute = next
  draw()
}
let drag
main.onpointerdown = (e) => {
  main.setPointerCapture(e.pointerId)
  drag = { x: e.clientX, y: e.clientY, z: Math.abs(goal) }
}
main.onpointermove = (e) => {
  if (!drag) {
    const near = Math.abs(e.clientX - x) <= span / 2 + 12 &&
      Math.abs(e.clientY - y) < (depth < 0 ? 60 : Math.min(140, H * .19 + 16))
    if (e.pointerType === 'mouse' && near) inspect(e.clientX)
    return
  }
  if (!drag.axis && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) > 4) {
    drag.axis = Math.abs(e.clientY - drag.y) > Math.abs(e.clientX - drag.x) ? 'zoom' : 'read'
  }
  if (drag.axis === 'zoom') go(drag.z + (drag.y - e.clientY) / Math.min(H * .3, 220))
  if (drag.axis === 'read') inspect(e.clientX)
}
main.onlostpointercapture = () => drag = null
addEventListener('resize', resize)
install(surface, paint, 'canvas')
go(1)
if (!location.search.includes('canvas')) accelerate(install).catch((error) => console.warn(error))
