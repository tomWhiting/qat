// One run, seven audio blocks. Durations in ms. The three contributors
// keep the same sample address at every distance.
const disk = 6, output = 7
const subjects = [
  ['Nova', 'Building playback', 0x79e3ce, 'Block 4 broke up. Follow its peak to the source.'],
  [
    'Iris',
    'Tracing disk waits',
    0xffbb78,
    'Read stalled on block 4. Compare a warm cache with the first read.',
  ],
  ['Sol', 'Encoding audio', 0x92bfff, 'I sent the same seven blocks to Echo for a round trip.'],
  [
    'Echo',
    'Checking the mix',
    0xb9abff,
    'The decoded packets match Sol’s source. The delay is upstream.',
  ],
  [
    'Vale',
    'Needs an answer',
    0xffcf76,
    'Keep a 10 ms buffer or allow 16 ms? More room costs latency.',
  ],
  [
    'Kite',
    'Fix to review',
    0xf4a7c6,
    'Prefetch moves the read off the callback. Compare the same block with and without it.',
  ],
  ['Disk reads', 'Cold and prefetched reads', 0x8ad7ed],
  ['Output', 'Playback against the buffer', 0x96e2c0],
]
const edges = [
  [0, 1, 'Block 4 · read delay'],
  [0, 2, 'Audio packets'],
  [2, 3, 'Round trip · 7 blocks'],
  [0, 4, 'Buffer decision'],
  [1, 5, 'Prefetch trial'],
  [1, disk, 'Source measurements'],
  [disk, 5, 'Prefetch trial'],
  [3, output, 'Mixed output'],
  [output, 4, 'Buffer decision'],
]
// A second route to the same offscreen subject shares the visible
// station until entered. Carry each outer branch with its own station.
const outer = edges.filter(([from]) => from < disk)
const source = (i) => i === disk ? 1 : 3
const connectionOf = (l, m) => edges.find(([a, b]) => (a === l && b === m) || (a === m && b === l))
const relation = (l, m) => connectionOf(l, m)?.[2]
// Local addresses survive renames and display ordering. A live station
// supplies its own exchange-qualified address.
const addresses = ['nova', 'iris', 'sol', 'echo', 'vale', 'kite', 'disk', 'output']
const names = subjects.map((p) => p[0])
const channels = ['Read', 'Encode', 'Mix']
const measured = [
  [1.4, 2.6, 1.1, 9.2, 1.5, 2.3, 1.7],
  [2.4, 2, 3.8, 2.8, 2.2, 3.6, 2],
  [1.1, 2.2, 1.5, 1.6, 2.8, 1.2, 1.6],
]
const warm = [1, 1.4, .9, 1.8, 1.2, 1.5, 1]
const dim = 0x58718a
const pi = Math.PI, tau = 2 * pi
const lerp = (a, b, t) => a + (b - a) * t
const clamp = (v) => Math.min(1, Math.max(0, v))
const ease = (t) => clamp(t) ** 2 * (3 - 2 * clamp(t))
const mixColour = (a, b, t) =>
  [16, 8, 0].reduce((c, n) => c | (Math.round(lerp((a >> n) & 255, (b >> n) & 255, t)) << n), 0)
export function run() {
  const state = { buffer: 10, choice: false, reviewed: false, prefetch: false }
  const logs = subjects.slice(0, disk).map((p) => [p[3]])
  const first = subjects.map(() => 0)
  function trim(id, limit = 40) {
    const n = Math.max(0, logs[id].length - limit)
    if (n) logs[id].splice(0, n)
    first[id] += n
  }
  function values(id) {
    const read = state.prefetch ? warm : measured[0]
    if (id === disk) return measured[0].slice()
    if (id === 4) return Array(7).fill(state.buffer)
    if (id === 1) return read.slice()
    if (id === 2 || id === 3) return measured[id - 1].slice()
    return (id === 5 ? warm : read).map((v, j) => v + measured[1][j] + measured[2][j])
  }
  const test = () => {
    const data = values(0)
    const misses = data.flatMap((n, i) => n > state.buffer ? [i + 1] : [])
    return Math.max(...data).toFixed(1) + ' ms peak · ' +
      (misses.length ? 'late on ' + misses.join(', ') : 'all seven fit')
  }
  function send(id, text) {
    if (!logs[id] || !text.trim()) return
    const cmd = text.trim().slice(0, 480), log = logs[id]
    const reply = (msg) => log.push(msg)
    if (cmd === 'clear') {
      trim(id, 0)
      return
    }
    log.push('› ' + cmd)
    if (cmd === 'test') reply(test())
    else if (cmd === 'help') reply('test · block 1–7 · clear · or write a note')
    else if (/^block [1-7]$/.test(cmd)) {
      const i = Number(cmd.slice(-1)) - 1
      reply(
        names[id] + ' · ' + values(id)[i].toFixed(1) + ' ms · total ' +
          sample(id, i).total.toFixed(1) +
          ' ms',
      )
    } else if (cmd.startsWith('block ')) reply('Choose a block from 1 to 7.')
    else reply('Note kept here with ' + names[id] + '.')
    trim(id)
  }
  function act(id, k) {
    if (id === 4 && [10, 16].includes(k)) {
      state.buffer = k
      state.choice = true
      logs[id].push('Answered · ' + k + ' ms. ' + test())
    } else if (id === 5 && typeof k === 'boolean') {
      state.prefetch = k
      state.reviewed = true
      logs[id].push((k ? 'Prefetch on. ' : 'Prefetch off. ') + test())
    } else return
    trim(id)
    logs[0].push(names[id] + ' · ' + logs[id].at(-1))
    trim(0)
  }
  // Keep a trial separate from the currently running configuration.
  function sample(i, j) {
    const parts = [
      i === 5 ? warm[j] : i === disk ? measured[0][j] : values(1)[j],
      measured[1][j],
      measured[2][j],
    ]
    const total = parts.reduce((a, b) => a + b, 0)
    return { parts, total, reading: values(i)[j], lead: i >= 1 && i <= 3 ? i : 1 }
  }
  return { state, values, sample, logs, first, test, send, act }
}

// Positions are local to a place. Neither the other stations nor their
// relationships move when the observer changes scale.
const seat = (i) => ({
  kind: i >= disk ? 'trace' : 'agent',
  i,
  id: addresses[i],
  title: names[i],
  colour: subjects[i][2],
})
const root = { kind: 'root', id: 'relay', title: 'Sound check', colour: 0xb0d6fa }
const anchor = (item, u, v, z) => ({ ...item, u, v, z })
// Use the same row of the evolving region for drawing, placement and picking.
export function position(core, b, u, v) {
  const span = core.lorien_span(v, b.open ?? 1)
  return [b.x + b.w * span * (u - .5), b.y + b.h * (v - .5)]
}
const mix = (p, q, t) => p.map((n, i) => lerp(n, q[i], t))
export function camera(core, w, h, { u, v, z }, t, pick = { x: u, y: v }) {
  const ptr = core.lorien_approach(w, h, u, v, z, t, pick.x, pick.y)
  if (!ptr) throw Error('Invalid passage')
  const [x, y, width, height] = new Float64Array(core.memory.buffer, ptr, 4)
  return { x, y, w: width, h: height }
}
const arc = (x, y, r, angle) => [x + r * Math.cos(angle), y + r * Math.sin(angle)]

