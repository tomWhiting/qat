// Run after just ribbon. A uniform drag must not kick a strand to the
// other side of a sampling corner. Pixels here are logical coordinates.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
const wasm = readFileSync('target/wasm32-unknown-unknown/release/examples/ribbon.wasm')
const { instance: { exports: g } } = await WebAssembly.instantiate(wasm)
const memory = g.memory.buffer.byteLength
function draw(v) {
  const ptr = g.ribbon_draw(1440, 900, v)
  assert(ptr && g.ribbon_count() === 2422)
  return ptr
}
// Direct visual invariant. The centre strand of each copy is a line in
// its own coordinates. Check the projected end points and the midpoint.
for (const bend of [0, -.72, .72]) {
  const rows = new Float32Array(g.memory.buffer, draw(bend), g.ribbon_count() * 8)
  for (const [i, mode] of ['carry', 'bend', 'turn'].entries()) {
    const first = (258 + i * 720 + 7) * 8
    const middle = first + 24 * 15 * 8
    const last = first + 47 * 15 * 8 + 2
    const x = rows[last] - rows[first], y = rows[last + 1] - rows[first + 1]
    const lift = (rows[first + 1] + rows[last + 1]) / 2 - rows[middle + 1]
    if (mode === 'turn' && bend) assert(y * Math.sign(bend) > 100)
    else assert(Math.abs(y) < .001)
    if (mode === 'bend' && bend) assert(lift * Math.sign(bend) > 10)
    else {
      assert(Math.abs(lift) < .001)
      assert(Math.abs(Math.hypot(x, y) - 1440 * .88 * .268) < .001)
    }
  }
}
let prev, delta
const max = [0, 0, 0]
for (let i = 0; i <= 1000; i++) {
  const a = new Float32Array(g.memory.buffer, draw(i / 1000) + 258 * 32, 720 * 3 * 8)
  const d = a.map((v, j) => v - (prev?.[j] ?? v))
  if (i >= 2) {
    for (let j = 0; j < d.length; j += 8) {
      const k = Math.floor(j / 5760)
      for (let p = j; p < j + 4; p++) max[k] = Math.max(max[k], Math.abs(d[p] - delta[p]))
    }
  }
  prev = a.slice()
  delta = d
}
const durations = []
for (let k = 0; k < 10; k++) {
  const begin = performance.now()
  for (let i = 0; i < 250; i++) draw(i / 124.5 - 1)
  durations.push((performance.now() - begin) / 250)
}
durations.sort((a, b) => a - b)
assert.equal(memory, g.memory.buffer.byteLength)
console.log({
  max,
  bytes: wasm.length,
  memory,
  ms: [durations[0], (durations[4] + durations[5]) / 2, durations.at(-1)],
})
assert(Math.max(...max) < .01, 'abrupt change in movement')
