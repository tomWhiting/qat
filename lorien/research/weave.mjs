// Run after just weave. Separate the cost of a full layout from browser paint.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
const bytes = readFileSync('target/wasm32-unknown-unknown/release/examples/weave.wasm')
const { instance: { exports: g } } = await WebAssembly.instantiate(bytes)
const n = g.weave_count()
const rows = g.weave_rows()
assert.equal(n, 65)
assert.equal(rows, 75)
const memory = g.memory.buffer.byteLength
let places = 0, maxGap = 0, minGap = Infinity
for (const [w, h] of [[272, 216], [272, 438], [341, 637], [920, 234], [1920, 1080], [3840, 1600]]) {
  for (const a of [.32, .62, .78]) {
    for (let k = 20; k <= 83; k++) {
      const b = k / 100, v = [a, b, .71], ptr = g.weave_draw(w, h, ...v)
      assert(ptr)
      const ink = new Float64Array(g.memory.buffer, ptr, 2 * n * 3)
      for (let i = 23; i <= 71; i += 3) {
        // Intersect the exact parent at the expected height, independently
        // of the child's sampled drawing. Include the middle knot.
        const c = i / 100, y = b * c + .31 * (1 - c)
        const at = (row, t) => {
          const j = t * 64, l = Math.floor(j), o = 2 * (row * n + l)
          return ink[o] * (1 - j + l) + ink[o + 2] * (j - l)
        }
        const x = c * at(0, y)
        minGap = Math.min(minGap, Math.hypot(x - ink[4 * n - 2], (y - b) * h))
        maxGap = Math.max(maxGap, Math.abs(x - at(1, c)))
        const place = g.weave_place(w, h, ...v, 2, x, y * h)
        assert(Math.abs(place - c) * w < 1, JSON.stringify({ w, h, v, c, place }))
        places++
      }
    }
  }
}
assert(maxGap < 0.5)
assert(minGap > 28)
const durations = []
for (let k = 0; k < 11; k++) {
  const begin = performance.now()
  for (let i = 0; i < 300; i++) {
    const t = i / 299
    assert(g.weave_draw(1920, 1080, .32 + .46 * t, .83 - .63 * t, .23 + .48 * t))
  }
  if (k) durations.push((performance.now() - begin) / 300)
}
durations.sort((a, b) => a - b)
assert.equal(g.memory.buffer.byteLength, memory)
console.log({
  places,
  maxGap,
  minGap,
  bytes: bytes.length,
  memory,
  outputBytes: rows * n * 16,
  ms: [durations[0], (durations[4] + durations[5]) / 2, durations.at(-1)],
})
