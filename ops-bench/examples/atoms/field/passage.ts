import type { Mark, Passage, Plot } from './parts.ts'

type Point = [number, number]

function dot(key: string, at: Point, width: number): Mark {
  return { key, points: [at, at], width }
}

function slot(i: number, count: number) {
  return (i + 0.5) / count
}

// Ragged lines on a common character scale. Empty captions keep the caret.
export function captions(rows: readonly Passage[], plot: Plot): Mark[] {
  const longest = Math.max(1, ...rows.map((row) => row.length))
  const half = Math.min(0.29 / rows.length, 9 / plot.height)
  return rows.flatMap<Mark>(({ key, length }, i) => {
    const y = slot(i, rows.length)
    const end = 0.1 + 0.8 * (length / longest)
    const gap = Math.min((end - 0.1) * 0.18, (plot.compact ? 3 : 8) / plot.width)
    return [
      { key, points: [[0.1, y], [end - gap, y]], width: 6, muted: length === 0 },
      { key, points: [[end, y - half], [end, y + half]], width: 3 },
    ]
  })
}

// Gather the left-hand stems into three fixed lanes. An empty lane stays empty.
export function groups(rows: readonly Passage[], plot: Plot): Mark[] {
  const inset = plot.compact ? 0.12 : 0.06
  const marks: Mark[] = []
  rows.forEach(({ key, group }, i) => {
    const from = slot(i, rows.length), to = slot(group, 3)
    const points: Point[] = [[inset, from]]
    for (let j = 0; j <= 24; j++) {
      const t = j / 24
      points.push([0.22 + 0.56 * t, from + (to - from) * t * t * (3 - 2 * t)])
    }
    points.push([1 - inset, to])
    marks.push({ key, points, width: 3 }, dot(key, [inset, from], 9))
  })
  return marks
}

// Match positions run from the start to the end of each caption.
// Above 56 hits show occupied intervals, keeping even the last hit visible.
function positions(hits: readonly number[]) {
  if (hits.length <= 56) return hits
  const bins = new Set<number>()
  for (const x of hits) bins.add(Math.round(x * 55) / 55)
  return [...bins]
}

export function concordance(rows: readonly Passage[], plot: Plot): Mark[] {
  const marks: Mark[] = []
  const half = Math.min(0.27 / rows.length, 9 / plot.height)
  rows.forEach(({ key, hits }, i) => {
    const y = slot(i, rows.length)
    marks.push({ key, points: [[0.08, y], [0.92, y]], width: 2, muted: true })
    for (const hit of positions(hits)) {
      const x = 0.08 + 0.84 * hit
      marks.push({ key, points: [[x, y - half], [x, y + half]], width: 5 })
    }
  })
  return marks
}

// A stack per passage. The top sheet is current. For deep stacks thin
// the interior folds while preserving the relative height of each stack.
export function history(rows: readonly Passage[], plot: Plot): Mark[] {
  const depth = Math.max(1, ...rows.map((row) => row.versions))
  const half = 0.31 / rows.length
  const fold = Math.min(0.06, half * plot.width / plot.height * 0.45)
  const marks: Mark[] = []
  rows.forEach(({ key, versions }, i) => {
    const x = slot(i, rows.length)
    const sheets = Math.min(28, versions)
    const top = (versions - 1) / Math.max(1, depth - 1)
    for (let j = 0; j < sheets; j++) {
      const y = depth === 1 ? 0.5 : 0.82 - 0.64 * top * j / Math.max(1, sheets - 1)
      const current = j === sheets - 1
      marks.push({
        key,
        points: [[x - half, y + fold], [x, y - fold], [x + half, y + fold]],
        width: current ? 6 : 3,
        muted: !current,
      })
    }
  })
  return marks
}

// Play from the dot along the arc. Rightward journeys go above the row,
// leftward ones below. A missing partner leaves only the source.
export function pairs(rows: readonly Passage[], plot: Plot): Mark[] {
  const marks: Mark[] = []
  const sources: Mark[] = []
  const inset = plot.compact ? 0.12 : 0.06
  const place = (i: number) =>
    rows.length === 1 ? 0.5 : inset + (1 - 2 * inset) * i / (rows.length - 1)
  rows.forEach(({ key, partner }, i) => {
    const x = place(i)
    sources.push(dot(key, [x, 0.5], 10))
    const other = rows.findIndex((row) => row.key === partner)
    if (other < 0) return
    const dx = place(other) - x
    const rise = Math.sign(dx) * (0.18 + 0.24 * Math.abs(dx))
    const radius = Math.min(inset * 0.7, 0.14 * plot.height / plot.width)
    const points: Point[] = []
    for (let j = 0; j <= 32; j++) {
      const angle = Math.PI * j / 32
      points.push(
        other === i
          ? [x + radius * Math.sin(2 * angle), 0.32 + 0.18 * Math.cos(2 * angle)]
          : [x + dx * (1 - Math.cos(angle)) / 2, 0.5 - rise * Math.sin(angle)],
      )
    }
    marks.push({ key, points, width: 3 })
    if (other !== i) {
      // Open the arrowhead at the crown when there is room for it.
      const cx = x + dx / 2, cy = 0.5 - rise
      const size = Math.min(6, Math.abs(dx) * plot.width / 10)
      const reach = size * Math.sign(dx) / plot.width
      const wing = size / plot.height
      marks.push({
        key,
        width: 3,
        // In the small sign the wings are two actual runs of the arc.
        points: plot.compact
          ? points.slice(15, 18)
          : [[cx - reach, cy - wing], [cx + reach, cy], [cx - reach, cy + wing]],
      })
    }
  })
  return [...marks, ...sources]
}
