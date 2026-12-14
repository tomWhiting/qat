import {
  destination,
  findPassage,
  fragments,
  inlineHit,
  openRecording,
  readPosition,
  readTrace,
  sourceLines,
  sourceOffset,
  stepAction,
  tableCells,
} from '../ui/trace.ts'

function check(ok: unknown, message: string): asserts ok {
  if (!ok) throw Error(message)
}

// A second read can return exactly the same evidence. It still has its own
// place in the walk, and a refusal in between owns no lines from either.
const revision = 'a'.repeat(40)
const request = { action: 'read', case: 'membership', role: 'decision', revision }
const match = {
  path: 'docs/decisions.md',
  role: 'decision',
  first: 631,
  last: 633,
  byte: 200,
  text: '🪶\r\nΩ R52 R52\n</pre><a href="/">R52</a>',
}
const reply = { result: 'ok', case: 'membership', revision, matches: [match], more: false }
const step = { id: 'step-2', request, reply }
const earlier = 'b'.repeat(40)
const trace = {
  version: 1,
  subject: 'ops.bench.evidence',
  steps: [
    { ...step, id: 'step-1', reply: { ...reply, matches: [] } },
    step,
    {
      id: 'step-3',
      request: { ...request, revision: earlier },
      reply: { result: 'refused', reason: 'revision unavailable' },
    },
    { ...step, id: 'step-4', reply: { ...reply, more: true } },
    { ...step, id: 'step-5' },
  ],
}
const saved = JSON.stringify(trace)
const inert = saved.replaceAll('<', '\\u003c')
check(JSON.stringify(openRecording(inert)) === saved, 'Changed the embedded text')
check(!openRecording(undefined) && !openRecording('{'), 'Accepted missing or broken data')
check(!openRecording(saved.padEnd(4 * 1024 * 1024)), 'Counted UTF-16 instead of UTF-8 at the limit')
const parsed = readTrace(JSON.parse(saved))
check(parsed && JSON.stringify(parsed) === saved, 'Dropped or changed a read')
check(parsed.steps[2]?.reply.result === 'refused', 'Lost refusal')
const position = {
  index: 1,
  step: 'step-2',
  revision,
  view: 'reading',
  scroll: 34,
  raw: false,
  find: false,
}
check(
  JSON.stringify(
    readPosition(parsed, { ...position, query: 'secret', grant: true, draft: 'private' }),
  ) === JSON.stringify(position),
  'Exposed private state or lost coordinates',
)
for (
  const stale of [
    undefined,
    {},
    { ...position, index: 4 },
    { ...position, revision: earlier },
    { ...position, step: 'step-5' },
    { ...position, view: 'hidden' },
    { ...position, scroll: -1 },
    { ...position, index: 2, step: 'step-3', revision: earlier },
  ]
) {
  check(!readPosition(parsed, stale), 'Accepted stale review view')
}
check(readTrace({ ...trace, steps: [] })?.steps.length === 0, 'Lost empty trace')
const truncated = { ...request, revision: revision.slice(0, 7) }
const rejectedPin = {
  ...step,
  request: truncated,
  reply: { result: 'refused', reason: 'invalid request' },
}
check(readTrace({ ...trace, steps: [rejectedPin] }), 'Dropped the reason a short pin failed')
const full = { ...match, text: 'Ω'.repeat(8192), last: 631 }
const capped = { ...step, reply: { ...reply, matches: [full, full], more: true } }
check(readTrace({ ...trace, steps: [capped] }), 'Lost a capped multi-passage response')
for (
  const broken of [
    null,
    { ...trace, version: 0 },
    { ...trace, subject: 'other' },
    { ...trace, steps: [step, step] },
    { ...trace, steps: Array.from({ length: 65 }, (_, i) => ({ ...step, id: String(i) })) },
    ...[
      { request: { ...request, action: 'write' } },
      { request: truncated },
      { request: { ...request, revision: earlier } },
      { request: { ...request, role: 'table' } },
      { reply: { ...reply, case: 'comments' } },
      { reply: { ...reply, revision: revision.slice(0, 7) } },
      { reply: { ...reply, matches: [], more: true } },
      { reply: { ...reply, matches: [full, full, full] } },
      { reply: { ...reply, matches: Array(65).fill(match) } },
      { reply: { ...reply, result: 'refused', reason: 'changed' } },
      ...[
        { first: 0 },
        { last: 634 },
        { byte: -1 },
        { byte: 65530 },
        { text: 'x'.repeat(16385), last: 631 },
        { text: '\uD800', last: 631 },
      ].map((change) => ({ reply: { ...reply, matches: [{ ...match, ...change }] } })),
    ].map((change) => ({ ...trace, steps: [step, { ...step, ...change, id: 'bad' }] })),
  ]
) check(!readTrace(broken), 'Accepted a malformed trace')

