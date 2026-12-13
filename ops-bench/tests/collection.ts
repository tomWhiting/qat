// Node 26: node ops-bench/tests/collection.ts
import { combine, type Note, type Target } from '../ui/collection.ts'

function check(ok: boolean, reason: string) {
  if (!ok) throw Error(reason)
}
function reject(...notes: Note[]) {
  try {
    combine(notes)
  } catch (error) {
    if (error instanceof RangeError) return
    throw error
  }
  throw Error('Expected refusal')
}

const mark = { key: 'A', version: 'a'.repeat(64), id: 'flat', label: 'Flat', state: { row: 1 } }
const newer = { ...mark, version: 'b'.repeat(64) }
const page = { key: 'C', version: mark.version, label: 'Whole design' }
const a = { text: 'Keep [this](#1) and [this](#2)', targets: [mark, page] }
const b = { text: '[[contrast]] [then](#2) and [now](#1) and [again](#2)', targets: [newer, mark] }
const result = combine([a, b])
check(result.text === a.text + '\n\n[[contrast]] [then](#4) and [now](#3) and [again](#4)', 'links')
check(
  JSON.stringify(result.targets) === JSON.stringify([mark, page, newer, mark]),
  'order or repeat lost',
)
result.targets.splice(0, 3)
if (result.targets[0]?.state) result.targets[0].state['row'] = 2
check(
  mark.state.row === 1 && a.targets.length === 2 && b.text.includes('[then](#2)'),
  'changed original',
)

// A local link must resolve before any other note supplies its extra targets.
reject({ ...a, text: '[missing](#3)' }, b)
reject(a, { ...b, text: '[missing](#3)' })
reject({ ...a, text: '[zero](#0)' })
reject({ ...a, text: '[ambiguous](#01)' })
reject()
reject({ ...b, targets: [] })
reject({ ...b, text: '  ' })
for (
  const change of [
    { version: 'latest' },
    { key: 'Z' },
    { label: '' },
    { id: ' ' },
    { state: { draft: 'private' } },
  ]
) reject({ text: 'Observation', targets: [{ ...mark, ...change }] })

const many: Note = { text: 'x', targets: Array<Target>(31).fill(mark) }
const one = { text: '[this](#1)', targets: [page] }
check(combine([many, one]).text.endsWith('[this](#32)'), 'last target')
reject(many, a)
// Allow for the separator and expansion of #1 → #32.
const exact = { ...many, text: 'x'.repeat(12000 - 2 - one.text.length - 1) }
check(combine([exact, one]).text.length === 12000, 'exact budget')
reject({ ...exact, text: exact.text + 'x' }, one)
