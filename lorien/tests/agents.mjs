import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { lab, session } from '../web/agents.mjs'

const binary = readFileSync('target/wasm32-unknown-unknown/release/lorien_web.wasm')
const { instance: { exports: core } } = await WebAssembly.instantiate(binary)
const agents = lab(core)
assert.equal(new Set(agents.map((a) => a.id)).size, 6)
for (const a of agents) {
  a.command('pause')
  const before = a.count
  a.tick()
  assert.equal(a.count, before)
  for (
    const invalid of ['run -1', 'run 0', 'run 129', 'run 3.5', 'run 2 2', 'pause && resume', 'no']
  ) {
    assert.match(a.command(invalid), /unknown|usage/i)
    assert.equal(a.count, before)
  }
  a.command('run 128')
  assert.equal(a.count, before + 128)
  assert.equal(a.running, false)
  assert.equal(a.failed, 0, a.name)
  assert.ok(a.sample.paths.length)
  a.command('resume')
  a.tick()
  assert.equal(a.count, before + 129)
  assert.ok(a.entries.length <= 64)
  for (let i = 0; i < 48; i++) a.command('tail 8')
  assert.equal(a.history.length, 32)
  assert.equal(a.rows.length, 80)
  a.command('clear')
  assert.equal(a.rows.length, 0)
  assert.equal(a.entries.length, 64)
}
const s = session('a', 'A', 'Check', () => {
  throw Error('refused')
})
s.tick()
assert.equal(s.failed, 1)
assert.equal(s.running, false)
assert.match(s.command('status'), /refused/)
console.log('Six local jobs, real Wasm probes, errors, limits and isolated controls')
