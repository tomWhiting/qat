// Node 26: node ops-bench/tests/steps.ts
import { makeWalk, validAnswer, validWalk } from '../ui/steps.ts'

function check(ok: boolean, message: string) {
  if (!ok) throw Error(message)
}

const cue = { text: 'Inspect the original row.' }
const question = { text: 'The result reverses.', question: 'Would you still ship it?' }
const limit = { text: '🟣'.repeat(2048), question: '🔷'.repeat(512) }
check(validWalk(Array(32).fill(limit), 32), 'exact limits')
check(!validWalk(Array(33).fill(cue), 33), 'too many cues')
check(!validWalk([cue], 2) && !validWalk([], 0), 'one cue per target required')
check(!validWalk(Array(1), 1), 'missing element')
check(!validWalk(Object.assign([cue], { answer: 0 }), 1), 'extra fields on list')
for (
  const bad of [
    null,
    [],
    true,
    1,
    'text',
    {},
    { text: ' \n' },
    { text: 1 },
    { text: limit.text + 'a' },
    { ...cue, question: limit.question + 'a' },
    { ...cue, question: null },
    { ...cue, question: undefined },
    { ...cue, question: ' ' },
    { ...cue, mark: 2 },
    { ...question, ignored: 0 },
    Object.create(cue),
    Object.assign(Object.create(question), cue),
    Object.defineProperty({ ...cue }, 'hidden', { value: 1 }),
    Object.defineProperty({}, 'text', { enumerable: true, get: () => 'runtime value' }),
  ]
) check(!validWalk([bad], 1), 'unexpected cue accepted')

const notes = [cue, question, cue]
check(validAnswer(0, [question]) && validAnswer(1, notes), 'valid question')
for (const bad of [-1, 0, 2, 3, 1.5, NaN, Infinity, '1', true, null, undefined, 2 ** 53]) {
  check(!validAnswer(bad, notes), 'invalid question ordinal')
}
check(!validAnswer(1, [null, question]) && !validAnswer(0, null), 'invalid parent walk')

const first = { key: 'A', version: 'a'.repeat(64), id: 'm'.repeat(1024) }
const targets = [first, { key: 'B', version: 'b'.repeat(64) }, { ...first, version: 'c'.repeat(64) }]
const play = makeWalk(notes, targets, 'review')
first.version = 'changed'
question.question = 'Edited later'
check(play.current.target.revision === 'a'.repeat(64) && play.current.target.part === '0', 'mutated pin')
check(play.complete(play.play()) && !play.pending, 'skipped question')
check(
  play.current.question === 'Would you still ship it?' && play.current.target.item === 'B',
  'lost question',
)
check(play.current.target.part === '1' && play.current.at.id === 'review/1', 'whole page')
play.seek(2)
check(play.current.target.revision === 'c'.repeat(64) && play.current.target.part === '2', 'newer mark')

let refused = false
try {
  makeWalk(notes, targets.slice(1), 'review')
} catch (error) {
  refused = error instanceof RangeError
}
check(refused, 'incomplete targets')