const peers = subjects.map((_, i) => edges.flatMap(([l, m]) => l === i ? [m] : m === i ? [l] : []))
// A working view only knows its incident lines. Their far ends can be
// outside the window. The boundary address is where travel starts.
const order = [disk, 4, 1, 0, 5, 2, 3, output]
function exits(i) {
  // Output is downstream from the mix and upstream of the buffer decision.
  const side = (j) =>
    i === output && j === 4
      ? 1
      : i === 4 && j === output
      ? 0
      : Number(order.indexOf(j) > order.indexOf(i))
  return peers[i].map((j) => {
    const u = side(j)
    const same = peers[i].filter((k) => side(k) === u)
    const v = .735 + (same.indexOf(j) - (same.length - 1) / 2) * .27
    return anchor({ ...seat(j), via: true }, u, v, 1)
  })
}
const tasks = [
  'Playback',
  'Read time',
  'Encode time',
  'Mix time',
  'Buffer',
  'Prefetch',
  'Cold read',
  'Output',
]
// Carry the same anchors between the narrow and wide arrangements.
// Make room horizontally before the trace moves up beside the editor.
const spread = (w) => clamp((w - 390) / 390)
const beside = (w) => ease(spread(w) * 2)
const lift = (w) => ease(spread(w) * 2 - 1)
export function contents(scene, w, lab, rows) {
  const { i, kind, colour } = scene
  const wide = spread(w)
  if (kind === 'root') {
    const compact = [[.445, .42], [.205, .132], [.815, .515], [.617, .803], [.206, .79], [
      .76,
      .076,
    ]]
    const expanded = [[.44, .47], [.23, .2], [.826, .34], [.726, .69], [.218, .73], [.572, .2]]
    const points = compact.map((p, j) => mix(p, expanded[j], wide))
    return [
      ...points.map(([u, v], j) => anchor(seat(j), u, v, .226)),
      anchor({ ...seat(disk), via: true }, 0, points[1][1], 1),
      anchor({ ...seat(output), via: true }, 1, points[3][1], 1),
    ]
  }
  if (kind === 'agent') {
    const graph = { kind: 'trace', id: 'signal', i, colour, title: tasks[i] }
    const terminal = { kind: 'term', id: 'console', title: 'Terminal', i, colour }
    const links = exits(i)
    return [
      anchor(terminal, lerp(.5, .334, beside(w)), lerp(.165, .286, lift(w)), lerp(.44, .5, wide)),
      anchor(graph, lerp(.5, .815, beside(w)), lerp(.457, .32, lift(w)), lerp(.257, .29, wide)),
      ...links,
    ]
  }
  if (kind === 'trace') {
    return lab.values(i).map((val, j) =>
      anchor(
        { kind: 'block', i, j, id: 'block-' + (j + 1), title: tasks[i] + ' · ' + (j + 1), colour },
        .104 + .792 * j / 6,
        .343 - .2 * val / 16,
        .123,
      )
    ).concat(exits(i))
  }
  if (kind === 'block') {
    const centres = rows(3, .183, .684)
    return [1, 2, 3].map((k, j) => anchor(seat(k), lerp(.23, .24, wide), centres[j], .198))
  }
  return []
}
// End at the stations' rims. Round the actual measured turn so a
// pointer follows precisely the same samples as the painted line.
export function connection(start, end, fromRadius, toRadius) {
  const [x, y] = start
  const dx = end[0] - x, dy = end[1] - y
  const ax = Math.abs(dx), ay = Math.abs(dy), dist = Math.hypot(dx, dy)
  const cut = (p, q, d) => {
    const len = Math.hypot(q[0] - p[0], q[1] - p[1])
    return mix(p, q, Math.min(1, d / len))
  }
  if (dist <= fromRadius + toRadius) return []
  const direct = () => [cut(start, end, fromRadius), cut(end, start, toRadius)]
  // Keep the elbow on the same path as the aspect ratio changes.
  // Approach the low station vertically where the two rims leave room.
  if (!ax || !ay) return direct()
  const high = dy > 0 ? start : end, low = dy > 0 ? end : start
  const sign = Math.sign(low[0] - high[0])
  const midpoint = mix(start, end, .5)
  const diagonal = [high[0] + sign * Math.max(0, ax - ay), high[1] + Math.max(0, ay - ax)]
  const corner = [low[0], high[1] + Math.min(ay * .45, ax * .68)]
  const clearance = Math.max(fromRadius, toRadius)
  const vertical = ease((ay / ax - .78) / .57) * ease((ax - clearance) / 42)
  const slant = ease((ay / ax - .08) / .27) * ease((ax - ay - clearance) / 74)
  const turn = mix(mix(midpoint, diagonal, slant), corner, vertical)
  const room = Math.min(
    Math.hypot(turn[0] - x, turn[1] - y) - fromRadius,
    Math.hypot(end[0] - turn[0], end[1] - turn[1]) - toRadius,
  )
  if (room < 5) return direct()
  const reach = Math.min(18, room * .8)
  const a = cut(turn, start, reach), b = cut(turn, end, reach)
  const points = [cut(start, turn, fromRadius)]
  const steps = Math.ceil(Math.sqrt(reach * 2))
  for (let k = 0; k <= steps; k++) {
    const t = k / steps
    points.push(mix(mix(a, turn, t), mix(turn, b, t), t))
  }
  points.push(cut(end, turn, toRadius))
  return points
}

// Morph centre lines before trimming. Both ends ride the actual moving
// circles, even while the bearing changes or the old corner straightens.
export function wire(core, before, after, t, reverse = 0, fraction = 1) {
  const route = bendWire(before, after, t, reverse)
  if (!route.length) return route
  const start = mix(before[0], after[0], t)
  const end = mix(before[1], after[1], t)
  if (route.length > 256) throw Error('Connection exceeds its vertex budget')
  const input = new Float64Array(core.memory.buffer, core.lorien_route_input(), 512)
  for (let i = 0; i < route.length; i++) {
    input[2 * i] = route[i][0]
    input[2 * i + 1] = route[i][1]
  }
  const ptr = core.lorien_route(route.length, ...start, ...end, fraction)
  if (!ptr) throw Error('Detached connection ' + [start, end, fraction])
  const result = new Float64Array(core.memory.buffer, ptr, 513)
  route.length = result[0]
  for (let i = 0; i < route.length; i++) {
    route[i][0] = result[1 + 2 * i]
    route[i][1] = result[2 + 2 * i]
  }
  return route
}

function bendWire(before, after, t, reverse) {
  const [a, b] = before, [c, d] = after
  const start = mix(a, c, t), end = mix(b, d, t)
  if (t === 0) return connection(a.slice(0, 2), b.slice(0, 2), a[2], b[2])
  const bend = 1 - ease(t * 1.65)
  const old = bend ? connection(a.slice(0, 2), b.slice(0, 2), a[2], b[2]) : null
  if (old?.length) {
    old.unshift(a.slice(0, 2))
    old.push(b.slice(0, 2))
  }
  const delta = end[0] - start[0], rise = end[1] - start[1]
  // The horizontal runs bend continuously into each other at the junction.
  const at = (
    f,
  ) => [
    start[0] + delta * f,
    start[1] + rise * lerp(f, ease((f - lerp(.08, .63, reverse)) / .29), t),
  ]
  const route = []
  const distance = (p, q) => Math.hypot(p[0] - q[0], p[1] - q[1])
  if (!old?.length) {
    if (t === 1 && rise !== 0) {
      route.push(at(0))
      const start = lerp(.08, .63, reverse)
      const count = Math.min(253, Math.max(12, Math.ceil(Math.sqrt(Math.abs(rise) * 5))))
      for (let k = 0; k <= count; k++) route.push(at(start + .29 * k / count))
      route.push(at(1))
    } else {
      const n = rise === 0 ? 1 : 36
      for (let i = 0; i <= n; i++) route.push(at(i / n))
    }
  } else {
    let total = 0
    const lengths = old.map((p, i) => i ? total += distance(p, old[i - 1]) : 0)
    for (let k = 1; k < old.length; k++) {
      const n = Math.ceil(18 * (lengths[k] - lengths[k - 1]) / total)
      for (let j = k === 1 ? 0 : 1; j <= n; j++) {
        const u = j / n, f = lerp(lengths[k - 1], lengths[k], u) / total
        const p = mix(old[k - 1], old[k], u)
        // Remove the straight chord before carrying the bend, so neither
        // endpoint ever runs ahead of its station.
        const chord = mix(a, b, f)
        const q = at(f)
        route.push([q[0] + (p[0] - chord[0]) * bend, q[1] + (p[1] - chord[1]) * bend])
      }
    }
  }
  function trim(p) {
    let i = 1
    while (i < route.length && distance(route[i], p) <= p[2]) i++
    if (i === route.length) return false
    const u = route[i - 1], v = route[i]
    const dx = v[0] - u[0], dy = v[1] - u[1], x = u[0] - p[0], y = u[1] - p[1]
    const aa = dx * dx + dy * dy, bb = x * dx + y * dy
    const f = (Math.sqrt(Math.max(0, bb * bb - aa * (x * x + y * y - p[2] * p[2]))) - bb) / aa
    route.splice(0, i, mix(u, v, f))
    return true
  }
  if (!route.length || !trim(start)) return []
  route.reverse()
  return trim(end) ? route.reverse() : []
}

