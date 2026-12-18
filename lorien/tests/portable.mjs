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
const rows = execFileSync('cargo', [
  'run',
  '--quiet',
  '--locked',
  '--offline',
  '-p',
  'lorien-components',
  '--example',
  'margin-samples',
], { encoding: 'utf8' }).trim().split('\n')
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
