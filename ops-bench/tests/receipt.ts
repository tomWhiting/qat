// Exercise the same wire envelope as the room. Object order is immaterial.
// Array position, null, omission, and even nested keys named "at" matter.
import { matchesReceipt, reserveIntent, type Slot } from '../ui/receipt.ts'

function check(ok: boolean, why: string) {
  if (!ok) throw Error(why)
}
const id = 'a'.repeat(36)
const targets = [
  { id: 'a', label: 'A', key: 'A', version: 'd'.repeat(64), state: { at: 3, values: [null, 2] } },
  { id: 'b', label: 'B', key: 'B', version: 'b'.repeat(64) },
]
const walk = [{ text: 'First', group: 'S', question: 'Why?' }, { text: 'Second', group: 'S' }]
const responds = { thread: 'X', step: 2 }
const sent = { id, author: 'W', targets, walk, text: 'Steps', parent: null, responds }
const body = JSON.stringify(sent)
const receipt = { at: 10, ...sent }
check(matchesReceipt(body, receipt), 'complete receipt')
check(
  matchesReceipt(body, { ...receipt, at: 20, responds: { step: 2, thread: 'X' } }),
  'object order',
)
const changed = [
  { id: 'b' },
  { author: 'Other' },
  { text: 'Steps ' },
  { parent: id },
  { extra: true },
  { targets: targets.toReversed() },
  { targets: [targets[0], targets[0]] },
  { targets: [{ ...targets[0], state: { at: 4, values: [null, 2] } }, targets[1]] },
  { targets: [{ ...targets[0], state: { at: 3, values: { 0: null, 1: 2 } } }, targets[1]] },
  { walk: walk.toReversed() },
  { walk: [{ ...walk[0], question: 'Where?' }, walk[1]] },
  { walk: [{ ...walk[0], group: 'T' }, walk[1]] },
  { responds: { ...responds, step: 1 } },
  { responds: { ...responds, thread: 'Y' } },
  { responds: null },
  { at: NaN },
  { at: 0.25 },
  { at: '10' },
]
for (const variation of changed) {
  check(!matchesReceipt(body, { ...receipt, ...variation }), JSON.stringify(variation))
}
const answer = { id, author: 'W', text: 'Here', parent: 'X', targets: [], answer: 0 }
check(matchesReceipt(JSON.stringify(answer), { ...answer, at: 30 }), 'step zero')
check(!matchesReceipt(JSON.stringify(answer), { ...answer, at: 30, answer: 1 }), 'answer changed')
check(!matchesReceipt(body, sent), 'missing server time')
check(!matchesReceipt('bad', receipt), 'invalid body')
check(!matchesReceipt(JSON.stringify(receipt), receipt), 'client-supplied at')
const nested = '['.repeat(12000) + '1' + ']'.repeat(12000)
const deep = '{"id":"1","targets":' + nested + '}'
check(matchesReceipt(deep, { ...JSON.parse(deep), at: 1 }), 'deep JSON')

// Node 26 and the browser both provide Web Locks. Keep the store synthetic.
// Hold network work outside reserveIntent, so the next caller can inspect
// the committed identity even when a response never arrives.
const key = 'test.review.draft'
let stored: string | null = null
let writes = 0
let persist = true
const store = {
  getItem: () => stored,
  setItem(_key: string, next: string) {
    writes++
    if (persist) stored = next
  },
}
const first: Slot = { previous: 'null' }
const second: Slot = { previous: 'null' }
function reserve(slot: Slot, signature = 'Original', text = 'Note') {
  return reserveIntent(
    key,
    slot,
    signature,
    (author) => JSON.stringify({ ...author, text }),
    (attempt) => JSON.stringify({ text, attempt }),
    store,
  )
}
async function reject(request: Promise<unknown>, why: string) {
  const error = await request.then(() => null, (e: unknown) => e)
  check(error instanceof Error, why)
}
await navigator.locks.request(key, async () => {
  await reject(reserve(first), 'contended lock')
})
check(writes === 0 && !first.attempt, 'contention wrote intent')
persist = false
await reject(reserve(first), 'missing readback')
check(!first.attempt && first.previous === 'null', 'lost write reported as stored')
persist = true
const winner = await reserve(first)
await reject(reserve(second), 'other tab overwrote attempt')
check(!second.attempt && !!second.conflict, 'loser minted an independent intent')
check(
  (await navigator.locks.query()).held?.every((lock) => lock.name !== key) === true,
  'lock held after write',
)
const loaded: Slot = { previous: first.previous, attempt: JSON.parse(first.previous).attempt }
const same = await reserve(loaded, 'Different')
check(
  winner.id === same.id && winner.body === same.body && same.author === 'Original',
  'identity drift',
)
await reject(reserve(loaded, 'Different', 'Edited'), 'reused same ID for changed bytes')
check(stored === first.previous, 'changed request escaped')
