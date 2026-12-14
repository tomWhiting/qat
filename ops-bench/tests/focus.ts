import { focusTrial, type Link, type Pin, type Route, type Saved } from '../ui/focus.ts'

function equal(actual: unknown, expected: unknown, reason: string) {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) throw Error(reason)
}

// Local IDs collide across origins. Saves 1 and 3 revisit identical bytes.
function pin(origin: string, occurrence = 'save-1'): Pin {
  return {
    focus: [origin, 'focus', '1'],
    walk: [origin, 'walk', '1'],
    step: 2,
    subject: ['source', 'sentence', 'abc'],
    occurrence,
  }
}
const p = pin('philosophy'),
  t = pin('tools'),
  e = pin('evidence'),
  later = pin('philosophy', 'save-3')
const outline: Route = { via: 'outline', edge: ['org', 'placement', '1'] }
const principle: Route = { via: 'principle', edge: ['org', 'authority', '2'] }
function saved(pin: Pin, answer: string): Saved {
  return {
    pin,
    basis: { source: 'abc', reviews: [[pin.focus[0], 'review', '1']], rules: '1' },
    answer,
    selection: [1, 3],
    scroll: 82,
    paused: true,
  }
}
const draft = saved(p, 'unsent wording'), tools = saved(t, 'another draft')
const records = [draft, tools, saved(e, 'independent'), saved(later, 'later wording')]
const independent: Link = { id: 'fixture', from: t, to: e }
const cite: Link = { id: 'obstruction', from: t, to: p }
const all = () => true
const sent: Link[] = []
const trial = focusTrial(records, [], all, (link) => sent.push(link))
const first = trial.open(p, outline)
equal(trial.read(first)?.saved, draft, 'initial exact answer')
const other = trial.open(t, outline)
equal(trial.read(first), undefined, 'late callback after switch')
equal(trial.read(other)?.saved, tools, 'same local IDs')
equal(sent, [], 'switch is not send')
// Structural typing permits extra fields on a caller's selection. Never
// copy them into a citation, even when both ends are currently visible.
const selection = { ...p, answer: draft.answer }
trial.report(other, 'obstruction', selection)
trial.report(other, 'fixture', e)
equal(sent, [cite, independent], 'only explicit citations leave the focus')
equal(trial.report(other, 'obstruction', e), false, 'existing occurrence cannot be retargeted')
const back = trial.open(structuredClone(p), principle)
equal(trial.read(first), undefined, 'prior generation of the same pin')
equal(trial.read(back)?.saved, draft, 'alternate route restored exact save and editing position')
equal(trial.read(back)?.route, principle, 'new route')
equal(trial.read(back)?.links[0]?.id, 'obstruction', 'placement move preserved link')
equal(sent, [cite, independent], 'no send on return')
const reverted = trial.read(trial.open(later, outline))
equal(reverted?.saved.answer, 'later wording', 'distinct save')
equal(reverted?.links, [], 'no redirect to a later save of the same bytes')

// Keep one side open as the other disappears. A revoked neighbour leaves
// exactly the view obtained if its history and link had never existed.
for (const [keep, lose] of [[t, p], [p, t]] as const) {
  const permitted = (pin: Pin) => pin.focus[0] !== lose.focus[0]
  const warm = focusTrial(records, [cite, independent], all)
  const before = warm.open(keep, outline)
  const visible = warm.read(before)
  equal(visible?.links.length, keep === t ? 2 : 1, 'both ends visible')
  equal(visible?.evidenceCount, 1, 'shared subject counted once')
  const after = warm.recheck(permitted)
  equal(warm.read(before), undefined, 'late callback after access change')
  equal(warm.exportLinks(before), undefined, 'late export after access change')
  equal(warm.report(before, 'stale', e), false, 'stale dispatch')
  equal(warm.report(after, 'hidden', lose), false, 'revoked dispatch')
  const cold = focusTrial(records, [cite, independent], permitted)
  const reference = focusTrial(
    records.filter((x) => permitted(x.pin)),
    keep === t ? [independent] : [],
    all,
  )
  const clean = reference.read(reference.open(keep, outline))
  equal(warm.read(after), clean, 'warm hidden link or ordinal leak')
  const coldTicket = cold.open(keep, outline)
  equal(cold.read(coldTicket), clean, 'cold leak')
  const expected = keep === t ? [independent] : []
  equal(warm.exportLinks(after), expected, 'only permitted outbound occurrences')
  equal(cold.exportLinks(coldTicket), expected, 'cold export')
  equal(clean?.saved, keep === t ? tools : draft, 'retained focus draft')
  equal(clean?.links.map((link) => link.id), keep === t ? ['fixture'] : [], 'stable occurrence')
  equal(clean?.evidenceCount, keep === t ? 1 : 0, 'visible evidence only')
  equal(warm.read(warm.open(lose, outline)), undefined, 'revoked destination unavailable')
  equal(warm.read(warm.open(pin('missing'), outline)), undefined, 'missing destination unavailable')
}
console.log('Focus return, explicit citations and both access changes passed')
