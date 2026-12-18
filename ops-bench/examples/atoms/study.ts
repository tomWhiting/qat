import { type Arc, glide, outside, position, room, turn } from './wheel.ts'
import { around, type Branch, ruled, travel } from './branches.ts'
import { arrange, type Atom, passage, type Point, type Scene, stroke } from './scene.ts'
import { insert, type Ring, slots, tau, within } from './rings.ts'
import { breakdown, divide } from './unfold.ts'
import { glyph } from '../../ui/glyph.ts'

type Cue = {
  phases: ReturnType<typeof breakdown>
  title: string
  minutes: number
  start: number
  owner: number
}
const owners = ['Stage', 'Booth'] as const
const schedule: [string, number, number][] = [
  ['Line check', 20, 0],
  ['Room tone', 10, 1],
  ['Drums', 25, 0],
  ['Bass', 15, 0],
  ['Keys', 15, 1],
  ['Guitars', 20, 0],
  ['Lead vocal', 25, 1],
  ['Harmonies', 15, 1],
  ['Monitors', 20, 0],
  ['Playback', 10, 1],
  ['Run-through', 30, 0],
  ['Final mix', 20, 1],
]
let clock = 9 * 60
const cues: Atom<Cue>[] = schedule.map(([title, minutes, owner], i) => {
  const start = clock
  clock += minutes
  return {
    id: 'cue-' + i,
    data: { phases: breakdown(i, start, minutes), title, minutes, start, owner },
  }
})
const byId = (id: string) => document.getElementById(id)!
const field = byId('field'), svg = document.querySelector<SVGSVGElement>('#sky')!
const el = <K extends keyof SVGElementTagNameMap>(parent: SVGElement, name: K, kind: string) => {
  const e = document.createElementNS('http://www.w3.org/2000/svg', name)
  e.setAttribute('class', kind)
  parent.append(e)
  return e
}
let fixed = el(svg, 'g', 'tracks')
fixed.setAttribute('aria-hidden', 'true')
const legend = el(svg, 'g', 'legend')

const hubs = owners.map((name, owner) => {
  const hub = el(legend, 'g', 'hub')
  const grip = el(hub, 'circle', 'grip')
  hub.style.color = tone(owner)
  hub.addEventListener('pointerdown', (e) => grabHub(e, owner))
  hub.addEventListener('keydown', (e) => nudge(e, owner))
  hub.addEventListener('click', () => {
    if (version >= 3 && !ignoreClick && !release) enterCrew(owner)
  })
  hub.addEventListener('keydown', (e) => {
    if (version >= 3 && !release && !e.repeat && (e.key === 'Enter' || e.key === ' ')) {
      e.preventDefault()
      enterCrew(owner)
    }
  })
  const title = label(hub, name, 'node', 0, -1)
  title.style.fill = tone(owner)
  const total = label(hub, '', 'total', 0, 21)
  return { hub, total, grip }
})
const seed = byId('seed'), caption = document.querySelector('input')!, hand = byId('handoff')
const footer = document.querySelector('footer')!
const nav = document.querySelector('nav')!
const views = ['fold', 'crew', 'time'] as const
type View = typeof views[number]
byId('time').insertAdjacentHTML('afterbegin', glyph('time'))
hand.insertAdjacentHTML('beforeend', glyph('forward'))
const reduce = matchMedia('(prefers-reduced-motion: reduce)')
const stamp = (n: number) =>
  [Math.floor(n / 60), n % 60].map((x) => String(x).padStart(2, '0')).join(':')
const range = (q: Cue) => stamp(q.start) + ' – ' + stamp(q.start + q.minutes)
let version = 5, modern = true
let inside: number | null = null, editing = false, ignoreClick = false
let row = 0, previewSize = 1, sheetScale = 1, sheetLift = 0
const sheet = byId('sheet'), trail = byId('trail')
trail.insertAdjacentHTML('afterbegin', glyph('back'))
const heading = byId('heading')
for (const id of ['before', 'next']) {
  const next = id === 'next'
  const button = byId(id)
  button.insertAdjacentHTML(next ? 'beforeend' : 'afterbegin', glyph(next ? 'forward' : 'back'))
  button.onclick = () => {
    const cue = cues[cues.indexOf(chosen) + (next ? 1 : -1)]
    if (cue) enterCue(cue, true)
  }
}
const inputs = Array.from({ length: 3 }, (_, index) => {
  const line = document.createElement('div')
  line.className = 'phase'
  const time = document.createElement('time')
  const input = document.createElement('input')
  input.maxLength = 58
  input.autocomplete = 'off'
  input.oninput = () => {
    chosen.data.phases[index]!.text = input.value
    name()
  }
  const check = document.createElement('button')
  check.innerHTML = glyph('check')
  function name() {
    const phase = chosen.data.phases[index]!
    const at = stamp(phase.start)
    time.textContent = at
    input.ariaLabel = at + ' – ' + stamp(phase.end) + ' · Step ' + (index + 1)
    check.ariaLabel = (phase.text || at) + ' complete'
    check.ariaPressed = String(phase.done)
  }
  check.onclick = () => {
    const phase = chosen.data.phases[index]!
    phase.done = !phase.done
    name()
    paint(shown)
    describe()
  }
  const lane = document.createElement('div'), words = document.createElement('div')
  lane.className = 'lane'
  words.className = 'words'
  words.append(time, input)
  lane.append(words)
  line.append(lane, check)
  byId('parts').append(line)
  return { input, name }
})
type Selection = [number, number, 'forward' | 'backward' | 'none']
const selections = new Map<string, Selection[]>()
let readingId = ''
const lettering = glide([
  heading.querySelector('span')!,
  ...sheet.querySelectorAll<HTMLElement>('.words'),
])
const arcs = new Map<string, Arc>(), targets = new Map<string, Arc>()
let sideways = false
// A crew opens far enough to read one cue in place. Give the same fields
// more room to write in when it opens again.
function showBody() {
  if (version === 5 && readingId && readingId !== chosen.id) {
    selections.set(
      readingId,
      inputs.map((
        { input },
      ) => [input.selectionStart!, input.selectionEnd!, input.selectionDirection!]),
    )
  }
  heading.querySelector('span')!.textContent = chosen.data.title || 'Untitled'
  sheet.style.setProperty('--tint', tone(chosen.data.owner))
  for (const [index, { input, name }] of inputs.entries()) {
    const phase = chosen.data.phases[index]!
    if (input.value !== phase.text) input.value = phase.text
    if (version === 5 && readingId !== chosen.id) {
      const old = selections.get(chosen.id)?.[index]
      if (old) input.setSelectionRange(...old)
    }
    name()
  }
  readingId = chosen.id
  for (const id of ['before', 'next']) {
    const other = cues[cues.indexOf(chosen) + (id === 'next' ? 1 : -1)]
    const b = byId(id) as HTMLButtonElement
    b.disabled = !other
    b.querySelector('span')!.textContent = other ? (other.data.title || 'Untitled') : ''
    b.ariaLabel = other
      ? (id === 'next' ? 'Next' : 'Previous') + ' cue · ' + (other.data.title || 'Untitled') +
        ' · ' + owners[other.data.owner]
      : ''
    b.style.setProperty('--glyph-accent', other ? tone(other.data.owner) : '')
  }
}
function enterCrew(owner: number) {
  if (release) return
  if (inside === owner && !editing) {
    if (chosen.data.owner === owner) enterCue(chosen)
    else out()
    return
  }
  editing = false
  inside = owner
  if (chosen.data.owner !== owner) {
    const cue = cues.find((c) => c.data.owner === owner)
    if (cue) select(cue)
  }
  change(current)
  if (chosen.data.owner === owner) byId(chosen.id).focus({ preventScroll: true })
  else trail.focus()
}
function enterCue(cue: Atom<Cue>, follow = false) {
  if (release) return
  const direction = Math.sign(cues.indexOf(cue) - cues.indexOf(chosen))
  select(cue)
  if (version === 3 && follow && !reduce.matches) {
    byId('parts').animate([{ transform: 'translateX(' + direction * 18 + 'px)', opacity: .25 }, {
      transform: 'none',
      opacity: 1,
    }], { duration: 240, easing: 'ease-out' })
  }
  if (inside !== null) inside = cue.data.owner
  editing = true
  change(current)
  if (
    !follow || document.activeElement?.hasAttribute('disabled') ||
    document.activeElement === document.body
  ) {
    if (matchMedia('(pointer:coarse)').matches) trail.focus({ preventScroll: true })
    else inputs[0]!.input.focus({ preventScroll: true })
  }
}
function out() {
  if (editing) {
    editing = false
    change(current)
    byId(chosen.id).focus({ preventScroll: true })
  } else if (inside !== null) {
    const target = hubs[inside]!.hub
    inside = null
    change(current)
    target.focus({ preventScroll: true })
  } else if (current !== 'fold') {
    change('fold')
    byId('fold').focus()
  }
}
trail.onclick = out
function overview() {
  inside = null
  editing = false
}
document.addEventListener('pointerdown', () => ignoreClick = false, true)

