// A handoff along the line two agents share. Written from bend/API.md alone.
import { arc, between, circle, group, ink, join, length, path, point, split, trim } from './path.ts'
import type { Node, Path, XY } from './path.ts'

const UNIT = 85 // px of line per unit of work
const A = { at: [420, 400] as XY, side: 1, tasks: [2, 3, 1.5], ink: '#68d9ca' } // the rim point its line leaves from
const B = { at: [800, 300] as XY, side: -1, tasks: [3, 2], ink: '#8cbfff' }
const GOLD = 2
const sum = (n: readonly number[]): number => n.reduce((a, b) => a + b, 0)
const radius = (work: number): number => (work * UNIT) / (2 * Math.PI)
const centre = (s: typeof A, r: number): XY => [s.at[0] - s.side * r, s.at[1]]
const from = (s: typeof A): number => (s.side === 1 ? 0 : 180)
const lerp = (a: number, b: number, t: number): number => a + (b - a) * t

const route = path([A.at, [436, 470], [510, 530], [620, 515], [720, 470], [786, 380], B.at], {
  smooth: true,
  id: 'route',
})

// the arc a ring has left for its own work, beside the gold's share of it
const gold = (s: typeof A, work: number): Path => {
  const r = radius(work), turn = (GOLD / work) * 360
  return s.side === 1 ? arc(centre(s, r), r, -turn, 0) : arc(centre(s, r), r, 180, 180 + turn)
}
const rest = (s: typeof A, work: number, id: string): Path => {
  const r = radius(work), turn = (GOLD / work) * 360, at = from(s)
  return path(
    s.side === 1
      ? arc(centre(s, r), r, at, at + 360 - turn)
      : arc(centre(s, r), r, at + turn, at + 360),
    { id },
  )
}
const alone = (s: typeof A, id: string): Path =>
  path(circle(centre(s, radius(sum(s.tasks))), radius(sum(s.tasks)), from(s)), { id })

// one piece per task, with the same small gap between every two
function tasks(whole: Path, works: readonly number[], colour: string, open = 1): Path[] {
  const all = sum(works), gap = 0.07 * open, cuts: number[] = []
  let at = 0
  for (const w of works) {
    cuts.push((at + gap) / all, (at + w - gap) / all)
    at += w
  }
  const pieces = split(whole, cuts)
  return works.map((_, i) => ink(pieces[i * 2 + 1]!, { stroke: colour, width: 11 }))
}

const track = join([gold(A, sum(A.tasks) + GOLD), route, gold(B, sum(B.tasks) + GOLD)])
const ribbon = (GOLD * UNIT) / length(track)
const slip = (0.07 * UNIT) / length(track)
const travelling = (t: number): Path => {
  const s = lerp(0, 1 - ribbon, t)
  return ink(path(trim(track, s + slip, s + ribbon - slip), { id: 'gold' }), {
    stroke: '#ffc26a',
    width: 14,
  })
}

export const names = ['Dot', 'Line', 'Agents', 'Handed over', 'Line', 'Dot']
export function scene(time: number): Node {
  const n = Math.min(4, Math.floor(time)), u = time - n
  const line = (open: number): Path =>
    ink(trim(route, 0.5 - open / 2, 0.5 + open / 2), {
      stroke: '#bde4ff',
      width: lerp(13, 2.5, open),
    })
  if (n === 0) return group([line(u)])
  if (n === 4) return group([line(1 - u)])
  const over = n === 1 ? 0 : n === 2 ? u : 1, open = n === 1 ? u : n === 3 ? 1 - u : 1
  const ringA = between(rest(A, sum(A.tasks) + GOLD, 'A'), alone(A, 'A'), over)
  const ringB = between(alone(B, 'B'), rest(B, sum(B.tasks) + GOLD, 'B'), over)
  const grow = (p: Path, at: XY): Path => (open === 1 ? p : between(point(at, 11), p, open))
  const held = travelling(over)
  return group([
    line(1),
    ...tasks(grow(ringA, A.at), A.tasks, A.ink, open),
    ...tasks(grow(ringB, B.at), B.tasks, B.ink, open),
    open === 1 ? held : ink(between(point(over === 0 ? A.at : B.at, 14), held, open), {
      stroke: '#ffc26a',
      width: 14 * open,
    }),
  ])
}
