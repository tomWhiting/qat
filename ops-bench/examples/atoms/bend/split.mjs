import assert from 'node:assert/strict'
import {
  along,
  between,
  circle,
  flatten,
  group,
  ink,
  join,
  length,
  line,
  path,
  split,
  trim,
} from './path.ts'
import { scene } from './handoff.ts'
const original = path(circle([0, 0], 40), { id: 7 })
const copy = (x) => JSON.parse(JSON.stringify(x))
const ids = (ps) => ps.map((p) => p.id)
for (let i = 0; i < 500; i++) {
  const a = i / 1000, b = 1 - a
  const ps = split(original, [a, a, b, b])
  const children = ps.flatMap((p) => split(p, [a, b]))
  assert.equal(new Set(ids(children)).size, 15)
  assert.deepEqual(ids(children), ids(split(original, 5).flatMap((p) => split(p, 3))))
  assert.deepEqual(join(copy(ps.map((p) => join(copy(split(p, [a, b])))))), original)
}
const multi = path(line([0, 0], [10, 0]), { holes: [line([90, 0], [100, 0])] })
for (const p of [original, multi, path([[1, 2], [3, 5], [8, 0]], { smooth: true })]) {
  const pieces = split(p, [0, 0, .5, .5, 1, 1])
  assert.deepEqual(join(copy(pieces)), p)
  for (const [i, t] of [[0, 0], [1, 0], [3, .5], [5, 1], [6, 1]]) {
    const piece = pieces[i]
    assert.equal(length(piece), 0)
    assert.equal(flatten(piece).length, 1)
    assert.deepEqual(along(piece, 0).point, along(p, t).point)
  }
}
function sample(node) {
  if ('children' in node) return node.children.forEach(sample)
  for (const v of flatten(node)) {
    assert.ok(v.length >= 2 && v.every((pt) => pt.every(Number.isFinite)))
  }
}
for (let i = 0; i <= 2500; i++) sample(scene(i / 500))
for (
  const [fail, pattern] of [
    [() => split(original, [.5, .49]), /split.*cuts\[1\].*0.49/],
    [() => split(original, [-.01]), /split.*cuts\[0\].*-0.01/],
    [() => split(original, [1.1]), /split.*cuts\[0\].*1.1/],
    [() => split(original, 65537), /split.*count.*65537/],
    [() => trim(original, .5, .1), /trim.*end.*0.1/],
    [() => between(original, original, NaN), /between.*t.*NaN/],
    [() => ink(original, { width: -1 }), /ink.*width.*-1/],
    [() => group([], { opacity: 2 }), /group.*opacity.*2/],
    [() => circle([0, 0], -4), /circle.*radius.*-4/],
    [() => path([[0, 0], [4, Infinity]]), /path.*1.*Infinity/],
    [() => flatten(original, 1e12), /flatten.*vertices.*\d+/],
  ]
) assert.throws(fail, pattern)
const tip = (y) => along(between(line([0, 0], [100, 0]), line([100, 0], [0, y]), .5), 1).point
console.log('Opposite heading endpoints', tip(-1e-6), tip(1e-6))
console.log('500 nested splits, empty cuts, 2501 handoff frames and errors passed')
for (const open of [0, .25, 1]) {
  const rim = ink(circle([0, 0], 80), { width: 6 })
  const half = 6 * open / length(rim)
  const ps = split(rim, [half, .2 - half, .2 + half, .7 - half, .7 + half, 1 - half])
  for (const gap of [length(ps[0]) + length(ps[6]), length(ps[2]), length(ps[4])]) {
    assert.ok(Math.abs(gap - open * 12) < 1e-10)
  }
  assert.deepEqual(join(copy(ps)), rim)
}