const weight = (id: string) => cues.find((c) => c.id === id)!.data.minutes
const original = (owner: number): Ring => ({
  turn: 0,
  ids: cues.filter((c) => c.data.owner === owner).map((c) => c.id),
})
const rings = owners.map((_, i) => original(i))
const positions = new Map<number, Point>()
const centres = new Map<number, Point>()
let pending: { cue: Atom<Cue>; ring: Ring; to: number } | undefined
for (const n of [1, 2, 3, 4, 5]) {
  byId('v' + n).onclick = () => {
    if (release || version === n) return
    if (version >= 4) clearFlow()
    lettering.clear()
    arcs.clear()
    sideways = false
    version = n
    modern = n !== 1
    overview()
    for (const id of [1, 2, 3, 4, 5]) byId('v' + id).ariaPressed = String(id === n)
    change(current)
  }
}
function tone(owner: number) {
  return owner ? 'var(--b)' : 'var(--a)'
}
const point = (
  x: number,
  y: number,
  r: number,
  a: number,
): Point => [x + r * Math.sin(a), y - r * Math.cos(a)]
function place(e: SVGElement, x: number, y: number) {
  e.setAttribute('transform', `translate(${x} ${y})`)
}
function label(
  parent: SVGElement,
  text: string,
  kind: string,
  x: number,
  y: number,
  anchor = 'middle',
) {
  const t = el(parent, 'text', kind)
  t.textContent = text
  t.setAttribute('text-anchor', anchor)
  place(t, x, y)
  return t
}

let current: View = 'fold', previous: View = 'crew', chosen = cues[2]!
const marks = cues.map((cue) => {
  const g = el(svg, 'g', 'item')
  const pieces = cue.data.phases.map(() => el(g, 'path', 'part'))
  g.id = cue.id
  g.setAttribute('role', 'button')
  const halo = el(g, 'path', 'halo'), ink = el(g, 'path', 'ink'), pin = el(g, 'circle', 'pin')
  pin.setAttribute('r', '2.8')
  const title = label(g, '', '', 0, 0)
  const touch = el(g, 'path', 'touch')
  g.addEventListener('click', () => {
    if (release || ignoreClick || (editing && version < 5) || field.dataset.moving === 'true') {
      return
    }
    if (version === 5 && editing && cue === chosen) out()
    else if (version >= 3) enterCue(cue)
    else select(cue)
  })
  g.addEventListener('pointerdown', (event) => {
    if (version === 5 && (inside !== null || editing)) steer(event, g, cue)
    else grab(event, g, cue)
  })
  g.addEventListener('keydown', (event) => {
    if (release || (editing && version < 5)) return
    const owner = editing ? chosen.data.owner : inside
    const available = owner === null ? cues : cues.filter((c) => c.data.owner === owner)
    const index = available.indexOf(cue)
    const moves: Record<string, number> = {
      ArrowLeft: index - 1,
      ArrowRight: index + 1,
      ArrowUp: index - 1,
      ArrowDown: index + 1,
      Home: 0,
      End: available.length - 1,
    }
    const i = moves[event.key]
    if (i !== undefined) {
      event.preventDefault()
      const next = available[(i + available.length) % available.length]!
      select(next)
      if (version >= 4 && (inside !== null || editing)) change(current)
      byId(next.id).focus()
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault()
      if (version >= 3) {
        if (!event.repeat) enterCue(cue)
        return
      }
      select(cue)
      caption.focus()
    }
  })
  return {
    cue,
    g,
    halo,
    ink,
    pin,
    title,
    touch,
    pieces,
    lines: [] as Branch[],
    detail: 0,
    word: 0,
    opening: 0,
  }
})
function select(cue: Atom<Cue>) {
  const swap = version >= 4 && cue !== chosen
  const from = marks[cues.indexOf(chosen)]!
  const to = marks[cues.indexOf(cue)]!
  if (swap && version === 5 && from.lines[0]?.scale && (editing || inside !== null)) {
    // Keep the ruled lines in the reader's hands as the rim turns.
    sideways = true
    lettering.shift(chosen.id, cue.id, Math.sign(cues.indexOf(cue) - cues.indexOf(chosen)))
    to.lines = from.lines
    to.opening = from.opening
    from.lines = ruled(divide(shown.get(chosen.id)!.points, 0, 0), 0, 0, 0, 0, 0)
    from.opening = 0
  } else if (swap) {
    returnWords()
    returns.get(cue.id)?.remove()
    returns.delete(cue.id)
  }
  chosen = cue
  const { data: q } = chosen
  if (caption.value !== q.title) caption.value = q.title
  footer.style.setProperty('--tint', tone(q.owner))
  footer.style.setProperty('--other', tone(1 - q.owner))
  byId('where').textContent = owners[q.owner] + ' · ' + q.minutes + ' min'
  byId('when').textContent = range(q)
  const back = q.owner === 1
  if (hand.querySelector('svg')?.dataset.glyph !== (back ? 'back' : 'forward')) {
    hand.querySelector('svg')?.remove()
    hand.insertAdjacentHTML(back ? 'afterbegin' : 'beforeend', glyph(back ? 'back' : 'forward'))
  }
  hand.querySelector('span')!.textContent = 'Hand to ' + owners[1 - q.owner]
  for (const m of marks) {
    const picked = m.cue === chosen
    m.g.setAttribute('aria-pressed', String(picked))
    m.g.tabIndex = picked ? 0 : -1
  }
  if (inside !== null && !editing) showBody()
  if (shown && !(swap && (editing || inside !== null))) paint(shown)
}
function describe() {
  for (const { cue: { data: q }, g, title } of marks) {
    g.setAttribute(
      'aria-label',
      `${q.title || 'Untitled'}, ${owners[q.owner]}, ${range(q)}, ${q.minutes} minutes`,
    )
    if (version >= 3) {
      g.ariaLabel += ', ' + q.phases.filter((p) => p.done).length + ' of 3 complete'
    }
    const name = q.title.trim() || 'Untitled'
    title.textContent = title.dataset.short ? stamp(q.start) : name
    const capacity = Number(title.dataset.space)
    if (capacity && title.getComputedTextLength() > capacity) {
      const chars = Array.from(name)
      while (chars.length && title.getComputedTextLength() > capacity) {
        chars.pop()
        title.textContent = chars.join('') + '…'
      }
    }
  }
}
caption.oninput = () => {
  chosen.data.title = caption.value
  if (editing || inside !== null) showBody()
  describe()
}
function handoff() {
  if (release) return
  const from = chosen.data.owner, to = 1 - from
  const previousRing = rings[from]!
  previousRing.ids = previousRing.ids.filter((id) => id !== chosen.id)
  chosen.data.owner = to
  if (pending && pending.cue === chosen) rings[to] = pending.ring
  else rings[to]!.ids.push(chosen.id)
  pending = undefined
  if (inside !== null) inside = to
  select(chosen)
  change(current)
}
hand.onclick = handoff

