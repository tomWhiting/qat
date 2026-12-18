export type XY = readonly [number, number]
export type Appearance = {
  stroke: string | null
  width: number
  fill: string | null
  opacity: number
  cap: CanvasLineCap
  join: CanvasLineJoin
  scaleStroke: boolean
  dash: readonly number[]
  offset: number
  rule: CanvasFillRule
  miterLimit: number
}

const defaults: Appearance = {
  stroke: 'currentColor',
  width: 1,
  fill: null,
  opacity: 1,
  cap: 'round',
  join: 'round',
  scaleStroke: false,
  dash: [],
  offset: 0,
  rule: 'nonzero',
  miterLimit: 10,
}
const limit = 65536
function check(valid: boolean, field: string, value: unknown, expected: string) {
  if (!valid) throw new RangeError(field + ' = ' + String(value) + '; expected ' + expected)
}
function finite(field: string, value: number) {
  check(Number.isFinite(value), field, value, 'a finite number')
}
function unit(field: string, t: number) {
  check(Number.isFinite(t) && t >= 0 && t <= 1, field, t, 'a fraction in [0, 1]')
}
function size(field: string, n: number, min = 0, max = limit) {
  check(
    Number.isInteger(n) && n >= min && n <= max,
    field,
    n,
    'an integer from ' + min + ' to ' + max,
  )
}
function positive(field: string, n: number) {
  check(Number.isFinite(n) && n > 0, field, n, 'a positive finite number')
}
function magnitude(field: string, n: number) {
  check(Number.isFinite(n) && n >= 0, field, n, 'a nonnegative finite number')
}
function pair(field: string, v: XY) {
  finite(field + '[0]', v[0])
  finite(field + '[1]', v[1])
}
const same = (a: XY, b: XY) => a[0] === b[0] && a[1] === b[1]
const lerp = (a: number, b: number, t: number) => a + (b - a) * t
const mix = (a: XY, b: XY, t: number): XY => [lerp(a[0], b[0], t), lerp(a[1], b[1], t)]

export function ink(p: Path, patch: Partial<Appearance>): Path {
  const style = { ...p.style, ...patch }
  const { width, opacity, dash, offset, miterLimit } = style
  size('ink.dash.length', dash.length)
  magnitude('ink.width', width)
  finite('ink.offset', offset)
  positive('ink.miterLimit', miterLimit)
  unit('ink.opacity', opacity)
  dash.forEach((d, i) => magnitude('ink.dash[' + i + ']', d))
  return { ...p, style }
}
function paintBetween(a: Appearance, b: Appearance, t: number): Appearance {
  if (a === b) return a
  const dash = Array.from(
    { length: Math.max(a.dash.length, b.dash.length) },
    (_, i) => lerp(a.dash[i] ?? 0, b.dash[i] ?? 0, t),
  )
  const blend = (x: string | null, y: string | null) => {
    if (x === y) return x
    if (x && y && /^#[0-9a-f]{6}$/i.test(x) && /^#[0-9a-f]{6}$/i.test(y)) {
      return '#' +
        [1, 3, 5].map((i) =>
          Math.round(lerp(parseInt(x.slice(i, i + 2), 16), parseInt(y.slice(i, i + 2), 16), t))
            .toString(16).padStart(2, '0')
        ).join('')
    }
    return 'color-mix(in srgb, ' + (x ?? 'transparent') + ' ' + (100 * (1 - t)) + '%, ' +
      (y ?? 'transparent') + ')'
  }
  return {
    ...(t < .5 ? a : b),
    stroke: blend(a.stroke, b.stroke),
    fill: blend(a.fill, b.fill),
    width: lerp(a.width, b.width, t),
    opacity: lerp(a.opacity, b.opacity, t),
    miterLimit: lerp(a.miterLimit, b.miterLimit, t),
    offset: lerp(a.offset, b.offset, t),
    dash,
  }
}
export type Transform = {
  scale?: number
  rotate?: number
  translate?: XY
  opacity?: number
  clip?: Path
}
export type Group = { children: readonly Node[]; transform: Transform }
export type Node = Path | Group
export function group(children: readonly Node[], transform: Transform = {}): Group {
  const { scale = 1, rotate = 0, translate = [0, 0], opacity = 1 } = transform
  finite('group.scale', scale)
  finite('group.rotate', rotate)
  pair('group.translate', translate)
  unit('group.opacity', opacity)
  return { children, transform }
}

