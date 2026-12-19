// A caller without a drawing, device events or a clock. Exercise the same
// bridge used by the hosts, including borrowing two results on one thread.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
const wasm = readFileSync('target/wasm32-unknown-unknown/release/examples/ribbon.wasm')
const { instance: { exports: g } } = await WebAssembly.instantiate(wasm)
const memory = g.memory.buffer
const copy = (ptr) => ptr ? Array.from(new Float64Array(memory, ptr, 2)) : null
const ask = (state, action, value = 0) => copy(g.ribbon_action(...state, action, value))
const label = ([v], field) => {
  const at = g.ribbon_text(v, field)
  assert(at)
  const bytes = new Uint8Array(memory)
  return new TextDecoder().decode(bytes.subarray(at, bytes.indexOf(0, at)))
}
const initial = copy(g.ribbon_initial())
assert.equal(label(initial, 0), 'Bend the line')
const left = ask(initial, 0, -.321)
const right = ask(initial, 5)
assert.deepEqual(right, [-1, -1])
assert.equal(ask(right, 2), null)
const flat = ask(left, g.ribbon_primary(left[0]))
assert.equal(label(flat, 1), 'Restore bend')
assert.match(label(flat, 3), /last bend/)
const restore = g.ribbon_primary(flat[0])
assert.deepEqual(ask(flat, restore), left)
assert.deepEqual(ask(right, 6), [1, 1])
assert.deepEqual(ask(flat, restore), [-.321, -.321])
const edited = ask(flat, 3)
assert.deepEqual(edited, [.01, .01])
assert.equal(ask(edited, restore), null)
assert.equal(ask(flat, 0, NaN), null)
assert.deepEqual(copy(g.ribbon_initial()), initial)
assert.equal(g.memory.buffer, memory)
assert.equal(g.ribbon_count(), 0)
