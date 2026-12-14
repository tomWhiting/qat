// Three station replies, one per line: linked, peer revoked, never linked.
// Each describes the same save. The local policy signal is synthetic.
import assert from 'node:assert/strict'
import { focusDelivery } from '../ui/focus-delivery.ts'

async function replies() {
  const data = Buffer.alloc(4096)
  let used = 0
  for await (const chunk of process.stdin) {
    if (used + chunk.length > data.length) throw Error('oversized')
    used += chunk.copy(data, used)
  }
  const lines = new TextDecoder('utf-8', { fatal: true }).decode(data.subarray(0, used))
    .replace(/\n$/, '').split('\n')
  assert.equal(lines.length, 3)
  return lines.map((line) => JSON.parse(line))
}

function replay([linked, revoked, independent]) {
  const { focus, basis } = linked
  assert.ok(focus === 'tools' || focus === 'philosophy')
  assert.ok(basis === 'saved' || basis === 'head')
  const peer = focus === 'tools' ? 'philosophy' : 'tools'
  const fixture = { id: 'fixture', focus: 'evidence', occurrence: 'save-1' }
  const clean = {
    result: 'ok',
    focus,
    basis,
    walk: 'walk',
    step: 2,
    occurrence: 'save-1',
    links: focus === 'tools' ? [fixture] : [],
  }
  assert.deepEqual(independent, clean)
  assert.deepEqual(revoked, independent)
  assert.deepEqual(linked, {
    ...clean,
    links: [{ id: 'obstruction', focus: peer, occurrence: 'save-1' }, ...clean.links],
  })

  const visible = focusDelivery()
  const shown = visible.begin(focus, basis)
  assert.ok(shown.receive(linked) && shown.publish())
  assert.deepEqual(visible.read(), linked)
  visible.policyChanged()
  assert.equal(visible.read(), undefined)

  // Start each schedule under the original grant.
  let result
  for (const staged of [false, true]) {
    const view = focusDelivery()
    const old = view.begin(focus, basis)
    if (staged) assert.ok(old.receive(linked))
    view.policyChanged()
    if (staged) assert.equal(old.publish(), false)
    assert.equal(view.read(), undefined)
    const fresh = view.begin(focus, basis)
    assert.ok(fresh.receive(revoked))
    assert.equal(old.publish(), false)
    assert.ok(fresh.publish())
    assert.equal(old.receive(linked), false)
    assert.equal(old.publish(), false)
    result = view.read()
    assert.deepEqual(result, independent)
  }
  return result
}

try {
  process.stdout.write(JSON.stringify(replay(await replies())) + '\n')
} catch {
  process.stderr.write('focus replay failed\n')
  process.exitCode = 1
}
