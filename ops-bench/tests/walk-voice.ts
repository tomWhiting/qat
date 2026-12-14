// node ops-bench/tests/walk-voice.ts
// Synthetic Pulse fixture from Voicecore's tests/independent_speech.rs,
// committed_text_returns_native_pcm_and_timing_provenance. This exercises
// the callback contract without running a voice, a device or a service.
import { Playback, Recorder } from '../ui/walkthrough.ts'
import { type VoiceChunk, type VoiceOutcome, WalkVoice } from '../ui/walk-voice.ts'

function check(ok: boolean, reason: string) {
  if (!ok) throw new Error(reason)
}

// Pulse emits 160 samples per item at 16 kHz. It flags punctuation as
// estimated. Only the frame length, not the samples, crosses this boundary.
function pulse(index: number, word: string, punctuation: string) {
  return {
    index,
    sentence: index,
    text: word + punctuation,
    frame: { at: index * 320, rate: 16000, samples: 320 },
    timings: [
      { word, start_ms: 0, end_ms: 10, is_word: true, estimated: false },
      { word: punctuation, start_ms: 10, end_ms: 20, is_word: false, estimated: true },
    ],
  } satisfies VoiceChunk
}

const alpha = pulse(0, 'Alpha', '.')
const beta = pulse(1, 'Beta', '!')
const complete: VoiceOutcome = { ending: 'Complete', delivered: { chunks: 2, samples: 640 } }
const record = new Recorder({ origin: 'study', item: 'walk', revision: '2' })
const target = { origin: 'fixture', item: 'pulse', revision: '1', kind: 'function' as const }
for (const id of ['start', 'repeat', 'ask', 'end']) {
  record.add(
    {
      id,
      target: { ...target, part: id },
      text: 'Alpha. Beta!',
      ...(id === 'ask' ? { question: 'Repeat?' } : {}),
    },
    'manual',
    'staged',
  )
}
const steps = record.release()
const player = new Playback(steps)
const voice = new WalkVoice(player)

function start() {
  const token = player.play()
  const request = voice.request()
  if (!request) throw new Error('no request')
  check(Object.isFrozen(request), 'mutable utterance token or text')
  check(request.token === token && request.text === player.current.text, 'wrong utterance')
  check(Object.keys(request).sort().join() === 'text,token', 'unrelated fields left the step')
  check(!voice.request(), 'started the same render twice')
  return token
}

function render(token: symbol) {
  check(voice.chunk(token, alpha) && voice.chunk(token, beta), 'rejected Pulse')
  check(voice.finish(token, complete), 'failed render')
}

function retire(token: symbol) {
  check(!voice.cue(token, 0), 'stale highlight')
  check(!voice.chunk(token, alpha) && !voice.finish(token, complete), 'late renderer')
  check(!voice.fail(token) && !voice.drained(token, 640), 'late sink')
}

check(!voice.request(), 'autoplay before play')
const first = start()
render(first)
check(player.current === steps[0] && player.pending === first, 'advanced on delivery')
for (
  const [sample, word, estimated, start, end] of [
    [0, 'Alpha', false, 0, 5],
    [160, '.', true, 0, 6],
    [320, 'Beta', false, 7, 11],
    [480, '!', true, 7, 12],
  ] as const
) {
  for (const position of [sample, sample + 159]) {
    const cue = voice.cue(first, position)
    if (!cue?.timing) throw new Error('missing Pulse timing')
    check(cue.timing.word === word && cue.timing.estimated === estimated, 'lost timing evidence')
    check(cue.start === start && cue.end === end, 'wrong source range')
    check(cue.precision === (estimated ? 'chunk' : 'word'), 'overstated precision')
    check(cue.frame.at + cue.timing.start_ms * 16 === sample, 'wrong chunk clock')
    check(cue.at === steps[0].at && cue.target === steps[0].target, 'unpinned target')
  }
}
check(!voice.cue(first, 640) && !voice.cue(first, -1) && !voice.cue(first, 0.5), 'outside clock')
check(!voice.drained(first, 639) && !voice.drained(first, 641), 'wrong drain count')
check(voice.drained(first, 640), 'did not advance on playback')
const next = voice.request()
if (!next) throw new Error('missed automatic step')
render(next.token)
retire(first)
check(voice.cue(next.token, 0)?.target.part === 'repeat', 'matched by caption')
check(voice.drained(next.token, 640) && player.current === steps[2], 'missed question')
check(!player.pending && !voice.request(), 'autoplay spoke through a question')
retire(next.token)

const beforeSeek = start()
render(beforeSeek)
player.seek(0)
player.seek(2)
const beforeRepeat = start()
render(beforeRepeat)
const current = start()
retire(beforeSeek)
retire(beforeRepeat)
check(!voice.cue(current, 0), 'old audio on replay')
render(current)
player.pause()
retire(current)
check(player.current === steps[2], 'pause moved selection')
const resume = start()
render(resume)
check(voice.drained(resume, 640) && player.current === steps[3], 'explicit continue')
const last = voice.request()
if (!last) throw new Error('missing last step')
render(last.token)
check(voice.drained(last.token, 640) && !player.pending, 'past end')

