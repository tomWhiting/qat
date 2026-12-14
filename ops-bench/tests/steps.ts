// Node 26: node ops-bench/tests/steps.ts
import { makeWalk, remapLinks, validAnswer, validWalk } from '../ui/steps.ts'

function check(ok: boolean, message: string) {
  if (!ok) throw Error(message)
}

const cue = { text: 'Inspect the original row.' }
const aside = { start: 0, end: 5, speaker: 'A', tone: 'sarcastic' }
const turns = { text: 'Great. Really?', readings: [aside, { start: 7, end: 14, speaker: 'B' }] }
check(validWalk([turns], 1), 'two speakers on one mark')
for (
  const readings of [
    [],
    Array(1),
    [aside, aside],
    [turns.readings[1], aside],
    [{ ...aside, start: -1 }],
    [{ ...aside, end: 15 }],
    [{ ...aside, end: 3.5 }],
    [{ ...aside, end: 0 }],
    [{ ...aside, start: 6, end: 7 }],
    [{ ...aside, tone: ' ' }],
    [{ ...aside, speaker: 'a'.repeat(81) }],
    [{ ...aside, confidence: 1 }],
    [{ start: 0, end: 1 }],
    [Object.create(aside)],
    [{ ...aside, speaker: 'A\nB' }],
  ]
) check(!validWalk([{ ...turns, readings }], 1), 'invalid speaker or tone accepted')
check(!validWalk([{ text: 'a😀', readings: [{ ...aside, end: 2 }] }], 1), 'split surrogate')
const shared = makeWalk([turns], [{ key: 'A', version: 'a'.repeat(64) }], 'thread')
aside.tone = 'deadpan'
check(
  shared.current.readings?.[0]?.tone === 'sarcastic' && Object.isFrozen(shared.current.readings[0]),
  'published tone followed draft',
)
check(
  remapLinks('[A](#1) [B](#2) [A](#1) [[idea]] [C](#3)', [2, 0, 1]) ===
    '[A](#3) [B](#1) [A](#3) [[idea]] [C](#2)',
  'citations followed the old position',
)
check(
  remapLinks('[A](#1) [B](#2) [C](#3) [D](#4) [E](#01)', [0, 0, -1]) ===
    '[A](#1) [B](#1) C [D](#4) [E](#01)',
  'merge or removal changed the wrong reference',
)
const question = { text: 'The result reverses.', question: 'Would you still ship it?' }
const grouped = { ...question, group: '🟢'.repeat(40) }
check(validWalk([grouped, { ...cue, group: grouped.group }], 2), 'grouped cues rejected')
check(validAnswer(0, [grouped, cue]), 'group changed question address')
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
    { ...cue, group: ' ' },
    { ...cue, group: undefined },
    { ...grouped, group: null },
    { ...grouped, group: grouped.group + '!' },
    { ...grouped, timings: [] },
    { ...grouped, screenshot: 'unreviewed' },
    Object.assign(Object.create({ group: 'inherited' }), cue),
    Object.defineProperty({ ...cue }, 'group', { enumerable: true, get: () => 'dynamic' }),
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
const targets = [first, { key: 'B', version: 'b'.repeat(64) }, {
  ...first,
  version: 'c'.repeat(64),
}]
const groupedWalk = makeWalk([grouped, cue, question], targets, 'grouped')
const originalGroup = grouped.group
grouped.group = 'Changed'
check(groupedWalk.current.group === originalGroup, 'group did not survive immutable playback')
groupedWalk.seek(1)
check(!('group' in groupedWalk.current), 'unlabelled step inherited its neighbour’s group')
const play = makeWalk(notes, targets, 'review')
first.version = 'changed'
question.question = 'Edited later'
check(
  play.current.target.revision === 'a'.repeat(64) && play.current.target.part === '0',
  'mutated pin',
)
check(play.complete(play.play()) && !play.pending, 'skipped question')
check(
  play.current.question === 'Would you still ship it?' && play.current.target.item === 'B',
  'lost question',
)
check(play.current.target.part === '1' && play.current.at.id === 'review/1', 'whole page')
play.seek(2)
check(
  play.current.target.revision === 'c'.repeat(64) && play.current.target.part === '2',
  'newer mark',
)

let refused = false
try {
  makeWalk(notes, targets.slice(1), 'review')
} catch (error) {
  refused = error instanceof RangeError
}
check(refused, 'incomplete targets')
