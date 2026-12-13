// Node 26: node ops-bench/tests/practice.ts
// Synthetic, single-origin log in receipt order. One task per message, two
// parent areas. This tests the evaluation protocol, not a learned model.
export {}

type Task = 'keys' | 'speech' | 'read-aloud' | 'dictate'
type Subject = 'direct' | 'accepted' | 'changed' | 'silent' | 'unseen' | 'dismissed' | 'ambiguous'
type Message = {
  id: Subject
  neighbours: readonly string[]
  explicit?: Task
}
type Event =
  | ['task', Task, string[]]
  | ['link', string, Task]
  | ['shown', Subject, Task]
  | ['confirm' | 'dismiss', Subject]
  | ['correct', Subject, Task]
  | ['reflect', Subject, 'close' | 'week' | 'months', string]

const log: Event[] = [
  ['task', 'keys', ['reader']],
  ['task', 'speech', ['audio']],
  ['link', 'shortcut', 'keys'],
  ['link', 'playback', 'speech'],
  // New at prediction time. No earlier message carries this task's ID.
  ['task', 'read-aloud', ['audio', 'reader']],
]
const basis = log.length
const both = ['shortcut', 'playback']
const held: Message[] = [
  { id: 'direct', neighbours: both, explicit: 'speech' },
  { id: 'accepted', neighbours: both },
  { id: 'changed', neighbours: both },
  { id: 'silent', neighbours: both },
  { id: 'unseen', neighbours: both },
  { id: 'dismissed', neighbours: both },
  { id: 'ambiguous', neighbours: ['shortcut'] },
]

// Require a unique task under every neighbouring area. Preserve an explicit
// link even if all neighbours suggest otherwise. An unresolved reference
// cannot stand in for a smaller neighbourhood.
function predict(prefix: readonly Event[], neighbours: readonly string[], explicit?: Task) {
  if (explicit) return explicit
  const tasks = new Map<Task, string[]>()
  const links = new Map<string, Task>()
  for (const e of prefix) {
    if (e[0] === 'task') tasks.set(e[1], e[2])
    if (e[0] === 'link') links.set(e[1], e[2])
  }
  const required = new Set<string>()
  for (const id of neighbours) {
    const task = links.get(id)
    const areas = task && tasks.get(task)
    if (!areas) return undefined
    for (const area of areas) required.add(area)
  }
  const matches = [...tasks].filter(([, areas]) => [...required].every((area) => areas.includes(area)))
  return required.size && matches.length === 1 ? matches[0]?.[0] : undefined
}

// Only the evaluator receives subsequent events. A displayed guess is
// recoverable independently of what today's model would suggest.
function review(through: number, revoked = new Set<Subject>()) {
  const prefix = log.slice(0, basis)
  const rows = held.filter((m) => !revoked.has(m.id)).map((m) => {
    const guess = predict(prefix, m.neighbours, m.explicit)
    let shown: Task | undefined
    let dismissed = false
    let label = m.explicit
    const reflections: string[] = []
    for (const e of log.slice(basis, through)) {
      if (e[1] !== m.id) continue
      if (e[0] === 'shown') shown = e[2]
      if (e[0] === 'dismiss') dismissed = true
      if (e[0] === 'confirm') label = shown
      if (e[0] === 'correct') label = e[2]
      if (e[0] === 'reflect') reflections.push(e[2] + ' ' + e[3])
    }
    return { ...m, guess, shown, dismissed, label, reflections }
  })
  function count(method: 'explicit' | 'guess') {
    let hits = 0, wrong = 0, missed = 0
    for (const row of rows) {
      if (row.label === undefined) continue
      if (row[method] === undefined) missed++
      else if (row[method] === row.label) hits++
      else wrong++
    }
    return { hits, wrong, missed }
  }
  return { rows, direct: count('explicit'), nearby: count('guess') }
}
function check(ok: boolean, reason: string) {
  if (!ok) throw Error(reason)
}
const initial = review(basis)
for (const row of initial.rows) {
  if (!row.explicit && row.guess && row.id !== 'unseen') log.push(['shown', row.id, row.guess])
}
log.push(['confirm', 'accepted'], ['dismiss', 'dismissed'], ['reflect', 'changed', 'close', 'worked'])
const close = log.length
log.push(['correct', 'changed', 'keys'], ['reflect', 'changed', 'week', 'shortcut conflicts'])
const week = log.length
log.push(['task', 'dictate', ['audio', 'reader']], ['reflect', 'changed', 'months', 'remapped'])

const early = review(close)
const later = review(log.length)
const target = later.rows.find((row) => row.id === 'changed')
check(target?.guess === 'read-aloud' && target.label === 'keys', 'correction changed the prediction')
check(predict(log, both) === undefined, 'future task should make the match ambiguous')
check(later.rows.find((r) => r.id === 'silent')?.shown === 'read-aloud', 'silent after display')
const unseen = later.rows.find((r) => r.id === 'unseen')
check(unseen?.guess === 'read-aloud' && !unseen.shown, 'unseen guess')
check(later.rows.find((r) => r.id === 'dismissed')?.dismissed === true, 'dismissal lost')
check(early.nearby.hits === 2 && early.nearby.wrong === 0, 'early view saw a later correction')
check(later.direct.hits === 1 && later.direct.missed === 2, 'explicit baseline')
check(later.nearby.hits === 2 && later.nearby.wrong === 1, 'extra coverage also costs a correction')
check(
  later.rows.filter((r) => r.label).map((r) => r.id).join() === 'direct,accepted,changed',
  'invented label',
)
check(later.rows.find((r) => r.id === 'ambiguous')?.guess === undefined, 'ambiguous input')
const views = [early, review(week), later].map((view) => view.rows.flatMap((r) => r.reflections).join())
check(
  views[0] === 'close worked' && views[1] === 'close worked,week shortcut conflicts',
  'future reflection',
)
check(views[2] === 'close worked,week shortcut conflicts,months remapped', 'lost earlier judgement')
for (const cut of [close, log.length]) {
  const visible = review(cut, new Set(['changed']))
  check(visible.rows.every((r) => r.id !== 'changed'), 'revoked subject')
  check(visible.nearby.wrong === 0 && visible.direct.missed === 1, 'revoked outcome counted')
}
