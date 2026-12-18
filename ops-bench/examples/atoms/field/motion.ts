// The two ends of a passage are drawings. An unmatched line doubles a
// stretch of ink belonging to the same record at the other end.
type Point = [number, number]
export type Line = {
  id: string
  kind: string
  key: string
  pts: Point[]
  width: number
  c: number
}
type Ink = Map<string, Line>
type Route = { from: Line; to: Line }
const span = ([x, y]: Point, [u, v]: Point) => Math.hypot(x - u, y - v)

function sources(ink: Ink, main?: string, neighbour?: string) {
  const byKey = new Map<string, Line[]>()
  for (const line of ink.values()) {
    if (line.kind === 'rule') continue
    const set = byKey.get(line.key) ?? []
    set.push(line)
    byKey.set(line.key, set)
  }
  return (other: Line) => {
    const options = byKey.get(other.key)
    if (!options) throw Error('Missing origin for ' + other.id)
    const same = options.filter((s) => s.kind === other.kind)
    const originKind = options.some((s) => s.kind === neighbour) ? neighbour : main
    const family = same.length ? same : options.filter((s) => s.kind === originKind)
    const pool = family.length ? family : options
    const start = other.pts[0]!, end = other.pts.at(-1)!
    // Straight strokes peel from a real segment. Prefer a long, nearby
    // segment. Reverse its traversal if the two ends would pass through
    // one another. This also works on a ruler with no matches.
    let best = -Infinity, origin = pool[0]!
    for (const line of pool) {
      for (let i = 1; i < line.pts.length; i++) {
        const a = line.pts[i - 1]!, b = line.pts[i]!
        const forward = span(start, a) + span(end, b)
        const reverse = span(start, b) + span(end, a)
        const score = Math.min(24, span(a, b)) / (1 + Math.min(forward, reverse) / 240)
        if (score <= best) continue
        best = score
        // Keep the first split local even on a line spanning the page.
        const length = span(a, b)
        const fraction = Math.min(1, 24 / (length || 1))
        const u = length
          ? ((start[0] + end[0] - 2 * a[0]) * (b[0] - a[0]) +
            (start[1] + end[1] - 2 * a[1]) * (b[1] - a[1])) / (2 * length * length)
          : 0
        const left = Math.max(0, Math.min(1 - fraction, u - fraction / 2))
        const at = (t: number): Point => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
        const l = at(left), r = at(left + fraction)
        origin = { ...line, pts: forward <= reverse ? [l, r] : [r, l] }
      }
    }
    return origin
  }
}

// Use both sets of vertices. Interpolating by nearest vertex would
// briefly draw an entire new curve through a single end of a line.
function pair(from: Line, to: Line): Route {
  const n = from.pts.length - 1, m = to.pts.length - 1
  if (n === m) return { from, to }
  const stops = new Set(from.pts.map((_, i) => i / n))
  to.pts.forEach((_, i) => stops.add(i / m))
  const knots = [...stops].sort((a, b) => a - b)
  const sample = (s: Line): Line => ({
    ...s,
    pts: knots.map((t) => {
      const u = t * (s.pts.length - 1), i = Math.floor(u), k = u - i
      const [x, y] = s.pts[i]!, [a, b] = s.pts[Math.ceil(u)]!
      return [x + (a - x) * k, y + (b - y) * k]
    }),
  })
  return { from: sample(from), to: sample(to) }
}

export function routes(a: Ink, b: Ink, first?: string, last?: string) {
  const before = sources(a, first, last), after = sources(b, last, first)
  const paths: Route[] = []
  for (const [id, from] of a) paths.push(pair(from, b.get(id) ?? after(from)))
  for (const [id, to] of b) if (!a.has(id)) paths.push(pair(before(to), to))
  return paths
}
