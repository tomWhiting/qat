import {
  along,
  between,
  circle,
  group,
  ink,
  join,
  line,
  type Node,
  type Path,
  path,
  point,
  split,
  type XY,
} from './path.ts'

const palette = [
  '#68d9ca',
  '#8cbfff',
  '#b7abfc',
  '#f598aa',
  '#ffc26a',
  '#97def1',
  '#a1baff',
  '#79c7b0',
]
export const names = ['Ring', 'Time', 'Rings', 'Move', 'Split', 'Join', 'Dot', 'Return']
export const descriptions = [
  'Eight pieces of a circle',
  'One timeline',
  'Five on the left, three on the right',
  'Gold moves to the right ring',
  'Gold separates into thirds',
  'Three pieces meet and join',
  'The entire path in one point',
  'Eight original pieces in their starting positions',
]
export function score(width: number, height: number, mode: 'bend' | 'straight' = 'bend') {
  const r = Math.min(width / 8, height / 3.35, 145), pen = .083 * r, d = 1.33 * r
  const whole = path(circle([0, 0], r, 90), { id: 'orbit' })
  const original = split(whole, 8)
  const pose = (p: Path, i: number) => between(original[i]!, p, 1)
  const row = line([-Math.PI * r, 0], [Math.PI * r, 0])
  const dot = ink(path(point([0, 0], pen * 1.5), { id: whole.id }), { stroke: '#bde4ff' })
  const left = circle([-d, 0], 5 * r / 8, 36), right = circle([d, 0], 3 * r / 8, 180)
  const pair = [...split(left, 5), ...split(right, 3)]
  const moved = [...split(circle([-d, 0], r / 2, 0), 4), ...split(circle([d, 0], r / 2, 135), 4)]
  const gold = split(pose(moved[4]!, 4), 3)
  const joined = join(gold)
  const transfer = (p: Path, q: Path, t: number) => between(p, q, t, mode)
  const bend = (t: number) => split(transfer(whole, row, t), 8)
  const [first, second] = split(row, [5 / 8])
  const wrap = (t: number) => [
    ...split(transfer(first!, left, t), 5),
    ...split(transfer(second!, right, t), 3),
  ]
  function present(parts: Path[], spread = 0, gather = 0) {
    return parts.flatMap((p, i) => {
      const [x, y] = along(p, .5).point
      const resting: XY = [x * .23 * (1 - gather), y * .23 * (1 - gather)]
      const paint = (v: Path) => ink(v, { stroke: palette[i]!, width: i === 4 ? pen * 1.35 : pen })
      if (i === 4 && spread > 0) {
        return gold.map((piece, j) =>
          group([paint(piece)], {
            translate: [resting[0] - .35 * r * spread, resting[1] + (1 - j) * .29 * r * spread],
          })
        )
      }
      const piece = pose(p, i)
      return [group([between(paint(piece), dot, gather)], { translate: resting })]
    })
  }
  const home = present(bend(0))
  return (time: number): Node => {
    if (time === 6) return dot
    const pieces = time === 0 || time === 7
      ? home
      : time < 1
      ? present(bend(time))
      : time < 2
      ? present(wrap(time - 1))
      : time < 3
      ? present(pair.map((p, i) => transfer(p, moved[i]!, time - 2)))
      : time < 5
      ? present(moved, 1 - Math.abs(time - 4))
      : time < 6
      ? present(moved.map((p, i) => i === 4 ? joined : p), 0, time - 5)
      : present(bend(0), 0, 7 - time)
    return group(pieces)
  }
}
