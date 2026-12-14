import { Transcript, wordsAt } from '../ui/capture.ts'
function equal(actual: unknown, expected: unknown) {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) {
    throw Error(JSON.stringify({ actual, expected }))
  }
}
// Delivery follows both clicks. The first word belongs on the first click.
// A decoder buffer starts 3 seconds into the take, not at the start of the take.
const final = {
  audio_ms: 2000,
  infer_ms: 1700,
  text: 'blue square',
  spans: [
    { text: 'blue', start_ms: 200, end_ms: 350, confidence: 0.87 },
    { text: 'square', start_ms: 1000, end_ms: 1200, confidence: 0.93 },
  ],
}
const words = wordsAt(final, 6700)
equal(words.map((w) => w.at), [3200, 4000])
equal(words.map((w) => w.span?.start_ms), [200, 1000])
// Unavailable or inconsistent timings keep the whole phrase intact.
for (const spans of [undefined, [], final.spans.slice(1), [{ ...final.spans[0], start_ms: -1 }]]) {
  const phrase = wordsAt({ ...final, spans }, 6700)
  equal(phrase.length, 1)
  equal(phrase[0]?.span, undefined)
  equal(phrase[0]?.text, final.text)
}

const page = { key: 'E', version: 'test', label: 'Whole design' }
const a = { ...page, id: 'a', label: 'Opening' }, b = { ...page, id: 'b', label: 'Promise' }
const live = new Transcript(page, 3)
live.mark(a, 3100)
live.interim('blue')
live.mark(b, 4000)
equal(live.rows(), [
  { target: a, text: '', partial: 'blue' },
  { target: b, text: '', partial: '' },
])
live.settle(final, 6700)
equal(live.rows().map((r) => r.text), ['blue', 'square'])
live.edit(0, '2027')
live.interim('blue square') // Delayed duplicate from the previous hearing.
equal(live.rows().map((r) => r.partial), ['', ''])
live.interim('blue')
equal(live.rows()[1]?.partial, '')
live.interim('next')
live.edit(1, 'box')
equal(live.rows()[1], { target: b, text: 'box', partial: 'next' })
// One word arrives late for the edited first mark, one at the current mark.
live.settle({
  ...final,
  text: 'again here',
  spans: final.spans.map((s, i) => ({
    ...s,
    text: i ? 'here' : 'again',
  })),
}, 6800)
live.interim('unconfirmed')
equal(live.result(), { targets: [a, b], cues: [{ text: '2027 again' }, { text: 'box here' }] })

// A partial before any mark can settle after a click. Never move the
// resulting whole-page caption onto that first element.
const intro = new Transcript(page, 2)
intro.interim('in general')
equal(intro.rows(), [{ target: page, text: '', partial: 'in general' }])
intro.mark(a, 3000)
intro.settle({ text: 'In general' }, 4300)
intro.edit(0, 'In principle')
intro.settle({ text: 'First point' }, 4600)
equal(intro.result(), {
  targets: [page, a],
  cues: [{ text: 'In principle' }, { text: 'First point' }],
})

// A timed word ending before the first click is general even if delivered later.
const late = new Transcript(page, 2)
late.mark(a, 3500)
late.edit(0, 'edited')
late.settle(final, 6700)
equal(late.result(), { targets: [page, a], cues: [{ text: 'blue' }, { text: 'edited square' }] })
equal(late.rows()[1]?.target === a, true)

// Untouched marks can fall back to their label. A deliberate deletion stays empty.
const manual = new Transcript(page, 2)
manual.mark(a, 3000)
manual.mark(b, 3000)
manual.settle(final, 6700)
equal(manual.rows().map((r) => r.text), ['', 'blue square'])
manual.edit(1, '')
equal(manual.mark(a, 5000), false)
equal(manual.result(), { targets: [a, b], cues: [{ text: 'Opening' }, { text: '' }] })
const aborted = new Transcript(page, 1)
aborted.interim('unconfirmed')
equal(aborted.result(), { targets: [], cues: [] })
aborted.disconnect()
equal(aborted.rows(), [])

// An interim can be replayed after a final. A new stream can also say
// exactly the same thing again. Only settled occurrences enter the result.
const repeat = new Transcript(page, 1)
equal(repeat.interim('again'), true)
equal(repeat.interim('again'), false)
repeat.settle({ text: 'again' }, 100)
equal(repeat.interim('again'), false)
repeat.disconnect()
equal(repeat.interim('again'), true)
repeat.settle({ text: 'again' }, 200)
equal(repeat.result().cues[0]?.text, 'again again')

// The microphone was stopped before the hand moved. Even decoder times
// nudged forward by transport delay cannot put speech on the manual mark.
const stopped = new Transcript(page, 2)
stopped.mark(a, 3090)
stopped.edit(0, 'typed')
stopped.settle(final, 6700, 3050)
equal(stopped.rows().map((r) => r.text), ['blue square', 'typed'])
stopped.settle({ text: 'resumed' }, 8000)
equal(stopped.rows()[1]?.text, 'typed resumed')

