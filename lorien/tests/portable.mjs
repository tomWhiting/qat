// Compare a native caller of the public component with Duet's exported Wasm view.
import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'

async function load(path) {
  const { instance: { exports: g } } = await WebAssembly.instantiate(readFileSync(path))
  return (args) => {
    const address = g.lorien_margin(...args)
    return address ? [...new Float64Array(g.memory.buffer, address, 18)] : null
  }
}

const layout = await load('target/wasm32-unknown-unknown/release/lorien_web.wasm')
// An optional pre-extraction module checks the old and new browser builds exactly.
const previous = process.argv[2] && await load(process.argv[2])
function samples(pkg, example) {
  const args = ['run', '--quiet', '--locked', '--offline', '-p', pkg, '--example', example]
  return execFileSync('cargo', args, { encoding: 'utf8' }).trim().split('\n')
}
const rows = samples('lorien-components', 'margin-samples')
assert.equal(rows.length, 7 * 33 * 6)
let worst = 0
for (const row of rows) {
  const [args, ...parts] = JSON.parse(row)
  const expected = parts.flat(2)
  const fields = layout(args)
  if (previous) assert.deepEqual(fields, previous(args), String(args))
  assert.equal(expected.length, 18)
  assert.ok(fields)
  for (const [i, value] of expected.entries()) {
    const delta = Math.abs(value - fields[i])
    // Only the coordinates may differ by floating-point rounding.
    assert.ok(delta <= (i < 16 ? 1e-9 : 0), `${args} field ${i}: ${fields[i]} vs ${value}`)
    worst = Math.max(worst, delta)
  }
}
const valid = [740, 580, 1, 1, 1, 1, 0]
for (
  const [i, x] of [[0, 279], [1, 16385], [2, NaN], [3, -1], [4, Infinity], [5, 1.01], [6, -.01]]
) {
  const bad = valid.with(i, x)
  assert.equal(layout(bad), null)
  if (previous) assert.equal(previous(bad), null)
}
console.log(`Margin native/Wasm: ${rows.length} layouts, max error ${worst} px, 7 refusals`)

// A malformed bookmark must not displace a valid one. An interruption
// before reveal and one after reveal have different consequences.
const { instance: { exports: g } } = await WebAssembly.instantiate(
  readFileSync('target/wasm32-unknown-unknown/release/lorien_web.wasm'),
)
assert.equal(g.lorien_tuck(5, 9, 2, 14.25), 1)
for (const bad of [[9, 5, 2, 0], [0, 0, 3, 0], [0, 0, 1, NaN]]) {
  assert.equal(g.lorien_tuck(...bad), 0)
}
g.lorien_intervene()
assert.equal(g.lorien_reveal(), 1)
assert.equal(g.lorien_reveal(), 0)
const saved = g.lorien_landing()
assert(saved)
assert.deepEqual([...new Float64Array(g.memory.buffer, saved, 4)], [5, 9, 2, 14.25])
assert.equal(g.lorien_landing(), 0)
for (const cancel of [g.lorien_intervene, g.lorien_close_margin]) {
  assert.equal(g.lorien_tuck(5, 9, 2, 0), 1)
  assert.equal(g.lorien_reveal(), 1)
  cancel()
  assert.equal(g.lorien_landing(), 0)
}
console.log('Return once, interrupt, close, malformed bookmark')

// Independent reference. The browser used this projection before sharing
// the contributor layout with the native caller.
function reference(w, h, at, t) {
  const ease = (x) => x <= 0 ? 0 : x >= 1 ? 1 : x * x * (3 - 2 * x)
  const fan = ease(t / .65), expand = ease((t - .21) / .79)
  const pad = Math.min(46, w * .1), span = w - 2 * pad
  const width = 25 * w * (span / (25 * w)) ** expand
  const left = (1 - expand) * w * .32 + expand * (pad + at * span) - at * width
  const top = Math.min(40, h * .12)
  const y = [0, 1, 2].map((i) => (1 - fan) * h / 2 + fan * (top + (h - top) * (i + .5) / 3))
  return [left, width, fan, expand, ...y]
}
const frames = samples('lorien-web', 'source-samples')
assert.equal(frames.length, 5 * 5 * 69)
const memory = g.memory.buffer
let hostError = 0, originalError = 0
for (const frame of frames) {
  const [args, positions, lines] = JSON.parse(frame)
  const ptr = g.lorien_sources(...args)
  assert(ptr, String(args))
  const values = new Float64Array(memory, ptr, 7)
  const native = positions.concat(lines)
  const expected = reference(...args)
  for (const [i, value] of values.entries()) {
    hostError = Math.max(hostError, Math.abs(value - native[i]))
    originalError = Math.max(originalError, Math.abs(value - expected[i]))
  }
}
assert(hostError < 1e-9 && originalError < 1e-9, [hostError, originalError].join(' / '))
const args = [390, 844, .5, .4]
const last = g.lorien_sources(...args)
const retained = new Float64Array(memory, last, 7)
const copy = retained.slice()
for (const [index, value] of [[0, 0], [1, 16385], [2, NaN], [3, Infinity], [2, 1.01], [3, -.01]]) {
  assert.equal(g.lorien_sources(...args.with(index, value)), 0)
  assert.deepEqual(retained, copy)
}
assert.equal(g.memory.buffer, memory)
console.log(
  `Sources: ${frames.length} poses, native/Wasm ${hostError}, prior browser ${originalError}, 6 refusals`,
)

// Projection is bounded by the visible page. A refusal cannot clobber it.
for (let count = 1; count <= 64; count++) {
  const base = g.lorien_rows(-2.25, 713.5, count)
  assert(base)
  const centres = new Float64Array(g.memory.buffer, base, count)
  for (const [i, y] of centres.entries()) {
    assert.ok(Math.abs(y - (-2.25 + 713.5 * (i + 0.5) / count)) < 1e-10)
  }
}
const page = new Float64Array(g.memory.buffer, g.lorien_rows(0, 640, 64), 64)
const previousPage = page.slice()
for (
  const bad of [[0, 100, 65], [0, 1, 0], [0, 1, -1], [0, 0, 3], [NaN, 4, 1], [0, Infinity, 2], [
    1e12,
    1e-12,
    64,
  ]]
) {
  assert.equal(g.lorien_rows(...bad), 0)
  assert.deepEqual(page, previousPage)
}
assert.equal(g.memory.buffer, memory)
console.log('Row projection: all 64 page sizes, 7 refusals, previous page retained')

const distance = g.lorien_distance
assert.equal(distance(5, 8, 0, 0, 10, 0), 8)
assert.equal(distance(13, 4, 0, 0, 10, 0), 5)
assert.equal(distance(13, 4, 10, 0, 0, 0), 5)
assert.equal(distance(NaN, 4, 10, 0, 0, 0), Infinity)
assert.equal(distance(0, 4, 10, 0, Infinity, 0), Infinity)
