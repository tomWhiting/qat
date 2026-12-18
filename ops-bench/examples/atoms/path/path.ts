// One connected contour, measured once. Length and all operations use the
// same chords, including on the arcs that made them.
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
export type Path = {
  readonly id: object
  readonly points: readonly XY[]
  readonly stops: readonly number[]
  readonly length: number
  readonly style: Appearance
  readonly source?: Path
  readonly range?: XY
}
const limit = 16384
function check(valid: boolean) {
  if (!valid) throw new RangeError('Invalid path, fraction or drawing budget')
}
function finite(...numbers: number[]) {
  check(numbers.every(Number.isFinite))
}
function unit(t: number) {
  check(t >= 0 && t <= 1)
  return t
}
const same = (a: XY, b: XY) => a[0] === b[0] && a[1] === b[1]
const lerp = (a: number, b: number, t: number) => a + (b - a) * t
const mix = (a: XY, b: XY, t: number): XY => [lerp(a[0], b[0], t), lerp(a[1], b[1], t)]

export function path(vertices: readonly XY[]): Path {
  check(vertices.length > 0 && vertices.length <= limit)
  const points: XY[] = [], stops: number[] = []
  let length = 0
  for (const [x, y] of vertices) {
    finite(x, y)
    const last = points.at(-1)
    if (last) {
      if (x === last[0] && y === last[1]) continue
      length += Math.hypot(x - last[0], y - last[1])
    }
    points.push([x, y])
    stops.push(length)
  }
  finite(length)
  if (!length) {
    points.push(points[0]!)
    stops.push(1)
  } else for (let i = 0; i < stops.length; i++) stops[i] = stops[i]! / length
  return { points, stops, length, style: defaults, id: {} }
}
export function ink(p: Path, patch: Partial<Appearance>): Path {
  const style = { ...p.style, ...patch }
  const { width, opacity, dash, offset, miterLimit } = style
  check(dash.length <= limit)
  finite(width, offset, miterLimit, ...dash)
  unit(opacity)
  check(width >= 0 && miterLimit > 0 && dash.every((n) => n >= 0))
  return { ...p, style }
}
export const line = (a: XY, b: XY) => path([a, b])
export const point = (at: XY, size = 1) => ink(line(at, at), { width: size })
export const polyline = path
export const polygon = (vertices: readonly XY[]) => {
  check(vertices.length > 0)
  return path([...vertices, vertices[0]!])
}
const radians = Math.PI / 180
export function arc([x, y]: XY, radius: number | XY, start: number, end: number): Path {
  const [rx, ry] = typeof radius === 'number' ? [radius, radius] : radius
  finite(x, y, rx, ry, start, end)
  check(rx >= 0 && ry >= 0)
  // At most 0.02 local units of sagitta. Split on quadrant boundaries
  // too, so the cardinal extrema are real vertices.
  const r = Math.max(rx, ry)
  const step = Math.min(12, 2 * Math.acos(1 - .02 / Math.max(r, 1)) / radians)
  check(Math.abs(end - start) / step < limit)
  const vertices: XY[] = []
  function add(angle: number) {
    const a = (angle % 360 + 360) % 360
    const cos = a % 90 === 0 ? [1, 0, -1, 0][a / 90]! : Math.cos(a * radians)
    const sin = a % 90 === 0 ? [0, 1, 0, -1][a / 90]! : Math.sin(a * radians)
    vertices.push([x + rx * cos, y + ry * sin])
  }
  add(start)
  const dir = Math.sign(end - start)
  let a = start
  while (a !== end) {
    const next = (Math.floor(dir * a / 90) + 1) * 90
    const b = dir * Math.min(next, dir * end)
    check(b !== a)
    const n = Math.max(1, Math.ceil(Math.abs(b - a) / step))
    check(vertices.length + n <= limit)
    for (let i = 1; i < n; i++) add(lerp(a, b, i / n))
    add(b)
    a = b
  }
  if ((end - start) % 360 === 0) vertices[vertices.length - 1] = vertices[0]!
  return path(vertices)
}
export const circle = (at: XY, radius: number, start = 0) => arc(at, radius, start, start + 360)
export const ellipse = (at: XY, radius: XY, start = 0) => arc(at, radius, start, start + 360)
export function rect([x, y]: XY, w: number, h: number, radius = 0) {
  check(w >= 0 && h >= 0 && radius >= 0)
  const r = Math.min(w / 2, h / 2, radius)
  if (!r) return polygon([[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
  return polygon([
    ...arc([x + w - r, y + r], r, -90, 0).points,
    ...arc([x + w - r, y + h - r], r, 0, 90).points,
    ...arc([x + r, y + h - r], r, 90, 180).points,
    ...arc([x + r, y + r], r, 180, 270).points,
  ])
}
function segment(p: Path, t: number) {
  let lo = 0, hi = p.stops.length - 1
  while (hi - lo > 1) {
    const mid = (hi + lo) >> 1
    if (p.stops[mid]! <= t) lo = mid
    else hi = mid
  }
  return lo
}
function at(p: Path, t: number, i = segment(p, t)): XY {
  if (t === 1) return p.points.at(-1)!
  const a = p.stops[i]!, b = p.stops[i + 1]!
  return mix(p.points[i]!, p.points[i + 1]!, (t - a) / (b - a))
}
export function along(p: Path, t: number) {
  const i = segment(p, unit(t)), a = p.points[i]!, b = p.points[i + 1]!
  const x = b[0] - a[0], y = b[1] - a[1], length = Math.hypot(x, y)
  const direction: XY = length ? [x / length, y / length] : [0, 0]
  return { point: at(p, t, i), direction, angle: (Math.atan2(y, x) / radians + 360) % 360 }
}
function shape(p: Path, geometry: Path, style = p.style): Path {
  return { ...p, points: geometry.points, stops: geometry.stops, length: geometry.length, style }
}
export function trim(p: Path, a: number, b: number) {
  check(unit(a) <= unit(b))
  if (a === 0 && b === 1) return p
  const vertices = [at(p, a)]
  for (let i = segment(p, a) + 1; p.stops[i]! < b; i++) vertices.push(p.points[i]!)
  vertices.push(at(p, b))
  return shape(p, path(vertices))
}
export function split(p: Path, cuts: number | readonly number[]) {
  if (typeof cuts === 'number') check(Number.isInteger(cuts) && cuts >= 1 && cuts <= limit)
  else check(cuts.length < limit)
  const ends = typeof cuts === 'number'
    ? Array.from({ length: cuts }, (_, i) => (i + 1) / cuts)
    : [...cuts, 1]
  let a = 0
  return ends.map((b): Path => {
    check(a < b)
    const range: XY = [a, b]
    const child = { ...trim(p, a, b), id: {}, source: p, range }
    original.set(child, p)
    a = b
    return child
  })
}
// Only unmodified pieces can be replaced by their exact original.
const original = new WeakMap<Path, Path>()
export function join(parts: readonly Path[]): Path {
  check(parts.length > 0 && parts.length <= limit)
  const first = parts[0]!, source = original.get(first)
  let end = 0, whole = !!source
  const vertices: XY[] = []
  for (const piece of parts) {
    if (vertices.length) check(same(vertices.at(-1)!, piece.points[0]!))
    whole = whole && original.get(piece) === source && piece.range?.[0] === end
    end = piece.range?.[1] ?? 0
    check(vertices.length + piece.points.length <= limit * 3)
    vertices.push(...piece.points)
  }
  if (whole && end === 1) return source!
  return {
    ...path(vertices.filter((q, i) => !i || !same(q, vertices[i - 1]!))),
    style: first.style,
  }
}
function paintBetween(a: Appearance, b: Appearance, t: number): Appearance {
  if (a === b) return a
  const dash = Array.from(
    { length: Math.max(a.dash.length, b.dash.length) },
    (_, i) => lerp(a.dash[i] ?? 0, b.dash[i] ?? 0, t),
  )
  const blend = (x: string | null, y: string | null) =>
    x === y ? x : 'color-mix(in srgb, ' + (x ?? 'transparent') + ' ' + (100 * (1 - t)) + '%, ' +
      (y ?? 'transparent') + ')'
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
// Both sets of corners survive. Never match vertices by array index.
export function between(a: Path, b: Path, t: number): Path {
  unit(t)
  if (t === 0 || a === b) return a
  if (t === 1) return shape(a, b, b.style)
  const stops = [...new Set([...a.stops, ...b.stops])].sort((x, y) => x - y)
  return shape(
    a,
    path(stops.map((u) => mix(at(a, u), at(b, u), t))),
    paintBetween(a.style, b.style, t),
  )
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
  finite(scale, rotate, ...translate)
  unit(opacity)
  return { children, transform }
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
        pen.join === 'miter' && n.points.length > 2 ? pen.miterLimit : 1,
      )
    for (const [u, v] of n.points) {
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