// In close, turn the view without reassigning a cue. The owner and the
// order stay put. The twelve o'clock bearing is where a release settles.
let twist = 0
function steer(event: PointerEvent, g: SVGGElement, cue: Atom<Cue>) {
  if (!event.isPrimary || event.button !== 0 || release || field.dataset.moving === 'true') return
  const a = arcs.get(cue.id)
  if (!a || a.rx <= 20) return
  const box = svg.getBoundingClientRect()
  const { pointerId, clientX, clientY } = event
  const bearing = (e: PointerEvent) =>
    Math.atan2((e.clientX - box.left - a.x) / a.rx, (a.y + box.top - e.clientY) / a.ry)
  const start = bearing(event)
  let moved = false
  const events = new AbortController(), options = { signal: events.signal }
  g.setPointerCapture(pointerId)
  event.preventDefault()
  function move(e: PointerEvent) {
    if (e.pointerId !== pointerId) return
    if (!moved && Math.hypot(e.clientX - clientX, e.clientY - clientY) < 5) return
    moved = ignoreClick = true
    twist = bearing(e) - start
    change(current, true, true)
  }
  function finish(commit = false) {
    events.abort()
    release = undefined
    if (g.hasPointerCapture(pointerId)) g.releasePointerCapture(pointerId)
    twist = 0
    if (!moved) return
    if (commit) {
      const group = cues.filter((c) => c.data.owner === cue.data.owner)
      const distance = (c: Atom<Cue>) => 1 - Math.cos(arcs.get(c.id)!.mid)
      const next = group.reduce((best, c) => distance(c) < distance(best) ? c : best)
      select(next)
    }
    change(current)
    if (document.activeElement?.closest('.item')) byId(chosen.id).focus({ preventScroll: true })
  }
  release = () => finish()
  g.addEventListener('pointermove', move, options)
  g.addEventListener('pointerup', (e) => {
    if (e.pointerId !== pointerId) return
    move(e)
    finish(true)
  }, options)
  for (const kind of ['lostpointercapture', 'pointercancel']) {
    g.addEventListener(kind, release, options)
  }
  globalThis.addEventListener('blur', release, options)
}

// Drag is a temporary arrangement. Only a release inside the other ring
// changes the cue. Use the last drawn stroke as the start of either trip.
let release: (() => void) | undefined
function canGrab(event: PointerEvent) {
  return current === 'crew' && inside === null && !editing && !release && event.isPrimary &&
    event.button === 0 &&
    field.dataset.moving !== 'true'
}
function relocate(owner: number, p: Point) {
  const next = within(p, centres.get(1 - owner)!, field.clientWidth, field.clientHeight, radius)
  positions.set(owner, next)
  change('crew', true, true)
}
function nudge(e: KeyboardEvent, owner: number) {
  if (!modern || current !== 'crew' || release || editing || inside !== null) return
  const [x, y] = centres.get(owner)!
  const delta: Record<string, Point> = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, -1],
    ArrowDown: [0, 1],
  }
  const step = delta[e.key]
  if (e.key === 'Home') {
    e.preventDefault()
    positions.clear()
    layouts.clear()
    change('crew')
    return
  }
  if (!step) return
  e.preventDefault()
  const n = e.shiftKey ? 1 : 12
  relocate(owner, [x + step[0] * n, y + step[1] * n])
}
function grabHub(event: PointerEvent, owner: number) {
  if (!modern || !canGrab(event)) return
  const hub = hubs[owner]!.hub
  const [x, y] = centres.get(owner)!
  const events = new AbortController(), options = { signal: events.signal }
  const { pointerId, clientX, clientY } = event
  hub.setPointerCapture(pointerId)
  hub.classList.add('moving')
  const move = (e: PointerEvent) => {
    if (e.pointerId !== pointerId) return
    const dx = e.clientX - clientX, dy = e.clientY - clientY
    if (!ignoreClick && Math.hypot(dx, dy) < 6) return
    ignoreClick = true
    relocate(owner, [x + dx, y + dy])
  }
  function stop() {
    events.abort()
    release = undefined
    hub.classList.remove('moving')
    if (hub.hasPointerCapture(pointerId)) hub.releasePointerCapture(pointerId)
  }
  release = () => {
    ignoreClick = true
    stop()
    positions.set(owner, [x, y])
    change('crew')
  }
  hub.addEventListener('pointermove', move, options)
  hub.addEventListener('pointerup', (e) => {
    if (e.pointerId === pointerId) {
      move(e)
      stop()
    }
  }, options)
  for (const kind of ['lostpointercapture', 'pointercancel']) {
    hub.addEventListener(kind, release, options)
  }
  globalThis.addEventListener('blur', release, options)
}
function grab(event: PointerEvent, g: SVGGElement, cue: Atom<Cue>) {
  if (!canGrab(event)) return
  const { pointerId, clientX, clientY } = event
  const to = 1 - cue.data.owner
  const target = hubs[to]!.hub
  const { e: x, f: y } = target.transform.baseVal.getItem(0).matrix
  const box = svg.getBoundingClientRect()
  const origin = shown.get(cue.id)!
  // Keep the part picked up under the hand, even near the end of a long arc.
  const distance = ([a, b]: Point) => Math.hypot(clientX - box.left - a, clientY - box.top - b)
  const nearest = origin.points.reduce(
    (best, p, i) => distance(p) < distance(origin.points[best]!) ? i : best,
    0,
  )
  const grip = nearest / (origin.points.length - 1) - .5
  let moved = false
  function offer(e: PointerEvent) {
    const dx = e.clientX - box.left - x, dy = e.clientY - box.top - y
    if (Math.hypot(dx, dy) < radius * .25 && pending) return
    const angle = Math.hypot(dx, dy) < radius * .25
      ? Math.atan2(clientX - box.left - x, y + box.top - clientY)
      : Math.atan2(dx, -dy)
    pending = { cue, to, ring: insert(rings[to]!, cue.id, angle, grip, radius, weight) }
  }
  const inside = (e: PointerEvent) =>
    Math.hypot(e.clientX - box.left - x, e.clientY - box.top - y) <= radius + (modern ? 22 : 12)
  const events = new AbortController()
  const options = { signal: events.signal }
  g.setPointerCapture(pointerId)
  function finish(commit = false) {
    events.abort()
    release = undefined
    if (g.hasPointerCapture(pointerId)) g.releasePointerCapture(pointerId)
    target.classList.remove('offered')
    g.classList.remove('held')
    if (!moved) return
    if (commit) handoff()
    else {
      pending = undefined
      change(current)
    }
  }
  release = () => {
    ignoreClick = true
    finish()
  }
  g.addEventListener('pointermove', (e) => {
    if (e.pointerId !== pointerId) return
    const u = e.clientX - clientX, v = e.clientY - clientY
    if (!moved && Math.hypot(u, v) < 6) return
    if (!moved) {
      select(cue)
      ignoreClick = true
      moved = true
      g.classList.add('held')
    }
    target.classList.toggle('offered', inside(e))
    if (modern && inside(e)) {
      offer(e)
      change('crew', false, true)
      return
    }
    if (pending) {
      pending = undefined
      change('crew', true, true)
    }
    const next = new Map(shown)
    next.set(cue.id, { ...origin, points: origin.points.map(([x, y]) => [x + u, y + v] as Point) })
    paint(next)
  }, options)
  g.addEventListener('pointerup', (e) => {
    if (e.pointerId !== pointerId) return
    if (moved && modern && inside(e)) offer(e)
    finish(inside(e))
  }, options)
  for (const type of ['lostpointercapture', 'pointercancel']) {
    g.addEventListener(type, release, options)
  }
  globalThis.addEventListener('blur', release, options)
}

