import assert from 'node:assert/strict'
import {
  along,
  arc,
  between,
  bounds,
  circle,
  ellipse,
  group,
  ink,
  join,
  line,
  path,
  point,
  polygon,
  polyline,
  rect,
  split,
  trim,
} from './path.ts'
import { score } from './score.ts'

const close = (x, y, eps = 1e-8) => assert.ok(Math.abs(x - y) < eps, x + ' differs from ' + y)
function near(a, b, eps) {
  a.forEach((x, i) => close(x, b[i], eps))
}
const p = polyline([[0, 0], [1, 0], [1, 9]])
const q = line([0, 0], [10, 0])
near(along(p, .5).point, [1, 4])
near(along(p, .1).direction, [0, 1])
near(along(p, 1).direction, [0, 1])
near(between(p, q, .5).points[1], [1, 0])
near(between(p, q, .5).points[2], [5.5, 4.5])
assert.deepEqual(along(point([7, 8]), .37).direction, [0, 0])
assert.deepEqual(bounds(point([7, 8], 8), true), { left: 3, top: 4, right: 11, bottom: 12 })
const ring = circle([20, 20], 20)
const corners = [[40, 20], [20, 40], [0, 20], [20, 0], [40, 20]]
corners.forEach((at, i) => near(along(ring, i / 4).point, at))
near(arc([0, 0], 9, 0, -90).points.at(-1), [0, -9])
assert.deepEqual(bounds(rect([3, 5], 10, 20, 2)), { left: 3, top: 5, right: 13, bottom: 25 })
const shapes = [
  p,
  q,
  point([0, 0], 7),
  polygon([[10, 1], [20, 8], [11, 11]]),
  ring,
  ellipse([0, 0], [17, 4]),
  arc([23, 4], 5, 22, 97),
  rect([1, 2], 9, 6, 2),
  path([[0, 1], [3, 0], [1, 2]]),
]
for (const a of shapes) {
  const pieces = split(a, [.03, .4, .42, .96])
  assert.equal(join(pieces), a)
  close(pieces.reduce((n, b) => n + b.length, 0), a.length)
  for (const child of pieces) {
    assert.equal(child.source, a)
    near(child.points[0], along(a, child.range[0]).point)
    near(child.points.at(-1), along(a, child.range[1]).point)
    close(child.length, (child.range[1] - child.range[0]) * a.length)
  }
  assert.equal(join(split(a, 3)), a)
  assert.equal(trim(a, .2, .8).id, a.id)
  for (const b of shapes) {
    assert.equal(between(a, b, 1).id, a.id)
    assert.deepEqual(between(a, b, 1).points, b.points)
    const middle = between(a, b, .25)
    const stops = [...new Set([...a.stops, ...b.stops])].sort((u, v) => u - v)
    const expected = path(
      stops.map((t) => along(a, t).point.map((x, i) => .75 * x + .25 * along(b, t).point[i])),
    )
    close(middle.length, expected.length)
    for (const t of [0, .25, .5, .99, 1]) near(along(middle, t).point, along(expected, t).point)
  }
}
const g = group([group([q], { scale: 2, rotate: 90, translate: [3, 7] })], {
  scale: 3,
  rotate: 90,
  translate: [2, 3],
})
near(Object.values(bounds(g)), [-79, 12, -19, 12])
near(Object.values(bounds(g, true)), [-79.5, 11.5, -18.5, 12.5])
const thick = ink(q, { scaleStroke: true, width: 4 })
assert.equal(thick.id, q.id)
near(Object.values(bounds(group([thick], { scale: 3 }), true)), [-6, -6, 36, 6])
assert.equal(between(thick, q, .25).style.width, 3.25)
for (
  const bad of [
    () => path([]),
    () => point([NaN, 1]),
    () => split(p, 0),
    () => split(p, [.5, .5]),
    () => split(p, 20000),
    () => between(p, q, 1.1),
    () => arc([0, 0], 3, 0, 1e9),
    () => trim(p, .7, .3),
    () => join([p, q]),
    () => ink(p, { opacity: 2 }),
    () => group([], { scale: Infinity }),
  ]
) {
  assert.throws(bad, RangeError)
}
// Shortest distance between the centre lines, including crossings and
// a cap that brushes the middle of a neighbour.
function gap(a, b) {
  let best = Infinity
  function sample([x, y], [u, v], [r, s]) {
    const dx = r - u, dy = s - v
    const t = Math.max(0, Math.min(1, ((x - u) * dx + (y - v) * dy) / (dx * dx + dy * dy || 1)))
    best = Math.min(best, Math.hypot(x - u - dx * t, y - v - dy * t))
  }
  const side = ([x, y], [u, v], [r, s]) => (u - x) * (s - y) - (v - y) * (r - x)
  for (let i = 1; i < a.points.length; i++) {
    for (let j = 1; j < b.points.length; j++) {
      const p = a.points[i - 1], q = a.points[i], r = b.points[j - 1], s = b.points[j]
      if (side(p, q, r) * side(p, q, s) < 0 && side(r, s, p) * side(r, s, q) < 0) best = 0
      sample(p, r, s)
      sample(q, r, s)
      sample(r, p, q)
      sample(s, p, q)
    }
  }
  return best - (a.style.width + b.style.width) / 2
}
for (const [w, h] of [[288, 300], [360, 512], [1200, 645]]) {
  const frame = score(w, h), start = frame(0)
  assert.equal(frame(6), start)
  assert.deepEqual(frame(5)[0].id === start[0].source.id, true)
  assert.equal(frame(5).length, 1)
  assert.equal(frame(5)[0].length, 0)
  assert.ok(frame(1).every((p) => p.points.every(([, y]) => y === 0)))
  assert.ok(frame(2)[4].points.every(([x]) => x < 0))
  assert.ok(frame(3)[4].points.every(([x]) => x > 0))
  assert.equal(frame(3)[4].id, start[4].id)
  assert.equal(frame(4).length, 10)
  assert.ok(frame(4).slice(4, 7).every((p) => p.source.id === start[4].id))
  assert.deepEqual(frame(2.375), frame(2.375))
  for (let i = 0; i <= 600; i++) {
    const items = frame(i / 100)
    assert.equal(new Set(items.map((m) => m.id)).size, items.length)
    const box = bounds(group(items), true)
    assert.ok(box.left >= -w / 2 && box.right <= w / 2 && box.top >= -h / 2 && box.bottom <= h / 2)
    if (i <= 300 && i % 2 === 0) {
      for (let j = 1; j < items.length; j++) {
        for (let k = 0; k < j; k++) {
          const space = gap(items[j], items[k])
          assert.ok(
            space > 0,
            'Overlap at ' + i / 100 + ' between ' + j + ' and ' + k + ', clearance ' + space,
          )
        }
      }
    }
    if (i !== 500) assert.ok(items.every((item) => item.length > 0))
  }
  for (const t of [1, 2, 3, 4, 5]) {
    const a = frame(t - 1e-9), b = frame(t + 1e-9)
    // Compare the drawn curves through the seams, including the moment
    // one stroke becomes three or they all share the same point.
    for (const [src, dst] of [[a, b], [b, a]]) {
      for (const item of src) {
        for (const u of [0, .2, .55, .9, 1]) {
          const [x, y] = along(item, u).point
          let nearest = Infinity
          for (const part of dst) {
            for (let j = 1; j < part.points.length; j++) {
              const [v, z] = part.points[j - 1],
                dx = part.points[j][0] - v,
                dy = part.points[j][1] - z
              const f = Math.min(
                1,
                Math.max(0, ((x - v) * dx + (y - z) * dy) / (dx * dx + dy * dy || 1)),
              )
              nearest = Math.min(nearest, Math.hypot(x - v - dx * f, y - z - dy * f))
            }
          }
          close(nearest, 0, .00001)
        }
      }
    }
  }
}
console.log(
  '9 shapes, 81 pairings, split provenance, transforms, limits and 1,803 score frames passed',
)
