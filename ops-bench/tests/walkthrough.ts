// Node 26: node ops-bench/tests/walkthrough.ts
// Scripted events. A's two marks and elapsed times come from the cited file.
import { Playback, Recorder } from '../ui/walkthrough.ts'

function check(ok: boolean, message: string) {
  if (!ok) throw new Error(message)
}
function refuses(action: () => unknown) {
  try {
    action()
  } catch (error) {
    if (error instanceof RangeError) return
    throw error
  }
  throw new Error('expected refusal')
}

const revision = 'a39b2576a10c3d5e5475394bc005474bc07867cb'
const target = {
  origin: 'qat',
  item: 'ops-bench/review/designs/a.html',
  revision,
  kind: 'component' as const,
  part: 'mark-flat',
  draft: 'private',
}
const walk = { origin: 'room', item: 'review', revision: '2' }
const record = new Recorder(walk)
const flat = { id: 'flat', target, text: 'Shared settled 2.53 ms faster than Paired.' }
check(record.add(flat, 'automatic', 'staged') === undefined, 'held step escaped')
target.part = 'mark-nested'
const nested = {
  id: 'nested',
  target,
  text: 'On the nested workload Shared took 1.28 ms longer.',
  criterion: { origin: 'qat', item: 'ops-bench/WORKSPACE.md#design-principles', revision },
  question: 'Would you ship the probe?',
  draft: 'private',
}
const shown = record.add(nested, 'manual', 'live')
if (!shown) throw new Error('live step missing')
check(!/private|mark-flat/.test(JSON.stringify(shown)), 'live event contained unrelated data')
refuses(() => record.add(nested, 'automatic', 'live'))
refuses(() => record.add({ ...flat, id: 'other', text: '   ' }, 'manual', 'staged'))
record.add({ ...flat, id: 'again', text: 'Check the measurements.' }, 'automatic', 'staged')

// The same host edits its working objects before releasing the walkthrough.
walk.revision = '3'
target.revision = 'newer'
nested.criterion.revision = 'newer'
const steps = record.release()
refuses(() => record.add({ ...flat, id: 'late' }, 'automatic', 'live'))
check(steps.length === 3 && steps[1] === shown, 'the live step changed on release')
check(steps.map((s) => s.capture).join() === 'automatic,manual,automatic', 'capture provenance lost')
check(steps[0].target.part === 'mark-flat' && shown.target.revision === revision, 'unfrozen subject')
check(shown.criterion?.revision === revision, 'followed a changed rule')
check(Object.isFrozen(steps) && Object.isFrozen(shown.target), 'mutable published data')

// The return can visit a function and a service without invoking either.
const answer = new Recorder({ ...walk, item: 'reply' })
const service = {
  origin: 'fixture',
  item: 'reader',
  revision: '17',
  kind: 'service' as const,
  part: 'run',
}
const reply = { id: 'no', target: service, text: 'Keep Paired pending a mixed trial.' }
refuses(() => answer.add({ ...reply, answers: steps[0] }, 'manual', 'staged'))
check(answer.add({ ...reply, answers: shown }, 'manual', 'staged') === undefined, 'reply escaped')
const condition = answer.add(
  {
    id: 'condition',
    target: { ...service, kind: 'function', part: 'select' },
    text: 'Check cancellation and refusal cost too.',
  },
  'automatic',
  'live',
)
const response = answer.release()
check(condition !== undefined && response[1] === condition, 'automatic live step missing')
const question = response[0].answers
check(
  question?.origin === 'room' && question.item === 'review' && question.revision === '2' &&
    question.id === 'nested',
  'wrong question',
)
check(!JSON.stringify(response).includes('Would you ship'), 'answer copied the original question')
check(response.map((s) => s.target.kind).join() === 'service,function', 'lost target kind')

const player = new Playback(steps)
const beforePause = player.play()
player.pause()
check(!player.complete(beforePause), 'autoplay advanced while paused')
const beforeSeek = player.play()
check(!player.complete(beforePause), 'resumed a stale utterance')
player.seek(1)
player.seek(0)
check(!player.complete(beforeSeek), 'seek did not stop autoplay')
const current = player.play()
check(!player.complete(beforeSeek), 'old event after returning to the same step')
check(player.complete(current) && player.current === shown, 'missed question')
check(!player.complete(current) && player.pending === undefined, 'skipped question')
player.seek(0)
const first = player.play()
check(player.complete(first) && player.current === shown, 'could not go back')
player.seek(2)
refuses(() => player.seek(3))
check(player.complete(player.play()) && !player.pending && player.current === steps[2], 'past end')
const other = new Playback(response)
check(other.complete(other.play()) && !!other.pending, 'autoplay stalled')

const bounded = new Recorder(walk)
refuses(() => bounded.release())
refuses(() => bounded.add({ ...flat, text: 'x'.repeat(4097) }, 'manual', 'live'))
for (let i = 0; i < 64; i++) bounded.add({ ...flat, id: String(i) }, 'manual', 'staged')
refuses(() => bounded.add(flat, 'automatic', 'live'))
check(bounded.release().length === 64, 'overflow lost steps')
