// Sweep both ends of a pushed tuck. The simple reference needs only
// the viewport and the size of the fully docked sheet.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const sizes = [
  [280, 580],
  [390, 844],
  [739, 580],
  [740, 320],
  [740, 580],
  [1140, 740],
  [1280, 760],
  [1920, 740],
  [3840, 2160],
  [16384, 16384],
]
const ticks = Array.from({ length: 411 }, (_, i) => i / 410)
for (const ms of [0.5, 0.1, 0.03, 0.025, 0.02, 0.01, 0.001, 0.0001, 0.00001, 0.000001]) {
  ticks.push(ms / 410, (410 - ms) / 410)
}
const phases = ticks.sort((a, b) => a - b).map((t) => t * t * (3 - 2 * t))
const path = process.argv[2] ?? 'target/wasm32-unknown-unknown/release/lorien_web.wasm'
const { instance: { exports: g } } = await WebAssembly.instantiate(readFileSync(path))
const memory = g.memory.buffer
let refused = 0, gaps = 0, maxGap = 0, maxTravelError = 0
for (const [width, height] of sizes) {
  const bottom = width < 740
  const axis = bottom ? 1 : 0
  const limit = bottom ? height : width
  const extent = bottom
    ? Math.min(420, Math.max(240, .42 * height))
    : Math.min(416, Math.max(308, .31 * width))
  let previous = 0
  for (const tuck of phases) {
    const p = g.lorien_margin(width, height, 1, 1, 1, 1, tuck)
    if (!p) {
      refused++
      continue
    }
    const view = new Float64Array(memory, p, 18)
    const edge = view[axis + 2]
    const gap = Math.abs(edge - view[axis + 4])
    if (gap > 1e-9) gaps++
    maxGap = Math.max(gap, maxGap)
    maxTravelError = Math.max(maxTravelError, Math.abs(edge - (limit - (1 - tuck) * extent)))
    assert(edge >= previous - 1e-9 && edge <= limit + 1e-9)
    previous = edge
  }
}
assert.equal(memory, g.memory.buffer)
console.log({ poses: sizes.length * phases.length, refused, gaps, maxGap, maxTravelError })
assert.equal(refused, 0)
assert.equal(gaps, 0)
assert(maxTravelError <= 1e-9)
