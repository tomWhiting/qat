// One camera. A change of aim starts a new stretch of the same zoom.
// Keep each pivot in screen coordinates so unwinding also works off-centre.
const stage = document.querySelector('main'), words = document.querySelector('#words')
const calm = matchMedia('(prefers-reduced-motion: reduce)')
const clamp = (n, a = 0, b = 1) => Math.min(b, Math.max(a, n))
const ramp = (a, b, n) => {
  const k = clamp((n - a) / (b - a))
  return k * k * (3 - 2 * k)
}
const colours = [0x55d7bf, 0xffb17c]
const ice = 0xb5d3ee, bg = 0x0f0f14, white = 0xeff7ff
const css = (c) => '#' + c.toString(16).padStart(6, '0')
const blend = (a, b, t) =>
  [16, 8, 0].reduce(
    (n, s) => n + (Math.round((a >> s & 255) * (1 - t) + (b >> s & 255) * t) << s),
    0,
  )
const tau = 2 * Math.PI
const conversation = E.get('talk:nova~astra')
const others = (name) => [...E.values()].filter((t) => t.kind === 'talk' && t.pair.includes(name))
const rings = conversation.pair.map((name, side) => {
  const peers = others(name), total = peers.reduce((n, t) => n + t.kids.length, 0)
  let a = -Math.PI * conversation.kids.length / total
  return {
    name,
    side,
    total,
    parts: peers.map((t) => {
      const start = a
      a += tau * t.kids.length / total
      return { t, start, end: a, peer: t.pair.find((n) => n !== name) }
    }),
  }
})
let surface = document.querySelector('canvas'), paint = paper(surface)
let W, H, dpr, frame = 0, last, level = 0, target = 0
let focus = conversation.kids[0], aim = 'line/' + focus, pointer
const turns = []
let spots = [], byKey = new Map()
const nodes = []
let count = 0
function label(tag, text, x, y, grow = 1, c = null, width = 0) {
  if (grow <= .01 || x < -320 || y < -80 || x > W + 320 || y > H + 80) return
  let el = nodes[count]
  if (!el || el.localName !== tag) {
    const next = document.createElement(tag)
    if (el) el.replaceWith(next)
    else stage.append(next)
    el = nodes[count] = next
  }
  count++
  if (tag === 'article') {
    if (el.dataset.id !== text.id || el.dataset.tone !== String(c)) {
      el.dataset.tone = String(c)
      const time = document.createElement('time'),
        b = document.createElement('b'),
        body = document.createElement('div')
      time.textContent = text.name
      b.textContent = text.by + ' → ' + E.get(text.home).pair.find((n) => n !== text.by)
      b.style.color = css(c)
      body.textContent = text.text
      el.replaceChildren(time, b, body)
      el.dataset.id = text.id
    }
    el.style.width = width + 'px'
  } else if (el.textContent !== text) el.textContent = text
  el.hidden = false
  el.style.color = tag === 'article' || !c ? '' : css(c)
  el.style.transform = 'translate(' + x + 'px,' + y + 'px) translate(-50%,-50%) scale(' + grow + ')'
}
function spot(key, x, y, r, id, group) {
  const p = { key, x, y, r, id, group }
  spots.push(p)
  byKey.set(key, p)
}
function nearest(x, y) {
  let best, d = Infinity
  for (const p of spots) {
    const n = Math.hypot(p.x - x, p.y - y)
    if (n <= p.r && n < d) {
      best = p
      d = n
    }
  }
  return best
}
function bead(x, y, r, c) {
  stroke(x, y, x, y, r * 2, c)
}
function arc(x, y, r, a, b, w, c) {
  if (x + r < 0 || x - r > W || y + r < 0 || y - r > H) return
  const n = Math.ceil((b - a) * Math.sqrt(r * 1.6))
  let u = x + Math.cos(a) * r, v = y + Math.sin(a) * r
  for (let i = 1; i <= n; i++) {
    const angle = a + (b - a) * i / n, xx = x + Math.cos(angle) * r, yy = y + Math.sin(angle) * r
    stroke(u, v, xx, yy, w, c)
    u = xx
    v = yy
  }
}
// The same sequence can sit between the two people or inside either one.
// Only the fixture knows what message an individual mark stands for.
function sequence(key, t, side, x, y, w, amount, room) {
  if (x + w / 2 < -20 || x - w / 2 > W + 20 || y < -room || y > H + room) return
  const pitch = w / (t.kids.length - 1), left = x - w / 2
  const full = ramp(164, 260, pitch) * ramp(160, 240, room)
  const stamp = ramp(58, 77, pitch) * (1 - full) * ramp(92, 116, room)
  stroke(left, y, left + w, y, amount, 0x74889c)
  for (const [i, id] of t.kids.entries()) {
    const u = left + i * pitch
    if (u < -pitch / 2 || u > W + pitch / 2) continue
    const e = E.get(id), upper = e.by === conversation.pair[side]
    const c = colours[upper ? side : 1 - side], sign = upper ? -1 : 1
    const h = Math.min(room * .32, (6 + e.text.length * .43) * clamp(pitch / 17, .35, 2)) * amount
    const active = id === focus
    // Inside a ring, a copy of each tick pulls free of that same message on the rim.
    const rim = amount < 1 && key !== 'line' ? byKey.get('ring' + side + '/' + id) : null
    const px = rim ? u + (rim.x - u) * (1 - amount) : u,
      py = rim ? y + (rim.y - y) * (1 - amount) : y
    stroke(px, py, px, py + sign * h, amount * (active ? 3.6 : 1.8), active ? c : blend(bg, c, .72))
    bead(px, py, amount * (active ? 5 : 1.8), active ? white : c)
    if (!rim) spot(key + '/' + id, u, y, Math.max(21, Math.min(86, pitch * .9 + 18)), id, key)
    label('time', e.name, u, y - sign * 21, stamp)
    label('span', e.by, u, y - sign * 41, stamp, c)
    const width = Math.min(320, pitch * .85, W - 34)
    if (active && u >= 0 && u <= W && y >= 0 && y <= H && full > 0) {
      // The preview moves with its own mark. Never replace it with a second copy.
      const centred = clamp(u, width / 2 + 12, W - width / 2 - 12)
      const dest = clamp(y - sign * 78, 94, H - 92)
      if (!detail || key === byKey.get(aim)?.group) {
        detail = { x: centred, y: dest, width, c, t: full }
      }
    } else if (!active && u >= width / 2 && u <= W - width / 2) {
      label('article', e, u, y - sign * 78, full, c, width)
    }
  }
}
function person({ name, side, total, parts }, x, y, r, open, vertical) {
  if (x + r < -80 || x - r > W + 80 || y + r < -80 || y - r > H + 80) return
  const c = colours[side]
  const inside = ramp(Math.min(214, W * .26), Math.min(296, W * .50), r)
  const small = 1 - ramp(0, .5, inside)
  const direction = (vertical ? Math.PI / 2 : 0) + side * Math.PI
  const key = 'ring' + side
  const rows = r * 1.10 / parts.length
  spot(key, x, y, Math.max(24, r * .82), null, key)
  label('strong', name, x, y - 12 * open - r * .62 * inside, open, c)
  label('small', total + ' messages', x, y + 16 * open, open * small)
  label('span', E.get(name).doing, x, y + 38, small * ramp(100, 145, r), 0x9aaaba)
  for (const [index, { t, start, end, peer }] of parts.entries()) {
    const gap = Math.min((end - start) * .18, 4 / r)
    const a = direction + start + gap, b = direction + end - gap, mid = (a + b) / 2
    const chosen = t.kids.includes(focus)
    const tint = blend(ice, chosen ? c : blend(bg, c, .65), open)
    arc(x, y, r, a, b, (chosen ? 4 : 2.4) * open, tint)
    for (const [i, id] of t.kids.entries()) {
      const angle = a + (b - a) * (i + .5) / t.kids.length
      const v = Math.cos(angle), u = Math.sin(angle)
      const e = E.get(id)
      const len = Math.min(r * .14, (3 + e.text.length * .23) * (e.by === name ? 1 : .46))
      const start = r - 6 * open
      const px = x + v * start, py = y + u * start
      stroke(
        px,
        py,
        px - v * len,
        py - u * len,
        (focus === id ? 2.3 : 1) * open,
        focus === id ? white : e.by === name ? tint : 0x748599,
      )
      spot(key + '/' + id, px, py, Math.max(19, Math.min(r * .15, 50)), id, key)
      if (id === focus && aim === key + '/' + id && r > 360) {
        const width = Math.min(288, W - 32)
        detail = {
          x: clamp(px - v * (width / 2 + 36), width / 2 + 12, W - width / 2 - 12),
          y: clamp(py - u * 96, 90, H - 76),
          width,
          c: e.by === name ? c : colours[1 - side],
          t: ramp(360, 640, r),
        }
      }
    }
    const dx = Math.cos(mid), dy = Math.sin(mid)
    bead(x + r * dx, y + r * dy, (chosen ? 3 : 2) * open, chosen ? white : c)
    if (t !== conversation) {
      const offset = vertical ? 18 : 35
      const lx = clamp(x + (r + offset + 24) * dx, 38, W - 38), ly = y + (r + offset) * dy
      if (x + r * dx > 0 && x + r * dx < W) {
        label(
          'span',
          peer + '  ' + t.kids.length,
          lx,
          ly,
          open * (1 - ramp(1.35, 2.3, scale)),
          chosen ? c : null,
        )
        if (scale < 1.6) {
          const mark = byKey.get(key + '/' + t.kids[Math.floor(t.kids.length / 2)])
          spot(key + '-' + peer, lx, ly, 31, mark.id, key)
          spots.at(-1).via = mark
        }
      }
    }
    if (inside > 0) {
      const sy = y + (index - (parts.length - 1) / 2) * rows
      const length = r * 1.08 * inside
      label('span', peer, x - r * .53, sy, inside)
      sequence(key + '-' + index, t, side, x + r * .20, sy, length, inside, rows)
    }
  }
}
let scale, detail, baseRadius
function view(z) {
  const s = z < 0 ? ramp(-1, 0, z) : 2 ** z
  let x = W / 2, y = H / 2
  for (let i = 0; i < turns.length && turns[i].z < z; i++) {
    const p = turns[i], k = 2 ** (Math.min(turns[i + 1]?.z ?? z, z) - p.z)
    x = p.x + (x - p.x) * k
    y = p.y + (y - p.y) * k
  }
  return { x, y, s }
}
function render() {
  if (!W || !H) return
  used = count = 0
  spots = []
  byKey = new Map()
  detail = null
  const { x, y, s } = view(level)
  scale = s
  const vertical = W < 790, open = ramp(.1, .96, s)
  const radius = vertical
    ? Math.min(103, W * .232, (H - 356) / 4)
    : Math.min(W * .126, H * .19, 206)
  const gap = vertical ? radius + Math.min(86, H * .105) : Math.min(W * .265, 448)
  baseRadius = Math.max(1, radius)
  const r = baseRadius * s
  const w = (vertical ? W * .75 : 2 * (gap - radius) - 36) * s
  const cy = y - (vertical ? H * .025 : H * .045) * s
  if (s > 0) {
    for (const ring of rings) {
      const d = ring.side ? 1 : -1
      const rx = x + (vertical ? 0 : d * gap * s), ry = cy + (vertical ? d * gap * s : 0)
      const end = x + d * w / 2
      if (vertical) {
        const a = ry - d * r, b = (a * 3 + cy) / 4
        stroke(x, a, x, b, open, 0x718497)
        stroke(x, b, end, b, open, 0x718497)
        stroke(end, b, end, cy, open, 0x718497)
      } else stroke(rx - d * r, cy, end, cy, open, 0x718497)
      person(ring, rx, ry, r, open, vertical)
    }
    sequence('line', conversation, 0, x, cy, w, open, H * .5)
    const more = open * (1 - ramp(1.2, 2.25, s))
    label(
      'span',
      conversation.kids.length + ' messages',
      x,
      cy - (vertical ? Math.min(43, H * .052) : 58) * s,
      more,
    )
    label(
      'time',
      E.get(conversation.kids[0]).name,
      x - w / 2 + 16 * s,
      cy + (vertical ? 36 : 49) * s,
      more,
    )
    label(
      'time',
      E.get(conversation.kids.at(-1)).name,
      x + w / 2 - 16 * s,
      cy + (vertical ? 36 : 49) * s,
      more,
    )
    const e = E.get(focus)
    const side = Number(aim.startsWith('ring1'))
    const tone = colours[e.by === conversation.pair[side] ? side : 1 - side]
    const t = detail?.t ?? 0
    const x0 = W / 2, y0 = H - (vertical ? 66 : 92), width = Math.min(540, W * .86)
    label(
      'article',
      e,
      detail ? x0 + (detail.x - x0) * t : x0,
      detail ? y0 + (detail.y - y0) * t : y0,
      open,
      detail?.c ?? tone,
      detail ? width + (detail.width - width) * t : width,
    )
  }
  bead(W / 2, H / 2, 6 * (1 - ramp(0, .11, s)), ice)
  for (let i = count; i < nodes.length; i++) nodes[i].hidden = true
  document.getElementById('tip').style.transform = 'scale(' + (1 - ramp(0, .8, Math.abs(level))) +
    ')'
  stage.dataset.level = String(level)
  stage.dataset.at = focus
  stage.dataset.settled = String(level === target)
  paint()
}
function choose(p) {
  if (!p) return
  aim = p.key
  if (p.id) focus = p.id
  const e = E.get(focus)
  const text = p.id
    ? e.name + ' ' + e.by + ' · ' + e.text
    : conversation.pair[Number(aim.slice(-1))]
  if (words.textContent !== text) words.textContent = text
}
function step(now) {
  frame = 0
  const dt = Math.min(48, now - (last ?? now - 16))
  last = now
  level = calm.matches ? target : level + (target - level) * (1 - Math.exp(-dt / 91))
  if (Math.abs(target - level) < .0005) level = target
  if (level <= 0 && target <= 0) turns.length = 0
  render()
  if (level !== target) run()
  else last = undefined
}
function run() {
  if (!frame) frame = requestAnimationFrame(step)
}
function zoom(delta, p) {
  let limit = 5
  if (delta > 0 && level >= 0) {
    if (target < level) target = level
    const anchor = p?.via ?? p ?? byKey.get(aim)?.via ?? byKey.get(aim) ??
      byKey.get('line/' + focus)
    if (!anchor) return
    if (!anchor.id) {
      limit = Math.max(level, Math.log2(Math.max(1, Math.min(355, W * .53, H * .38) / baseRadius)))
    }
    while (turns.length && turns.at(-1).z >= level) turns.pop()
    const lastTurn = turns.at(-1)
    if (lastTurn?.key !== anchor.key) {
      if (level > 0) target = level
      if (turns.length >= 128) return
      turns.push({ x: anchor.x, y: anchor.y, z: level, key: anchor.key })
    }
    choose(anchor)
  }
  target = clamp(target + delta, -1, level < 0 ? 0 : limit)
  if (delta < 0) {
    while (turns.length && turns.at(-1).z >= Math.max(level, target)) turns.pop()
  }
  run()
}
function install(canvas, painter, renderer) {
  surface.replaceWith(canvas)
  surface = canvas
  paint = painter
  stage.dataset.renderer = renderer
  size()
}
function size() {
  if (!innerWidth || !innerHeight) return
  const changed = W && ((W < 790) !== (innerWidth < 790))
  if (changed) {
    turns.length = 0
    level = target = 0
  } else {
    for (const p of turns) {
      p.x *= innerWidth / W
      p.y *= innerHeight / H
    }
  }
  W = innerWidth
  H = innerHeight
  dpr = Math.min(devicePixelRatio, 2)
  surface.width = Math.round(W * dpr)
  surface.height = Math.round(H * dpr)
  render()
}
function hover(x, y) {
  const p = nearest(x, y)
  if (p && p.key !== aim) {
    choose(p)
    run()
  }
}
const fingers = new Map()
let spread = 0
stage.onpointerdown = (e) => {
  fingers.set(e.pointerId, e)
  stage.setPointerCapture(e.pointerId)
}
stage.onpointermove = (e) => {
  if (fingers.has(e.pointerId)) fingers.set(e.pointerId, e)
  if (fingers.size === 2) {
    const [a, b] = fingers.values(),
      distance = Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY)
    if (spread && distance) {
      zoom(
        Math.log2(distance / spread),
        nearest((a.clientX + b.clientX) / 2, (a.clientY + b.clientY) / 2),
      )
    }
    spread = distance
  } else hover(e.clientX, e.clientY)
}
stage.onpointercancel = stage.onpointerup = stage.onlostpointercapture = (e) => {
  fingers.delete(e.pointerId)
  spread = 0
}
addEventListener('wheel', (e) => {
  e.preventDefault()
  if (!e.deltaY) return
  if (
    !pointer || Math.hypot(e.clientX - pointer.x, e.clientY - pointer.y) > 6 || level <= 0
  ) {
    const hovered = nearest(e.clientX, e.clientY)
    pointer = { x: e.clientX, y: e.clientY, key: (hovered?.via ?? hovered)?.key }
  }
  const factor = e.ctrlKey ? .024 : e.deltaMode ? .12 : .0035
  const delta = clamp(-e.deltaY * factor, -.7, .7)
  // Reverse from the visible scale. Do not overshoot the overview on a reversal.
  if (delta < 0 && target > level) target = Math.max(level, Math.min(target, -delta))
  zoom(delta, byKey.get(pointer.key))
}, { passive: false })
addEventListener('keydown', (e) => {
  if (e.altKey || e.metaKey || e.ctrlKey) return
  const p = byKey.get(aim)
  if (e.key === 'Escape') target = level > 0 ? 0 : -1
  else if (['+', '=', '-', '_'].includes(e.key)) zoom(['-', '_'].includes(e.key) ? -.5 : .5, p)
  else if (['ArrowLeft', 'ArrowRight'].includes(e.key)) {
    const group = spots.filter((q) => q.group === (p?.group ?? 'line') && q.id)
    if (group.length) {
      choose(group[clamp(group.indexOf(p) + (e.key === 'ArrowLeft' ? -1 : 1), 0, group.length - 1)])
    }
  } else if (e.key === 'Tab' && level >= 0) {
    const choices = spots.filter((q) =>
      q.x > 0 && q.x < W && q.y > 0 && q.y < H &&
      (!q.id || q.group === 'line' && q.id === focus ||
        q.group.includes('-') && q.id.endsWith('/0'))
    )
    const i = choices.indexOf(p) + (e.shiftKey ? -1 : 1)
    if (!choices[i]) return
    choose(choices[i])
  } else return
  e.preventDefault()
  run()
})
addEventListener('resize', size)
stage.dataset.renderer = 'canvas'
size()
if (!location.search.includes('canvas')) accelerate(install).catch((error) => console.warn(error))
