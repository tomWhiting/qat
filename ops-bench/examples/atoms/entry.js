// In this edition each step keeps the point we went through. Only the two
// sides of the crossing need drawing. A return uses the same path backwards.
const nav = $('nav')
const make = (tag, cls, text = '') => {
  const el = document.createElement(tag)
  el.className = cls
  el.textContent = text
  return el
}
const sky = make('div', 'plane sky')
sky.append(canvas, hosts, counter, track, clock, preview)
document.body.prepend(sky)
const dot = make('div', 'plane')
const seed = button('Open messages', () => go({ kind: 'map', el: sky, title: 'Messages' }, seed))
seed.id = 'seed'
dot.append(seed)
sky.before(dot)
const path = [{ kind: 'dot', el: dot, title: 'Origin' }]
const here = () => path.at(-1)
const point = (el, f = .5) => {
  const b = el.getBoundingClientRect()
  return [b.x + f * b.width, b.y + b.height / 2]
}
let flight
function trail() {
  const onMap = here().kind === 'map'
  const back = button('Back to ' + path.at(-2)?.title, () => leave())
  back.textContent = path.at(-2)?.title
  const current = make('button', '', here().title)
  current.setAttribute('aria-current', 'page')
  current.disabled = true
  if (onMap) nav.replaceChildren(overview, pair)
  else if (here().kind === 'dot') nav.replaceChildren()
  else nav.replaceChildren(back, current)
}
function depth() {
  document.body.dataset.depth = flight ? 'moving' : here().kind === 'map' ? 'atom' : here().kind
}
function show(p) {
  p.el.hidden = false
  p.el.inert = true
  if (p.el === sky) draw()
  p.wake?.()
  if (p.kind === 'dialogue') {
    p.roll.scrollTop = p.offset ?? 0
    if (p.offset == null) p.locate(p.at)
  }
}
function go(p, from, anchor = () => point(from)) {
  if (flight) return
  p.from = from
  p.anchor = anchor
  if (p.kind === 'person') person(p)
  if (p.kind === 'dialogue') dialogue(p)
  path.push(p)
  show(p)
  cross(0, 1)
}
function leave() {
  if (flight) {
    flight.direction = -1
    return
  }
  if (path.length === 1) return
  show(path.at(-2))
  cross(1, -1)
}
function cross(fraction, direction) {
  const inside = here(), outside = path.at(-2)
  if (outside.roll && direction > 0) outside.offset = outside.roll.scrollTop
  const [x, y] = inside.anchor?.() ?? point(seed)
  outside.el.inert = inside.el.inert = true
  const accent = inside.tint || '#b5d3ee'
  const rim = make('div', 'rim')
  rim.style.cssText = 'position:fixed;pointer-events:none;border-radius:100%;border:2px solid ' +
    accent + ';z-index:1'
  document.body.append(rim)
  nav.inert = true
  const root = inside.kind === 'map'
  const orbit = inside.el.querySelector('.orbit')
  const enteringRing = orbit && outside.el === sky
  const startRadius = enteringRing ? regions.find((r) => r.side === inside.side).radius : 6.5
  const fullRadius = orbit?.offsetWidth * 711 / 1440
  if (enteringRing || root) rim.hidden = true
  const transcript = inside.roll?.firstElementChild
  const spine = transcript
    ? transcript.getBoundingClientRect().left +
      parseFloat(getComputedStyle(transcript, '::before').left)
    : 0
  const particles = []
  const title = inside.el.querySelector('h1')
  const nameY = title ? H / 2 - point(title)[1] : 0
  if (enteringRing) {
    const o = orbit.getBoundingClientRect()
    for (const r of regions.filter((r) => r.side === inside.side)) {
      const group = inside.el.querySelector('[data-thread="' + r.t.id + '"]')
      const gap = Math.min(.2 * r.extent, 4 / r.radius)
      for (const [i, bar] of Array.from(group.querySelectorAll('i')).entries()) {
        const u = r.a + (r.extent - 2 * gap) * ((i + .5) / r.t.kids.length - .5)
        const b = bar.getBoundingClientRect()
        const l = (r.radius - 6) * fullRadius / r.radius
        const own = E.get(r.t.kids[i]).by === inside.name
        particles.push([
          bar,
          o.x + o.width / 2 + l * Math.cos(u) - b.x - b.width / 2,
          o.y + o.height / 2 + l * Math.sin(u) - (own ? b.bottom : b.y),
          Math.atan2(
            Math.sin(u + (own ? -Math.PI / 2 : Math.PI / 2)),
            Math.cos(u + (own ? -Math.PI / 2 : Math.PI / 2)),
          ),
        ])
      }
    }
  }
  flight = { direction }
  let last = performance.now()
  function step(now) {
    fraction = quiet.matches
      ? Number(flight.direction > 0)
      : clamp(fraction + flight.direction * (now - last) / 680)
    last = now
    const t = ease(fraction)
    const cx = mix(x, W / 2, t), cy = mix(y, H / 2, t)
    const extent = Math.hypot(W, H) * .52
    const radius = enteringRing
      ? mix(startRadius, fullRadius, t) + mix(4, extent - fullRadius, ease(clamp((t - .42) / .58)))
      : mix(startRadius, extent, t * t)
    if (transcript) {
      transcript.style.transform = 'translateX(' + ((W / 2 - spine) * (1 - t * t)) + 'px)'
    }
    for (const [bar, dx, dy, angle] of particles) {
      bar.style.transform = 'translate(' + dx * (1 - t) + 'px,' + dy * (1 - t) +
        'px) translateY(var(--shift)) rotate(' + angle * (1 - t) + 'rad)'
    }
    if (enteringRing) {
      inside.el.style.setProperty('--amount', String(t))
      title.style.transform = 'translateY(' + nameY * (1 - t) + 'px) scale(' +
        mix(startRadius / fullRadius < .4 ? 2.2 : 1.65, 1, t) + ')'
    }
    const zoom = enteringRing ? mix(1, fullRadius / startRadius, t) : 1 + t * 3
    outside.el.style.transform = 'translate(' + (cx - x * zoom) + 'px,' + (cy - y * zoom) +
      'px) scale(' + zoom + ')'
    const grow = enteringRing
      ? mix(startRadius / fullRadius, 1, t)
      : root
      ? mix(.008, 1, t)
      : mix(.075, 1, Math.sqrt(t))
    inside.el.style.transform = 'translate(' + (cx - W * grow / 2) + 'px,' + (cy - H * grow / 2) +
      'px) scale(' + grow + ')'
    inside.el.style.clipPath = root ? '' : 'circle(' + radius / grow + 'px at 50% 50%)'
    if (root) {
      outside.el.style.transform = 'translate(' + (cx - x * (1 - t)) + 'px,' + (cy - y * (1 - t)) +
        'px) scale(' + (1 - t) + ')'
    }
    position(rim, cx - radius, cy - radius)
    rim.style.width = rim.style.height = 2 * radius + 'px'
    if (fraction !== Number(flight.direction > 0)) {
      requestAnimationFrame(step)
      return
    }
    rim.remove()
    for (const p of [inside, outside]) {
      p.el.style.transform = p.el.style.clipPath = ''
      p.el.hidden = true
    }
    if (fraction) outside.sleep?.()
    if (!fraction) {
      path.pop()
      if (inside.el !== sky) inside.el.remove()
    }
    const p = here()
    p.el.hidden = p.el.inert = false
    flight = null
    nav.inert = false
    trail()
    depth()
    const focus = fraction ? p.focus ?? track : inside.from
    focus.focus({ preventScroll: true })
  }
  depth()
  step(last)
}
function seePerson(name, from, tint, side) {
  go({ kind: 'person', name, title: name, tint, side }, from)
}
function seeThread(t, first, i, from, anchor, tint = colour[0]) {
  go(
    { kind: 'dialogue', t, first, at: i, title: first + ' · ' + peer(t, first), tint },
    from,
    anchor,
  )
}
function person(p) {
  const el = p.el = make('section', 'plane person')
  const orbit = make('div', 'orbit'), friends = make('div', 'friends')
  const rim = make('canvas', 'surround')
  const echo = make('div', 'echo')
  el.style.setProperty('--self', p.tint)
  el.ariaLabel = p.name
  el.tabIndex = -1
  p.focus = el
  el.append(orbit, echo)
  orbit.append(rim, friends)
  friends.append(make('h1', '', p.name))
  const peers = around(p.name)
  const total = peers.reduce((a, t) => a + t.kids.length, 0)
  const ctx = rim.getContext('2d')
  rim.height = rim.width = 1440
  const other = colour.find((c) => c !== p.tint)
  let start = -Math.PI / 2
  function circle(a, b, c, w) {
    ctx.lineWidth = w
    ctx.strokeStyle = c
    ctx.beginPath()
    ctx.arc(720, 720, 711, a, b)
    ctx.stroke()
  }
  echo.textContent = E.get(p.name)?.doing ?? ''
  const arcs = []
  for (const t of peers) {
    const name = peer(t, p.name)
    const region = regions.find((r) => r.side === p.side && r.t === t)
    const a = region ? region.a - region.extent / 2 : start,
      b = region ? a + region.extent : (start += tau * t.kids.length / total)
    const paint = () => circle(a + .011, b - .011, p.tint + 'aa', 5)
    arcs.push(paint)
    paint()
    const series = make('span', 'pulses')
    let i = 0
    const btn = button(
      name + ' · ' + t.kids.length + ' messages',
      () => seeThread(t, p.name, i, btn, () => point(series.children[i]), p.tint),
    )
    btn.className = 'friend'
    btn.dataset.thread = t.id
    btn.append(make('span', '', name), series, make('small', '', t.kids.length))
    const msgs = records(t)
    for (const e of msgs) {
      const bar = make('i', '')
      const out = e.by === p.name
      bar.style.setProperty('--tone', out ? p.tint : other)
      bar.style.setProperty('--shift', out ? '-50%' : '50%')
      bar.style.setProperty('--end', out ? '100%' : '0%')
      bar.style.height = Math.min(19, 3 + e.text.length * .23) + 'px'
      series.append(bar)
    }
    const light = (j) => {
      series.children[i].className = ''
      i = j
      series.children[i].className = 'lit'
      const e = msgs[i]
      echo.textContent = e.name + '   ' + e.by + '   ·   ' + e.text
      circle(a + .011, b - .011, p.tint, 9)
    }
    btn.onpointermove = (e) => {
      const r = series.getBoundingClientRect()
      if (e.clientX >= r.left && e.clientX <= r.right) {
        light(Math.round(clamp((e.clientX - r.x) / r.width) * (msgs.length - 1)))
      }
    }
    btn.onpointerdown = btn.onpointermove
    btn.onfocus = btn.onpointerenter = () => light(i)
    btn.onblur = btn.onpointerleave = () => {
      series.children[i].className = ''
      echo.textContent = E.get(p.name)?.doing ?? ''
      circle(a + .011, b - .011, '#141921', 12)
      circle(a + .011, b - .011, p.tint + 'aa', 5)
    }
    btn.onkeydown = (e) => {
      if (['ArrowRight', 'ArrowLeft'].includes(e.key)) {
        e.preventDefault()
        light(Math.min(msgs.length - 1, Math.max(0, i + (e.key === 'ArrowLeft' ? -1 : 1))))
      }
    }
    friends.append(btn)
  }
  // Release the drawing surface at rest behind another space.
  p.sleep = () => {
    rim.width = rim.height = 0
  }
  p.wake = () => {
    if (rim.width) return
    rim.width = rim.height = 1440
    for (const paint of arcs) paint()
  }
  document.body.append(el)
}
function dialogue(p) {
  const el = p.el = make('section', 'plane dialogue')
  const roles = make('div', 'roles'), roll = p.roll = make('div', 'roll')
  const body = make('div', '')
  const msgs = records(p.t)
  const tint = (name) => name === p.first ? p.tint : colour.find((c) => c !== p.tint)
  for (const name of [p.first, peer(p.t, p.first)]) {
    const btn = button('Enter ' + name, () => seePerson(name, btn, tint(name)))
    btn.style.setProperty('--tone', tint(name))
    btn.textContent = name
    roles.append(btn)
    if (name === p.first) roles.append(make('small', '', msgs.length + ' messages'))
  }
  function mark(i) {
    body.children[p.at]?.removeAttribute('aria-current')
    p.at = i
    body.children[i].setAttribute('aria-current', 'true')
    el.dataset.message = msgs[i].id
  }
  p.locate = (i) => {
    const row = body.children[i]
    roll.scrollTop = body.offsetTop + row.offsetTop + row.offsetHeight / 2 - roll.clientHeight / 2
    mark(i)
  }
  for (const [i, e] of msgs.entries()) {
    const row = make('div', 'turn')
    row.style.setProperty('--tone', tint(e.by))
    row.dataset.id = e.id
    const time = button('Centre ' + e.name + ' from ' + e.by, () => p.locate(i))
    time.textContent = e.name
    const text = make('span', '')
    text.append(make('b', '', e.by), e.text)
    row.append(time, text)
    body.append(row)
  }
  roll.tabIndex = 0
  roll.ariaLabel = p.title
  p.focus = roll
  roll.append(body)
  el.append(roles, roll)
  document.body.append(el)
  roll.onscroll = () => {
    if (el.hidden || el.inert) return
    const nearest = Array.from(
      body.children,
      (el) =>
        Math.abs(
          body.offsetTop + el.offsetTop + el.offsetHeight / 2 - roll.scrollTop -
            roll.clientHeight / 2,
        ),
    )
    mark(nearest.indexOf(Math.min(...nearest)))
  }
  roll.onkeydown = (e) => {
    const i = { ArrowUp: p.at - 1, ArrowDown: p.at + 1, Home: 0, End: msgs.length - 1 }[e.key]
    if (typeof i === 'number') {
      e.preventDefault()
      p.locate(Math.min(msgs.length - 1, Math.max(0, i)))
    }
  }
}

