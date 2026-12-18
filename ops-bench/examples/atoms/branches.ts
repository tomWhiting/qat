import type { Point } from './scene.ts'

// Keep each cut in the order it occupied on the original stroke.
// The middle of each cut carries its words. A reversal starts with the actual
// samples on screen, even halfway between the ring and the page.
export type Branch = { points: Point[]; scale: number }
export function ruled(
  parts: Point[][],
  x: number,
  y: number,
  width: number,
  gap: number,
  scale: number,
): Branch[] {
  return parts.map((points, i) => ({
    scale,
    points: scale === 0 ? points : points.map((_, j): Point => [
      x + (j / (points.length - 1) - .5) * width * scale,
      y + (i - .5) * gap * scale,
    ]),
  }))
}
export function travel(from: Branch[], to: Branch[], t: number): Branch[] {
  if (!t) return from
  if (t === 1) return to
  return from.map(({ points, scale }, i) => {
    const end = to[i]!
    return {
      scale: scale + (end.scale - scale) * t,
      points: points.map(([x, y], j): Point => {
        const [u, v] = end.points[j]!
        return [x + (u - x) * t, y + (v - y) * t]
      }),
    }
  })
}

// When a page already occupies the centre, its surrounding strokes peel
// towards the nearer margin, travel up it, then rejoin above the page.
export function around(width: number, large: Point, small: Point, f: number) {
  const [x, y] = large, [u, v] = small
  const margin = x < width / 2 ? 14 : width - 14
  const ease = (n: number) => {
    const a = Math.min(1, Math.max(0, n))
    return a * a * (3 - 2 * a)
  }
  const towards = ease(f / .38), across = ease((f - .63) / .37)
  const side = x + (margin - x) * towards
  const cx = side + (u - side) * across
  const cy = y + (v - y) * ease((f - .26) / .51)
  const gather = 1 - .89 * towards * (1 - across)
  const dx = cx - (x + (u - x) * f), dy = cy - (y + (v - y) * f)
  const shift = ([a, b]: Point): Point => [cx + (a + dx - cx) * gather, cy + (b + dy - cy) * gather]
  return { dx, dy, shift, gather }
}
