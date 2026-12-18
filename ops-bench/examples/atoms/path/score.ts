import { arc, between, circle, ink, line, type Path, point, split, trim, type XY } from './path.ts'

// Six moves. Each stop owns geometry, the player owns time.
export function score(width: number, height: number) {
  const r = Math.min(width / 5.5, height / 3.8, 146), pen = Math.max(4, r * .092)
  const colours = [
    '#68d9ca',
    '#8cbfff',
    '#b7abfc',
    '#f598aa',
    '#ffc26a',
    '#97def1',
    '#a1baff',
    '#79c7b0',
  ]
  const whole = circle([0, 0], 1.48 * r, 90)
  const cut = (p: Path, t = 1) => {
    const gap = Math.min(.23, .092 * r / p.length) * t
    return trim(p, gap, 1 - gap)
  }
  const ring = split(whole, 8).map((p, i) =>
    ink(cut(p), { stroke: colours[i]!, width: i === 4 ? pen * 1.32 : pen })
  )
  const dot = between(whole, ink(point([0, 0], pen * 1.35), { stroke: '#bde4ff' }), 1)
  const segment = (at: XY, mid: number, span: number) =>
    cut(arc(at, r, mid - span / 2, mid + span / 2))
  const wheel = (x: number, n: number, start: number) =>
    Array.from({ length: n }, (_, i) => segment([x, 0], start + (i + .5) * 360 / n, 360 / n))
  const d = 1.44 * r
  const pose = (shapes: Path[]) => ring.map((p, i) => between(p, ink(shapes[i]!, p.style), 1))
  const row = pose(split(line([-2.5 * r, 0], [2.5 * r, 0]), 8).map((p) => cut(p)))
  const pair = pose([...wheel(-d, 5, 36), ...wheel(d, 3, 180)])
  const moved = pose([...wheel(-d, 4, 45), ...wheel(d, 4, 135)])
  const bow = (x: number, n: number, radius: number, turn = 0) =>
    split(arc([x, .75 * r], radius, 180 + turn, 360 + turn), n).map((p) => cut(p, 1.35))
  const bend = pose(bow(0, 8, 2.36 * r))
  const bends = pose([...bow(-d, 5, 1.35 * r, -15), ...bow(d, 3, 1.35 * r, 30)])
  const thirds = split(moved[4]!, 3)
  const open = (
    t: number,
  ) => [...moved.slice(0, 4), ...thirds.map((p) => cut(p, t)), ...moved.slice(5)]
  const divided = open(1)
  const morph = (a: Path[], b: Path[], t: number) => a.map((p, i) => between(p, b[i]!, t))

  const via = (a: Path[], control: Path[], b: Path[], t: number) =>
    morph(morph(a, control, t), morph(control, b, t), t)
  return (time: number): Path[] => {
    if (time === 0 || time === 6) return ring
    if (time < 1) return via(ring, bend, row, time)
    if (time < 2) return via(row, bends, pair, time - 1)
    if (time < 3) {
      const t = time - 2, paths = morph(pair, moved, t)
      const crossing = segment([d * (2 * t - 1), 0], -180 * t, 72 + 18 * t)
      paths[4] = between(pair[4]!, ink(crossing, pair[4]!.style), 1)
      return paths
    }
    if (time === 3) return moved
    if (time < 4) return open(time - 3)
    if (time < 5) return divided.map((p) => between(p, dot, time - 4))
    if (time === 5) return [dot]
    return ring.map((p) => between(p, dot, 6 - time))
  }
}