// Keep V8's hit regions and both of its highlights. A sweep only previews.
function enterLine(from) {
  seeThread(
    thread,
    who[0],
    selected,
    from,
    () => point(track, selected / Math.max(1, items.length - 1)),
  )
}
for (const [i, side] of sides.entries()) {
  side.home.ariaLabel = 'Enter ' + side.name
  side.home.onclick = () => seePerson(side.name, side.home, colour[i], i)
  for (const part of side.parts) {
    part.label.onclick = () =>
      seeThread(part.t, side.name, 0, part.label, () => point(part.label), colour[i])
  }
}
canvas.onpointerup = (e) => {
  const r = hit(e)
  if (r && r.t === pressed?.t && r.side === pressed.side) {
    const dx = e.clientX - r.x, dy = e.clientY - r.y
    const delta = Math.atan2(dy, dx) - r.a
    const f = clamp(
      .5 +
        Math.atan2(Math.sin(delta), Math.cos(delta)) /
          (r.extent - 2 * Math.min(.2 * r.extent, 4 / r.radius)),
    )
    const j = Math.min(r.t.kids.length - 1, Math.floor(f * r.t.kids.length))
    const origin = () => {
      const n = regions.find((v) => v.label === r.label)
      const a = n.a + (f - .5) * (n.extent - 2 * Math.min(.2 * n.extent, 4 / n.radius))
      return [n.x + Math.cos(a) * n.radius, n.y + Math.sin(a) * n.radius]
    }
    seeThread(
      r.t,
      sides[r.side].name,
      j,
      r.label.hidden ? sides[r.side].home : r.label,
      origin,
      colour[r.side],
    )
  }
  pressed = null
}
let down
track.onpointerdown = (e) => {
  down = { x: e.clientX, y: e.clientY }
}
track.addEventListener('pointermove', (e) => {
  if (down && Math.hypot(e.clientX - down.x, e.clientY - down.y) > 5) down = null
})
track.onpointercancel = () => {
  down = null
}
track.onclick = () => {
  if (down) enterLine(track)
  down = null
}
track.onkeydown = (e) => {
  if (e.key === 'Enter') enterLine(track)
}
for (const el of [preview, counter, pair]) el.onclick = () => enterLine(el)
overview.onclick = leave
overview.ariaLabel = 'Fold messages to the dot'
sky.hidden = sky.inert = true
trail()
depth()
canvas.onpaint = () => {
  if (flight || here().kind !== 'map') depth()
}
addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    e.stopImmediatePropagation()
    e.preventDefault()
    if (!e.repeat) leave()
  } else if (flight) e.stopImmediatePropagation()
  else if (here().kind !== 'map' && ['ArrowRight', 'ArrowLeft'].includes(e.key)) {
    if (!e.target.closest?.('.friend')) e.stopImmediatePropagation()
  }
}, true)

addEventListener('wheel', (e) => {
  e.stopImmediatePropagation()
  if (e.ctrlKey || flight || Math.abs(e.deltaY) < 4 || here().kind !== 'map') return
  if (e.deltaY > 0) return
  const target = e.target.closest?.('button')
  if (target?.closest('#stations')) target.click()
  else if (e.target === track || target === counter || target === preview) enterLine(track)
}, { capture: true, passive: true })
addEventListener('resize', () => {
  if (innerWidth && innerHeight) { for (const p of path) if (p.roll) p.offset = null }
  if (innerWidth && innerHeight && here().roll) here().locate(here().at)
})
