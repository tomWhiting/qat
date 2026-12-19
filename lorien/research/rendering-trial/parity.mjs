// Compare the complete borrowed packet and the effects of picking each dot.
// Run against the executable used in the offscreen and interactive Metal cases.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
const lines = process.argv.includes('--lines')
const size = lines ? 19552 : 18612
const limit = lines ? 512 : 16
const { instance: { exports: g } } = await WebAssembly.instantiate(
  readFileSync(lines ? 'target/lines.wasm' : 'target/playback.wasm'),
)
const atlas = readFileSync('target/font.bin')
const checkCaption = (name, x, size, w) => {
  const span = [...name].reduce((sum, ch) => sum + atlas.readFloatLE(ch.charCodeAt(0) * 4), 0) *
    size / 40
  assert(Math.min(x, w - x) - span * .5 >= 6, 'caption clipped')
}
// The first mobile capture lost the P on the left edge.
assert.throws(
  () => checkCaption('Playback   /   Block 2   /   6.8 ms', 122, 18, 390),
  /caption clipped/,
)
const cases = []
for (const [w, h] of [[390, 640], [1280, 720]]) {
  for (let j = 0; j <= 40; j++) {
    for (let k = 1; k <= 7; k++) {
      cases.push([w, h, (lines && k > 3 ? -j : j) / 40, j % 2 ? -k : k, 512])
    }
  }
  cases.push([w, h, 1, 2, 15], [w, h, 0, 2, 513], [w, h, .5, 0, 16], [w, h, 1.1, 4, 16], [
    0,
    h,
    0,
    3,
    16,
  ])
}
const native = spawnSync(lines ? 'target/lines' : 'target/playback', ['--samples'], {
  input: cases.map((c) => c.join(' ')).join('\n'),
  timeout: 15000,
  maxBuffer: 16 << 20,
})
assert.equal(native.status, 0, String(native.error || native.stderr))
const bytes = native.stdout
let offset = 0, maxError = 0, refused = 0, maxVertices = 0, maxBytes = 0, picks = 0
const read = () => {
  offset += 4
  return bytes.readInt32LE(offset - 4)
}
const compare = (x, y) =>
  assert.ok(Number.isFinite(x) && Number.isFinite(y) && Math.abs(x - y) <= .001, 'host placement')
assert.throws(() => compare(1, 1.002), /host placement/)
for (const c of cases) {
  const length = read(), ptr = g.trial_draw(...c)
  assert.equal(length === 0, ptr === 0)
  if (!ptr) {
    refused++
    continue
  }
  assert.equal(length, size)
  const mem = Buffer.from(g.memory.buffer, ptr, length)
  const [n, m] = [mem.readUInt32LE(0), mem.readUInt32LE(4)]
  if (lines) assert(n > 16 && n <= 512)
  else assert.equal(n, 16)
  assert(m >= 5 && m <= 261)
  maxVertices = Math.max(m, maxVertices)
  const name = mem.toString('ascii', 76, mem.indexOf(0, 76))
  checkCaption(name, mem.readFloatLE(8), mem.readFloatLE(16), c[0])
  let glyphs = name.replaceAll(' ', '').length
  if (lines) {
    for (let offset = 18612; offset < 19508; offset += 56) {
      const str = mem.toString('ascii', offset + 24, mem.indexOf(0, offset + 24))
      if (str) checkCaption(str, mem.readFloatLE(offset), mem.readFloatLE(offset + 8), c[0])
      glyphs += str.replaceAll(' ', '').length
    }
  }
  maxBytes = Math.max(maxBytes, 16 + 32 * n + (m - 1) * 60 + 48 * glyphs)
  assert.equal(name, bytes.toString('ascii', offset + 76, bytes.indexOf(0, offset + 76)))
  for (let i = 0; i < length; i += 4) {
    if (i >= 19508) {
      if (i === 19508) assert.equal(mem.readInt32LE(i), bytes.readInt32LE(offset + i))
      if (i >= 19512 && (i - 19512) % 8 === 0) {
        compare(mem.readDoubleLE(i), bytes.readDoubleLE(offset + i))
      }
      continue
    }
    if (
      i < 8 || (i >= 76 && i < 140) || (i >= 2228 && i < 18612 && (i - 2228) % 32 >= 16) ||
      (i >= 18612 && (i - 18612) % 56 >= 24)
    ) {
      assert.equal(mem.readUInt32LE(i), bytes.readUInt32LE(offset + i))
      continue
    }
    const a = mem.readFloatLE(i), b = bytes.readFloatLE(offset + i)
    compare(a, b)
    maxError = Math.max(maxError, Math.abs(a - b))
  }
  offset += length
  for (let j = 0; j < 7; j++) {
    const pick = g.trial_pick(mem.readFloatLE(20 + j * 8), mem.readFloatLE(24 + j * 8))
    assert.equal(pick, j + 1)
    assert.equal(pick, read())
    assert.equal(g.trial_action(c[3], pick), read())
    assert.equal(g.trial_action(c[3], -j - 1), read())
    picks++
  }
}
assert.equal(offset, bytes.length)
assert.equal(refused, 10)
// Changing the offer while running out of space must leave frame and picking intact.
const ptr = g.trial_draw(390, 640, lines ? -1 : 1, 4, limit)
const live = Buffer.from(g.memory.buffer, ptr, size)
const saved = Buffer.from(live)
assert.equal(g.trial_draw(390, 640, 0, 7, 15), 0)
assert.deepEqual(live, saved)
assert.equal(g.trial_pick(saved.readFloatLE(44), saved.readFloatLE(48)), 4)
assert(g.trial_draw(390, 640, 0, 7, limit))
const start = performance.now()
for (let i = 0; i < 10000; i++) assert(g.trial_draw(1280, 720, (i % 101) / 100, 4, 512))
console.log({
  poses: cases.length - refused,
  refused,
  maxError,
  picks,
  maxVertices,
  maxBytes,
  wasmMemory: g.memory.buffer.byteLength,
  wasmUsPerFrame: (performance.now() - start) / 10,
})
