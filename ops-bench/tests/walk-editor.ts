import { editCaption } from '../ui/readings.ts'
import { type Target } from '../ui/collection.ts'
import { type Cue, remapLinks, validWalk } from '../ui/steps.ts'
import { reviseSteps } from '../ui/walk-editor.ts'

function check(ok: boolean, message: string) {
  if (!ok) throw Error(message)
}

const flat = { key: 'A', version: 'a'.repeat(64), label: 'Flat', id: 'point', state: { x: 1 } }
const nested = { ...flat, state: { x: 2 }, label: 'Nested' }
const targets: Target[] = [flat, nested, { ...flat, version: 'b'.repeat(64) }]
const cues: Cue[] = [
  { text: 'Faster', question: 'Why?' },
  { text: 'Slower', question: 'By how much?' },
  { text: 'Other save' },
]
function apply(i: number, op: Parameters<typeof reviseSteps>[3]) {
  const result = reviseSteps(targets, cues, i, op)
  if (typeof result === 'string') throw Error(result)
  return result
}
const moved = apply(1, 'up')
check(targets[0] === nested && cues[0]?.question === 'By how much?', 'Detached mark or question')
check(remapLinks('[Flat](#1) [Nested](#2)', moved) === '[Flat](#2) [Nested](#1)', 'Citations')
apply(0, 'down')
apply(1, 'group')
check(!!cues[1]?.group && cues[1]?.group === cues[0]?.group, 'Group above')
apply(1, 'ungroup')
check(!Object.hasOwn(cues[1]!, 'group') && cues[0]?.group !== undefined, 'Ungroup changed sibling')
apply(1, 'merge')
check(cues[0]?.text === 'Faster\nSlower' && cues[1]?.text === 'Nested', 'Lost or repeated caption')
check(cues[1]?.group === cues[0]?.group && validWalk(cues, 3), 'Invalid grouped walk')
check(cues[0]?.question === 'Why?' && cues[1]?.question === 'By how much?', 'Lost question')
check(targets[0] === flat && targets[1] === nested, 'Merged different states')
apply(2, 'merge')
check(targets.length === 3, 'Collapsed distinct revisions')
targets.splice(1, 0, structuredClone(flat))
cues.splice(1, 0, { text: 'Also here' })
const collapsed = apply(1, 'merge')
check(collapsed.join() === '0,0,1,2' && validWalk(cues, 3), 'Incorrect duplicate collapse')
check(remapLinks('[Also](#2) [End](#4)', collapsed) === '[Also](#1) [End](#3)', 'Merged citations')
targets[1] = structuredClone(flat)
apply(1, 'merge')
check(targets.length === 3 && cues[1]?.question === 'By how much?', 'Dropped a second question')
cues[0]!.text = 'x'.repeat(4096)
cues[1]!.text = 'more'
const before = JSON.stringify([targets, cues])
for (const i of [1, 0, -1, 1.5, 3, NaN]) {
  check(typeof reviseSteps(targets, cues, i, 'merge') === 'string', 'Invalid merge accepted')
  check(JSON.stringify([targets, cues]) === before, 'Rejected merge wrote to the draft')
}
check(typeof reviseSteps([], cues, 1, 'up') === 'string', 'Accepted broken pairing')
console.log('Walk editor keeps marks, questions, citation order and limits')

const turns: Cue[] = [
  { text: 'Yes', readings: [{ speaker: 'A', start: 0, end: 3 }] },
  { text: 'Of course', readings: [{ speaker: 'B', tone: 'sarcastic', start: 0, end: 9 }] },
]
const two = [flat, nested]
reviseSteps(two, turns, 1, 'merge')
const both = turns[0]!
check(
  validWalk(turns, 2) && both.readings?.[1]?.start === 4 && !turns[1]?.readings,
  'Lost speaker in merge',
)
check(
  editCaption(both, 'Now Yes\nOf course') === 0 && both.readings?.[1]?.start === 8,
  'Prefix moved a label',
)
check(
  editCaption(both, 'Now Yes\nNo chance') === 1 && both.readings?.[0]?.speaker === 'A',
  'Rewording kept stale sarcasm',
)
const repeated: Cue = { text: 'fine fine', readings: [{ start: 0, end: 4, speaker: 'A' }] }
check(
  editCaption(repeated, 'fine') === 1 && !repeated.readings,
  'Guessed which repeated word survived',
)
