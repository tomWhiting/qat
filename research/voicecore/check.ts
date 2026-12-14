// Synthetic sink. Receive the real Rust render metadata over a private pipe.
// Neither PCM nor a device clock is involved in this second process.
import { Playback, Recorder } from '../../ops-bench/ui/walkthrough.ts'
import { type VoiceChunk, type VoiceOutcome, WalkVoice } from '../../ops-bench/ui/walk-voice.ts'

declare const process: { stdin: AsyncIterable<Uint8Array> }
function requireCase(ok: unknown, why: string): asserts ok {
  if (!ok) throw Error(why)
}
let raw = ''
const decoder = new TextDecoder('utf-8', { fatal: true })
for await (const data of process.stdin) {
  raw += decoder.decode(data, { stream: true })
  requireCase(raw.length < 8192, 'unexpected render size')
}
const rendered: {
  text: string
  digest: string
  chunks: VoiceChunk[]
  outcome: VoiceOutcome
} = JSON.parse(raw + decoder.decode())
const recorder = new Recorder({ origin: 'fixture', item: 'walk', revision: '2' })
const target = { origin: 'fixture', item: 'probe', revision: '1', kind: 'function' as const }
const text = 'marker. marker!'
recorder.add({ id: 'read', text, target: { ...target, part: 'first' } }, 'manual', 'staged')
recorder.add(
  { id: 'ask', text, question: 'Repeat?', target: { ...target, part: 'next' } },
  'manual',
  'staged',
)
const steps = recorder.release()
const player = new Playback(steps)
const playback = new WalkVoice(player)
player.play()
const first = playback.request()
requireCase(first, 'missing render request')
const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(first.text))
const expected = Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, '0')).join('')
requireCase(rendered.digest === expected && rendered.text === first.text, 'different wording')
requireCase(rendered.chunks.length === 2, 'chunk count')
for (const chunk of rendered.chunks) {
  requireCase(playback.chunk(first.token, chunk), 'chunk rejected')
}
requireCase(playback.finish(first.token, rendered.outcome), 'premature failure')
requireCase(player.current === steps[0], 'render completion advanced playback')
for (
  const [sample, start, end, estimated] of [
    [0, 0, 6, false],
    [159, 0, 6, false],
    [160, 0, 7, true],
    [319, 0, 7, true],
    [320, 8, 14, false],
    [479, 8, 14, false],
    [480, 8, 15, true],
    [639, 8, 15, true],
  ] as const
) {
  const cue = playback.cue(first.token, sample)
  requireCase(cue && cue.at === steps[0].at && cue.target === steps[0].target, 'wrong pin')
  requireCase(
    cue.start === start && cue.end === end && cue.timing?.estimated === estimated,
    'wrong cue',
  )
  requireCase(cue.precision === (estimated ? 'chunk' : 'word'), 'wrong precision')
}
requireCase(!playback.drained(first.token, 639), 'early drain')
requireCase(playback.drained(first.token, 640) && !player.pending, 'question skipped')
requireCase(player.current === steps[1], 'did not reach question')
player.seek(0)
player.play()
const replay = playback.request()
requireCase(replay && replay.token !== first.token, 'reused request')
requireCase(!playback.drained(first.token, 640) && !playback.cue(first.token, 0), 'late callback')
console.log(
  'Walkthrough passed with Voicecore marker recognition, two rendered chunks, eight cues, question stop and stale callback rejection.',
)
