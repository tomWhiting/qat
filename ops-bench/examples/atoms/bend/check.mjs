import assert from 'node:assert/strict'
import {
  along,
  between,
  bounds,
  circle,
  ellipse,
  flatten,
  group,
  ink,
  join,
  length,
  line,
  path,
  point,
  rect,
  split,
  trim,
} from './path.ts'
import { score } from './score.ts'
const near = (a, b, e = 1e-8) => assert.ok(Math.abs(a - b) < e, a + ' vs ' + b)
const roundtrip = (x) => JSON.parse(JSON.stringify(x))
const sum = (items) => items.reduce((a, b) => a + length(b), 0)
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
  const pieces = (t) => frame(t).children.map((g) => g.children[0])
  assert.deepEqual(frame(7), start)
  assert.equal(frame(6).id, 'orbit')
  assert.equal(length(frame(6)), 0)
  assert.equal(pieces(4).length, 10)
  assert.ok(pieces(4).slice(4, 7).every((p) => p.source.id === pieces(3)[4].id))
  assert.deepEqual(pieces(5), pieces(3))
  assert.ok(pieces(1).every((p) => flatten(p)[0].every(([, y]) => Math.abs(y) < 1e-8)))
  assert.ok(along(pieces(2)[4], .5).point[0] < 0 && along(pieces(3)[4], .5).point[0] > 0)
  const L = sum(pieces(0))
  let smallest = Infinity, when
  for (let i = 0; i <= 500; i++) {
    const t = i / 100
    const items = frame(t).children.map(({ children: [p], transform: { translate: [x, y] } }) => ({
      ...p,
      points: flatten(p)[0].map(([u, v]) => [x + u, y + v]),
    }))
    assert.equal(new Set(items.map((p) => p.id)).size, items.length)
    near(sum(items), L)
    for (let j = 0; j < items.length; j++) {
      for (let k = j + 1; k < items.length; k++) {
        if (t > 3 && t < 5 && j >= 4 && k <= 6 && t !== 4) continue
        const clearance = gap(items[j], items[k])
        if (clearance < smallest) {
          smallest = clearance
          when = [t, j, k]
        }
      }
    }
  }
  assert.ok(smallest > 0, 'touching at ' + when)
  console.log(w, 'minimum clearance', smallest, when)
}
const r = 145, ring = path(circle([0, 0], r, 90), { id: 42 })
const row = line([-Math.PI * r, 0], [Math.PI * r, 0])
for (const t of [0, .01, .1, .25, .5, .75, .99, 1]) {
  const arc = between(ring, row, t)
  near(length(arc), length(ring))
  near(sum(split(arc, 8)), length(ring))
  near(along(arc, .5).direction[0], 1)
  near(along(arc, 1).direction[0], Math.cos(Math.PI * (1 - t)))
  assert.equal(arc.id, 42)
}
assert.ok(length(between(ring, row, .5, 'straight')) < length(ring) * .8)
const nested = split(ring, 8)
nested[4] = join(roundtrip(split(nested[4], 3)))
assert.deepEqual(join(roundtrip(nested)), ring)
assert.equal(ink(ring, { width: 5 }).id, 42)
const error = (zoom) => {
  const v = flatten(roundtrip(ring), zoom)[0]
  let max = 0
  for (let i = 1; i < v.length; i++) {
    const [x, y] = v[i - 1], [a, b] = v[i]
    max = Math.max(max, 1000 * Math.abs(r - Math.hypot((x + a) / 2, (y + b) / 2)))
  }
  return max
}
assert.ok(error(1) > 50)
assert.ok(error(1000) <= .08)
console.log('1,000× max radial error in px', error(1000), 'fixed mesh control', error(1))
const stroke = path([[0, 0], [15, -7], [22, 7], [28, 1], [31, 0]], { smooth: true, id: 'free' })
const oval = ellipse([9, 2], [16, 9])
for (const shape of [oval, stroke, rect([0, 0], 30, 30, 8)]) {
  assert.ok(flatten(shape, 1000)[0].length > flatten(shape, 1)[0].length)
  const parts = split(shape, [.15, .44])
  near(sum(parts), length(shape))
  assert.deepEqual(join(roundtrip(parts)), shape)
  near(length(between(shape, stroke, .35)), length(shape) * .65 + length(stroke) * .35)
}
const holes = path(ring, { holes: [circle([0, 0], 9), circle([60, 0], 18)] })
assert.equal(flatten(holes).length, 3)
assert.equal(holes.style.rule, 'evenodd')
near(length(holes), sum(split(holes, 7)))
assert.deepEqual(join(roundtrip(split(holes, 7))), holes)
const other = between(ring, holes, .3)
assert.equal(flatten(other).length, 3)
assert.deepEqual(flatten(other), flatten(roundtrip(other)))
near(length(join([line([0, 0], [1, 0]), line([1, 0], [1, 2])])), 3)
assert.deepEqual(bounds(group([point([2, 4], 4)], { scale: 3 }), true), {
  left: 4,
  right: 8,
  top: 10,
  bottom: 14,
})
for (
  const fail of [
    () => circle([0, 0], -1),
    () => path([]),
    () => path(ring, { id: {} }),
    () => path(ring, { id: 2 ** 54 }),
    () => split(ring, [.2, .1]),
    () => split(ring, 65537),
    () => between(row, ring, NaN),
    () => trim(ring, .4, .3),
    () => flatten(ring, 0),
    () => flatten(ring, 1e12),
    () => join([line([2, 3], [3, 4]), row]),
    () => join([]),
    () => ink(row, { opacity: 1.2 }),
  ]
) assert.throws(fail, RangeError)

const run = score(900, 650)
for (const t of [0, .7, 1, 1.5, 2, 2.5, 3, 4, 5, 5.5, 6.5, 7]) {
  const p = run(t).children.map((g) => g.children[0])
  assert.ok(p.every((q) => q.source.id === 'orbit' || q.source.parent.id === 'orbit'))
  if (t === 4) p.splice(4, 3, join(p.slice(4, 7)))
  assert.deepEqual(p.map((q) => q.id), run(0).children.map((g) => g.children[0].id))
}
assert.notEqual(split(path(row, { id: 1 }), 2)[0].id, split(path(row, { id: '1' }), 2)[0].id)
assert.equal(length(trim(holes, 1, 1)), 0)
assert.equal(length(trim(holes, 0, 0)), 0)
console.log('Bend, split, join, IDs, freehand, holes, budgets and return passed')