const lines = sourceLines(match)
check(
  sourceOffset(lines[0]!, 204) === 2 && sourceOffset(lines[1]!, 209) === 2,
  'Lost UTF-8 position',
)
for (const bad of [199, 201, 202, 203, 207, 202.5, NaN]) {
  check(sourceOffset(lines[0]!, bad) === undefined, 'Accepted stale or partial byte position')
}
check(lines.map((l) => l.text).join('') === match.text, 'Changed the exact source')
check(lines.map((l) => l.byte).join() === '200,206,217', 'Byte offset counted characters')
check(lines.map((l) => l.line).join() === '631,632,633', 'Source line drift')
check(sourceLines({ ...match, text: 'a\n\nb\n' }).length === 3, 'Phantom final line')
const found = findPassage(lines, 'R52')
check(found.length === 3 && found[0]?.line === 632 && found[0].byte === 209, 'Wrong first R52')
check(found[1]?.byte === 213 && found[1].start === 6, 'Repeated hit or UTF-16 offset')
check(found[2]?.line === 633 && found[2].byte === 235, 'Literal tag text')
check(findPassage(lines, '.*').length === 0 && !findPassage(lines, '').length, 'Nonliteral find')
check(findPassage(lines, ' ')[0]?.byte === 208, 'Ignored source whitespace')
check(!findPassage(lines, 'a'.repeat(121)).length, 'Excess query')

const prose = '🙂 [R52](café.md#id) **yes** _fine_ `a+b`'
const source = [{ line: 42, byte: 100, text: prose }]
const runs = fragments(prose)
const display = runs.map((run) => prose.slice(run.start, run.end)).join('')
check(display === '🙂 R52 yes fine a+b', 'Lost Markdown wording')
const link = findPassage(source, 'R52')[0]!
const hidden = findPassage(source, 'café')[0]!
check(link.byte === 106 && inlineHit(runs, link.start, 3)?.target === 'café.md#id', 'Link bytes')
check(hidden.byte === 111 && !inlineHit(runs, hidden.start, 4), 'Projected a hidden URL')
const bold = findPassage(source, 'yes')[0]!
check(bold.byte === 126 && inlineHit(runs, bold.start, 3)?.tag === 'strong', 'Offset after URL')
check(!inlineHit(runs, link.start, 4), 'Marked across a formatting boundary')
const attack = '[hello](javascript:run()) <img src=x>'
const tokens = fragments(attack)
check(tokens.length === 2 && tokens.every((t) => t.tag === 'span'), 'Produced active content')
const cells = tableCells('| Ω | **first** |')
check(cells[1]?.start === 6 && cells[1].text === '**first**', 'Table cell mapping')
check(!tableCells('ordinary prose').length, 'Spurious table')

const state = { index: 1, total: 5, visit: 2, allowed: true }
const back = stepAction('back', state.visit), forward = stepAction('forward', state.visit)
check(destination(state, back) === 0 && destination(state, forward) === 2, 'Clock direction')
check(destination({ ...state, index: 0 }, back) === undefined, 'Wrapped at the start')
check(destination({ ...state, index: 4 }, forward) === undefined, 'Wrapped at the end')
check(destination({ ...state, allowed: false }, back) === undefined, 'Bypassed host state')
check(destination({ ...state, visit: 4 }, back) === undefined, 'Reused old visit to this step')
for (
  const event of [
    null,
    {},
    { ...back, direction: 'forward' },
    { ...back, direction: 'sideways' },
    { ...back, icon: 'timeForward' },
    { ...back, id: 'dispatch' },
    { ...back, allowed: true },
  ]
) check(destination(state, event) === undefined, 'Accepted an invalid clock action')
console.log(
  'Recorded reads preserve source coordinates, repeated steps, refusals and local actions',
)