const radians = Math.PI / 180, tau = 2 * Math.PI
export type ID = string | number
// A straight line and a circular arc have the same intrinsic coordinates.
// Heading is the tangent at half length. Turn is signed and never wrapped.
type Run = { kind: 'run'; mid: XY; heading: number; turn: number; length: number }
type Curve =
  | Run
  | { kind: 'oval'; centre: XY; radii: XY; start: number; sweep: number }
  | { kind: 'knots'; vertices: readonly XY[]; smooth: boolean }
  | { kind: 'slice'; base: Curve; range: XY }
  | { kind: 'many'; parts: Curve[]; connect: boolean }
  | { kind: 'blend'; a: Curve; b: Curve; t: number; mode: 'bend' | 'straight' }
type Origin = { id: ID; range: XY; parent?: Origin }
export type Path = {
  readonly id: ID
  readonly curve: Curve
  readonly style: Appearance
  readonly source?: Origin
}
type Options = { id?: ID; smooth?: boolean; holes?: readonly Path[] }
function fingerprint(curve: Curve) {
  let h = 2166136261
  const s = JSON.stringify(curve)
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619)
  return 'p' + (h >>> 0).toString(36)
}
function make(curve: Curve, id: ID = fingerprint(curve), style = defaults): Path {
  check(
    typeof id === 'string' || Number.isSafeInteger(id),
    'path.id',
    id,
    'a string or safe integer',
  )
  return { curve, id, style }
}
function straight(a: XY, b: XY): Run {
  const dx = b[0] - a[0], dy = b[1] - a[1]
  pair('line.start', a)
  pair('line.end', b)
  finite('line.length', Math.hypot(dx, dy))
  return {
    kind: 'run',
    mid: mix(a, b, .5),
    heading: Math.atan2(dy, dx),
    turn: 0,
    length: Math.hypot(dx, dy),
  }
}
export function path(input: readonly XY[] | Path, options: Options = {}): Path {
  let p: Path
  if ('curve' in input) p = options.id === undefined ? input : { ...input, id: options.id }
  else {
    size('path.vertices.length', input.length, 1)
    input.forEach((xy, i) => pair('path.vertices[' + i + ']', xy))
    p = make(
      input.length <= 2
        ? straight(input[0]!, input.at(-1)!)
        : { kind: 'knots', vertices: input, smooth: !!options.smooth },
      options.id,
    )
  }
  check(
    typeof p.id === 'string' || Number.isSafeInteger(p.id),
    'path.id',
    p.id,
    'a string or safe integer',
  )
  if (!options.holes?.length) return p
  size('path.holes.length', options.holes.length, 0, limit - 1)
  return ink(
    make(
      {
        kind: 'many',
        parts: [p, ...options.holes].map((v) => v.curve),
        connect: false,
      },
      options.id,
      p.style,
    ),
    { rule: 'evenodd' },
  )
}
export const line = (a: XY, b: XY) => make(straight(a, b))
export const point = (at: XY, size = 1) => {
  pair('point.at', at)
  magnitude('point.size', size)
  return ink(line(at, at), { width: size })
}
export const polyline = (v: readonly XY[]) => {
  size('polyline.vertices.length', v.length, 1)
  return path(v)
}
export const polygon = (v: readonly XY[]) => {
  size('polygon.vertices.length', v.length, 1, limit - 1)
  return path([...v, v[0]!])
}
function round(op: string, centre: XY, radius: number | XY, start: number, end: number) {
  const [x, y] = centre, [a, b] = typeof radius === 'number' ? [radius, radius] : radius
  const turn = (end - start) * radians
  pair(op + '.centre', centre)
  magnitude(op + '.radius[0]', a)
  magnitude(op + '.radius[1]', b)
  finite(op + '.start', start)
  finite(op + '.end', end)
  check(Math.abs(turn) <= tau * 1024, op + '.sweep', end - start, 'at most 1024 turns')
  finite(op + '.length', Math.max(a, b) * turn)
  if (a !== b) {
    return make({ kind: 'oval', centre, radii: [a, b], start: start * radians, sweep: turn })
  }
  const angle = start * radians + turn / 2
  return make({
    kind: 'run',
    mid: [x + a * Math.cos(angle), y + a * Math.sin(angle)],
    heading: angle + Math.sign(turn) * Math.PI / 2,
    turn,
    length: Math.abs(turn) * a,
  })
}
export const arc = (centre: XY, radius: number | XY, start: number, end: number) =>
  round('arc', centre, radius, start, end)
