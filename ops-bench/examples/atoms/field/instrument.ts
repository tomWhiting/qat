import { balance, duration, loop, sequence, wave } from './signal.ts'
import { captions, concordance, groups, history, pairs } from './passage.ts'
import type { Mark, Passage, Plot, Signal } from './parts.ts'

export const instruments = {
  wave,
  duration,
  balance,
  sequence,
  loop,
  captions,
  groups,
  concordance,
  history,
  pairs,
}
export type Instrument = keyof typeof instruments
type Ink = Mark & { id: string }
// Preserve record identity through a reorder. Positions belong to the current layout.
export function drawMarks(
  kind: Instrument,
  rows: readonly (Signal & Passage)[],
  plot: Plot,
): Ink[] {
  const index = new Map<string, number>()
  return instruments[kind](rows, plot).map((mark) => {
    const next = index.get(mark.key) ?? 0
    index.set(mark.key, next + 1)
    return { ...mark, id: JSON.stringify([kind, mark.key, next]) }
  })
}

export type Drawing = ReturnType<typeof project>
export function project(
  kind: Instrument,
  rows: readonly (Signal & Passage)[],
  box: Plot & { x: number; y: number },
) {
  return drawMarks(kind, rows, box).map((m) => ({
    id: m.id,
    key: m.key,
    kind,
    muted: m.muted ?? false,
    width: box.compact ? Math.min(4, Math.max(1.25, m.width * .41)) : m.width,
    pts: m.points.map((
      [x, y],
    ): [number, number] => [box.x + (x - .5) * box.width, box.y + (y - .5) * box.height]),
  }))
}

// The nearest painted stroke and its accessible label resolve the same record.
export function pick(drawing: Drawing, x: number, y: number, padding = 12) {
  let best = padding, key: string | undefined
  for (const m of drawing) {
    for (let j = 1; j < m.pts.length; j++) {
      const [u, v] = m.pts[j - 1]!, a = m.pts[j]![0] - u, b = m.pts[j]![1] - v
      const t = Math.min(1, Math.max(0, ((x - u) * a + (y - v) * b) / (a * a + b * b || 1)))
      const distance = Math.hypot(x - u - a * t, y - v - b * t) - m.width / 2
      if (distance < best) {
        best = distance
        key = m.key
      }
    }
  }
  return key
}
