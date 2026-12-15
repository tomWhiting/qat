// Walkthrough narration without Voicecore, driven by substitute recognisers.
// No microphone, browser speech, socket or network is touched.
import { showEvidence, Transcript } from '../ui/capture.ts'
import {
  browserSpeech,
  BrowserTake,
  disclosure,
  engine,
  type Hooks,
  labels,
  narration,
  press,
  reasonFor,
  type Recognizer,
} from '../ui/narration.ts'

function equal(actual: unknown, expected: unknown) {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) {
    throw Error(JSON.stringify({ actual, expected }))
  }
}
const results = (...items: [string, boolean][]) =>
  items.map(([transcript, isFinal]) => ({ isFinal, 0: { transcript } }))

class Fake implements Recognizer {
  static made: Fake[] = []
  lang = ''
  continuous = false
  interimResults = false
  onstart: Recognizer['onstart'] = null
  onresult: Recognizer['onresult'] = null
  onerror: Recognizer['onerror'] = null
  onend: Recognizer['onend'] = null
  calls: string[] = []
  constructor() {
    Fake.made.push(this)
  }
  start() {
    this.calls.push('start')
  }
  stop() {
    this.calls.push('stop')
  }
  abort() {
    this.calls.push('abort')
  }
  say(...items: [string, boolean][]) {
    this.onresult?.({ results: results(...items) })
  }
}

// Choice. A configured port always wins, even when browser speech exists
// and even after local speech has failed. Reading support makes nothing.
equal(engine({}), undefined)
equal(engine({ webkitSpeechRecognition: Fake }), Fake)
equal(narration('4100', true), { kind: 'local', port: '4100' })
equal(narration('4100', false), { kind: 'local', port: '4100' })
equal(narration(undefined, true), { kind: 'browser' })
equal(narration('', true), { kind: 'browser' })
equal(narration(undefined, false), { kind: 'none' })
equal(Fake.made.length, 0)
// Configured rooms keep their existing wording.
equal(labels({ kind: 'local', port: '4100' }, 'failed', 'x'), {
  state: 'Notes · mic off',
  title: 'Local Voicecore · 4100',
  mic: 'Start local mic',
  hidden: false,
  note: '',
})
// Absent, unsupported and failed are distinct without hover or motion.
const browser = { kind: 'browser' } as const
const absent = labels(browser, 'idle'), none = labels({ kind: 'none' }, 'idle')
const failed = labels(browser, 'failed', reasonFor('not-allowed'))
equal([absent.title, absent.mic, absent.hidden], [
  'Local Voicecore not set up',
  'Browser dictation…',
  false,
])
equal([none.state, none.hidden], ['Notes · no dictation here', true])
equal(failed.state, 'Notes · browser dictation failed')
equal(
  failed.note,
  'Microphone blocked for this page · check site and system access · your words are kept',
)
equal(new Set([absent.state + absent.title, none.state, failed.state]).size, 3)

// Consent. The first press only names the option and where audio may go.
equal(press('idle', 1), 'disclose')
equal(labels(browser, 'consent').note, disclosure)
equal(/browser/i.test(disclosure) && /speech provider/.test(disclosure), true)
equal(labels(browser, 'consent').mic, 'Start browser dictation')
equal(press('consent', 2), 'none') // second half of a double click
equal(press('consent', 1), 'start')
equal(press('consent', 0), 'start') // keyboard activation
equal(press('failed', 1), 'disclose') // retry re-discloses
equal(press('listening', 1), 'stop')
equal(press('opening', 2), 'stop')

// Error codes map to bounded reasons. Unknown text is never echoed raw.
equal(
  new Set(['not-allowed', 'audio-capture', 'network', 'no-speech'].map(reasonFor)).size,
  4,
)
equal(reasonFor('<img src=x>'), 'Browser dictation failed')
equal(reasonFor(undefined), 'Browser dictation failed')

