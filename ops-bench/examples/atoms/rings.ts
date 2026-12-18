import type { Point } from './scene.ts'

// A ring uses a centre, an angular origin and a local order. The running
// order and ownership stay with the caller. Angles start at twelve o'clock.
export const tau = 2 * Math.PI
export type Ring = { turn: number; ids: string[] }
export type Slot = { mid: number; sweep: number }
type Weight = (id: string) => number
export function slots(ring: Ring, radius: number, weight: Weight) {
  const total = ring.ids.reduce((n, id) => n + weight(id), 0)
  const parts = new Map<string, Slot>()
  let edge = ring.turn
  for (const id of ring.ids) {
    const angle = tau * weight(id) / total
    parts.set(id, { mid: edge + angle / 2, sweep: Math.max(.05, angle - 14 / radius) })
    edge += angle
  }
  return parts
}

// Open the nearest seam, turning the enlarged ring just enough to put
// the point held by the hand at the requested bearing.
export function insert(
  ring: Ring,
  id: string,
  angle: number,
  grip: number,
  radius: number,
  weight: Weight,
): Ring {
  const target = angle -
    grip * slots({ ...ring, ids: [...ring.ids, id] }, radius, weight).get(id)!.sweep
  const sum = ring.ids.reduce((n, k) => n + weight(k), 0)
  let seam = 0, best = Infinity, edge = ring.turn
  for (const [i, k] of ring.ids.entries()) {
    const d = 1 - Math.cos(edge - target)
    if (d < best) {
      seam = i
      best = d
    }
    edge += tau * weight(k) / sum
  }
  const ids = ring.ids.slice()
  ids.splice(seam, 0, id)
  const mid = slots({ turn: 0, ids }, radius, weight).get(id)!.mid
  return { ids, turn: target - mid }
}

// Preserve the arrangement within the available room. Keep a path to
// each rim, even when the two centres are pulled towards one another.
export function within(p: Point, other: Point, w: number, h: number, r: number): Point {
  // The smallest screen must still fit both circles with a reachable rim.
  const inset = r + Math.min(45, Math.max(w, h) * .065)
  const gap = Math.min(2 * r + Math.min(110, Math.min(w, h) * .12), Math.max(w, h) - 2 * inset)
  const clamp = (a: number, n: number) => Math.max(inset, Math.min(n - inset, a))
  const x = clamp(p[0], w), y = clamp(p[1], h)
  const dx = x - other[0], dy = y - other[1], d = Math.hypot(dx, dy)
  if (d >= gap) return [x, y]
  const theta = d ? Math.atan2(dy, dx) : 0
  // Include corners where the exclusion circle meets an edge of the field.
  const angles = [theta]
  for (const a of [inset, w - inset]) {
    const t = Math.acos((a - other[0]) / gap)
    angles.push(t, -t)
  }
  for (const b of [inset, h - inset]) {
    const t = Math.asin((b - other[1]) / gap)
    angles.push(t, Math.PI - t)
  }
  let nearest: Point | undefined, cost = Infinity
  for (const a of angles) {
    const u = other[0] + gap * Math.cos(a), v = other[1] + gap * Math.sin(a)
    const distance = Math.hypot(u - x, v - y)
    if (Math.abs(clamp(u, w) - u) < .01 && Math.abs(clamp(v, h) - v) < .01 && distance < cost) {
      nearest = [u, v]
      cost = distance
    }
  }
  return nearest ?? p
}