export function relay(a, core, ink) {
  const { button, caption, place } = a
  const { line, dot } = ink
  const coordinate = (b, u, v) => position(core, b, u, v)
  const lab = run()
  const { state } = lab
  const places = (s) => contents(s, a.width, lab, a.rows)
  const stack = [root]
  const leg = a.travel([0])
  const pin = a.travel([0])
  const fields = [], logs = []
  let passage = null,
    kept = -1,
    over = '',
    selected = 3,
    focus = '',
    landing = null,
    hits = [],
    rail = -1
  const top = () => stack.at(-1)
  const titleOf = (i) =>
    i === 4 && state.choice
      ? 'Buffer · ' + state.buffer + ' ms'
      : i === 5 && state.reviewed
      ? (state.prefetch ? 'Prefetch on' : 'Reviewed')
      : subjects[i][1]
  const read = (i, j = selected) => lab.values(i)[j].toFixed(1) + ' ms'
  const depth = () => stack.length - 1 + Number(!!passage?.inward)
  const ids = () => [...stack.slice(1), ...(passage?.inward ? [passage.child] : [])]
  let preview = 0, release = 0, carryWheel = null, lastRoll = -Infinity
  const aim = (inward) => {
    clearTimeout(release)
    carryWheel = null
    preview = 0
    passage.inward = inward
    leg.to([Number(inward)], performance.now(), a.quiet ? 0 : 355)
    over = ''
    rail = -1
    a.invalidate()
  }
  function enter(child, pick, partial = false) {
    if (passage || !child) return
    if (stack.length >= 32) return
    leg.to([0], performance.now(), 0)
    passage = { child: { ...child, pick }, prior: selected, inward: true }
    if (child.kind === 'block') selected = child.j
    if (!partial) {
      landing = null
      aim(true)
    }
  }
  function back() {
    landing = null
    carryWheel = null
    if (passage) {
      if (passage.inward) aim(false)
      return true
    }
    if (stack.length === 1) return true
    const child = stack.pop()
    passage = { child, prior: child.prior }
    leg.to([1], performance.now(), 0)
    aim(false)
    return true
  }
  function settle() {
    const { child, inward, prior, trail } = passage
    if (inward && trail) stack.push(...trail)
    else if (inward) stack.push({ ...child, prior })
    else selected = prior
    const here = top()
    focus = inward
      ? (here.kind === 'agent' || here.kind === 'term'
        ? 'type-' + here.i
        : here.kind === 'trace'
        ? 'go-block-' + (selected + 1)
        : 'go-' + addresses[lab.sample(here.i, here.j).lead])
      : (here.kind === 'agent' && (child.kind === 'term' || fields[here.i]?.value)
        ? 'type-' + here.i
        : 'go-' + child.id)
    passage = null
  }
  function keep() {
    if (passage) return
    kept = kept >= 0 ? -1 : top().i
    pin.to([Number(kept >= 0)], performance.now(), a.quiet ? 0 : 300)
    a.invalidate()
  }
  function forward() {
    if (passage) return
    const h = hits.find((h) => h.id === document.activeElement.id)
    enter(
      h?.child ??
        (top().kind === 'agent'
          ? hits.find((h) => h.child.kind === 'trace')
          : top().kind === 'trace'
          ? hits.find((h) => h.child.kind === 'block' && h.child.j === selected)
          : top().kind === 'block'
          ? hits.find((h) => h.child.i === lab.sample(top().i, top().j).lead)
          : hits[0])?.child,
    )
  }
  function nearest(x, y) {
    let best = Infinity, found
    for (const hit of hits) {
      const d = Math.hypot(
        Math.max(0, Math.abs(x - hit.x) - hit.w),
        Math.max(0, Math.abs(y - hit.y) - hit.h),
      )
      if (d < best && d < 14) {
        found = hit
        best = d
      }
    }
    return found
  }
  // Capture intent at the start of the push. Momentum from that push
  // cannot choose a second destination underneath a stationary pointer.
  const pointer = (x, y) => ({ x: clamp(x / a.width), y: clamp(y / a.height) })
  function roll(delta, x, y, now) {
    if (!delta) return
    const gap = now - lastRoll
    lastRoll = now
    // Only a new push or continuing effort can cross a landing. Never
    // bank a flick's trailing distance while a place is opening.
    if (!preview && landing && gap < 150) {
      delta = landing(delta, now, false)
      if (!delta) return
    }
    if (!preview) landing = null
    if (passage && !preview) {
      // A click has committed to the other end. Outward intent belongs
      // to that station even if the crossing hasn't finished painting.
      if (passage.child.via && passage.inward && !passage.trail) {
        if (delta < 0) carryWheel = { delta, x, y, now }
        return
      }
      if ((delta > 0) !== passage.inward) {
        if (Math.abs(delta) >= 4) {
          aim(delta > 0)
          landing = a.wheelLanding(Math.sign(delta), now, Math.abs(delta))
        }
      } else if ((passage.inward ? leg.values[0] : 1 - leg.values[0]) > .40) {
        // Continue from the newly displayed coordinates on the next
        // frame, even when the pointer hasn't moved.
        if (!carryWheel) leg.to([Number(passage.inward)], performance.now(), 185)
        carryWheel = {
          delta: Math.sign(delta) *
            Math.min(80, Math.abs(delta) + (carryWheel ? Math.abs(carryWheel.delta) : 0)),
          x,
          y,
          now,
        }
      }
      return
    }
    if (!passage) {
      if (delta < 0) {
        if (stack.length === 1) return
        // Escape follows history. Zoom follows containment. Keep the
        // original trail until a sideways arrival really leaves its map.
        const here = top()
        if (stack.length > 2 && (here.via || here.kind === 'agent')) {
          const child = places(root).find((p) => p.i === here.i)
          if (!child) return
          passage = { child, prior: selected, inward: false, trail: stack.splice(1) }
        } else {
          const child = stack.pop()
          passage = { child, prior: child.prior, inward: false }
        }
        leg.to([1], performance.now(), 0)
      } else {
        const target = destination(x, y)
        if (!target || target.line || target.child.via) return
        enter(target.child, pointer(x, y), true)
        if (!passage) return
      }
      over = ''
      rail = -1
    }
    const dir = passage.inward ? 1 : -1
    preview += delta * dir
    clearTimeout(release)
    if (preview >= 64 || preview <= 0 || a.quiet) {
      landing = a.wheelLanding(dir, now, Math.abs(delta))
      aim(preview > 0 ? dir > 0 : dir < 0)
      return
    }
    const p = .60 * preview / 64
    leg.to([dir > 0 ? p : 1 - p], performance.now(), 76)
    release = setTimeout(() => {
      if (preview >= 32) landing = a.wheelLanding(dir, now, Math.abs(delta))
      aim(preview >= 32 ? dir > 0 : dir < 0)
    }, 100)
    a.invalidate()
  }
  let tracks = []
  function railAt(x, y) {
    let best = 9, index = -1
    for (const [i, { points }] of tracks.entries()) {
      for (let j = 1; j < points.length; j++) {
        const distance = a.distance(x, y, ...points[j - 1], ...points[j])
        if (distance < best) {
          index = i
          best = distance
        }
      }
    }
    return index
  }
  function destination(x, y) {
    const mark = nearest(x, y)
    const index = railAt(x, y)
    if (
      index < 0 ||
      mark && (mark.child.kind === 'agent' || mark.child.kind === 'trace' && y < mark.y + mark.h)
    ) return mark
    const { from, to, points } = tracks[index]
    const near = (p) => Math.hypot(x - p[0], y - p[1])
    const child = from && near(points[0]) < near(points.at(-1)) ? from : to
    return { child, line: true, rail: index }
  }
  function hover(x, y) {
    if (passage) return
    const target = destination(x, y)
    const id = target?.line ? 'go-' + target.child.id : target?.id ?? ''
    if (target?.child.kind === 'block' && selected !== target.child.j) {
      selected = target.child.j
      a.invalidate()
    }
    const edge = target?.rail ?? -1
    if (id !== over || edge !== rail) {
      over = id
      rail = edge
      a.invalidate()
    }
  }
  // The canvas is one DOM target. Bind the press to the actual visit
  // and connection. Never let a different line inherit the release.
  function press(x, y) {
    if (passage) return
    const held = destination(x, y)
    if (!held) return
    const visit = top()
    const pick = held.line ? undefined : pointer(x, y)
    const edge = tracks[held.rail]?.edge
    return {
      end(u, v) {
        if (passage || visit !== top() || u < 0 || v < 0 || u >= a.width || v >= a.height) return
        const here = destination(u, v)
        if (!here || here.line !== held.line || tracks[here.rail]?.edge !== edge) return
        const { child } = here
        if (child.id === held.child.id && child.i === held.child.i) enter(child, pick)
      },
    }
  }
  // One measured line for painting, highlighting, clicking and travel.
  function track(owner, points, from, to, edge, colour, weight = 1.45) {
    const j = tracks.length
    tracks.push({ points, from, to, edge, reason: reason(edge[0], edge[1]) })
    const lit = !passage &&
      (j === rail || (rail < 0 && (over === 'go-' + from?.id || over === 'go-' + to.id)))
    joinPath(owner, points, lit ? 2.4 : weight, lit ? to.colour : colour)
  }
  // A caption must separate from a point on the thing it describes.
  // Ink, placement and the hit region use the same returned sample.
  function branch([x, y], [u, v], t) {
    const ptr = core.lorien_branch(x, y, u, v, t)
    if (!ptr) throw Error('Invalid branch')
    return new Float64Array(core.memory.buffer, ptr, 3)
  }
  const label = (owner, id, s, source, end, w, c, progress, cls = 'minor') => {
    const [x, y, z] = branch(source, end, progress)
    const el = caption(id, s, x, y, w, cls, z)
    const base = ink.at(owner, source[0], source[1])
    el.mark = { x, y, c, z, site: ink.at(base, end[0], end[1], progress) }
    return el
  }
  function activate(owner, child, x, y, w, h, t, alt = false) {
    const id = (alt ? 'lane-' : 'go-') + child.id
    if (passage) return
    const b = button(
      id,
      '',
      x,
      y,
      w,
      (e) => {
        if (b.inert || passage) return
        const rect = document.querySelector('main').getBoundingClientRect()
        enter(child, e?.detail ? pointer(e.clientX - rect.left, e.clientY - rect.top) : undefined)
      },
      'landing',
      t,
    )
    // A cancelled press on the accessible landing has the same effect
    // as a cancelled press on the canvas. Transfer focus on arrival.
    b.owner = owner
    b.onpointerdown = (e) => {
      if (e.isPrimary && !e.button) e.preventDefault()
    }
    b.style.height = h + 'px'
    b.inert = t < 1
    b.ariaLabel = 'Enter ' + child.title +
      (child.kind === 'agent'
        ? ' · ' + titleOf(child.i)
        : child.kind === 'block'
        ? ' · ' + read(child.i, child.j)
        : '')
    if (child.kind === 'block') {
      b.onfocus = () => {
        if (!passage && b.matches(':focus-visible') && selected !== child.j) {
          selected = child.j
          a.invalidate()
        }
      }
    }
    if ((child.kind === 'agent' || child.via) && !alt) b.dataset.station = ''
    if (child.via) {
      b.ariaDescription = reason(top().i ?? source(child.i), child.i) + ' · ' + reading(child.i)
    } else b.removeAttribute('aria-description')
    hits.push({ id, child, x, y, w: w / 2, h: h / 2 })
  }
  function ground(owner, b, t, col) {
    ink.split()
    b.open = t
    const ptr = core.lorien_perimeter(b.x, b.y, b.w, b.h, t)
    if (!ptr) throw Error('Invalid opening')
    const n = new Float64Array(core.memory.buffer, ptr, 1)[0]
    const points = new Float64Array(core.memory.buffer, ptr + 8, n * 2)
    const surface = mixColour(0x192c40, 0x0b121c, ease(t))
    ink.region(ink.at(owner, b.x, b.y), points, mixColour(col, surface, ease(t * 3)))
  }
  function feed(i) {
    const box = logs[i]
    if (!box) return
    while (box.firstChild && box.firstChild.index < lab.first[i]) box.firstChild.remove()
    for (const row of lab.logs[i].slice(box.childElementCount)) {
      const el = document.createElement('div')
      el.index = lab.first[i] + box.childElementCount
      el.textContent = row
      box.append(el)
    }
    box.scrollTop = box.scrollHeight
  }
  // The same three strokes travel from the station to the insertion point.
  function prompt(owner, x, y, u, c) {
    const width = Math.max(.15, u * .32)
    line(owner, x, y - u, x + u, y, width, c)
    line(owner, x + u, y, x, y + u, width, c)
    line(owner, x + 1.5 * u, y + u, x + 2.9 * u, y + u, width, c)
  }
  function consoleAt(owner, i, b, t, expand, radius = 0) {
    const expanded = expand === 1
    const { x, y, w, h } = b, c = subjects[i][2]
    const width = w * t, height = h * t
    const x0 = x - width / 2, x1 = x + width / 2, y0 = y - height / 2, y1 = y + height / 2
    const terminal = ink.at(owner, x, y)
    ink.region(
      terminal,
      [x0, y0, x1, y0, x1, y1, x0, y1, x0, y0],
      mixColour(0x060d15, 0x0b121c, expand),
    )
    const inset = Math.min(19, width * .066)
    const left = x - width / 2 + inset
    const rule = y + height / 2 - inset
    const log = place(
      'words-' + i,
      'div',
      null,
      x,
      y - 20 * t,
      Math.max(1, width - 2 * inset),
      'record',
    )
    const field = place(
      'type-' + i,
      'input',
      names[i] + ' console',
      x + 11 * t,
      rule - 15 * t,
      Math.max(1, width - 2 * inset - 22 * t),
      'entry',
    )
    log.owner = field.owner = terminal
    if (logs[i] !== log) {
      logs[i] = log
      log.dataset.scroll = ''
      log.tabIndex = 0
      log.setAttribute('role', 'log')
      log.ariaLabel = names[i] + ' · simulation'
      feed(i)
    }
    if (fields[i] !== field) {
      const last = fields[i]
      fields[i] = field
      field.maxLength = 480
      field.autocomplete = 'off'
      field.spellcheck = false
      field.placeholder = 'test or help'
      if (last) {
        field.value = last.value
        field.setSelectionRange(last.selectionStart, last.selectionEnd, last.selectionDirection)
      }
      field.onkeydown = (e) => {
        if (e.key !== 'Enter' || e.repeat || e.isComposing || field.inert) return
        e.preventDefault()
        lab.send(i, field.value)
        field.value = ''
        feed(i)
        a.invalidate()
      }
    }
    log.style.height = Math.max(0, height - 2 * inset - 42 * t) + 'px'
    field.style.minHeight = '0'
    field.style.height = 30 * t + 'px'
    for (const item of [field, log]) {
      item.inert = !!passage || t < 1
      item.style.transform += ' scaleY(' + ease((t - .4) / .6) + ')'
    }
    if (!log.inert && log.delivered !== log.lastElementChild) {
      log.scrollTop = log.scrollHeight
      log.delivered = log.lastElementChild
    }
    // The transcript itself is the keyboard destination. Keep text
    // selection and typing native. Wheel entry covers the entire terminal.
    log.ariaLabel = names[i] + (expanded ? ' terminal' : ' terminal · Enter to expand')
    log.onkeydown = (e) => {
      if (!expanded && e.key === 'Enter' && !e.repeat && !passage) {
        e.preventDefault()
        enter(places(top())[0])
      }
    }
    if (!expanded && !passage) {
      hits.push({ child: places(top())[0], id: log.id, x, y, w: width / 2, h: height / 2 })
    }
    const u = radius * .17
    prompt(
      terminal,
      lerp(x - u * 1.5, left, t),
      lerp(y, rule - 15 * t, t),
      lerp(u, 5, t),
      mixColour(0x0c1726, c, ease(t * 3)),
    )
  }
  const radius = () => Math.min(36, a.width * .077, a.height * .059)
  const box = (x, y, w, h) => ({ x, y, w, h })
  const centre = (b, u, v, w, h) => box(...coordinate(b, u, v), b.w * w, b.h * h)
  const small = () => Math.min(20, a.width * lerp(.045, .022, spread(a.width)), a.height * .032)
  function reason(src, dst) {
    if ((src === 0 && dst === 1) || (src === 1 && dst === 0)) {
      return 'Block ' + (selected + 1) + ' · read ' + read(1)
    }
    return relation(src, dst)
  }
  function reading(i) {
    const parts = ['Play', 'Read', 'Encode', 'Mix', 'Buffer', 'Trial', 'Cold', 'Play']
    return parts[i] + ' ' + (+lab.values(i)[selected].toFixed(1)) + ' ms'
  }
  function stop(owner, child, [x, y, d], detail, scale = 1) {
    const { i, colour: c } = child
    const r = d - 3 * scale
    if (x < -100 || x > a.width + 100 || r <= 0) return
    const id = 'go-' + child.id
    const hot = over === id && !passage
    if (
      !passage && document.activeElement.id === id &&
      document.activeElement.matches(':focus-visible')
    ) {
      ink.path(owner, 64, (f) => arc(x, y, r + 5, f * tau), 1.55, 0xffcc87)
    }
    ring(owner, [x, y], r, c, [c, ...peers[i].map((j) => subjects[j][2])], 1)
    const u = r * .17 * (1 - detail)
    if (u > 0) prompt(owner, x - u * 1.5, y, u, 0x0c1726)
    const below = y + r + lerp(19, 14, detail)
    label(
      owner,
      'name-1-' + i,
      child.title,
      [x, y + r],
      [x, below],
      100,
      hot ? c : mixColour(0xe2eef9, c, detail),
      scale,
      'name',
    )
    // Return the role to the name before its reading unfolds.
    const name = [x, y + r + (below - y - r) * scale]
    const suffix = [x, below + 19]
    if (detail < .5) {
      label(owner, 'role-' + i, titleOf(i), name, suffix, 184, 0xa6bcd0, scale * (1 - 2 * detail))
    } else {label(
        owner,
        'reading-' + i,
        reading(i),
        name,
        suffix,
        184,
        0xa6bcd0,
        scale * (2 * detail - 1),
      )}
    if (!detail) activate(owner, child, x, y + 14, Math.min(108, a.width * .29), 2 * r + 48, 1)
  }
  // The line continues through the edge. Its name and measurement ride
  // the horizontal part on our side. Only the route has a destination.
  function sign(owner, dest, x, y, scale = 1) {
    if (scale <= 0 || x < -70 || x > a.width + 70) return
    const { i, colour } = dest
    const id = 'go-' + dest.id
    const lit = over === id || document.activeElement.id === id
    const c = lit ? 0xf8fbff : colour
    label(owner, 'exit-' + i, dest.title, [x, y], [x, y - 16], 116, c, scale, 'name')
    label(owner, 'sample-' + i, reading(i), [x, y], [x, y + 16], 120, lit ? c : 0xb2c7d8, scale)
    activate(owner, dest, x, y, Math.min(132, a.width * .285), 48, scale)
  }
  const hub = (dx = 0, dy = 0) => [a.width * .5 + dx, a.height * .735 + dy, small() + 3]
  const beyond = (
    k,
    dx = 0,
    dy = 0,
  ) => [(k.u ? 1.12 : -.12) * a.width + dx, k.v * a.height + dy, small() + 3]
  const nearEdge = (k) => (k.u ? .843 : .157) * a.width
  function local(owner, s, dx = 0, dy = 0, omit = null, seed = null, fraction = 1, leave = 0) {
    const carry = (p) => seed ? mix(seed, p, fraction) : p
    const node = carry(hub(dx, dy))
    const localSite = ink.at(owner, node[0], node[1])
    for (const dest of exits(s.i)) {
      if (dest.i === omit?.i) continue
      const extend = dest.u === omit?.u ? 1 - ease(leave / .48) : 1
      if (!extend) continue
      // Take the prefix of the existing line. Shortening the chord would
      // drag its bend off the path while the neighbouring station leaves.
      const pair = [node, carry(beyond(dest, dx, dy))]
      const path = wire(core, pair, pair, 1, 0, extend)
      if (path.length < 2) continue
      track(
        localSite,
        path,
        null,
        dest,
        connectionOf(s.i, dest.i),
        mixColour(dim, dest.colour, .65),
      )
      const [tip, y] = path.at(-1)
      const x = lerp(node[0], nearEdge(dest) + dx, fraction)
      sign(owner, dest, dest.u ? Math.min(x, tip) : Math.max(x, tip), y, fraction * extend)
    }
    stop(localSite, s, node, 1, fraction)
  }
  // As a station becomes the working space, its neighbours travel past
  // the edge. Carry their branches out with them. No loose ends.
  function overview(owner, target, t, dx = 0, dy = 0, travelling = null, progress = 0) {
    const all = places(root)
    const before = all.map(
      (k) => [k.u * a.width, k.v * a.height, 3 + radius() * (k.i === 0 ? 1.22 : .88)],
    )
    for (const dest of all.filter((k) => k.via)) before[dest.i] = beyond(dest)
    const after = before.slice(), links = target ? exits(target.i) : []
    if (travelling !== null) {
      for (const k of all) {
        const [x, y, r] = before[k.i]
        const extra = k.i === travelling ? 0 : Math.sign(dx) * .42 * a.width
        after[k.i] = [x + dx + extra, y + dy, r]
      }
    }
    if (target) {
      after[target.i] = hub()
      const work = [target.i]
      for (const i of work) {
        for (const [l, m] of outer) {
          if (i !== l && i !== m) continue
          const j = i === l ? m : l
          if (work.includes(j)) continue
          const [x, y, r] = after[i]
          after[j] = i === target.i
            ? beyond(links.find((k) => k.i === j))
            : [x + Math.sign(x - a.width * .5) * a.width * .38, y, r]
          work.push(j)
        }
      }
    }
    const move = travelling === null ? t + .6 * t * (1 - t) : progress
    const sites = ink.stations(before, after, move)
    const nodes = before.map((p, i) => {
      const [x, y] = branch(p, after[i], move)
      return [x, y, lerp(p[2], after[i][2], move)]
    })
    for (const edge of edges) {
      const [l, m] = edge
      // At overview scale the trial shares the read line. The output
      // branch on the buffer station is still gathered in its rim.
      if (l >= disk && target?.i !== m) continue
      if (dx && m === (dx > 0 ? disk : output)) continue
      const from = target?.i === m ? m : l, to = from === l ? m : l
      const dest = all[to]
      const prior = l === disk
        ? before[1]
        : l === output
        ? [before[4][0] - .1, before[4][1], 0]
        : before[to]
      const path = wire(core, [before[from], prior], [
        after[from],
        l >= disk ? beyond(links.find((k) => k.i === l)) : after[to],
      ], move)
      track(
        sites[from] ?? ink.at(owner, nodes[from][0], nodes[from][1]),
        path,
        to >= disk ? null : all[from],
        dest,
        edge,
        mixColour(dim, dest.colour, lerp(.38, .65, move)),
      )
    }
    if (!target && !dx) {
      for (const exit of all.filter((k) => k.via)) {
        const [x, y, r] = before[source(exit.i)]
        const rim = x + (exit.u ? r : -r), boundary = exit.u * a.width
        activate(owner, exit, (rim + boundary) / 2, y, Math.abs(boundary - rim), 44, 1)
        if (
          document.activeElement.id === 'go-' + exit.id &&
          document.activeElement.matches(':focus-visible')
        ) {
          line(owner, rim, y, boundary, y, 3, exit.colour)
        }
      }
    }
    for (const child of all) {
      if (child.via) continue
      stop(
        sites[child.i],
        child,
        nodes[child.i],
        child.i === target?.i ? move : 0,
      )
    }
    for (const dest of links) {
      const [x, y] = dest.i >= disk ? beyond(dest) : nodes[dest.i]
      const f = ease((move - .61) / .39)
      sign(owner, dest, lerp(x, nearEdge(dest), f), lerp(y, dest.v * a.height, f), f)
    }
  }
  // A crossing is a journey along the existing line, not another zoom
  // into its label. The far station enters through the same edge.
  function cross(owner, s, dest, t, level) {
    const step = dest.u ? 1 : -1
    const width = step * a.width
    const view = (offset) => box(a.width / 2 + offset, a.height / 2, a.width, a.height)
    const departing = view(-width * t), arriving = view(width * (1 - t))
    inside(ink.at(owner, departing.x, departing.y), s, departing, level, 1, 0)
    inside(ink.at(owner, arriving.x, arriving.y), dest, arriving, level + 1, 1, 0)
    const start = s.kind === 'root' ? places(root)[source(dest.i)] : null
    const reverse = exits(dest.i).find((k) => k.i === (start?.i ?? s.i))
    const origin = start ? [start.u * a.width, start.v * a.height, 3 + radius() * .88] : hub()
    const from = mix(origin, beyond(reverse), t)
    const to = mix(beyond(dest), hub(), t)
    const offset = from[0] - origin[0]
    if (start) {
      const end = beyond(reverse)
      overview(owner, null, 0, end[0] - origin[0], end[1] - origin[1], start.i, t)
    } else local(owner, s, offset, from[1] - origin[1], dest, null, 1, t)
    local(owner, dest, to[0] - a.width * .5, to[1] - a.height * .735, reverse, null, 1, 1 - t)
    const pair = [from, to]
    const path = wire(core, pair, pair, 1, t)
    joinPath(owner, path, 1.45, mixColour(dim, mixColour(dest.colour, reverse.colour, t), .65))
    if (!start) sign(owner, dest, nearEdge(dest) + offset, to[1], 1 - ease(t * 3))
    sign(owner, reverse, nearEdge(reverse) + to[0] - a.width * .5, from[1], ease(3 * t - 2))
  }
  function zone(owner, s, frame, level) {
    const target = passage?.child
    const t = target ? leg.values[0] : 0
    if (target?.via) {
      cross(owner, s, target, t, level)
      return
    }
    const framed = s.kind === 'agent' || s.kind === 'trace'
    const behind = target?.kind === 'term' || target?.kind === 'block'
    if (framed && behind) {
      const x = frame.x - a.width * .5, y = frame.y + .235 * frame.h - a.height * .735
      local(owner, s, x, y)
    }
    inside(owner, s, frame, level, 1, 0)
    if (s.kind === 'root') overview(owner, target, t)
    else if (framed && !behind) local(owner, s)
    else if (s.kind === 'block' && target?.kind === 'agent') {
      local(owner, target, 0, 0, null, [...coordinate(frame, target.u, target.v), 0], t)
    }
  }
  // The ring and its descendants share one arc parameter. Split it
  // across the next ring or straighten it through the seven readings.
  function segment(x, y, r, j, n) {
    const span = tau / n
    const theta = -pi / 2 + (j + .5) * span
    return (f) => arc(x, y, r, theta + (span - .18) * (f - .5))
  }
  // Translate the source once with its centre. Interpolate only its
  // offsets here, or the outer trace will lag behind the prompt.
  function carry(at, weight, [x, y]) {
    const [u, v] = at(.5)
    return {
      weight,
      at(f) {
        const [a, b] = at(f)
        return [x + (a - u), y + (b - v)]
      },
    }
  }
  function ring(owner, [x, y], r, c, pieces, z, source) {
    if (r > 0) dot(owner, x, y, r * 1.26, c)
    const width = Math.min(3.4, r * .15)
    for (let k = 0; k < pieces.length; k++) {
      const end = segment(x, y, r, k, pieces.length)
      if (source) {
        ink.path(
          owner,
          24,
          (f) => mix(source.at((k + f) / pieces.length), end(f), z),
          lerp(source.weight, width, z),
          mixColour(c, pieces[k], z),
        )
      } else ink.path(owner, 24, end, width, pieces[k])
    }
  }
  function station(owner, child, pt, r, z, level, open, frame, source) {
    const { i, colour: c } = child
    const [x, y] = pt
    const pieces = [c, ...peers[i].map((j) => subjects[j][2])]
    const b = box(x, y, lerp(1.26 * r, frame.w, open), lerp(1.26 * r, frame.h, open))
    const chip = 'go-' + child.id
    const hot = over === chip
    if (
      !passage && document.activeElement.id === chip &&
      document.activeElement.matches(':focus-visible')
    ) {
      ink.path(owner, 64, (f) => arc(x, y, r + 5, f * tau), 1.55, 0xffcc87)
    }
    if (open) ground(owner, b, open, c)
    if (!open) {
      ring(owner, pt, r, c, pieces, z, source)
      const u = r * .17
      if (r > 0) prompt(owner, x - u * 1.5, y, u, 0x0c1726)
    } else inside(owner, child, b, level, open, r)

    const zoom = ease((z - .74) / .26) * (1 - open)
    const below = y + Math.max(r, b.h / 2)
    label(
      owner,
      'name-' + level + '-' + i,
      child.title,
      [x, below],
      [x, below + 19],
      112,
      hot ? c : 0xe2eef9,
      zoom,
      'name',
    )
    if (!open) activate(owner, child, x, y + 14, Math.min(108, a.width * .29), 2 * r + 48, z)
  }
  function mini(s, x, y, r, t) {
    const v = lab.values(s.i)
    return v.map((n, j) => [x + (j - 3) * r * .51 * t, y + (.44 - n / 16) * r * 1.2 * t])
  }
  function joinPath(owner, points, weight, c) {
    ink.path(owner, points.length - 1, (_, i = 0) => points[i], weight, c)
  }
  const bigPoints = (b, s) => places(s).slice(0, 7).map((k) => coordinate(b, k.u, k.v))
  function graph(owner, s, p, r, z, level, open, frame, source) {
    const [x, y] = p
    const from = mini(s, x, y, r, 1)
    const b = box(x, y, lerp(3.06 * r, frame.w, open), lerp(1.3 * r, frame.h, open))
    if (open) {
      ground(owner, b, open, 0x0b121c)
      const targets = bigPoints(b, s)
      plot(owner, s, b, level, open, from.map((point, j) => mix(point, targets[j], open)))
    } else {
      if (source) {
        ink.path(
          owner,
          24,
          (f) => {
            const k = Math.min(5, Math.floor(f * 6))
            return mix(source.at(f), mix(from[k], from[k + 1], f * 6 - k), z)
          },
          lerp(source.weight, 2, z),
          s.colour,
        )
      } else joinPath(owner, from, 2, s.colour)
      if (z > 0) {
        from.forEach((pt, j) =>
          dot(
            owner,
            ...(source ? mix(source.at(j / 6), pt, z) : pt),
            (j === selected ? 8 : 3.5) * z,
            s.colour,
          )
        )
      }
      activate(owner, s, x, y - 16, Math.min(177, a.width * .48), 94, z)
    }
    const size = ease((z - .70) / .30) * (1 - ease(open * 2))
    label(
      owner,
      'trace-name-' + level,
      s.title,
      from[3],
      [x, y - r * .70 - 30],
      148,
      s.colour,
      size,
      'name',
    )
    label(
      owner,
      'trace-read-' + level,
      'Block ' + (selected + 1) + ' · ' + read(s.i),
      from[3],
      [x, y - r * .70 - 10],
      155,
      0xb1c6dd,
      size,
    )
  }
  function actions(owner, i, b, t) {
    if (i !== 4 && i !== 5) return
    const opts = i === 4
      ? [[10, '10 ms'], [16, '16 ms']]
      : [[false, 'Original'], [true, 'Prefetch']]
    for (const [n, [v, msg]] of opts.entries()) {
      const chosen = i === 4
        ? state.choice && state.buffer === v
        : state.reviewed && state.prefetch === v
      const btn = button(
        'pick-' + i + '-' + n,
        msg,
        ...coordinate(b, .5 + (n - .5) * .37, .456),
        Math.min(116, b.w * .32),
        () => {
          lab.act(i, v)
          feed(i)
          feed(0)
          a.invalidate()
        },
        'choice',
        t,
      )
      btn.owner = owner
      btn.ariaPressed = String(chosen)
      btn.inert = !!passage
    }
  }
  function plot(owner, s, b, level, t, points = bigPoints(b, s)) {
    const children = places(s)
    const target = level === stack.length - 1 && !passage?.child.via ? passage?.child : null
    const progress = target ? leg.values[0] : 0
    const next = target?.kind === 'block' ? target : null
    const key = s.i >= disk ? s.id + '-' : ''
    const v = lab.values(s.i)
    const r = lerp(4, 8, t)
    const rise = ease((t - .46) / .54)
    const limit = .343 - .2 * state.buffer / 16
    if (s.i === output) {
      const accent = subjects[4][2], y = limit
      line(owner, ...coordinate(b, 0, y), ...coordinate(b, 1, y), 1.5, accent)
      const ms = state.buffer - v[selected]
      label(
        owner,
        'headroom',
        state.buffer + ' ms buffer · ' + Math.abs(ms).toFixed(1) +
          (ms < 0 ? ' ms late' : ' ms spare'),
        coordinate(b, .5, limit),
        coordinate(b, .5, .463),
        268,
        ms < 0 ? accent : s.colour,
        1 - ease(progress / .35),
        'name',
      )
    }
    let trial
    if (s.i === disk) {
      const accent = subjects[5][2]
      trial = warm.map((n, j) => coordinate(b, children[j].u, .343 - .2 * n / 16))
      joinPath(owner, trial, 2, accent)
      for (const [j, p] of trial.entries()) dot(owner, ...p, j === selected ? 10 : 5, accent)
      const k = 1 - ease(progress / .35)
      label(
        owner,
        'warm',
        'Prefetched · ' + warm[selected].toFixed(1) + ' ms',
        trial[selected],
        coordinate(b, .5, .463),
        212,
        accent,
        k,
        'name',
      )
    }
    for (let j = 0; j < 7; j++) {
      const [x, y] = points[j]
      const hot = j === selected
      const c = v[j] > state.buffer && (s.i === 0 || s.i === output) ? subjects[4][2] : s.colour
      const textSize = rise * (1 - ease(progress / .35))
      if (j) {
        const p = points[j - 1]
        const k = j === next?.j ? 1 - progress : j - 1 === next?.j ? 1 - progress : 1
        const start = j - 1 === next?.j ? mix([x, y], p, k) : p
        line(
          owner,
          ...start,
          ...(j === next?.j ? mix(p, [x, y], k) : [x, y]),
          lerp(2, 2.1, t),
          s.colour,
        )
      }
      const [, foot] = branch(points[j], [x, b.y - b.h * .123], t * (1 - ease(progress / .47)))
      line(
        owner,
        x,
        next?.j === j ? lerp(y, foot, ease(progress * 2)) : y,
        x,
        foot,
        1,
        mixColour(dim, 0x223e53, t),
      )
      label(
        owner,
        key + 'number-' + j,
        String(j + 1),
        [x, foot],
        [x, foot + 15],
        35,
        0x95adc3,
        textSize,
      )
      let valueY = y - 25
      if (s.i === output) {
        const threshold = coordinate(b, 0, limit)[1]
        if (Math.abs(threshold - valueY) < 14) valueY = threshold - 14
      }
      label(
        owner,
        key + 'value-' + j,
        v[j].toFixed(1),
        points[j],
        [x, valueY],
        50,
        c,
        textSize,
        'value',
      )
      if (next?.j !== j) {
        dot(owner, x, y, hot ? 2 * r : lerp(3.5, 10, t), mixColour(s.colour, c, t))
        if (hot) dot(owner, x, y, r * .74 * t, 0x101c2b)
        const low = trial?.[j][1] ?? y
        activate(
          owner,
          children[j],
          x,
          (y + low) / 2,
          Math.min(68, b.w * .127),
          64 + Math.abs(low - y),
          rise,
        )
      }
    }
    label(
      owner,
      key + 'run-label',
      'Block ' + (selected + 1) + ' · ' + (s.i === disk ? 'Cold ' : '') + read(s.i),
      points[selected],
      coordinate(b, .5, .044),
      205,
      s.colour,
      rise * (1 - ease(progress / .35)),
      'name',
    )
    actions(owner, s.i, b, rise * (1 - ease(progress / .35)))
    if (next) {
      const [x, y] = points[next.j]
      const open = progress
      const raw = box(x, y, lerp(2 * r, b.w * next.z, open), lerp(2 * r, b.h * next.z, open))
      const block = ink.at(owner, x, y)
      ground(block, raw, open, s.i === 0 && v[next.j] > state.buffer ? subjects[4][2] : next.colour)
      inside(block, next, raw, level + 1, open, r)
    }
  }
  function inside(owner, s, b, level, t, r) {
    const children = places(s)
    const target = level === stack.length - 1 && !passage?.child.via ? passage?.child : null
    const progress = target ? leg.values[0] : 0
    const z = ease((t - .14) / .86)
    const far = radius() * Math.min(1.8, Math.sqrt(b.w / a.width))
    const nextFrame = (child) =>
      box(...coordinate(b, child.u, child.v), b.w * child.z, b.h * child.z)
    const inOrder = (list) =>
      target
        ? [...list.filter((p) => p.id !== target.id), ...list.filter((p) => p.id === target.id)]
        : list
    if (s.kind === 'term') {
      consoleAt(owner, s.i, b, 1, 1)
      return
    }
    if (s.kind === 'trace') plot(owner, s, b, level, 1)
    if (s.kind === 'agent') {
      const term = children[0], signal = children[1]
      const rect = centre(
        b,
        term.u,
        term.v,
        lerp(.91, .593, beside(a.width)),
        lerp(.29, .487, lift(a.width)),
      )
      const targetRect = nextFrame(term)
      const q = target?.kind === 'term' ? progress : 0
      const reveal = ease((t - .14) / .86)
      const home = box(lerp(b.x, rect.x, reveal), lerp(b.y, rect.y, reveal), rect.w, rect.h)
      for (const k of ['x', 'y', 'w', 'h']) home[k] = lerp(home[k], targetRect[k], q)
      consoleAt(owner, s.i, home, reveal, q, r)
      const arcAt = t < 1 ? segment(b.x, b.y, r, 0, 1 + peers[s.i].length) : null
      // Lift the trace clear of the moving rails as it opens. Its origin
      // and both resting positions remain unchanged on reversal.
      const pt = mix(arcAt ? arcAt(.5) : [b.x, b.y], coordinate(b, signal.u, signal.v), t)
      pt[1] -= Math.min(68, a.height * .115) * Math.sin(pi * t) ** 2
      const source = arcAt ? carry(arcAt, Math.min(3.4, r * .15), pt) : null
      graph(
        ink.at(owner, pt[0], pt[1]),
        signal,
        pt,
        far * lerp(1.04, 1.76, spread(a.width)),
        t,
        level + 1,
        target?.kind === 'trace' ? progress : 0,
        nextFrame(signal),
        source,
      )
    }
    if (target?.kind === 'agent' && s.kind !== 'block' && progress) {
      const frame = nextFrame(target)
      const base = s.kind === 'root' ? radius() * (target.i === 0 ? 1.22 : .88) : small()
      const place = box(
        frame.x,
        frame.y,
        lerp(1.26 * base, frame.w, progress),
        lerp(1.26 * base, frame.h, progress),
      )
      const agent = ink.at(owner, place.x, place.y)
      ground(agent, place, progress, target.colour)
      inside(agent, target, place, level + 1, progress, base)
    }
    if (s.kind === 'block') {
      const j = s.j
      const { parts, total, reading } = lab.sample(s.i, j)
      let fraction = 0
      const y = b.y - b.h * .329
      const top = lerp(b.y, y, ease(z * 1.7))
      const x = b.x - b.w * .35 * z
      label(
        owner,
        'sum',
        tasks[s.i] + ' · ' + reading.toFixed(1) + ' ms',
        [b.x, top],
        [b.x, top - 30],
        238,
        0xddefff,
        z,
        'name',
      )
      if (s.i !== 0 && s.i !== 5 && s.i !== output) {
        label(
          owner,
          'total',
          (s.i === disk ? 'Cold playback · ' : 'Playback · ') + total.toFixed(1) + ' ms',
          [b.x, top],
          [b.x, top + 18],
          210,
          0xabc5dd,
          z,
        )
      }
      const stations = []
      for (const child of children) {
        const length = parts[child.i - 1] / total
        const start = x + fraction * b.w * .7 * z, end = start + length * b.w * .7 * z
        const colour = child.colour
        line(owner, start, top, end, top, lerp(3, 7, z), colour)
        const birth = [(start + end) / 2, top]
        const [u, v] = branch(birth, coordinate(b, child.u, child.v), z)
        const open = child.id === target?.id ? progress : 0
        const y0 = v
        const x1 = b.x + b.w * .27
        const lengthHere = length * b.w * .338 * z
        const begin = lerp(birth[0], b.x - b.w * .068, z)
        const right = lerp(begin, x1, z)
        line(owner, begin, y0, right, y0, 1, dim)
        line(owner, begin, y0, begin + lengthHere, y0, 4.5, colour)
        const k = ease((z - .65) / .35) * (1 - progress)
        label(
          owner,
          'part-' + child.i,
          channels[child.i - 1],
          [begin, y0],
          [begin + 26, y0 - 20],
          72,
          colour,
          k,
          'name',
        )
        label(
          owner,
          'ms-' + child.i,
          parts[child.i - 1].toFixed(1) + ' ms',
          [right, y0],
          [right + 22, y0],
          72,
          colour,
          k,
        )
        const source = z < 1
          ? carry((f) => [lerp(start, end, f), top], lerp(3, 7, z), [u, v])
          : null
        stations.push({ child, u, v, open, source })
        if (!passage) {
          activate(owner, child, (begin + right) / 2, v, right - begin + 28, 59, 1, true)
        }
        fraction += length
      }
      for (const stationChild of inOrder(children)) {
        const { child, u, v, open, source } = stations.find((item) => item.child === stationChild)
        station(
          ink.at(owner, u, v),
          child,
          [u, v],
          far * .7 * ease((z - .25) / .75),
          z,
          level + 1,
          open,
          nextFrame(child),
          source,
        )
      }
    }
  }
  return {
    get route() {
      return ids().map((p) => p.id).join('/')
    },
    get depth() {
      return depth()
    },
    get backSize() {
      return stack.length > 1 ? 1 : passage ? leg.values[0] : 0
    },
    get travelling() {
      return !!passage
    },
    running: () => !!passage || pin.moving,
    forward,
    retreat: back,
    press,
    hover,
    roll,
    ownsWheel(e) {
      const log = e.target.closest('[data-scroll]')
      return e.ctrlKey || !!passage || top().kind !== 'term' || !log ||
        log.scrollHeight <= log.clientHeight
    },
    pause() {
      clearTimeout(release)
      carryWheel = null
      landing = null
      if (preview) aim(!passage.inward)
    },
    draw(now, owner) {
      leg.advance(now, a.quiet)
      pin.advance(now, a.quiet)
      if (passage && !leg.moving && !preview) settle()
      hits = []
      tracks = []
      const phase = passage ? leg.values[0] : 0
      const insideChild = phase >= .5
      const path = stack.slice(1)
      if (insideChild) path.push(passage.child)
      const here = path.at(-1) ?? root
      this.shift = insideChild ? ease((.66 - phase) / .16) : -ease((phase - .34) / .16)
      const w = a.width, h = a.height
      let frame = box(w / 2, h / 2, w, h)
      if (passage && !passage.child.via) {
        const child = places(top()).find((k) => k.id === passage.child.id)
        frame = camera(core, w, h, child, leg.values[0], passage.child.pick)
      }
      zone(ink.at(owner, frame.x, frame.y), top(), frame, stack.length - 1)
      const first = here.kind === 'root'
      const crumbs = [root, ...path].map((p) => p.title)
      const title = crumbs.pop()
      const trail = crumbs.length ? crumbs.slice(-3).join('  ›  ') : 'Relay  /  Simulated session'
      const hot = over ||
        (!passage && document.activeElement.matches(':focus-visible')
          ? document.activeElement.id
          : '')
      const nearby = hot ? hits.find((h) => h.id === hot)?.child : null
      const status = stack.length >= 32
        ? 'Route full · step back'
        : nearby?.via || tracks[rail] && nearby
        ? nearby.title + ' · ' +
          (tracks[rail]?.reason ?? reason(here.i ?? source(nearby.i), nearby.i))
        : nearby?.kind === 'agent'
        ? titleOf(nearby.i)
        : first
        ? state.choice ? '6 agents' : '6 agents · 1 question'
        : here.kind === 'term'
        ? 'Local console'
        : here.kind === 'agent'
        ? titleOf(here.i)
        : here.i === disk
        ? 'Block ' + (selected + 1) + ' · ' + (measured[0][selected] - warm[selected]).toFixed(1) +
          ' ms saved'
        : here.i === 5
        ? 'Prefetch trial'
        : lab.test()
      const action = kept >= 0 ? 'Release ' + names[kept] : first ? '' : 'Keep ' + names[here.i]
      a.heading(trail, title, status, '', forward, action, keep)
      if (kept >= 0) {
        // A retained trace is the same set of samples at the current address.
        if (w > 640) {
          const points = mini(seat(kept), w - Math.min(210, w * .26), 40, 16, pin.values[0])
          const reference = ink.at(owner, ...points[3])
          joinPath(reference, points, 1.5, subjects[kept][2])
          dot(reference, ...points[selected], 5, subjects[kept][2])
        }
        const ref = document.querySelector('#action')
        ref.ariaLabel = 'Release ' + names[kept] + ' · block ' + (selected + 1) + ' · ' + read(kept)
        ref.dataset.reading = '#' + (selected + 1) + ' · ' + read(kept)
      } else {
        const ref = document.querySelector('#action')
        ref.removeAttribute('aria-label')
        delete ref.dataset.reading
      }
      if (carryWheel && !passage) {
        const { delta, x, y, now: when } = carryWheel
        carryWheel = null
        if (now - when < 180) roll(delta, x, y, when)
      }
      if (focus && !passage) {
        const dest = document.getElementById(focus)
        if (dest && !dest.inert) dest.focus({ preventScroll: true })
        focus = ''
      }
    },
  }
}
