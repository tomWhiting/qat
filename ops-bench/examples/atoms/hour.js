// The same points as the original spark, held open before they become rows.
// This file runs in the offline study's script scope.
const hour = document.createElement('section')
hour.id = 'hour'
hour.ariaLabel = 'Activity, simulated readings'
hour.hidden = true
hour.innerHTML =
  `<header><output></output><span></span><time></time><button id="rows" aria-label="Unfold all readings" title="Unfold all readings"><svg aria-hidden="true" width="20" height="20" viewBox="0 0 20 20" stroke="currentColor" stroke-linecap="round" fill="none"><path d="M2 4h4m4 0h8M2 10h4m4 0h8M2 16h4m4 0h8"/></svg></button></header>
<input id="scrub" type="range" min="0" step="1" aria-label="Time of reading">
<button id="origin"><span></span><svg aria-hidden="true" width="20" height="20" viewBox="0 0 20 20" stroke="#b5d3ee" stroke-width="1.5" fill="none"><path d="M2 10h15m-6-6 6 6-6 6"/></svg></button>`
document.body.append(hour)
const scrub = hour.querySelector('input'),
  origin = hour.querySelector('#origin'),
  rows = hour.querySelector('#rows')
const visited = new Map()
let activeMeter = null, hourInFrame = false, cursor = null, hotId = '', backToPoint = false
const amount = (u) => soft(near01(.46, .73, u))
function dimensions() {
  const width = Math.min(710, W * .78)
  const height = Math.min(202, H * .30, W * .29)
  const lift = Math.max(0, Math.min(26, (600 - W) / 8))
  return { width, height, lift }
}
function plotPoint(p, i, x, y, r, u) {
  const { width, height, lift } = dimensions(), k = amount(u)
  const [sx, sy] = point(p.e, i, x, y, r)
  const ratio = i / Math.max(1, p.kids.length - 1)
  return [
    lerp(sx, x + width * (ratio - .5), k),
    lerp(sy, y - lift + (.5 - p.kids[i].e.v) * height, k),
  ]
}
function currentReading(p) {
  const id = visited.get(p.e.id)
  return p.kids.find((k) => k.e.id === id) ??
    p.kids.reduce((best, k) => k.e.value > best.e.value ? k : best)
}
function displayPoint(p, i) {
  const selected = p.kids[i]
  if (!selected) return
  visited.set(p.e.id, selected.e.id)
  if (hotId === selected.e.id) return
  hotId = selected.e.id
  const { name, value, unit } = selected.e
  scrub.max = String(p.kids.length - 1)
  scrub.value = String(i)
  scrub.ariaValueText = name + ' · ' + value + ' ' + unit
  hour.querySelector('time').textContent = name
  hour.querySelector('output').textContent = value
  hour.querySelector('header span').textContent = unit
  const source = selected.kids.find((q) => q.e.kind === 'words')
  origin.querySelector('span').textContent = source?.e.text ?? 'Source unavailable'
  origin.disabled = !source
}
function hideHour() {
  if (!activeMeter) return
  activeMeter = null
  cursor = null
  hour.hidden = true
}
Object.assign(hour, {
  plot,
  stepOut,
  endFrame() {
    if (!hourInFrame) hideHour()
    hourInFrame = false
  },
})
function visit(p) {
  if (p.e.kind === 'reading') visited.set(p.up.e.id, p.e.id)
  go(p)
}
function stepOut(h) {
  if (h.e.kind === 'reading' && h.up?.e.kind === 'meter') {
    backToPoint = true
    go(h.up, null, .75)
    return true
  }
  if (h.e.kind === 'meter' && seen(h).s > fit(h) * .88) {
    backToPoint = true
    go(h, null, .75)
    return true
  }
  return false
}
function choose(i) {
  if (!activeMeter) return
  const start = cursor?.at ?? activeMeter.kids.indexOf(currentReading(activeMeter))
  displayPoint(activeMeter, i)
  cursor = { start, at: start, end: i, since: performance.now() }
}
scrub.oninput = () => choose(Number(scrub.value))
scrub.onpointermove = (e) => {
  if (e.pointerType !== 'mouse' || e.buttons || hour.inert || !activeMeter) return
  const b = scrub.getBoundingClientRect()
  const i = Math.round(near01(b.x, b.right, e.clientX) * (activeMeter.kids.length - 1))
  if (i !== Number(scrub.value)) choose(i)
}
function followReading() {
  if (activeMeter) visit(currentReading(activeMeter))
}
scrub.onkeydown = (e) => {
  if (e.key === 'Enter') {
    e.preventDefault()
    followReading()
  }
}
origin.onclick = followReading
rows.onclick = () => {
  if (activeMeter) go(activeMeter, null, 1)
}
function plot(p, x, y, r, u, open, now) {
  const k = amount(u), grow = k * (1 - soft(near01(0, .2, open)))
  const { width, height, lift } = dimensions()
  const points = p.kids.map((_, i) => plotPoint(p, i, x, y, r, u))
  const active = currentReading(p), i = p.kids.indexOf(active)
  let at = i
  if (activeMeter === p && cursor) {
    const f = calm ? 1 : soft(near01(0, 145, now - cursor.since))
    at = cursor.at = lerp(cursor.start, cursor.end, f)
    if (f === 1) cursor = null
  }
  const left = points[Math.floor(at)], right = points[Math.ceil(at)]
  const a = at - Math.floor(at)
  const px = lerp(left[0], right[0], a), py = lerp(left[1], right[1], a)
  g.save()
  g.lineCap = g.lineJoin = 'round'
  g.strokeStyle = '#7fa8cf'
  g.lineWidth = lerp(3.2, 2, k)
  g.beginPath()
  // Each half of a segment retreats into its own reading before the rows separate.
  const reach = .5 * (1 - soft(near01(0, .2, open)))
  for (let j = 1; j < points.length; j++) {
    const [x0, y0] = points[j - 1], [x1, y1] = points[j]
    g.moveTo(x0, y0)
    g.lineTo(lerp(x0, x1, reach), lerp(y0, y1, reach))
    g.moveTo(x1, y1)
    g.lineTo(lerp(x1, x0, reach), lerp(y1, y0, reach))
  }
  g.stroke()
  for (const [x0, y0] of points) {
    const dot = lerp(3.2 * near01(44, 80, r), 3.7, k)
    g.beginPath()
    g.arc(x0, y0, dot, 0, 2 * Math.PI)
    g.fillStyle = '#cfe2f6'
    g.fill()
  }
  const baseline = y - lift + height / 2 + 19
  g.strokeStyle = '#7fa8cf'
  g.lineWidth = 1.25
  g.beginPath()
  g.moveTo(px, py)
  g.lineTo(px, lerp(py, baseline, grow))
  g.lineTo(lerp(px, x - width / 2, grow), lerp(py, baseline, grow))
  g.stroke()
  g.beginPath()
  g.arc(px, py, 7 * grow, 0, 2 * Math.PI)
  g.fillStyle = '#121218'
  g.fill()
  g.lineWidth = 2.5
  g.strokeStyle = '#52d5bc'
  g.stroke()
  if (grow > .01) {
    g.font = '500 ' + 12 * grow + 'px "JetBrains Mono",monospace'
    g.textAlign = 'center'
    g.fillStyle = '#a6b7c9'
    for (const j of [0, points.length - 1]) {
      const q = points[j]
      g.textAlign = j === 0 ? 'left' : 'right'
      g.fillText(p.kids[j].e.name, q[0], lerp(q[1], y - lift - height / 2, grow))
    }
  }
  g.restore()
  if (!grow || Math.abs(x - W / 2) > W * .8 || Math.abs(y - H / 2) > H * .8) return
  hourInFrame = true
  if (activeMeter !== p) {
    activeMeter = p
    cursor = null
    displayPoint(p, i)
  }
  const top = y - lift - height / 2 - 61
  hour.style.width = width + 'px'
  hour.style.height = (height + 144) + 'px'
  hour.style.transform = 'translate(' + (px + (x - width / 2 - px) * grow) + 'px,' +
    (py + (top - py) * grow) + 'px) scale(' + grow + ')'
  scrub.style.top = '46px'
  scrub.style.height = (height + 29) + 'px'
  origin.style.top = (baseline - top + 8) + 'px'
  hour.hidden = false
  hour.inert = !!fly || grow < .995
  if (!hour.inert && backToPoint) {
    backToPoint = false
    scrub.focus({ preventScroll: true })
  }
}
