// One known onset, one scripted response, one separately gated presentation.
// No audio device, wall-clock deadline, synthetic sleep or measured speed claim.
import { firstPartial, type Sample } from '../ui/speech-timing.ts'
import { feed, packets, processor } from './fixtures/worklet.ts'
import { Transcript } from '../ui/capture.ts'

function check(ok: boolean, why: string) {
  if (!ok) throw Error(why)
}
function run(sender: number, presenter: number) {
  const rows: Sample[] = []
  let now = 0, requests = 0, cancelled = 0
  let frame = () => {}
  const timing = firstPartial((sample) => rows.push(sample), {
    now: () => now,
    request(f) {
      frame = f
      return ++requests
    },
    cancel(id) {
      check(id === requests, 'cancelled another request')
      cancelled++
    },
  })
  const note = new Transcript({ key: 'A', version: 'a'.repeat(64), label: 'Page' }, 3)
  const last = () => rows.at(-1)!
  function offer(text: string, received: number, handled: number) {
    now = handled
    timing.offer(received, handled, (accepted) => {
      now += 2
      if (!note.interim(text)) return
      accepted(note.waiting)
      now += presenter
      note.rows()
    })
  }
  // A gate opens 160 samples into the first 320-sample block. The browser
  // observes only the block send and VAD notice, not the fixture's onset.
  const tone = Float32Array.from({ length: 320 }, (_, i) => i < 160 ? 0 : Math.cos(i / 8))
  const source = processor()
  for (let i = 0; i < tone.length; i += 128) {
    const turn = tone.subarray(i, i + 128)
    now += turn.length / 16
    check(feed(source, turn), 'processor stopped')
    if (i < 256) check(!packets.length, 'early block')
  }
  const block = packets[0]
  if (!(block instanceof ArrayBuffer)) throw Error('no audio sent')
  timing.sent()
  const samples = new DataView(block)
  let gate = 0
  while (gate < block.byteLength && !samples.getFloat32(gate, true)) gate += 4
  const onset = gate / 4 / 16
  check(onset === 10 && now === 20 && packets.length === 1, 'fixture gate')
  timing.voice(onset + 20)
  offer('  ', 35, 36)
  now = 40
  check(feed(source, tone) && packets.length === 2, 'next block')
  timing.sent()
  check(requests === 0 && last().state === 'waiting', 'rejected text scheduled a frame')
  offer('private fixture', 40 + sender, 43 + sender)
  const before = last()
  check(before.state === 'scheduled' && requests === 1, 'first accepted preview')
  check(before.stream === 20 + sender && before.notice === 10 + sender, 'upstream wait')
  check(before.dispatch === 3 && before.accept === 2, 'dispatch and handling')
  check(before.present === presenter && before.frame === undefined, 'presentation')
  check(!JSON.stringify(rows).includes('fixture'), 'text escaped into timing data')
  const end = now
  return {
    timing,
    last,
    offer,
    release() {
      now = end + 7
      frame()
      check(now - onset === 42 + sender + presenter, 'fixture onset to callback')
    },
    counts: () => [requests, cancelled].join('/'),
  }
}
for (const [sender, presenter] of [[120, 0], [0, 120]] as const) {
  const test = run(sender, presenter)
  test.release()
  const sample = test.last()
  check(sample.state === 'frame' && sample.frame === 7, 'callback without a paint claim')
  check(sample.toFrame === presenter + 7, 'sender delay counted as presentation')
  test.offer('different', 200, 201)
  test.timing.end()
  check(test.last() === sample && test.counts() === '1/0', 'later preview replaced the first')
}
for (const reason of ['final', 'stop', 'cleared', 'revised']) {
  const test = run(0, 1)
  test.offer('private fixture', 46, 47)
  check(test.counts() === '1/0', 'ignored duplicate cancelled a frame')
  if (reason === 'stop') test.timing.end()
  else if (reason === 'final') test.timing.replace()
  else test.offer(reason === 'cleared' ? '' : 'replacement', 50, 51)
  test.release()
  check(test.last().state === 'interrupted' && test.counts() === '1/1', reason)
}

// Unusable clocks cannot turn into zero-delay service evidence.
for (const timestamp of [NaN, Infinity, -1, 13]) {
  const rows: Sample[] = []
  const timing = firstPartial((sample) => rows.push(sample), {
    now: () => 12,
    request: () => 0,
    cancel: () => {},
  })
  timing.voice(9)
  timing.offer(timestamp, 12, (accepted) => accepted(true))
  const sample = rows.at(-1)!
  check(
    sample.state === 'scheduled' && sample.stream === undefined &&
      sample.notice === undefined && sample.dispatch === undefined,
    'bad event timestamp',
  )
  timing.end()
  check(rows.at(-1)?.state === 'interrupted', 'request id zero')
}
