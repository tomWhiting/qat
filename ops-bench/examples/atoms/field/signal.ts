import type { Mark, Plot, Signal } from './parts.ts'

type Point = [number, number]

export function wave(rows: readonly Signal[], plot: Plot): Mark[] {
  return rows.flatMap(({ key, peaks }, i) => {
    // Stack samples in the sign. The tallest in each column is its peak.
    const columns = plot.compact ? Math.max(1, Math.floor(10 / rows.length)) : peaks.length
    const step = 0.92 / (columns * rows.length)
    return peaks.map<Mark>((peak, j) => {
      const column = Math.floor(j * columns / peaks.length)
      const x = 0.04 + step * (i * columns + column + 0.5)
      const h = 0.41 * peak
      return {
        key,
        width: Math.max(2, Math.min(6, plot.width * step * 0.55)),
        points: [[x, 0.5 - h], [x, 0.5 + h]],
      }
    })
  })
}

export function duration(rows: readonly Signal[], plot: Plot): Mark[] {
  // Keep the ruler steady through trims of short clips. Grow in whole seconds.
  const limit = Math.ceil(Math.max(3, ...rows.map((row) => row.seconds)))
  const cap = Math.min(0.23 / rows.length, 18 / plot.width)
  return rows.flatMap<Mark>(({ key, seconds }, i) => {
    const x = (i + 0.5) / rows.length
    const end = 0.92 - 0.84 * (seconds / limit)
    return [
      { key, width: 3, points: [[x, 0.92], [x, end]] },
      { key, width: 6, points: [[x - cap, 0.92], [x + cap, 0.92]] },
      { key, width: 6, points: [[x - cap, end], [x + cap, end]] },
    ]
  })
}

export function balance(rows: readonly Signal[], plot: Plot): Mark[] {
  // Nested pan dials share a centre. Straight up gives equal weight to both channels.
  const spread = Math.min(0.42, 2 * plot.height / plot.width)
  return rows.flatMap<Mark>(({ key, pan }, i) => {
    const radius = 1 - i * 0.72 / Math.max(1, rows.length - 1)
    const at = (value: number): Point => {
      const angle = value * Math.PI / 2
      return [0.5 + spread * radius * Math.sin(angle), 0.85 - 0.75 * radius * Math.cos(angle)]
    }
    const tip = at(pan)
    return [
      { key, width: 2, muted: true, points: Array.from({ length: 37 }, (_, j) => at(j / 18 - 1)) },
      { key, width: 5, points: Array.from({ length: 19 }, (_, j) => at(j / 18 * pan)) },
      { key, width: plot.compact ? Math.min(10, 34 / rows.length) : 10, points: [tip, tip] },
    ]
  })
}

export function sequence(rows: readonly Signal[], plot: Plot): Mark[] {
  // Each step starts when this clip enters the mix, counting previous repeats.
  const total = rows.reduce((sum, row) => sum + row.seconds * row.repeats, 0)
  let start = 0.05
  return rows.flatMap<Mark>(({ key, seconds, repeats }, i) => {
    const x = start
    const span = 0.9 * (seconds * repeats / total)
    start += span
    const y = 0.5 + 0.72 * ((i + 0.5) / rows.length - 0.5)
    const end = start - Math.min(span * 0.18, 7 / plot.width)
    return [
      { key, width: 7, points: [[x, y], [end, y]] },
      { key, width: 10, points: [[x, y], [x, y]] },
    ]
  })
}

export function loop(rows: readonly Signal[], plot: Plot): Mark[] {
  // A circular loop grows two straight sections. Equal distances per play
  // keep the repeats countable even at the narrow ends of the track.
  const count = rows.reduce((sum, row) => sum + row.repeats, 0)
  if (!count) return []
  const radius = 0.41 * Math.min(plot.width, plot.height)
  const straight = 0.41 * plot.width - radius
  const half = 2 * straight + Math.PI * radius
  const at = (distance: number): Point => {
    const side = distance < half ? 1 : -1
    const d = side === 1 ? distance : distance - half
    const angle = Math.min(Math.PI, Math.max(0, (d - straight) / radius))
    const x = Math.min(d, straight, half - d) + radius * Math.sin(angle)
    return [0.5 + side * x / plot.width, 0.5 - side * radius * Math.cos(angle) / plot.height]
  }
  const steps = Math.ceil(144 / count)
  const length = 2 * half / count
  const gap = Math.min(0.38 * length, plot.compact ? 4 : 12)
  let play = 0
  return rows.flatMap(({ key, repeats }) =>
    Array.from({ length: repeats }, (_, j): Mark => {
      const from = play++ * length + gap * (j === 0 ? 1 : 0.5)
      const to = play * length - gap * (j === repeats - 1 ? 1 : 0.5)
      const points = Array.from({ length: steps + 1 }, (_, step) =>
        at(from + (to - from) * step / steps))
      return { key, width: plot.compact ? Math.min(6, gap * 2) : 6, points }
    })
  )
}