// Placement. Final words land once on the step where they first appeared.
const page = { key: 'E', version: 'test', label: 'Whole design' }
const a = { ...page, id: 'a', label: 'Opening' }, b = { ...page, id: 'b', label: 'Promise' }
let clock = 0, stopped: number | undefined
const log: string[] = []
const hooks: Hooks = {
  now: () => clock,
  stopped: () => stopped,
  started: () => log.push('started'),
  update: ({ changed, warning }) => log.push('update ' + changed + (warning ? ' ' + warning : '')),
  ended: (failure) => log.push('ended ' + (failure ?? 'ok')),
}
const walk = new Transcript(page, 8, true)
walk.mark(a, 100)
const first = browserSpeech(Fake, walk, 'en-AU', hooks)
const rec = Fake.made.at(-1)!
equal([rec.calls, rec.continuous, rec.interimResults, rec.lang], [['start'], true, true, 'en-AU'])
rec.onstart?.()
clock = 200
rec.say(['blue', false])
equal(walk.rows().map((r) => r.partial), ['blue'])
clock = 300
walk.mark(b, 300)
clock = 900
rec.say(['blue square', true])
equal(walk.rows().map((r) => [r.text, r.partial]), [['blue square', ''], ['', '']])
// The browser repeats its whole list on each event. Nothing lands twice.
rec.say(['blue square', true])
rec.say(['blue square', true], ['next', false])
equal(walk.rows().map((r) => [r.text, r.partial]), [['blue square', ''], ['', 'next']])
// A typed correction on the first step survives later finals.
walk.edit(0, 'blue square, 2027')
rec.say(['blue square', true], ['next one', true])
equal(walk.rows().map((r) => r.text), ['blue square, 2027', 'next one'])

// Failure keeps provisional words visible and in Review, never as a caption.
rec.say(['blue square', true], ['next one', true], ['half a', false])
equal(walk.rows()[1]?.partial, 'half a')
rec.onerror?.({ error: 'network' })
rec.onend?.()
equal(log.filter((l) => l.startsWith('ended')), [
  'ended The browser speech provider could not be reached',
])
equal(walk.rows().map((r) => [r.text, r.partial]), [['blue square, 2027', ''], [
  'next one',
  'half a',
]])

// Stale events after closure change nothing, even once a later take starts.
const before = JSON.stringify(walk.rows())
const reports = log.length
rec.say(['blue square', true], ['next one', true], ['ghost', true])
rec.onstart?.()
first.stop()
equal(JSON.stringify(walk.rows()), before)
const second = browserSpeech(Fake, walk, 'en-AU', hooks)
const again = Fake.made.at(-1)!
clock = 1500
rec.say(['ghost', false])
rec.say(['blue square', true], ['next one', true], ['ghost', true])
rec.onend?.()
again.say(['fresh', true])
equal(walk.rows().map((r) => [r.text, r.partial]), [
  ['blue square, 2027', ''],
  ['next one fresh', 'half a'],
])
equal(log.filter((l) => l.startsWith('ended')).length, 1)
// Only the later recogniser reported anything after the first closed.
equal(log.slice(reports), ['update true'])

// Words spoken before a stop never move to a mark added after it.
const c = { ...page, id: 'c', label: 'Close' }
second.stop()
equal(again.calls, ['start', 'stop'])
stopped = 1600
clock = 1700
walk.mark(c, 1700)
again.say(['fresh', true], ['tail', true])
again.onend?.()
equal(walk.rows().map((r) => r.text), ['blue square, 2027', 'next one fresh tail', ''])
stopped = undefined

// Review carries no invented timing, tone or extra fields.
const { targets, cues } = walk.result()
equal(targets.map((t) => t.label), ['Opening', 'Promise', 'Close'])
equal(cues, [{ text: 'blue square, 2027' }, { text: 'next one fresh tail' }, { text: 'Close' }])

// Evidence names browser speech and its unknown timing. A tiny substitute
// document records only what showEvidence creates.
class Node {
  children: Node[] = []
  textContent = ''
  style = {}
  append(...more: Node[]) {
    this.children.push(...more)
  }
}
const text = (n: Node): string => n.textContent + n.children.map(text).join(' ')
;(globalThis as { document?: unknown }).document = { createElement: () => new Node() }
const view = new Node()
view.children.push(new Node(), new Node(), new Node())
showEvidence(view as unknown as HTMLElement, targets)
const shown = view.children.map(text)
// Close was a manual mark. Never attribute it to the browser provider.
equal(shown.map((s) => s.includes('Browser speech · no word timing')), [true, true, false])
equal(shown.map((s) => s.includes('Audio may have gone to the browser speech provider')), [
  true,
  true,
  false,
])
equal(shown.map((s) => s.includes('Private')), [false, false, true])
equal(shown.some((s) => s.includes('≈')), false)
equal(shown[1]!.includes('next one (phrase only) · fresh (phrase only)'), true)
equal(shown[1]!.includes('Unconfirmed words'), true)
equal(shown[1]!.includes('confirmed · half a'), true)
equal(shown.some((s) => /tone|emotion|angry/i.test(s)), false)

