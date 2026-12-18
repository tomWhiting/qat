// Identical changing controls on every run. Compile and warm-up are separate.
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'
const bytes = readFileSync(
  new URL('../target/wasm32-unknown-unknown/release/lorien_web.wasm', import.meta.url),
)
const start = performance.now()
const { instance: { exports: g } } = await WebAssembly.instantiate(bytes)
const compile = performance.now() - start
const cases = Array.from(
  { length: 257 },
  (
    _,
    i,
  ) => [
    i % 2 ? 1440 : 390,
    i % 2 ? 800 : 740,
    .54,
    .385,
    1,
    Math.cos(i * .02),
    i / 256,
    1 - i / 256,
    Number(!(i % 2)),
    0,
    0,
  ],
)
const n = g.lorien_count()
function geometry(k) {
  const p = g.lorien_pose(...cases[k % cases.length])
  assert(p)
  for (let i = 0; i < 3; i++) for (const t of [.2, .5, .8]) assert(g.lorien_anchor(i, t))
  assert(g.lorien_nearest(1, 170, 210) >= 0)
  return p
}
for (let i = 0; i < 1000; i++) geometry(i)
const memory = g.memory.buffer
const samples = []
let check = 0
for (let i = 0; i < 5000; i++) {
  const t = performance.now()
  const p = geometry(i)
  samples.push((performance.now() - t) * 1000)
  check += new Float64Array(memory, p + n * 16, 1)[0]
}
assert.equal(g.memory.buffer, memory)
assert(Number.isFinite(check))
samples.sort((a, b) => a - b)
console.log({
  bytes: bytes.length,
  compileMs: compile,
  warmFrames: 1000,
  samples: samples.length,
  budget: memory.byteLength,
  medianUs: samples[2500],
  p95Us: samples[4750],
  p99Us: samples[4950],
  maxUs: samples[4999],
  check,
})