// Hubs and captions follow the same correspondence as the ink.
const destinations = new Map<SVGGraphicsElement, Point>()
let radius = 0
function layout(view: View): Scene {
  const w = field.clientWidth, h = field.clientHeight
  const cx = w / 2, cy = h / 2
  targets.clear()
  const wheel = version === 5 ? room(w, h) : null
  const page = wheel?.width ?? Math.min(510, w - 48)
  row = wheel?.row ?? Math.max(45, Math.min(78, (h - 204) / 3))
  const middle = cy + 26
  sheet.style.setProperty('--page', page + 'px')
  sheet.style.setProperty('--middle', middle + 'px')
  sheet.style.setProperty('--row', row + 'px')
  fixed.replaceChildren()
  if (view === 'fold') {
    for (const { hub } of hubs) {
      hub.tabIndex = -1
      destinations.set(hub, [cx, cy])
    }
    for (const { title } of marks) destinations.set(title, [cx, cy])
    return arrange(cues, () => stroke(() => [cx, cy], 16, .5))
  }
  const strokes: Scene = new Map()
  const deep = inside !== null || editing
  const tall = w < h * 1.08
  radius = Math.min(184, tall ? Math.min(w * .26, h * .18) : Math.min(h * .31, w * .133))
  const separation = tall ? Math.min(h * .254, radius + 110) : Math.min(w * .25, radius + 182)
  const step = Math.min(49, (h - 93) / cues.length)
  const top = cy - step * cues.length / 2 + 28
  const origin = (side: number): Point =>
    tall ? [cx, cy + side * separation] : [cx + side * separation, cy]
  const gutter = w < 360 ? 32 : 43
  const span = Math.min(cx - gutter - 4, 430)
  const maxLength = Math.max(20, Math.min(span * .55, span - 108))
  for (const owner of owners.keys()) {
    const side = owner ? 1 : -1
    const ring = modern ? (pending?.to === owner ? pending.ring : rings[owner]!) : original(owner)
    const active = editing && wheel ? chosen.data.owner : inside
    const mini = deep && (wheel ? owner !== active : editing || owner !== inside)
    const turning = wheel && deep && !mini
    const zoom = editing ? 1 : .9
    const r = mini
      ? 20
      : turning
      ? wheel.rx * zoom
      : deep
      ? Math.min(w * .355, (h - 128) * .5, 294)
      : radius
    const ry = turning ? wheel.ry * zoom : r
    const parts = slots(ring, mini ? 82 : r, weight)
    const spin = turning ? (parts.get(chosen.id)?.mid ?? 0) - twist : 0
    const group = marks.filter((m) => parts.has(m.cue.id))
    const minutes = group.reduce((n, m) => n + m.cue.data.minutes, 0)
    const [x, y]: Point = mini
      ? [w - 42 - (editing && !wheel ? (1 - owner) * 72 : 0), 36]
      : deep
      ? [cx, cy + (wheel ? 8 : 18)]
      : view === 'crew'
      ? (modern && positions.get(owner) || origin(side))
      : [cx + side * (45 + span * .45), top - 34]
    const { hub, total, grip } = hubs[owner]!
    const movable = !deep && view === 'crew' && modern
    const navigable = version >= 3 && (deep || view === 'crew')
    hub.classList.toggle('mini', mini)
    hub.classList.toggle('home', deep && !mini)
    const reading = deep && !mini && group.length > 0
    hub.style.setProperty(
      '--lift',
      reading ? -(turning ? ry - 34 : Math.min(r * .48, 114)) + 'px' : '0px',
    )
    hub.style.setProperty('--legend-offset', mini ? '39px' : '0px')
    if (reading) {
      previewSize = turning
        ? .79
        : Math.min(1, (r * (w < 680 ? 1.34 : 1.46)) / page, (r * .92) / (row * 1.5 + 40))
    }
    place(hub.querySelector('.node')!, 0, -1)
    if (view === 'crew' && !deep) centres.set(owner, [x, y])
    hub.tabIndex = movable || navigable ? 0 : -1
    grip.setAttribute('r', String(mini ? 23 : deep || movable ? r - 27 : 0))
    hub.setAttribute('role', navigable ? 'button' : movable ? 'group' : 'img')
    hub.setAttribute(
      'aria-label',
      (navigable
        ? (mini || !deep ? 'Open ' : group.length ? 'Open ' + chosen.data.title + ' in ' : 'Leave ')
        : '') +
        owners[owner] + ' · ' + original(owner).ids.length + ' cues' +
        (movable ? ' · Drag or use arrows to move · Home resets both' : ''),
    )
    if (movable) hub.setAttribute('aria-roledescription', 'movable ring')
    else hub.removeAttribute('aria-roledescription')
    destinations.set(hub, [x, y])
    total.style.fontSize = w < 360 || (view === 'crew' && radius < 80) ? '11px' : ''
    const duration = minutes >= 60
      ? Math.floor(minutes / 60) + 'h ' + (minutes % 60 ? minutes % 60 + 'm' : '')
      : minutes + 'm'
    if (!pending) {
      total.textContent = group.length + (group.length === 1 ? ' cue' : ' cues') + ' · ' + duration
    }
    hub.dataset.radius = String(r)
    hub.dataset.vertical = String(ry)
    if (version < 4) {
      if (view === 'crew' || deep) {
        const guide = el(fixed, 'circle', 'line')
        place(guide, x, y)
        guide.setAttribute('r', String(r))
        let d = ''
        for (let i = 0; r > 81 && i < minutes; i += 5) {
          const a = ring.turn + tau * i / minutes
          d += 'M' + point(x, y, r - 14, a) + 'L' + point(x, y, r - (i % 30 ? 17 : 23), a)
        }
        el(fixed, 'path', 'line').setAttribute('d', d)
      } else {
        const axis = cx + side * gutter
        el(fixed, 'path', 'line').setAttribute('d', `M${axis},${top}v${step * cues.length}`)
      }
    }
    for (const { cue, title: t, g } of group) {
      const q = cue.data
      const body = version < 4 && editing && cue === chosen
      g.classList.toggle('pocket', mini && !body)
      g.setAttribute('aria-hidden', String(mini))
      g.tabIndex = !mini && cue === chosen ? 0 : -1
      if (body) {
        strokes.set(cue.id, stroke((f) => [cx + (f - .5) * page, middle + row / 2], 1.5, owner))
        destinations.set(t, [cx, middle - row * 1.5])
        continue
      }
      delete t.dataset.short
      if (view === 'crew' || deep) {
        if (pending?.cue === cue && pending.to !== owner) continue
        const slot = parts.get(cue.id)!
        const mid = slot.mid - spin, sweep = slot.sweep
        const arc = { x, y, rx: r, ry, mid, sweep }
        if (wheel) targets.set(cue.id, arc)
        strokes.set(
          cue.id,
          stroke(
            (f) => position(arc, f),
            mini && version >= 4 ? 2.5 : 6,
            owner,
          ),
        )
        if (turning) {
          const [tx, ty] = outside(arc, w)
          const narrow = w < 760
          t.setAttribute('text-anchor', 'middle')
          destinations.set(t, [tx, ty + 4])
          t.dataset.space = String(Math.max(36, 2 * Math.min(tx, w - tx) - 8))
          if (narrow) t.dataset.short = 'yes'
          t.style.display = group.length > 9 && narrow && cue !== chosen ? 'none' : ''
          continue
        }
        const [tx, ty] = point(x, y, r + 21, mid)
        const align = Math.abs(Math.sin(mid)) < .26 ? 'middle' : tx < x ? 'end' : 'start'
        t.setAttribute('text-anchor', align)
        destinations.set(t, [tx, ty + 4])
        const limit = modern ? Math.min(x, w - x) : tall ? cx : Math.min(x, w - x)
        const available = limit - Math.abs(tx - x) - 8
        t.dataset.space = String(Math.max(1, available))
        if (!deep && (limit - radius - 29 < 77 || group.length > 8)) t.dataset.short = 'yes'
        t.style.display = !deep && (limit - radius - 29 < 38 || radius < 76 || group.length > 9)
          ? 'none'
          : ''
        if (deep && !mini) {
          const narrow = w < 680
          if (narrow) {
            const [ix, iy] = point(x, y, r + 27, mid)
            t.setAttribute('text-anchor', 'middle')
            destinations.set(t, [Math.max(22, Math.min(w - 22, ix)), iy + 4])
            t.dataset.space = String(Math.max(41, Math.min(ix, w - ix) * 2 - 6))
            if (group.length > 9) t.style.display = 'none'
          }
          if (narrow) t.dataset.short = 'yes'
        }
      } else {
        const row = top + (cues.indexOf(cue) + .5) * step
        const width = maxLength * q.minutes / 30
        strokes.set(cue.id, stroke((f) => [cx + side * (gutter + f * width), row], 6, owner))
        if (version < 4) label(fixed, stamp(q.start), 'tick', cx, row + 4)
        destinations.set(t, [cx + side * (gutter + width + 12), row + 4])
        t.setAttribute('text-anchor', side > 0 ? 'start' : 'end')
        t.dataset.space = String(Math.max(1, cx - gutter - width - 20))
        t.style.display = ''
      }
    }
  }
  describe()
  return strokes
}