// A recogniser that never ends cannot hold Review open.
const stuck = new Transcript(page, 4, true)
stuck.mark(a, 0)
const hung: string[] = []
const late = browserSpeech(Fake, stuck, 'en', { ...hooks, ended: (f) => hung.push(f ?? 'ok') }, 5)
const silent = Fake.made.at(-1)!
silent.say(['still speaking', false])
late.stop()
late.stop()
await new Promise((resolve) => setTimeout(resolve, 30))
equal(hung, ['Browser dictation did not finish · unconfirmed words kept'])
equal(silent.calls, ['start', 'stop', 'abort'])
equal(stuck.rows()[0]?.partial, 'still speaking')

// Malformed and runaway input stop the take and keep the provisional words.
const odd = new Transcript(page, 4, true)
odd.mark(a, 0)
const take = new BrowserTake(odd)
take.results(results(['maybe', false]), 10)
const broken = [{ isFinal: true, 0: {} }] as unknown as ReturnType<typeof results>
equal(take.results(broken, 20).failure, 'Missing speech result · dictation stopped')
equal([take.open, odd.rows()[0]?.partial], [false, 'maybe'])
// Each layer refuses late input on its own.
const closed = new Transcript(page, 4, true)
closed.mark(a, 0)
const ended = new BrowserTake(closed)
equal(ended.close(), false)
equal(ended.results(results(['late', true], ['later', false]), 5), { changed: false })
equal(closed.rows(), [{ target: a, text: '', partial: '' }])
const flood = new BrowserTake(new Transcript(page, 4, true))
const many = Array.from({ length: 65 }, () => ['x', true] as [string, boolean])
equal(flood.results(results(...many), 0).failure, 'Too many speech updates · dictation stopped')

// Discard aborts silently. No ended report, nothing posted from here.
const gone = new Transcript(page, 4, true)
const quiet: string[] = []
browserSpeech(Fake, gone, 'en', { ...hooks, ended: (f) => quiet.push(f ?? 'ok') }).abort()
Fake.made.at(-1)!.onend?.()
equal([quiet, Fake.made.at(-1)!.calls], [[], ['start', 'abort']])

// A start that throws leaves no open take behind.
class Refuses extends Fake {
  override start(): void {
    throw Error('InvalidStateError')
  }
}
let threw = false
try {
  browserSpeech(Refuses, new Transcript(page, 2, true), 'en', hooks)
} catch {
  threw = true
}
equal(threw, true)

// A new provisional phrase may repeat the previous final on a different mark.
// Browser result indexes disambiguate it. Never move it to the latest mark.
const repeated = new Transcript(page, 4, true)
const phrases = new BrowserTake(repeated)
repeated.mark(a, 1)
phrases.results(results(['yes', true], ['yes', false]), 2)
repeated.mark(b, 3)
phrases.results(results(['yes', true], ['yes', true]), 4)
equal(repeated.rows().map((row) => row.text), ['yes yes', ''])
const large = new Transcript(page, 4, true)
const overlong = new BrowserTake(large)
overlong.results(results(['preserve', false]), 1)
equal(overlong.results(results(['x'.repeat(65537), true]), 2).failure, 'Speech update too long')
equal(large.rows()[0]?.partial, 'preserve')
const attempts = new Transcript(page, 4, true)
for (let i = 0; i < 2; i++) {
  equal(attempts.full, false)
  attempts.interim('x'.repeat(65536))
  equal(attempts.hold(), true)
}
equal(attempts.full, true)

console.log(
  'Browser narration choice, consent, placement, failure, stale events and deadline passed',
)
