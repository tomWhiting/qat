// Small calls on an analytic circle. One process, alternating order.
// Keep default allocation visible as well as caller-provided storage.
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'
import * as w from '../ops-bench/examples/atoms/bend/bridge.mjs'
await w.init(
  readFileSync(
    new URL(
      '../ops-bench/examples/atoms/bend/core/target/wasm32-unknown-unknown/release/one_path.wasm',
      import.meta.url,
    ),
  ),
)
const p = w.circle([80, 120], 45, 90)
for (const n of [1, 4, 16, 64, 256]) {
  const stops = Float64Array.from({ length: n }, (_, i) => (i + .5) / n)
  const scratch = new Float64Array(4 * n)
  const methods = {
    scalar() {
      for (let i = 0; i < n; i++) {
        const { point, direction } = w.along(p, stops[i])
        scratch[4 * i] = point[0]
        scratch[4 * i + 1] = point[1]
        scratch[4 * i + 2] = direction[0]
        scratch[4 * i + 3] = direction[1]
      }
      return scratch
    },
    fresh: () => w.alongMany(p, stops),
    reuse: () => w.alongMany(p, stops, 1, scratch),
  }
  const times = { scalar: [], fresh: [], reuse: [] }
  const order = Object.keys(methods)
  let expected
  for (let trial = 0; trial < 18; trial++) {
    order.push(order.shift())
    for (const name of order) {
      let sum = 0
      const begin = performance.now()
      for (let k = 0; k < 16384 / n; k++) {
        const v = methods[name]()
        for (let j = 0; j < v.length; j++) sum += v[j]
      }
      const ns = (performance.now() - begin) * 1e6 / 16384
      expected ??= sum
      assert.equal(sum, expected)
      if (trial >= 3) times[name].push(ns)
    }
  }
  console.log(
    n,
    'ns/position',
    Object.fromEntries(
      Object.entries(times).map((
        [key, values],
      ) => [key, Math.round(values.sort((a, b) => a - b)[7])]),
    ),
  )
}