const bounded = new Transcript(page, 1)
bounded.mark(a, 3000)
const full = 'a'.repeat(4096)
// The transport limit belongs to one cue. A full cue must not cause a
// later final to disappear from either the next caption or private evidence.
const across = new Transcript(page, 2)
across.mark(a, 100)
across.settle({ text: full }, 200)
across.mark(b, 300)
equal(across.settle({ text: 'after' }, 400), undefined)
equal(across.rows().map((r) => r.text.length), [4096, 5])
equal(across.points[1]?.words.map((w) => w.text), ['after'])

// The next phrase can continue the same subject. Even late timed splits
// must leave the following, different subject in its original order.
const long = new Transcript(page, 3)
long.mark(a, 3100)
long.edit(0, full)
long.mark(b, 4000)
equal(long.settle(final, 6700), undefined)
equal(long.result().targets, [a, a, b])
equal(long.points[1]?.target === a, false)
equal(long.rows().map((r) => r.text.length), [4096, 4, 6])
equal(long.points.map((p) => p.words.map((w) => w.text)), [[], ['blue'], ['square']])

// One long final may straddle a UTF-16 pair. The two editable parts must
// preserve the phrase and the private original remains a single occurrence.
const over = new Transcript(page, 2)
const spill = full.slice(1) + '🍒finish'
equal(over.interim(spill), true)
equal(over.waiting, true)
equal(over.settle({ text: spill }, 600), undefined)
equal(over.waiting, false)
equal(over.result().cues.map((c) => c.text.length), [4095, 8])
equal(over.result().cues.map((c) => c.text).join(''), spill)
equal(over.points.flatMap((p) => p.words.map((w) => w.text)), [spill])
over.settle({ text: 'next' }, 800)
equal(over.result().cues[1]?.text, '🍒finish next')

bounded.interim(full)
equal(bounded.rows()[0]?.partial, full)
equal(bounded.settle({ text: full }, 4000), undefined)
equal(!!bounded.settle({ text: 'overflow' }, 5000), true)
equal(bounded.edit(0, full + '!'), false)
equal(bounded.result().cues[0]?.text, full)
equal(bounded.points[0]?.words[1]?.text, 'overflow')
const crowded = new Transcript(page, 1)
crowded.mark(a, 5000)
equal(!!crowded.settle(final, 6700), true)
equal(crowded.rows()[0]?.text, '')
equal(crowded.points[0]?.unplaced?.map((w) => w.text), ['blue', 'square'])
equal(crowded.result().cues, [{ text: 'Opening' }])

// Selection replacement gets one settled group and the exact current
// caption. The other mark falls back to append, even in the same final.
const focused = new Transcript(page, 2)
focused.mark(a, 3100)
focused.mark(b, 4000)
focused.edit(0, 'paint red here')
focused.edit(1, 'a')
const calls: unknown[] = []
focused.interim('blue')
focused.settle(final, 6700, undefined, (target, original, words) => {
  calls.push([target, original, words])
  return target === a ? original.replace('red', words) : undefined
})
equal(calls, [[a, 'paint red here', 'blue'], [b, 'a', 'square']])
equal(focused.result(), {
  targets: [a, b],
  cues: [{ text: 'paint blue here' }, { text: 'a square' }],
})
const grouped = new Transcript(page, 1)
grouped.mark(a, 3100)
grouped.edit(0, full)
const insertions: string[] = []
equal(
  grouped.settle(final, 6700, undefined, (_, original, words) => {
    insertions.push(words)
    return original.slice(words.length) + words
  }),
  undefined,
)
equal(insertions, ['blue square'])
const edited = grouped.rows()[0]!.text
equal(edited.length, 4096)
equal(edited.endsWith('blue square'), true)
equal(!!grouped.settle({ text: 'late' }, 7300, undefined, () => full + '!'), true)
equal(grouped.result(), { targets: [a], cues: [{ text: edited }] })
equal(grouped.points[0]?.words.map((w) => w.text), ['blue', 'square', 'late'])
const general = new Transcript(page, 1)
general.settle({ text: 'private' }, 500, undefined, () => '')
equal(general.result(), { targets: [page], cues: [{ text: '' }] })
equal(general.rows(), [{ target: page, text: '', partial: '' }])

// Advancing doesn't finish a pending phrase, alias the first callout or
// switch away from the pinned revision and viewport.
const step = new Transcript(page, 3)
const pinned = { ...a, state: { scroll: 7 } }
step.mark(pinned, 3100)
step.interim('blue')
equal(step.next(4000), true)
equal(step.rows().map((r) => r.partial), ['blue', ''])
equal(step.rows()[1]?.target === pinned, false)
step.edit(0, 'first')
step.settle(final, 6700)
step.next(7000)
equal(step.next(7100), false)
equal(step.result(), {
  targets: [pinned, pinned],
  cues: [{ text: 'first blue' }, { text: 'square' }],
})
step.edit(2, 'typed')
equal(step.result().cues[2]?.text, 'typed')
const free = new Transcript(page, 3)
free.next(100)
equal(free.rows(), [{ target: page, text: '', partial: '' }])
equal(free.rows()[0]?.target === page, false)
equal(free.result().cues, [])
free.interim('almost')
free.next(200)
free.settle({ text: 'almost there' }, 300)
free.settle({ text: 'more' }, 400)
equal(free.result(), { targets: [page, page], cues: [{ text: 'almost there' }, { text: 'more' }] })
console.log('Walkthrough word assignment, live edits, general speech and manual capture passed')