// Only one page can be edited. When changing cues, carry the old words
// home on their own lines while the new ones come out of their arc.
const returns = new Map<string, HTMLElement>()
function returnWords() {
  const old = marks.find((m) => m.cue === chosen)!
  if (!old.lines[0]?.scale) return
  const copy = sheet.cloneNode(true) as HTMLElement
  copy.inert = true
  copy.removeAttribute('id')
  copy.removeAttribute('aria-labelledby')
  copy.setAttribute('aria-hidden', 'true')
  for (const node of copy.querySelectorAll('[id]')) node.removeAttribute('id')
  returns.get(chosen.id)?.remove()
  returns.set(chosen.id, copy)
  field.append(copy)
}
function carry(page: HTMLElement, lines: Branch[], full: number) {
  const width = Number.parseFloat(sheet.style.getPropertyValue('--page'))
  const title = page.firstElementChild as HTMLElement
  const along = page.lastElementChild as HTMLElement
  const phases = page.querySelectorAll<HTMLElement>('.phase')
  for (const [i, line] of lines.entries()) {
    const half = (line.points.length - 1) / 2
    const first = line.points[Math.floor(half)]!, last = line.points[Math.ceil(half)]!
    const x = (first[0] + last[0]) / 2, y = (first[1] + last[1]) / 2
    const s = line.scale
    const tx = x - width / 2
    const phase = phases[i]!
    phase.style.transform = 'translate(' + tx + 'px,' + (y - row) + 'px) scale(' + s + ')'
    const button = phase.querySelector('button')!
    button.style.transform = 'translateY(' + ((1 - full) * row / 2) + 'px) scale(' + full + ')'
    if (i === 0) {
      title.style.transform = 'translate(' + tx + 'px,calc(-100% + ' + (y - (row + 8) * s) +
        'px)) scale(' + s + ')'
    }
    if (i === 2) {
      along.style.transform = 'translate(' + tx + 'px,' + (y + 9 * full) + 'px) scale(' +
        (s * full) + ')'
    }
  }
}
function trace(m: typeof marks[number], width: number) {
  const { cue, g, ink, pieces, halo, pin, lines, opening, detail } = m
  const selected = cue === chosen
  const done = cue.data.phases
  const size = lines[0]!.scale
  ink.style.visibility = ''
  // Leave a filament at the original location while the three strokes open.
  ink.style.strokeWidth = String(2.5 * size)
  halo.style.strokeWidth = String((width + 16) * detail * (selected ? 1 : 0))
  halo.style.stroke = 'color-mix(in srgb,currentColor 13%,transparent)'
  const core = selected ? 5 : 2.8
  pin.style.r = core * detail + 'px'
  pin.style.strokeWidth = String(2 * detail)
  g.classList.toggle('completed', done.every((p) => p.done))
  for (const [i, p] of pieces.entries()) {
    const line = lines[i]!
    p.setAttribute('d', 'M' + line.points.join('L'))
    p.setAttribute(
      'stroke',
      done[i]!.done
        ? 'color-mix(in srgb, var(--ink) ' + (extent * 100) + '%, var(--dot))'
        : 'currentColor',
    )
    p.removeAttribute('opacity')
    const weight = width + (selected ? 3 : 0) * detail
    p.setAttribute('stroke-width', String(weight + (1.5 - weight) * Math.min(1, size * 4)))
  }
  const page = selected ? sheet : returns.get(cue.id)
  if (page) carry(page, lines, opening)
  if (!size && !selected && page) {
    returns.delete(cue.id)
    page.remove()
  }
}
let extent = 0, depth = 0, timeline = 0
const guides = owners.map(() => ({ r: 0, ry: 0, lift: 0, total: 0, font: 0 }))
function flowing(view: View, destination: Scene, scale: number, lift: number, passing: boolean) {
  const w = field.clientWidth, h = field.clientHeight
  const cx = w / 2, cy = h / 2
  const spread = extent, deep = depth, time = timeline
  const wide = view !== 'fold'
  const byTime = view === 'time' && !editing && inside === null
  const mix = (a: number, b: number, t: number) => a + (b - a) * t
  const foot = footer.offsetTop + footer.offsetHeight / 2 - field.offsetTop
  const trailX = trail.offsetLeft
  // A ring crossing from below the work to its upper corner takes the
  // outside route. Its caption, guide and every joined piece travel together.
  const bends = hubs.map(({ hub }, i) => {
    const { e: x, f: y } = hub.transform.baseVal.getItem(0).matrix
    const [u, v] = destinations.get(hub)!
    const old = guides[i]!.r
    const end = Number(hub.dataset.radius)
    const viaEdge = wide && spread === 1 && !byTime && !time &&
      Math.max(y, v) > cy + h * .12 && Math.min(y, v) < 80 && Math.min(old, end) <= 20
    return (t: number): Point => {
      if (!viaEdge || t === 0 || t === 1) return [0, 0]
      const f = y > v ? t : 1 - t
      const dx = Math.max(0, w - mix(old, end, t) - 14 - mix(x, u, t))
      return [dx * (1 - (1 - f) ** 3) * (1 - f ** 6), Math.abs(v - y) * f * (1 - f)]
    }
  })
  const branches = marks.map((m) => {
    const points = destination.get(m.cue.id)!.points
    const owner = m.cue.data.owner
    const before = shown.get(m.cue.id)!.points[16]!
    const radius = guides[owner]!.r
    const target = Number(hubs[owner]!.hub.dataset.radius)
    const wrap = version === 4 && wide && deep === 1 && inside === owner &&
      Math.min(radius, target) === 20 &&
      Math.max(radius, target) > 75
    const route = wrap
      ? (t: number) =>
        radius > target ? around(w, before, points[16]!, t) : around(w, points[16]!, before, 1 - t)
      : null
    const old = m.lines.length
      ? m.lines
      : ruled(divide(shown.get(m.cue.id)!.points, 0, 0), 0, 0, 0, 0, 0)
    const goal = ruled(
      divide(points, 0, 0),
      cx,
      cy + (version === 5 ? 8 : 26) + lift,
      Number.parseFloat(sheet.style.getPropertyValue('--page')),
      row,
      m.cue === chosen ? scale : 0,
    )
    const full = wide && !m.g.classList.contains('pocket') && (version === 5 || !editing)
    const label = full && m.title.style.display !== 'none'
    m.title.style.display = ''
    const tick = el(fixed, 'text', 'tick')
    tick.setAttribute('text-anchor', 'middle')
    tick.textContent = stamp(m.cue.data.start)
    const start = arcs.get(m.cue.id), end = targets.get(m.cue.id)
    const rotate = start && end && wide && !pending && !release &&
      Math.min(start.rx, end.rx) > 20 &&
      (Math.abs(start.ry - start.rx) > .1 || Math.abs(end.ry - end.rx) > .1 || deep || editing ||
        inside !== null)
    return {
      m,
      old,
      goal,
      route,
      start,
      end,
      rotate,
      detail: m.detail,
      word: m.word,
      label,
      full,
      tick,
    }
  })
  const rings = hubs.map(({ hub, total }, i) => {
    const circle = el(fixed, 'circle', 'line')
    const axis = el(fixed, 'path', 'line')
    const mini = hub.classList.contains('mini')
    const node = hub.querySelector<SVGTextElement>('.node')!
    node.style.fontSize = ''
    const font = parseFloat(getComputedStyle(node).fontSize)
    const small = hub.classList.contains('home') && (w < 680 || innerHeight <= 680)
    const r = wide && !byTime ? Number(hub.dataset.radius) : 0
    const lift = wide ? parseFloat(hub.style.getPropertyValue('--lift')) + (mini ? 39 : 0) : 0
    const live = guides[i]!
    return {
      live,
      old: { ...live },
      r,
      lift,
      show: wide && !mini && !small &&
          !(version === 5 && hub.classList.contains('home') && Number(hub.dataset.vertical) < 240)
        ? 1
        : 0,
      node,
      total,
      circle,
      axis,
      hub,
      font,
    }
  })
  return (t: number, scene: Scene) => {
    extent = mix(spread, Number(wide), t)
    depth = mix(deep, Number(editing || inside !== null), t)
    timeline = mix(time, Number(byTime), t)
    // Let the caption and the details exchange places at the seed.
    const body = extent * extent
    const offsets = bends.map((b) => b(t))
    hubs.forEach(({ hub }, i) => {
      const [dx, dy] = offsets[i]!
      const { e: x, f: y } = hub.transform.baseVal.getItem(0).matrix
      place(hub, x + dx, y + dy)
    })
    footer.style.transform = 'translateY(' + ((cy - foot) * (1 - body)) + 'px) scale(' + body + ')'
    seed.style.transform = 'translate(-50%,-50%) scale(' + (1 - extent) + ')'
    trail.style.transform = 'translate(' + ((cx - trailX) * (1 - depth)) + 'px,' +
      ((cy - 36) * (1 - depth)) + 'px) scale(' + depth + ')'
    for (const { live, old, r, lift, show, node, total, hub, font, circle, axis } of rings) {
      const { e: x, f: y } = hub.transform.baseVal.getItem(0).matrix
      live.r = mix(old.r, r, t)
      live.ry = mix(old.ry, r ? Number(hub.dataset.vertical) : 0, t)
      live.lift = mix(old.lift, lift, t)
      live.total = mix(old.total, show, t)
      live.font = mix(old.font || font, font, t)
      node.style.fontSize = live.font + 'px'
      node.setAttribute('transform', 'translate(0 ' + (live.lift - 1) + ') scale(' + body + ')')
      total.setAttribute(
        'transform',
        'translate(0 ' + (live.lift + 21 * live.total) + ') scale(' + (live.total * body) + ')',
      )
      place(circle, x, y)
      circle.setAttribute('r', String(live.r))
      if (live.r && version === 5) {
        circle.setAttribute(
          'transform',
          'translate(' + x + ' ' + y + ') scale(1 ' + (live.ry / live.r) + ')',
        )
      }
      const step = Math.min(49, (h - 93) / cues.length)
      const left = cx + (hub === hubs[0]!.hub ? -1 : 1) * (w < 360 ? 32 : 43)
      axis.setAttribute(
        'd',
        'M' + mix(x, left, timeline) + ',' + mix(y, cy - step * cues.length / 2 + 28, timeline) +
          'v' + (timeline * step * cues.length),
      )
      axis.style.strokeWidth = String(timeline)
    }
    for (
      const { m, old, goal, route, start, end, rotate, detail, word, label, full, tick } of branches
    ) {
      // Along the same route, let the outgoing words pass first.
      const step = passing && goal[0]!.scale
        ? Math.max(0, (t - .48) / .52)
        : passing && old[0]!.scale
        ? Math.min(1, t / .52)
        : t
      m.lines = travel(old, goal, step)

      m.detail = mix(detail, Number(full), t)
      m.word = mix(word, Number(label), t)
      const stroke = scene.get(m.cue.id)!
      let labelPoint: Point | undefined
      if (rotate && start && end) {
        const a = turn(start, end, t)
        arcs.set(m.cue.id, a)
        stroke.points = stroke.points.map((_, i) => position(a, i / (stroke.points.length - 1)))
        if (!old[0]!.scale && !goal[0]!.scale) {
          m.lines = ruled(divide(stroke.points, 0, 0), 0, 0, 0, 0, 0)
        }
        if (t > 0 && t < 1) {
          const origin = outside(start, w), dest = outside(end, w), mid = outside(a, w)
          const { e, f } = m.title.transform.baseVal.getItem(0).matrix
          labelPoint = [
            e + mid[0] - mix(origin[0], dest[0], t),
            f + mid[1] - mix(origin[1], dest[1], t),
          ]
        }
      } else if (t === 1 && end) arcs.set(m.cue.id, end)
      else arcs.delete(m.cue.id)
      const bend = t > 0 && t < 1 ? route?.(t) : null
      const [dx, dy] = bend ? [bend.dx, bend.dy] : offsets[m.cue.data.owner]!
      if (bend || dx || dy) {
        const shift = bend?.shift ?? (([x, y]: Point): Point => [x + dx, y + dy])
        stroke.points = stroke.points.map(shift)
        if (!old[0]!.scale && !goal[0]!.scale) {
          for (const line of m.lines) line.points = line.points.map(shift)
        }
      }
      const [x, y] = stroke.points[16]!
      const mat = m.title.transform.baseVal.getItem(0).matrix
      const [tx, ty] = labelPoint ?? (bend ? bend.shift([mat.e, mat.f]) : [mat.e + dx, mat.f + dy])
      m.title.setAttribute(
        'transform',
        'translate(' + tx + ' ' + ty + ') scale(' + (m.word * m.word * (bend?.gather ?? 1)) + ')',
      )
      tick.setAttribute(
        'transform',
        'translate(' + mix(x, cx, timeline) + ' ' + (y + 4 * timeline) + ') scale(' + timeline +
          ')',
      )
    }
  }
}
function clearFlow() {
  for (const copy of returns.values()) copy.remove()
  returns.clear()
  for (
    const el of [
      seed,
      footer,
      trail,
      heading,
      byId('along'),
      ...sheet.querySelectorAll<HTMLElement>('.phase,.phase button'),
    ]
  ) {
    el.style.transform = ''
  }
  for (const m of marks) {
    m.lines = []
    for (const el of [m.pin, m.ink, m.halo]) el.removeAttribute('style')
  }
  for (const { hub, total } of hubs) {
    const node = hub.querySelector<SVGTextElement>('.node')!
    node.style.fontSize = ''
    place(total, 0, 21)
  }
}