// Arithmetic probe, not engine timings. In the second 44.1 kHz chunk,
// [1, 9) ms becomes [44, 396) samples after the 882-sample origin.
const fractional = start()
check(
  voice.chunk(fractional, {
    ...alpha,
    frame: { at: 0, samples: 882, rate: 44100 },
  }),
  'missing first frame',
)
check(
  voice.chunk(fractional, {
    ...beta,
    frame: { at: 882, samples: 882, rate: 44100 },
    timings: beta.timings.map((item) => item.is_word ? { ...item, start_ms: 1, end_ms: 9 } : item),
  }),
  'missing second frame',
)
check(
  voice.finish(fractional, { ending: 'Complete', delivered: { chunks: 2, samples: 1764 } }),
  'frame totals',
)
const edge = (sample: number) => voice.cue(fractional, sample)
check(edge(881)?.timing?.word === '.', 'lost frame edge')
check(edge(882)?.timing === null && edge(925)?.timing === null, 'word started too early')
check(edge(926)?.timing?.word === 'Beta', '1 ms must start at sample 882 + 44')
check(edge(1277)?.timing?.word === 'Beta', 'word ended too early')
check(edge(1278)?.timing === null, '9 ms must end before sample 882 + 396')
check(edge(1323)?.timing?.word === '!' && !edge(1764), 'wrong punctuation or frame end')
const pinned = edge(926)
if (!pinned) throw new Error('missing pinned cue')
check(
  pinned.at === steps[3]?.at && pinned.target === steps[3]?.target &&
    Object.isFrozen(steps[3]) && Object.isFrozen(pinned.at) && Object.isFrozen(pinned.target),
  'step or target unpinned',
)
player.seek(3)
check(!edge(926), 'seek retained a pending cue before a new request')
const replay = start()
check(
  !edge(926) && !voice.drained(fractional, 1764) && player.pending === replay,
  'old completion after replay',
)
check(voice.fail(replay), 'old callback consumed replay')

// Format and failure probes derived from Pulse. No new timing observations.
function invalid(second: VoiceChunk) {
  const token = start()
  check(voice.chunk(token, alpha) && !voice.chunk(token, second), 'accepted malformed chunk')
  check(!player.pending && player.current === steps[3], 'bad render advanced')
  retire(token)
}
invalid(alpha)
invalid({ ...beta, sentence: 2 })
invalid({ ...beta, frame: { ...beta.frame, at: 319 } })
invalid({ ...beta, frame: { ...beta.frame, rate: 24000 } })
invalid({ ...beta, text: 'Wrong!' })
invalid({ ...beta, timings: [] })
invalid({ ...beta, timings: alpha.timings })
invalid({ ...beta, timings: beta.timings.map((item) => ({ ...item, end_ms: 21 })) })
const noProvenance = pulse(1, 'Beta', '!')
for (const item of noProvenance.timings) Reflect.deleteProperty(item, 'estimated')
invalid(noProvenance)
// Vary the provenance alone, then collapse the punctuation to its last
// edge. The gap and the estimated word must never get a precise highlight.
const coarse = start()
check(
  voice.chunk(coarse, {
    ...alpha,
    timings: alpha.timings.map((item) => ({
      ...item,
      estimated: true,
      start_ms: item.is_word ? item.start_ms : item.end_ms,
    })),
  }),
  'coarse timing unavailable',
)
const estimated = voice.cue(coarse, 0)
check(estimated?.precision === 'chunk' && estimated.timing?.estimated === true, 'guessed word')
const gap = voice.cue(coarse, 160)
check(gap?.precision === 'chunk' && gap.timing === null, 'invented timing in a gap')
check(voice.fail(coarse), 'could not stop partial audio')
for (
  const outcome of [
    { ending: 'Cancelled', delivered: { chunks: 1, samples: 320 } },
    { ending: 'Complete', delivered: { chunks: 1, samples: 320 } },
    complete,
  ] as const
) {
  const token = start()
  check(voice.chunk(token, alpha) && !voice.drained(token, 320), 'early drain')
  check(!voice.finish(token, outcome) && !player.pending, 'partial result accepted')
  retire(token)
}

// Repeat a marker with a surrogate pair. Literal offsets must follow
// occurrences and the original whitespace even when the sink reuses buffers.
const unicode = new Recorder({ origin: 'study', item: 'unicode', revision: '1' })
unicode.add({ id: 'twice', target: steps[0].target, text: '🦀.\n  🦀!' }, 'manual', 'staged')
const other = new Playback(unicode.release())
const repeat = new WalkVoice(other)
const token = other.play()
const buffer = pulse(1, '🦀', '!')
check(!!repeat.request() && repeat.chunk(token, pulse(0, '🦀', '.')), 'first marker')
check(repeat.chunk(token, buffer) && repeat.finish(token, complete), 'second marker')
buffer.frame.at = 0
buffer.timings.length = 0
const cue = repeat.cue(token, 320)
check(
  cue?.start === 6 && cue.end === 8 && cue.timing?.word === '🦀',
  'reused chunk or wrong offsets',
)
check(repeat.fail(token) && !other.pending && !repeat.drained(token, 640), 'sink failure advanced')
