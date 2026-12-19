// Compare identical inputs with the actual library linked by the AppKit host.
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'
const wasm = readFileSync('target/wasm32-unknown-unknown/release/examples/ribbon.wasm')
const { instance: { exports: g } } = await WebAssembly.instantiate(wasm)
const cases = [[0, 200, 0], [800, 500, 1.1], [1000, 720, -1.1], [18000, 500, 0]]
for (const [w, h] of [[1000, 600], [390, 684], [640, 640], [1400, 440], [320, 264]]) {
  for (let i = -20; i <= 20; i++) cases.push([w, h, i / 20])
}
const result = spawnSync('target/ribbon-macos', ['--samples'], {
  input: cases.map((c) => c.join(' ')).join('\n'),
  timeout: 10000,
  maxBuffer: 18 * 1024 * 1024,
})
assert.equal(result.status, 0, String(result.error || result.stderr))
let offset = 0, max = 0, scalars = 0, refused = 0
for (const c of cases) {
  const ptr = g.ribbon_draw(...c)
  const n = result.stdout.readUInt32LE(offset)
  offset += 4
  assert.equal(n, g.ribbon_count())
  assert.equal(n === 0, ptr === 0)
  if (!ptr) {
    refused++
    continue
  }
  const rows = new Float32Array(g.memory.buffer, ptr, n * 8)
  assert.equal(n, 2422)
  for (const [i, x] of rows.entries()) {
    const error = Math.abs(x - result.stdout.readFloatLE(offset))
    if (i % 8 >= 4) assert.equal(error, 0)
    max = Math.max(error, max)
    offset += 4
    scalars++
  }
}
assert.equal(offset, result.stdout.length)
assert.equal(refused, 4)
console.log({ poses: cases.length - refused, refused, scalars, max })
assert(max <= 0.001)