export const circle = (at: XY, r: number, start = 0) => round('circle', at, r, start, start + 360)
export const ellipse = (at: XY, r: XY, start = 0) => round('ellipse', at, r, start, start + 360)
export function rect([x, y]: XY, w: number, h: number, radius = 0) {
  pair('rect.topLeft', [x, y])
  magnitude('rect.width', w)
  magnitude('rect.height', h)
  magnitude('rect.radius', radius)
  const r = Math.min(w / 2, h / 2, radius)
  if (!r) return polygon([[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
  return make({
    kind: 'many',
    connect: true,
    parts: [
      arc([x + w - r, y + r], r, -90, 0),
      arc([x + w - r, y + h - r], r, 0, 90),
      arc([x + r, y + h - r], r, 90, 180),
      arc([x + r, y + r], r, 180, 270),
      point([x + w - r, y]),
    ].map((p) => p.curve),
  })
}

const dir = (angle: number): XY => [Math.cos(angle), Math.sin(angle)]
const plus = ([x, y]: XY, [a, b]: XY, k = 1): XY => [x + a * k, y + b * k]
const delta = ([x, y]: XY, [a, b]: XY): XY => [x - a, y - b]
const dist = (a: XY, b: XY) => Math.hypot(...delta(a, b))
const sinc = (x: number) => x === 0 ? 1 : Math.sin(x) / x
function onRun(run: Run, u: number) {
  const d = u - .5, half = d * run.turn / 2
  return plus(run.mid, dir(run.heading + half), run.length * d * sinc(half))
}
function runOf(c: Curve, depth = 0): Run | undefined {
  size('flatten.depth', depth, 0, 63)
  if (c.kind === 'run') return c
  if (c.kind !== 'slice') return
  const base = runOf(c.base, depth + 1)
  if (!base) return
  const [a, b] = c.range, d = b - a, u = (a + b) / 2
  return {
    kind: 'run',
    mid: onRun(base, u),
    heading: base.heading + (u - .5) * base.turn,
    turn: base.turn * d,
    length: base.length * d,
  }
}
// Anchor the average position of the ink, so unwinding is balanced.
function centroid(r: Run) {
  const k = r.turn ? (1 - sinc(r.turn / 2)) / r.turn : 0
  return plus(r.mid, dir(r.heading + Math.PI / 2), r.length * k)
}
function nearest(angle: number) {
  return angle - tau * Math.round(angle / tau)
}
function bend(a: Run, b: Run, t: number): Run {
  const heading = a.length
    ? b.length ? a.heading + nearest(b.heading - a.heading) * t : a.heading
    : b.heading
  const turn = a.length ? b.length ? lerp(a.turn, b.turn, t) : a.turn : b.turn
  const r: Run = { kind: 'run', mid: [0, 0], heading, turn, length: lerp(a.length, b.length, t) }
  r.mid = delta(mix(centroid(a), centroid(b), t), centroid(r))
  return r
}
export function between(a: Path, b: Path, t: number, mode: 'bend' | 'straight' = 'bend'): Path {
  unit('between.t', t)
  check(mode === 'bend' || mode === 'straight', 'between.mode', mode, 'bend or straight')
  if (!t) return a
  const x = runOf(a.curve), y = runOf(b.curve)
  const curve: Curve = t === 1
    ? b.curve
    : mode === 'bend' && x && y
    ? bend(x, y, t)
    : { kind: 'blend', a: a.curve, b: b.curve, t, mode }
  return { ...a, curve, style: t === 1 ? b.style : paintBetween(a.style, b.style, t) }
}
export function trim(p: Path, a: number, b: number): Path {
  unit('trim.start', a)
  unit('trim.end', b)
  check(a <= b, 'trim.end', b, 'at least ' + a)
  return a === 0 && b === 1 ? p : { ...p, curve: { kind: 'slice', base: p.curve, range: [a, b] } }
}
export function split(p: Path, cuts: number | readonly number[]): Path[] {
  if (typeof cuts === 'number') size('split.count', cuts, 1)
  else size('split.cuts.length', cuts.length, 0, limit - 1)
  const ends = typeof cuts === 'number'
    ? Array.from({ length: cuts }, (_, i) => (i + 1) / cuts)
    : [...cuts, 1]
  let start = 0
  return ends.map((end, index) => {
    const field = 'split.cuts[' + index + ']'
    unit(field, end)
    check(start <= end, field, end, 'at least ' + start)
    const range: XY = [start, end]
    start = end
    return {
      curve: { kind: 'slice', base: p.curve, range },
      style: p.style,
      id: typeof p.id + ':' + p.id + '/' + index,
      source: { id: p.id, range, ...(p.source ? { parent: p.source } : {}) },
    }
  })
}
export function join(items: readonly Path[]): Path {
  size('join.items.length', items.length, 1)
  const first = items[0]!, base = first.curve.kind === 'slice' ? first.curve.base : null
  let end = 0
  if (
    base && first.source && items.every((p) => {
      if (
        p.source?.id !== first.source?.id || p.curve.kind !== 'slice' || p.curve.range[0] !== end ||
        !(p.curve.base === base || JSON.stringify(p.curve.base) === JSON.stringify(base))
      ) return false
      end = p.curve.range[1]
      return true
    }) && end === 1
  ) {
    const original = make(base, first.source.id, first.style)
    return first.source.parent ? { ...original, source: first.source.parent } : original
  }
  for (let i = 1; i < items.length; i++) {
    const gap = dist(along(items[i - 1]!, 1).point, along(items[i]!, 0).point)
    check(gap < 1e-7, 'join.items[' + i + '].gap', gap, 'touching ends within 1e-7')
  }
  return make(
    { kind: 'many', connect: true, parts: items.map((p) => p.curve) },
    undefined,
    first.style,
  )
}

// Samples are disposable. The saved path contains only the curve recipe.
type Strip = XY[]
function subdivision(radius: number, turn: number, tolerance: number) {
  const step = 4 * Math.asin(Math.sqrt(Math.min(.5, tolerance / (2 * radius || 1))))
  const n = Math.max(1, Math.ceil(Math.abs(turn) / Math.min(Math.PI / 8, step)))
  const count = turn && turn % tau === 0 ? 4 * Math.ceil(n / 4) : n
  size('flatten.vertices', count + 1)
  return count
}
function freehand(v: readonly XY[], tol: number) {
  const result = [v[0]!]
  // Catmull–Rom converted locally to cubic Beziers, then de Casteljau.
  function cubic(a: XY, b: XY, c: XY, d: XY, depth = 0) {
    size('flatten.vertices', result.length + 1)
    size('flatten.cubicDepth', depth, 0, 31)
    if (Math.max(dist(b, mix(a, d, 1 / 3)), dist(c, mix(a, d, 2 / 3))) <= tol) {
      result.push(d)
      return
    }
    const ab = mix(a, b, .5), bc = mix(b, c, .5), cd = mix(c, d, .5)
    const l = mix(ab, bc, .5), r = mix(bc, cd, .5), m = mix(l, r, .5)
    cubic(a, ab, l, m, depth + 1)
    cubic(m, r, cd, d, depth + 1)
  }
  const closed = same(v[0]!, v.at(-1)!)
  for (let i = 1; i < v.length; i++) {
    const a = v[i - 1]!, d = v[i]!
    const prev = v[i - 2] ?? (closed ? v.at(-2)! : a), next = v[i + 1] ?? (closed ? v[1]! : d)
    cubic(a, plus(a, delta(d, prev), 1 / 6), plus(d, delta(a, next), 1 / 6), d)
  }
  return result
}
function measure(v: Strip) {
  const stops = [0]
  let length = 0
  for (let i = 1; i < v.length; i++) {
    length += dist(v[i - 1]!, v[i]!)
    stops.push(length)
  }
  finite('measure.length', length)
  if (length) { for (let i = 0; i < stops.length; i++) stops[i] = stops[i]! / length }
  else stops[stops.length - 1] = 1
  function locate(t: number) {
    let lo = 0, hi = v.length - 1
    while (hi - lo > 1) {
      const m = (lo + hi) >> 1
      if (stops[m]! <= t) lo = m
      else hi = m
    }
    const a = v[lo]!, b = v[hi]!
    const span = stops[hi]! - stops[lo]!
    return { at: t === 1 ? b : mix(a, b, span ? (t - stops[lo]!) / span : 0), vector: delta(b, a) }
  }
  return { v, length, stops, locate }
}
function locateStrip(rows: ReturnType<typeof measure>[], t: number) {
  let at = t * rows.reduce((s, v) => s + v.length, 0)
  const last = rows.at(-1)!
  for (const row of rows) {
    if (at < row.length || row === last) {
      return row.locate(row.length ? Math.min(1, at / row.length) : 0)
    }
    at -= row.length
  }
  throw new RangeError('along.contours.length = 0; expected at least one')
}
function slice(parts: Strip[], [a, b]: XY) {
  const rows = parts.map(measure), total = rows.reduce((n, r) => n + r.length, 0)
  if (a === b) {
    const p = locateStrip(rows, a).at
    return [[p, p]]
  }
  if (!total) return parts
  let pos = 0
  const result: Strip[] = []
  for (const { v, stops, length, locate } of rows) {
    if (!length) continue
    const lo = Math.max(0, (a * total - pos) / length), hi = Math.min(1, (b * total - pos) / length)
    pos += length
    if (lo > hi || lo === hi && a !== b) continue
    result.push([
      locate(lo).at,
      ...v.filter((_, i) => stops[i]! > lo && stops[i]! < hi),
      locate(hi).at,
    ])
  }
  return result
}
function average(v: Strip) {
  let sum: XY = [0, 0], len = 0
  for (let i = 1; i < v.length; i++) {
    const a = v[i - 1]!, b = v[i]!, l = dist(a, b)
    sum = plus(sum, mix(a, b, .5), l)
    len += l
  }
  return len ? plus([0, 0], sum, 1 / len) : v[0]!
}
function blend(a: Strip, b: Strip, t: number, straight: boolean) {
  const x = measure(a), y = measure(b)
  const stops = [...new Set([...x.stops, ...y.stops])].sort((u, v) => u - v)
  size('between.stops.length', stops.length)
  if (straight || !x.length || !y.length) {
    return stops.map((u) => mix(x.locate(u).at, y.locate(u).at, t))
  }
  // Integrate tangents on the union of length intervals. Choose a
  // single winding for the second curve, never a flip at each vertex.
  const directions: number[] = [], turns: number[] = []
  let previous = 0, mean = 0
  for (let i = 1; i < stops.length; i++) {
    const u = stops[i - 1]!, v = stops[i]!, mid = (u + v) / 2
    const [ax, ay] = x.locate(mid).vector, [bx, by] = y.locate(mid).vector
    const angle = Math.atan2(ay, ax)
    previous += nearest(Math.atan2(by, bx) - angle - previous)
    directions.push(angle)
    turns.push(previous)
    mean += (v - u) * previous
  }
  const offset = nearest(mean) - mean
  const out: Strip = [[0, 0]]
  for (let i = 0; i < directions.length; i++) {
    const angle = directions[i]! + (turns[i]! + offset) * t
    out.push(plus(out[i]!, dir(angle), (stops[i + 1]! - stops[i]!) * lerp(x.length, y.length, t)))
  }
  const shift = delta(mix(average(a), average(b), t), average(out))
  return out.map((p) => plus(p, shift))
}
function sample(c: Curve, tol: number, depth = 0): Strip[] {
  size('flatten.depth', depth, 0, 63)
  const r = runOf(c)
  if (r) {
    const n = r.turn ? subdivision(r.length / Math.abs(r.turn), r.turn, tol) : 1
    const v = Array.from({ length: n + 1 }, (_, i) => onRun(r, i / n))
    if (r.turn && r.turn % tau === 0) v[n] = v[0]!
    return [v]
  }
  const next = (curve: Curve) => sample(curve, tol, depth + 1)
  switch (c.kind) {
    case 'run':
      throw new RangeError('flatten.curve = run; expected a resolved arc')
    case 'oval': {
      const n = subdivision(Math.max(...c.radii), c.sweep, tol)
      const v = Array.from({ length: n + 1 }, (_, i): XY => {
        const a = c.start + c.sweep * i / n
        return [c.centre[0] + c.radii[0] * Math.cos(a), c.centre[1] + c.radii[1] * Math.sin(a)]
      })
      if (c.sweep % tau === 0) v[n] = v[0]!
      return [v]
    }
    case 'knots':
      return [c.smooth ? freehand(c.vertices, tol) : [...c.vertices]]
    case 'slice':
      return slice(next(c.base), c.range)
    case 'many': {
      const parts: Strip[] = []
      let size = 0
      for (const child of c.parts) {
        for (const v of next(child)) {
          size += v.length
          check(size <= limit, 'flatten.vertices', size, 'at most ' + limit)
          parts.push(v)
        }
      }
      return c.connect ? [parts.flat()] : parts
    }
    case 'blend': {
      const a = next(c.a), b = next(c.b)
      return Array.from({ length: Math.max(a.length, b.length) }, (_, i) => {
        const centre = average((a[i] ?? b[i])!)
        return blend(a[i] ?? [centre, centre], b[i] ?? [centre, centre], c.t, c.mode === 'straight')
      })
    }
  }
}
export function flatten(p: Path, zoom = 1) {
  positive('flatten.zoom', zoom)
  const strips = sample(p.curve, .08 / zoom)
  size('flatten.vertices', strips.reduce((n, v) => n + v.length, 0))
  return strips
}
export function length(p: Path, zoom = 1) {
  positive('length.zoom', zoom)
  return runOf(p.curve)?.length ?? flatten(p, zoom).reduce((sum, v) => sum + measure(v).length, 0)
}
export function along(p: Path, t: number, zoom = 1) {
  unit('along.t', t)
  positive('along.zoom', zoom)
  const r = runOf(p.curve)
  let position: XY, vector: XY
  if (r) {
    position = onRun(r, t)
    vector = r.length ? dir(r.heading + (t - .5) * r.turn) : [0, 0]
  } else {
    const strips = flatten(p, zoom).map(measure)
    const found = locateStrip(strips, t)
    position = found.at
    vector = found.vector
  }
  const l = Math.hypot(...vector)
  return {
    point: position,
    direction: plus([0, 0], vector, 1 / (l || 1)),
    angle: (Math.atan2(vector[1], vector[0]) / radians + 360) % 360,
  }
}
// World-space envelope before clips. For nonround joins and dashes this
// can include unpainted corners and gaps. Scale the pen only on request.
export function bounds(node: Node, stroke = false) {
  let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity
  function visit(n: Node, x: number, y: number, angle: number, scale: number) {
    const c = scale * Math.cos(angle), s = scale * Math.sin(angle)
    if ('children' in n) {
      const { translate: [u, v] = [0, 0], rotate = 0, scale: k = 1 } = n.transform
      for (const child of n.children) {
        visit(child, x + c * u - s * v, y + s * u + c * v, angle + rotate * radians, k * scale)
      }
      return
    }
    const pen = n.style
    const radius = stroke && pen.stroke
      ? pen.width / 2 * (pen.scaleStroke ? Math.abs(scale) : 1)
      : 0
    const r = radius *
      Math.max(
        pen.cap === 'square' ? Math.SQRT2 : 1,
        pen.join === 'miter' ? pen.miterLimit : 1,
      )
    for (const [u, v] of flatten(n, Math.max(1, Math.abs(scale))).flat()) {
      const a = x + c * u - s * v, b = y + s * u + c * v
      left = Math.min(left, a - r)
      top = Math.min(top, b - r)
      right = Math.max(right, a + r)
      bottom = Math.max(bottom, b + r)
    }
  }
  visit(node, 0, 0, 0, 1)
  return left === Infinity ? null : { left, top, right, bottom }
}
