import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import * as w from './bridge.mjs'
const bytes = readFileSync(
  new URL('core/target/wasm32-unknown-unknown/release/one_path.wasm', import.meta.url),
)
await w.init(bytes)
const curve = w.path(Array.from({ length: 65 }, (_, i) => [20 * i, 70 * Math.sin(i * .29)]), {
  smooth: true,
})
const ring = w.circle([80, 120], 30, 90), line = w.line([-3, 4], [24, 30])
const ts = Float64Array.from({ length: 10000 }, (_, i) => i / 9999)
const out = new Float64Array(40000)
assert.equal(w.alongMany(curve, ts, 1, out), out)
for (let i = 0; i < ts.length; i++) {
  const { point, direction } = w.along(curve, ts[i])
  assert.deepEqual([...out.subarray(4 * i, 4 * i + 4)], [...point, ...direction])
}
const keep = w.mark()
const pairs = Array.from(
  { length: 1000 },
  (_, i) => [i % 7 ? ring : curve, line, i / 999, i % 5 ? 'bend' : 'straight'],
)
const v = w.sampleBetween(pairs)
assert.equal(w.mark(), keep)
let k = 0, error = 0
for (const args of pairs) {
  const ref = w.samples(w.between(...args))
  assert.equal(v[k++], 1)
  assert.equal(v[k++], ref[2])
  for (let j = 3; j < ref.length; j++) error = Math.max(error, Math.abs(ref[j] - v[k++]))
}
assert.equal(k, v.length)
assert.ok(error < 1e-9)
w.reset(keep)
const full = w.alongMany(curve, new Float64Array(32768))
assert.equal(full.length, 131072)
assert.deepEqual(w.sampleBetween([]), new Float64Array())
const unchanged = out.slice()
for (
  const fail of [
    () => w.alongMany(curve, [0, NaN], 1, out),
    () => w.alongMany(curve, new Float64Array(32769)),
    () => w.alongMany(curve, [1], 1, new Float64Array(3)),
    () => w.alongMany({ h: keep }, [1]),
    () => w.alongMany(curve, [], 0),
    () => w.sampleBetween([[ring, line, 0.2, 'other']]),
    () => w.sampleBetween([[ring, line, 1.1]]),
    () => w.sampleBetween(Array(4097).fill([line, line, 0])),
    () => w.sampleBetween([[line, ring, 0]], 1, new Float64Array(5)),
    () => w.sampleBetween(Array(4096).fill([ring, line, 0]), 1, out),
  ]
) assert.throws(fail, RangeError)
assert.deepEqual(out, unchanged)
assert.deepEqual(w.sampleBetween(pairs), v)
assert.equal(w.mark(), keep)
w.reset()
assert.deepEqual(out, unchanged)
console.log(
  '10000 scalar positions and tangents exact, 1000 bends max delta',
  error,
  'ten rejections, storage and recovery checked',
)

// Independent radii, clockwise and anticlockwise sweeps, non-unit zoom.
// Include every coordinate, since a matching first vertex is insufficient.
let worst = 0, coordinates = 0, seed = 183015
const random = () => {
  seed = (Math.imul(1664525, seed) + 1013904223) >>> 0
  return seed / 2 ** 32
}
for (let k = 0; k < 1000; k++) {
  w.reset()
  const radius = 10 ** (random() * 6 - 3),
    heading = (random() - .5) * 800,
    turn = (random() - .5) * 2700
  const a = w.arc([123, -234], radius, heading, heading + turn)
  const b = w.arc([-.1, 23], radius * .1, 0, (random() - .5) * 960)
  const t = random(), z = 10 ** (random() * 4 - 2)
  const ref = w.samples(w.between(a, b, t), z), actual = w.sampleBetween([[a, b, t]], z)
  assert.equal(ref.length, actual.length + 1)
  for (let i = 3; i < ref.length; i++) {
    worst = Math.max(worst, Math.abs(ref[i] - actual[i - 1]) * z)
    coordinates++
  }
}
assert.ok(worst < 1e-7)
console.log(coordinates, 'coordinates, largest projected delta', worst, 'px')