let shown: Scene
function paint(scene: Scene) {
  shown = scene
  for (const m of marks) {
    const { cue, g, halo, ink, pin, touch, pieces, opening } = m
    const s = scene.get(cue.id)!
    const d = 'M' + s.points.join('L')
    const colour = `color-mix(in srgb, var(--b) ${100 * s.colour}%, var(--a))`
    g.style.color = version >= 4
      ? `color-mix(in srgb,var(--dot),${colour} ${extent * 100}%)`
      : colour
    for (const line of [halo, ink, touch]) line.setAttribute('d', d)
    if (version >= 4 && m.lines.length) {
      if (g.classList.contains('held') && !pending) {
        m.lines = ruled(divide(s.points, 0, 0), 0, 0, 0, 0, 0)
      }
      trace(m, s.width)
      place(pin, ...s.points[16]!)
      continue
    }
    ink.setAttribute('stroke-width', String(s.width + (cue === chosen ? 3 : 0)))
    halo.setAttribute('stroke-width', String(s.width + 16))
    const split = opening > 0 || (version >= 3 && cue.data.phases.some((p) => p.done))
    ink.style.visibility = split ? 'hidden' : ''
    g.classList.toggle('completed', version >= 3 && cue.data.phases.every((p) => p.done))
    if (split) {
      const lines = divide(s.points, opening, row)
      for (const [index, p] of pieces.entries()) {
        p.setAttribute('d', 'M' + lines[index]!.join('L'))
        const done = cue.data.phases[index]!.done
        p.setAttribute(
          'stroke-width',
          String(
            g.classList.contains('pocket')
              ? 2.5
              : s.width + (cue === chosen ? 3 * (1 - opening) : 0),
          ),
        )
        p.setAttribute('stroke', done ? 'var(--ink)' : 'currentColor')
        p.setAttribute('opacity', String(done ? 1 : 1 - opening * .45))
      }
    } else for (const p of pieces) p.removeAttribute('d')
    place(pin, ...s.points[Math.floor(s.points.length / 2)]!)
  }
}

