// One id survives all three roles. A thread seen in a rim, the thread between
// two people, and the space in which its messages can be read.
const $ = (s) => document.querySelector(s)
const canvas = $('canvas'), pen = canvas.getContext('2d')
const hosts = $('#stations'), track = $('#track'), counter = $('#counter'), clock = $('#clock')
const letters = $('#letters'), preview = $('#preview'), pair = $('#pair'), overview = $('#overview')
const quiet = matchMedia('(prefers-reduced-motion: reduce)')
const tau = Math.PI * 2,
  mix = (a, b, t) => a + (b - a) * t,
  clamp = (x) => Math.max(0, Math.min(1, x))
const ease = (x) => x * x * (3 - 2 * x)
const colour = ['#55d7bf', '#ffb17c']
const threads = [...E.values()].filter((e) => e.kind === 'talk')
const records = (t) => t.kids.map((id) => E.get(id))
const peer = (t, name) => t.pair.find((id) => id !== name)
const around = (name) => threads.filter((t) => t.pair.includes(name))
const saved = new Map()
const button = (label, fn) => {
  const el = document.createElement('button')
  el.ariaLabel = label
  el.onclick = fn
  return el
}
const position = (el, x, y) => {
  el.style.left = x + 'px'
  el.style.top = y + 'px'
}
let W, H, slim, thread, who, items, selected, deep = 0, goal = 0, job = 0, previous, travel = 1
let highlight = null, moveFrom = 0, selectedAt = 0, markerTime = 0
const sides = [{}, {}]
let regions = [], pressed, sourceSide = 0
const hit = (e) => {
  if (deep || goal || travel < 1) return
  for (const r of regions) {
    const dx = e.clientX - r.x, dy = e.clientY - r.y
    if (Math.abs(Math.hypot(dx, dy) - r.radius) > 17) continue
    const angle = Math.atan2(dy, dx) - r.a
    if (Math.abs(Math.atan2(Math.sin(angle), Math.cos(angle))) <= r.extent / 2) return r
  }
}
canvas.onpointermove = (e) => {
  const r = hit(e)
  canvas.style.cursor = r ? 'pointer' : ''
  if (highlight !== r?.t) {
    highlight = r?.t
    run()
  }
}
canvas.onpointerleave = () => {
  highlight = null
  run()
}
canvas.onpointerdown = (e) => {
  pressed = hit(e)
}
canvas.onpointercancel = () => {
  pressed = null
}
canvas.onpointerup = (e) => {
  const r = hit(e)
  if (r && r.t === pressed?.t && r.side === pressed.side) r.label.click()
  pressed = null
}
function openThread(next, left, slot) {
  if (thread === next) {
    expand(!goal)
    return
  }
  sourceSide = slot ?? 0
  thread = next
  who = [left, peer(next, left)]
  items = records(next)
  selected = saved.get(next.id)?.index ?? 0
  selectedAt = moveFrom = selected
  pair.textContent = who.join(' · ')
  track.max = items.length - 1
  counter.firstChild.textContent = items.length + ' messages'
  clock.replaceChildren(...[items[0], items.at(-1)].map((e) => {
    const t = document.createElement('time')
    t.textContent = e.name
    return t
  }))
  hosts.replaceChildren()
  for (const [side, name] of who.entries()) {
    const neighbours = around(name), sum = neighbours.reduce((v, t) => v + t.kids.length, 0)
    const ring = neighbours.slice(neighbours.indexOf(thread)).concat(
      neighbours.slice(0, neighbours.indexOf(thread)),
    )
    const home = button(
      name + ', ' + sum + ' messages. ' + (goal ? 'Return to overview' : 'Read conversation'),
      () => expand(!goal),
    )
    home.className = 'home'
    home.style.setProperty('--c', colour[side])
    const heading = document.createElement('strong'),
      total = document.createElement('small'),
      status = document.createElement('span')
    heading.textContent = name
    total.textContent = sum + ' messages'
    status.textContent = E.get(name)?.doing ?? ''
    home.append(heading, total, status)
    hosts.append(home)
    let base = -Math.PI * ring[0].kids.length / sum
    const parts = ring.map((t) => {
      const arc = t.kids.length / sum * tau, mid = base + arc / 2
      base += arc
      const other = peer(t, name)
      const label = button(
        other + ' · ' + t.kids.length + ' messages with ' + name,
        () => openThread(t, side === 0 ? name : other, side),
      )
      label.className = 'peer'
      label.textContent = other
      const count = document.createElement('small')
      count.textContent = t.kids.length
      label.append(count)
      label.onpointerenter = label.onfocus = () => {
        highlight = t
        draw()
      }
      label.onpointerleave = label.onblur = () => {
        highlight = null
        draw()
      }
      hosts.append(label)
      return { t, arc, mid, label, other }
    })
    const old = sides[side]
    const angle = old.name === name ? (old.parts.find((v) => v.t === thread)?.mid ?? 0) : 0
    sides[side] = { home, parts, name, status, turn: angle > Math.PI ? angle - tau : angle }
  }
  letters.replaceChildren(...items.map((e, i) => {
    const el = document.createElement('article'),
      b = document.createElement('b'),
      copy = document.createElement('span')
    const time = button('Locate ' + e.name + ' from ' + e.by, () => select(i, false))
    time.textContent = e.name
    b.textContent = e.by
    copy.textContent = e.text
    el.dataset.id = e.id
    el.style.setProperty('--c', colour[who.indexOf(e.by)])
    el.append(time, b, copy)
    el.onpointerup = () => {
      if (getSelection()?.isCollapsed) select(i, false)
    }
    return el
  }))
  highlight = null
  travel = quiet.matches ? 1 : 0
  select(selected, false)
  if (goal) letters.scrollTop = saved.get(thread.id)?.offset ?? 0
  if (slot != null) sides[slot].home.focus({ preventScroll: true })
  run()
}
function select(i, follow = true) {
  const e = items[i]
  if (!e) return
  if (selected !== i) {
    moveFrom = selectedAt
    markerTime = performance.now()
    selected = i
  }
  track.value = String(i)
  track.ariaValueText = e.name + ' · ' + e.by + ' · ' + (i + 1) + ' of ' + items.length
  preview.querySelector('time').textContent = e.name
  const by = preview.querySelector('.by span')
  by.textContent = e.by + '  →  ' + peer(thread, e.by)
  by.style.color = colour[who.indexOf(e.by)]
  preview.querySelector('.copy').textContent = e.text
  for (const [j, el] of Array.from(letters.children).entries()) {
    i === j ? el.setAttribute('aria-current', 'true') : el.removeAttribute('aria-current')
  }
  if (follow && goal) reveal()
  run()
}
function reveal() {
  const row = letters.children[selected]
  letters.scrollTop = row.offsetTop - (letters.clientHeight - row.offsetHeight) / 2
}
function expand(inward) {
  if (inward === !!goal) return
  goal = Number(inward)
  if (goal) {
    letters.hidden = false
    const s = saved.get(thread.id)
    if (s && s.index === selected) letters.scrollTop = s.offset
    else reveal()
  } else saved.set(thread.id, { index: selected, offset: letters.scrollTop })
  letters.inert = !goal
  preview.inert = !!goal
  ;(inward ? pair : overview).setAttribute('aria-current', 'page')
  ;(inward ? overview : pair).removeAttribute('aria-current')
  counter.firstChild.textContent = goal ? 'Back to map' : items.length + ' messages'
  for (const side of sides) {
    side.home.ariaLabel = side.name + ' · ' + (goal ? 'Return to overview' : 'Read conversation')
  }
  track.focus({ preventScroll: true })
  run()
}
track.oninput = () => select(+track.value)
track.onkeydown = (e) => {
  if (e.key === 'Enter') expand(!goal)
}
track.onpointermove = (e) => {
  if (e.buttons || e.pointerType !== 'mouse' || goal || deep !== 0) return
  const b = track.getBoundingClientRect()
  const i = Math.round(clamp((e.clientX - b.x) / b.width) * (items.length - 1))
  if (i !== selected) select(i)
}
counter.onclick = () => expand(!goal)
overview.onclick = () => expand(false)
pair.onclick = preview.onclick = () => expand(true)
addEventListener('keydown', (e) => {
  if (e.key === 'Escape') expand(false)
  if (!e.defaultPrevented && e.target !== track && ['ArrowLeft', 'ArrowRight'].includes(e.key)) {
    e.preventDefault()
    select(Math.min(items.length - 1, Math.max(0, selected + (e.key === 'ArrowRight' ? 1 : -1))))
  }
})
addEventListener('wheel', (e) => {
  if (e.ctrlKey || letters.contains(e.target) || Math.abs(e.deltaY) < 4) return
  if (!goal && deep === 0 && e.deltaY < 0) expand(true)
  else if (goal && deep === 1 && e.deltaY > 0) expand(false)
}, { passive: true })
function ink(points, col, w = 1) {
  pen.strokeStyle = col
  pen.lineWidth = w
  pen.beginPath()
  for (const [i, [x, y]] of points.entries()) pen[i ? 'lineTo' : 'moveTo'](x, y)
  pen.stroke()
}
function bead(x, y, r, col) {
  pen.fillStyle = col
  pen.beginPath()
  pen.arc(x, y, r, 0, tau)
  pen.fill()
}
function arc(x, y, r, a, b, c, w) {
  pen.beginPath()
  pen.strokeStyle = c
  pen.lineWidth = w
  pen.arc(x, y, r, a, b)
  pen.stroke()
}
function ground(x, y, w, h, turn) {
  const bevel = Math.min(50, w * .16, h * .16), s = turn ? -1 : 1
  pen.save()
  pen.translate(x, y)
  pen.scale(s, 1)
  pen.beginPath()
  pen.moveTo(-w + bevel, -h)
  pen.lineTo(w - bevel, -h)
  pen.lineTo(w, -h + bevel)
  pen.lineTo(w, h - bevel)
  pen.lineTo(w - bevel, h)
  pen.lineTo(-w + bevel, h)
  pen.lineTo(-w, h - bevel)
  pen.lineTo(-w, -h + bevel)
  pen.closePath()
  pen.fillStyle = '#7e93a80b'
  pen.fill()
  pen.strokeStyle = '#7e93a81e'
  pen.lineWidth = 1
  pen.stroke()
  pen.clip()
  for (let i = -Math.floor(w / 21); i <= w / 21; i++) {
    for (let j = -Math.floor(h / 21); j <= h / 21; j++) {
      if (Math.hypot(i, j) * 21 > w * .53) {
        bead(i * 21, j * 21, .8, '#9ab3c029')
      }
    }
  }
  pen.restore()
}
function ring(side, x, y, r, fold) {
  const { home, parts, name, turn, status } = sides[side]
  const c = colour[side], toward = slim ? Math.PI / 2 + side * Math.PI : side * Math.PI
  const start = toward + turn * (1 - ease(travel))
  const open = 1 - fold
  const radius = r * (turn ? 1 : .56 + .44 * ease(travel))
  const pos = (a, d) => [x + Math.cos(a) * d, y + Math.sin(a) * d]
  position(home, x, y)
  home.style.width = radius * 1.28 + 'px'
  home.style.height = radius * 1.28 + 'px'
  home.style.transform = 'translate(-50%,-50%) scale(' + mix(1, .7, fold) + ')'
  home.querySelector('small').hidden = fold > .6
  status.hidden = fold > .25 || radius < Math.max(95, status.textContent.length * 4.6) ||
    !status.textContent
  arc(x, y, radius, 0, tau, '#27313b', 1)
  const names = []
  for (const { t, mid, arc: extent, label } of parts) {
    const selected = t === thread, active = t === highlight
    const a = start + mid
    regions.push({ x, y, radius, a, extent, t, label, side })
    const gap = extent >= tau - .01 ? 0 : Math.min(.2 * extent, 4 / radius)
    const left = a - extent / 2 + gap, right = a + extent / 2 - gap
    const w = (selected || active ? 4 : 2.5) * (.66 + .34 * open)
    const tint = selected || active ? c : c + '9a'
    if (active || selected) arc(x, y, radius, left, right, c + '19', w + 9 * open)
    arc(x, y, radius, left, right, tint, w)
    const ids = t.kids
    for (const [j, id] of ids.entries()) {
      const e = E.get(id), u = left + (right - left) * (j + .5) / ids.length
      const n = radius - 6
      const extent = Math.min(radius * .14, 3 + e.text.length * .23) * open
      const inner = e.by === name ? n - extent : n - extent * .46
      const activeTick = selected && j === Math.round(selectedAt)
      ink(
        [pos(u, n), pos(u, inner)],
        activeTick ? '#f4f4f5' : e.by === name ? c + '95' : '#9eb6ce88',
        activeTick ? 2 : 1,
      )
    }
    const dot = pos(a, radius)
    bead(...dot, selected ? 4 : 3, '#10151b')
    bead(...dot, selected ? 2.7 : 1.5, selected ? '#f1f7ff' : c)
    label.hidden = selected || fold > .82
    if (label.hidden) continue
    const cos = Math.cos(a), sin = Math.sin(a)
    const half = label.offsetWidth / 2
    const shift = slim ? 12 : 25
    const limit = Math.min(half + 6, W / 2)
    // Leave a gap for the connecting track on either side of the count.
    const towardTrack = slim && (side ? -sin : sin) > .72
    const lead = towardTrack
      ? Math.max(68 + half, Math.abs(cos) * (radius + shift + half)) *
        Math.sign(cos)
      : cos * (radius + shift + half)
    const lx = Math.max(limit, Math.min(W - limit, x + lead))
    const ly = y + sin * (radius + shift + (towardTrack ? -8 : 10))
    if (!slim && fold < .5) {
      const a = pos(start + mid, radius + 4), b = pos(start + mid, radius + 14)
      ink([a, b], active ? c : '#687e90', 1)
      bead(...b, active ? 2.6 : 1.6, active ? c : '#99afc2')
    }
    names.push({ label, lx, ly, half })
    label.inert = !!goal
    label.style.transform = 'translate(-50%,-50%) scale(' + open + ')'
    label.style.color = active ? c : ''
  }
  // When two short arcs meet, keep the names in bearing order and make
  // room for both hit areas without changing the angles of the segments.
  names.sort((a, b) => a.ly - b.ly)
  for (let i = 0; i < names.length; i++) {
    const b = names[i]
    for (const a of names.slice(0, i)) {
      if (Math.abs(b.lx - a.lx) >= a.half + b.half + 2) continue
      const space = slim ? 33 : 37
      const push = Math.max(0, space - (b.ly - a.ly)) / 2
      a.ly -= push
      b.ly += push
    }
  }
  for (const n of names) position(n.label, n.lx, n.ly)
}
function draw() {
  if (!items || !W) return
  regions = []
  const t = ease(deep), room = 1 - t
  const h = slim ? Math.max(452, H - 110) : H
  const r = slim ? Math.min(104, W * .233, (h - 258) / 4) : Math.min(W * .126, H * .208, 210)
  const cy = slim ? h * .55 : Math.min(H * .46, H - 196 - r)
  const cx = W / 2
  const gap = slim ? r + Math.min(85, h * .15) : Math.min(W * .262, 434)
  const boardY = mix(cy, slim ? 126 : 136, t)
  const board = slim ? W * .75 : gap * 2 - 2 * r - 36
  const bw = mix(board, Math.min(W * (slim ? .86 : .7), 700), t)
  const trackX = cx - bw / 2, trackY = boardY
  pen.clearRect(0, 0, W, H)
  pen.lineCap = pen.lineJoin = 'round'
  pen.globalAlpha = room
  const centers = []
  for (let side = 0; side < 2; side++) {
    const d = side ? 1 : -1
    const x = mix(cx + (slim ? 0 : gap * d), cx + d * (slim ? W * .33 : Math.min(W * .375, 438)), t)
    const y = mix(cy + (slim ? gap * d : 0), slim ? 67 : 89, t)
    const radius = mix(r, slim ? 23 : 33, t)
    centers.push([x, y, radius])
    ground(x, y, radius + (slim ? 51 : Math.min(95, W * .07)), radius + (slim ? 33 : 67), side)
  }
  pen.globalAlpha = 1
  for (let side = 0; side < 2; side++) {
    const [x, y, radius] = centers[side], sign = side ? 1 : -1
    const endX = cx + sign * bw / 2
    const X = mix(slim ? x : x - sign * radius, x, t)
    const Y = mix(slim ? y - sign * radius : y, y + radius, t)
    const knee = Math.min(24, Math.abs(endX - X) * .5, Math.abs(Y - trackY) * .5)
    const ex = endX
    if (slim && t < .999) {
      const v = mix(Y + (trackY - Y) * .14, trackY, t)
      const q = mix(Math.min(12, Math.abs(trackY - Y) * .2), 0, t)
      const adj = side === 0 ? 1 : -1
      ink(
        [[X, Y], [X, v - adj * q], [X + sign * q, v], [ex - sign * q, v], [ex, v + adj * q], [
          ex,
          trackY,
        ]],
        '#70889c',
        1,
      )
      continue
    }
    ink(
      [[X, Y], [X, Y + Math.sign(trackY - Y) * Math.max(0, Math.abs(trackY - Y) - knee)], [
        X + Math.sign(ex - X) * knee,
        trackY,
      ], [ex, trackY]],
      '#7e93a8',
      1.35,
    )
  }
  ink([[trackX, trackY], [trackX + bw, trackY]], '#74889c', 1)
  position(track, trackX, trackY - 28)
  track.style.width = bw + 'px'
  track.style.height = '56px'
  const step = bw / Math.max(1, items.length - 1)
  // Pull the selected arc out into an ordered line of individual messages.
  const root = sides[sourceSide]
  const facing = (slim ? Math.PI / 2 : 0) + sourceSide * Math.PI + root.turn * (1 - ease(travel))
  const [rx, ry, rad] = centers[sourceSide]
  const start = rad * (root.turn ? 1 : .56 + .44 * ease(travel)) - 6
  const spread = root.parts[0].arc - Math.min(.4 * root.parts[0].arc, 8 / (start + 6))
  const unroll = ease(travel)
  const projected = (i, len) => {
    const a = facing + spread * ((i + .5) / items.length - .5)
    return [
      mix(rx + Math.cos(a) * (start - len), trackX + i * step, unroll),
      mix(
        ry + Math.sin(a) * (start - len),
        trackY + (items[Math.round(i)].by === who[0] ? -len : len),
        unroll,
      ),
    ]
  }
  for (const [i, e] of items.entries()) {
    const sender = who.indexOf(e.by)
    const length = 6 + e.text.length * (slim ? .28 : .45)
    const c = colour[sender]
    const weight = Math.max(0, 1 - Math.abs(i - selectedAt))
    const base = projected(i, 0)
    ink(
      [base, projected(i, mix(Math.min(rad * .14, length * .52), length, unroll))],
      c + (weight > .5 ? 'ff' : 'a3'),
      mix(1, mix(2, 4, weight), unroll),
    )
    bead(...base, 1.8, c)
  }
  const marker = projected(selectedAt, 0)
  bead(...marker, 6, '#111920')
  bead(...marker, 3.8, '#ecf5ff')
  position(clock, trackX, trackY + 30)
  clock.style.width = bw + 'px'
  position(counter, cx, trackY - (slim ? 40 : 58))
  counter.querySelector('svg').style.transform = 'rotate(' + (t * 180) + 'deg)'
  for (const [i, p] of centers.entries()) ring(i, ...p, t)
  const row = letters.children[selected]
  const dest = letters.offsetTop + (row ? row.offsetTop - letters.scrollTop : 0) + 20
  const py = slim ? Math.min(h + 6, cy + gap + r + 57) : cy + r + Math.min(103, H * .105)
  position(preview, cx, mix(py, dest, t))
  preview.style.transform = 'translate(-50%,0) scale(' + room + ')'
  preview.hidden = t === 1
  // Each row has the same origin as its stroke on the line.
  if (!letters.hidden) {
    const left = letters.offsetLeft - letters.offsetWidth / 2
    const seeds = Array.from(
      letters.children,
      (row) => [row, row.offsetLeft, row.offsetTop + row.offsetHeight / 2],
    )
    for (const [i, [el, x, y]] of seeds.entries()) {
      const dx = (trackX + step * i) - (left + x)
      const dy = trackY - letters.offsetTop - y + letters.scrollTop
      el.style.transform = t === 1
        ? 'none'
        : 'translate(' + dx * room + 'px,' + dy * room + 'px) scale(' + t + ')'
    }
    letters.style.maskImage = t === 1 ? '' : 'none'
    letters.style.overflow = t === 1 ? 'auto' : 'hidden'
  }
  if (t === 0 && !goal) letters.hidden = true
  document.body.dataset.depth = t === 1 ? 'space' : t === 0 && travel === 1 ? 'atom' : 'moving'
  canvas.onpaint?.()
}
function frame(now) {
  job = 0
  const dt = Math.min(60, now - (previous ?? now))
  previous = now
  const delta = goal - deep
  deep = quiet.matches ? goal : deep + Math.sign(delta) * Math.min(Math.abs(delta), dt / 620)
  travel = quiet.matches ? 1 : clamp(travel + dt / 530)
  selectedAt = quiet.matches
    ? selected
    : mix(moveFrom, selected, ease(clamp((now - markerTime) / 155)))
  draw()
  if (deep !== goal || travel < 1 || selectedAt !== selected) run()
  else previous = null
}
function run() {
  if (!job) job = requestAnimationFrame(frame)
}
function resize() {
  if (!innerWidth || !innerHeight) return
  W = innerWidth
  H = innerHeight
  slim = W < 790
  const ratio = Math.min(2, devicePixelRatio || 1)
  canvas.width = W * ratio
  canvas.height = H * ratio
  canvas.style.width = W + 'px'
  canvas.style.height = H + 'px'
  pen.setTransform(ratio, 0, 0, ratio, 0, 0)
  run()
}
resize()
openThread(E.get('talk:nova~astra'), 'nova')
overview.setAttribute('aria-current', 'page')
document.fonts.ready.then(run)
addEventListener('resize', resize)
quiet.addEventListener('change', run)
