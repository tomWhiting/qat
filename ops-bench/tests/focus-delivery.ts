import { focusDelivery } from '../ui/focus-delivery.ts'

function expect(condition: boolean, why: string) {
  if (!condition) throw Error(why)
}

const view = focusDelivery()
function visible(expected: unknown, why: string) {
  expect(JSON.stringify(view.read()) === JSON.stringify(expected), why)
}
const fixture = { id: 'fixture', focus: 'evidence', occurrence: 'save-1' }
const peer = { id: 'obstruction', focus: 'philosophy', occurrence: 'save-1' }
const linked = {
  result: 'ok',
  focus: 'tools',
  basis: 'saved',
  walk: 'walk',
  step: 2,
  occurrence: 'save-1',
  links: [peer, fixture],
}
const permitted = { ...linked, links: [fixture] }
const denied = { result: 'refused', reason: 'focus unavailable' }
const begin = () => view.begin('tools', 'saved')
const first = begin()
expect(
  JSON.stringify(first.request) === '{"action":"focus","focus":"tools","basis":"saved"}',
  'wire',
)
const copy = structuredClone(linked)
expect(first.receive(copy), 'accept station object')
copy.links.length = 0
visible(undefined, 'no publication before paint')
expect(!first.receive(denied) && first.publish() && !first.publish(), 'exactly once')
const read = view.read()
if (read?.result === 'ok') read.links.length = 0
visible(linked, 'no mutable aliases')
view.policyChanged()
visible(undefined, 'clear visible result immediately')

// A replacement request alone must invalidate an older callback, even
// with the same policy and an identical focus, basis and occurrence.
for (const change of [false, true]) {
  for (const rendered of [false, true]) {
    const prior = begin()
    if (rendered) expect(prior.receive(linked), 'initial stage')
    if (change) {
      view.policyChanged()
      if (rendered) expect(!prior.publish(), 'queued at revoke')
      else expect(!prior.receive(linked), 'arrived at revoke')
      visible(undefined, 'nothing during transition')
    }
    const next = begin()
    expect(next.receive(permitted), 'new generation')
    expect(!prior.publish(), 'stale callback cannot publish new reply')
    visible(undefined, 'new reply still pending')
    expect(next.publish(), 'fresh paint')
    expect(!prior.receive(linked) && !prior.publish(), 'late superseded reply')
    visible(permitted, 'stale reply changed links or count')
  }
}

const delayed = begin()
view.policyChanged()
view.policyChanged()
expect(!delayed.receive(linked), 'two policy changes never revive an epoch')
// Inject a policy change while the projection is being prepared.
const interrupted = begin()
const updating = {
  ...linked,
  get links() {
    view.policyChanged()
    return linked.links
  },
}
expect(!interrupted.receive(updating) && !interrupted.publish(), 'interrupted projection')
visible(undefined, 'revoked during projection')
const refused = view.begin('philosophy', 'saved')
expect(refused.receive(denied) && refused.publish(), 'own focus denied')
visible(denied, 'only a generic refusal')
const later = view.begin('tools', 'head')
const moved = { ...linked, basis: 'head', occurrence: 'save-3', links: [] }
expect(later.receive(moved) && later.publish(), 'new occurrence allowed at head')
visible(moved, 'no inherited links')

for (
  const bad of [
    null,
    { ...linked, basis: 'head' },
    { ...linked, focus: 'philosophy' },
    { ...linked, occurrence: 'save-3', links: [] },
    { ...linked, answer: 'unsent' },
    { ...linked, links: [] },
    { ...linked, links: [peer] },
    { ...linked, links: [fixture, peer] },
    { ...linked, links: [peer, peer] },
    { ...linked, links: [{ ...fixture, focus: 'tools' }] },
    { ...linked, links: [{ ...peer, occurrence: 'save-3' }] },
    { ...denied, links: [] },
  ]
) {
  const attempt = begin()
  expect(!attempt.receive(bad) && !attempt.publish(), 'invalid reply')
  visible(undefined, 'failed closed')
}
console.log('Focus delivery passed across request, permission and render changes')