let frame = 0
function change(view: View, instant = false, gesture = false) {
  // A command can arrive before ResizeObserver delivers a smaller frame.
  // Never animate from offscreen coordinates in the old arrangement.
  if (fitRoom()) instant = true
  if (!gesture) release?.()
  field.dataset.version = String(version)
  field.dataset.level = editing ? 'cue' : inside === null ? 'wide' : 'inside'
  const deep = inside !== null || editing
  trail.inert = !deep
  trail.querySelector('span')!.textContent = editing && inside !== null
    ? owners[inside]!
    : (view === 'time' ? 'Time' : 'Crews')
  sheet.inert = !editing
  if (editing || inside !== null) showBody()
  const opening = marks.map((m) => m.opening)
  const wasOpen = Number(sheet.style.opacity)
  cancelAnimationFrame(frame)
  field.dataset.view = view
  if (view === 'fold' && current !== 'fold') previous = current
  current = view
  for (const choice of views) byId(choice).setAttribute('aria-pressed', String(choice === view))
  nav.style.setProperty('--at', String(views.indexOf(view)))
  const folded = view === 'fold'
  footer.inert = folded
  seed.inert = !folded
  seed.hidden = version < 4
  svg.style.visibility = 'visible'
  svg.style.pointerEvents = 'none'
  svg.toggleAttribute('inert', folded)
  svg.setAttribute('aria-hidden', String(folded))
  field.dataset.moving = 'true'
  const tracks = fixed
  fixed = el(svg, 'g', 'tracks')
  svg.prepend(fixed)
  fixed.setAttribute('aria-hidden', 'true')
  for (const old of svg.querySelectorAll('.tracks')) {
    if (old !== fixed && old !== tracks) old.remove()
  }
  // A caption can switch alignment on the journey. Start from its actual
  // centre so changing the anchor never jumps a word across its cue.
  const centres = marks.map(({ title }) => {
    const r = title.getBoundingClientRect()
    return r.width ? r.x + r.width / 2 : null
  })
  const words = marks.map((m) => m.title.textContent)
  const destination = layout(view)
  if (version >= 4) {
    for (const [i, m] of marks.entries()) {
      if (
        m.word > 0 &&
        ((editing && version === 4) || m.g.classList.contains('pocket') ||
          m.title.style.display === 'none')
      ) m.title.textContent = words[i]!
    }
  }
  for (const [i, { title }] of marks.entries()) {
    const before = centres[i]
    if (before == null) continue
    const r = title.getBoundingClientRect()
    if (!r.width) continue
    const a = title.transform.baseVal.getItem(0).matrix
    place(title, a.e + before - r.x - r.width / 2, a.f)
  }
  const reading = inside !== null && !editing && chosen.data.owner === inside && version >= 3
  const scaleFrom = sheetScale, liftFrom = sheetLift
  const scaleTo = reading ? previewSize : 1
  const liftTo = reading ? row * .45 * previewSize : 0
  const move = passage(shown, destination)
  const labels = Array.from(destinations, ([e, [x, y]]) => {
    const a = e.transform.baseVal.getItem(0).matrix
    return { e, x, y, u: a.e, v: a.f }
  })
  const wasVisible = Number(legend.style.opacity)
  const wasTracks = Number(tracks.style.opacity || 1)
  const passing = version >= 4 && (reading || editing) &&
    marks.some((m) => m.cue !== chosen && m.lines[0]?.scale)
  const flow = version >= 4
    ? flowing(view, destination, reading || editing ? scaleTo : 0, liftTo, passing)
    : null
  if (flow) {
    tracks.remove()
    legend.style.opacity = sheet.style.opacity = '1'
    sheet.style.transform = 'none'
    for (const m of marks) m.title.style.opacity = m.pin.style.opacity = '1'
  }
  const slide = version === 5 ? lettering.begin() : null
  const movingAcross = sideways
  sideways = false
  const start = performance.now()
  const duration = instant || reduce.matches
    ? 0
    : gesture
    ? 150
    : movingAcross
    ? 580
    : passing
    ? 1040
    : 740
  function draw(now: number) {
    const t = duration ? Math.min(1, Math.max(0, (now - start) / duration)) : 1
    const eased = gesture
      ? 1 - (1 - t) ** 3
      : passing
      ? t * t * (3 - 2 * t)
      : t * t * t * (10 + t * (-15 + 6 * t))
    for (const [i, m] of marks.entries()) {
      const end = editing && chosen === m.cue ? 1 : 0
      const rate = passing
        ? (chosen === m.cue ? Math.max(0, (eased - .48) / .52) : Math.min(1, eased / .52))
        : eased
      m.opening = opening[i]! + (end - opening[i]!) * rate
    }
    slide?.(eased)
    if (flow) {
      const scene = move(eased)
      for (const { e, x, y, u, v } of labels) place(e, u + (x - u) * eased, v + (y - v) * eased)
      flow(eased, scene)
      paint(scene)
    } else {
      sheetScale = scaleFrom + (scaleTo - scaleFrom) * eased
      sheetLift = liftFrom + (liftTo - liftFrom) * eased
      sheet.style.transform = 'translate(-50%,calc(-50% + ' + sheetLift + 'px)) scale(' +
        sheetScale +
        ')'
      const content = editing || reading
      sheet.style.opacity = String(
        content
          ? wasOpen + (1 - wasOpen) * Math.max(0, 2 * eased - 1)
          : wasOpen * Math.max(0, 1 - 2 * eased),
      )
      paint(move(eased))
      const visible = wasVisible + ((folded ? 0 : 1) - wasVisible) * eased
      const alpha = Math.max(0, visible * 2 - 1)
      for (const { e, x, y, u, v } of labels) place(e, u + (x - u) * eased, v + (y - v) * eased)
      for (const { title, pin } of marks) {
        title.style.opacity = String(alpha)
        pin.style.opacity = String(visible)
      }
      legend.style.opacity = String(visible)
      fixed.style.opacity = String(eased)
      tracks.style.opacity = String(wasTracks * (1 - eased))
    }
    if (t < 1) frame = requestAnimationFrame(draw)
    else {
      tracks.remove()
      seed.hidden = !folded
      svg.style.visibility = folded && !flow ? 'hidden' : 'visible'
      svg.style.pointerEvents = folded ? 'none' : ''
      field.dataset.moving = 'false'
    }
  }
  draw(gesture ? start + 12 : start)
}
for (const view of views) {
  byId(view).onclick = () => {
    overview()
    change(view)
  }
}
seed.onclick = () => {
  change(previous)
  byId(previous).focus()
}
document.addEventListener('keydown', (e) => {
  if (release) {
    if (e.key === 'Escape') release()
    e.preventDefault()
    return
  }
  if (e.isComposing || e.altKey || e.metaKey || e.ctrlKey || e.repeat) return
  if (e.key === 'Escape' && (e.target !== caption || editing || inside !== null)) out()
  if (version < 3 || e.target instanceof HTMLInputElement) return
  if (e.key === '-' || e.key === '_') {
    e.preventDefault()
    out()
  }
  if (e.key === '+' || e.key === '=') {
    e.preventDefault()
    advance(chosen)
  }
})
function advance(cue: Atom<Cue>) {
  if (current === 'fold') {
    change(previous)
    byId(previous).focus()
  } else if (!editing) {
    if (inside === null && current === 'crew') {
      select(cue)
      enterCrew(cue.data.owner)
    } else if (inside === null || cue.data.owner === inside) enterCue(cue)
  }
}
// One stop per wheel gesture. Leave browser magnification and text editing alone.
let lastWheel = -Infinity, lastDirection = 0, wheelSum = 0, travelled = false
field.addEventListener('wheel', (e) => {
  if (
    version < 3 || e.ctrlKey || e.metaKey || release ||
    e.target instanceof HTMLInputElement || Math.abs(e.deltaY) <= Math.abs(e.deltaX)
  ) return
  if (document.documentElement.scrollHeight > innerHeight) return
  e.preventDefault()
  const direction = Math.sign(e.deltaY)
  if (e.timeStamp - lastWheel > 165 || direction !== lastDirection) {
    wheelSum = 0
    travelled = false
  }
  lastWheel = e.timeStamp
  lastDirection = direction
  wheelSum += Math.abs(e.deltaY) * (e.deltaMode ? 35 : 1)
  if (travelled || wheelSum < 28) return
  travelled = true
  if (direction > 0) {
    out()
    return
  }
  const hit = e.target instanceof Element ? e.target : null
  const hub = hit?.closest('.hub')
  if (hub && current === 'crew' && inside === null && !editing) {
    enterCrew(hubs.findIndex((h) => h.hub === hub))
    return
  }
  const item = hit?.closest('.item')
  const cue = cues.find((c) => c.id === item?.id)
  if (!cue && current === 'crew' && inside === null) {
    const b = field.getBoundingClientRect()
    const d = (k: number) => {
      const [x, y] = centres.get(k)!
      return Math.hypot(e.clientX - b.x - x, e.clientY - b.y - y)
    }
    enterCrew(d(0) < d(1) ? 0 : 1)
    return
  }
  advance(cue ?? chosen)
}, { passive: false })
const layouts = new Map<boolean, { size: number[]; positions: Map<number, Point> }>()
let size = [field.clientWidth, field.clientHeight]
function fitRoom() {
  if (field.clientWidth === size[0] && field.clientHeight === size[1]) return false
  // Different shapes need different room. Keep the most recent arrangement
  // of each orientation, including when a phone is turned back.
  const portrait = size[0]! < size[1]! * 1.08
  if (positions.size) layouts.set(portrait, { size, positions: new Map(positions) })
  positions.clear()
  size = [field.clientWidth, field.clientHeight]
  const last = layouts.get(size[0]! < size[1]! * 1.08)
  if (last && last.size[0] === size[0] && last.size[1] === size[1]) {
    for (const [owner, p] of last.positions) {
      positions.set(owner, p)
    }
  }
  return true
}
new ResizeObserver(() => {
  if (field.clientWidth !== size[0] || field.clientHeight !== size[1]) change(current, true)
}).observe(field)
reduce.onchange = () => change(current, true)
shown = layout('fold')
legend.style.opacity = '0'
for (const [e, [x, y]] of destinations) place(e, x, y)
select(chosen)
if (location.hash === '#dot') change('fold', true)
else change('crew')
