// Exercise the field speech controls with synthetic browser events.
// No microphone, voice or network. Stubs stand in for the few DOM calls.
export {}

function expect(value: unknown, wanted: unknown, reason: string) {
  if (JSON.stringify(value) !== JSON.stringify(wanted)) {
    throw Error(reason + ' · saw ' + JSON.stringify(value) + ' · expected ' + JSON.stringify(wanted))
  }
}

type Listener = (event: { target: unknown; relatedTarget?: unknown }) => void
const made: Stub[] = []
const page = { activeElement: null as unknown, hidden: false }

class Stub {
  hidden = false
  className = ''
  textContent = ''
  innerHTML = ''
  dataset: Record<string, string> = {}
  style: Record<string, string> = {}
  children: unknown[] = []
  listeners = new Map<string, Listener[]>()
  live = false
  offsetHeight = 24
  offsetWidth = 24
  offsetParent = null
  clientTop = 0
  clientLeft = 0
  scrollTop = 0
  scrollLeft = 0
  onclick = () => {}
  setAttribute() {}
  after() {}
  append(...nodes: unknown[]) {
    this.children.push(...nodes)
  }
  contains(node: unknown) {
    return node === this || this.children.includes(node)
  }
  closest(selector: string) {
    return selector === '[data-live-caption]' && this.live ? this : null
  }
  focus() {
    page.activeElement = this
  }
  getBoundingClientRect() {
    return { top: 0, bottom: 20, left: 0, right: 200 }
  }
  addEventListener(type: string, listener: Listener) {
    this.listeners.set(type, [...this.listeners.get(type) ?? [], listener])
  }
  fire(type: string, target: unknown) {
    for (const listener of this.listeners.get(type) ?? []) listener({ target })
  }
}

const root = new Stub()

class Area extends Stub {
  id = ''
  value = ''
  maxLength = -1
  readOnly = false
  disabled = false
  isConnected = true
  selectionStart = 0
  selectionEnd = 0
  inputs = 0
  select(from: number, to = from) {
    this.selectionStart = from
    this.selectionEnd = to
  }
  // The platform rules for the two selection modes this module uses.
  setRangeText(text: string, start: number, end: number, mode: string) {
    const after = start + text.length, delta = text.length - (end - start)
    this.value = this.value.slice(0, start) + text + this.value.slice(end)
    if (mode === 'end') return this.select(after)
    const from = this.selectionStart, to = this.selectionEnd
    this.selectionStart = from > end ? from + delta : from > start ? start : from
    this.selectionEnd = to > end ? to + delta : to > start ? after : to
  }
  dispatchEvent() {
    this.inputs++
    root.fire('input', this)
    return true
  }
  type(value: string) {
    this.value = value
    root.fire('input', this)
  }
}

type Result = { isFinal: boolean; 0: { transcript: string } }
class Speech {
  static last: Speech | undefined
  stopped = false
  results: Result[] = []
  onresult = (_: { results: Result[] }) => {}
  onend = () => {}
  constructor() {
    Speech.last = this
  }
  start() {}
  abort() {}
  stop() {
    this.stopped = true
  }
  say(transcript: string) {
    this.results.push({ isFinal: true, 0: { transcript } })
    this.onresult({ results: this.results })
  }
}

Object.assign(globalThis, {
  document: Object.assign(page, {
    documentElement: { dataset: {} },
    addEventListener() {},
    createElement() {
      const node = new Stub()
      made.push(node)
      return node
    },
  }),
  addEventListener() {},
  innerHeight: 800,
  Event: class {},
  Node: Stub,
  Element: Stub,
  HTMLElement: Stub,
  HTMLTextAreaElement: Area,
  HTMLInputElement: class {},
  SpeechRecognition: Speech,
})

const { fields } = await import('../ui/field.ts')
let allowed = true
const voice = fields(root as never, () => {}, () => {}, () => allowed)
const [strip, note, begin, mic, where, read] = made as [Stub, Stub, Stub, Stub, Stub, Stub]
const shown = () => [begin, read, where, mic].filter((control) => !control.hidden).length

const text = new Area()
text.value = 'one two'
root.fire('focusin', text)
expect([strip.hidden, strip.dataset['state'], shown(), mic.hidden], [false, 'rest', 1, false], 'microphone alone at rest')
expect(strip.children.at(-1) === mic, true, 'the microphone stays last')

mic.onclick()
expect([begin.hidden, strip.dataset['state'], Speech.last === undefined], [false, 'note', true], 'disclosure before any recognition')
expect(note.textContent.includes('speech provider'), true, 'disclosure names the provider')
begin.onclick()
const speech = Speech.last
if (!speech) throw Error('recognition did not start after Start')
expect([voice.listening, where.hidden, begin.hidden, read.hidden, strip.dataset['state']], [true, false, true, true, 'live'], 'position control only while listening')

text.select(4, 7)
speech.say('three')
expect([text.value, text.selectionStart, text.inputs], ['one three', 9, 1], 'cursor mode replaces the selection once')

text.select(3)
where.onclick()
expect(where.dataset['mode'], 'anchor', 'second position is the fixed point')
text.type('X' + text.value)
text.select(text.value.length)
speech.say('mid')
expect(text.value, 'Xone mid three', 'a keyboard edit before the fixed point carries it along')
speech.say('more')
expect([text.value, text.selectionStart], ['Xone mid more three', 19], 'the fixed point follows its own words and the cursor stays free')
text.type(text.value.replace('three', 'four'))
speech.say('yet')
expect(text.value, 'Xone mid more yet four', 'an edit after the fixed point leaves it alone')

where.onclick()
expect(where.dataset['mode'], 'append', 'third position is the end')
text.select(0, 4)
speech.say('last')
expect([text.value, text.selectionStart, text.selectionEnd], ['Xone mid more yet four last', 0, 4], 'append keeps the selection')

text.maxLength = text.value.length + 2
speech.say('over')
expect([text.value.endsWith('last'), voice.listening], [true, false], 'the field limit stops dictation without a partial insert')

expect([where.hidden, read.hidden, strip.dataset['state']], [true, false, 'rest'], 'reading is offered for a selection once listening ends')
allowed = false
mic.onclick()
expect(read.hidden, true, 'the host can withhold reading')
text.select(2)
allowed = true
mic.onclick()
expect([read.hidden, shown()], [true, 1], 'no reading without a selection')

const caption = new Area()
caption.live = true
root.fire('focusin', caption)
expect(strip.hidden, true, 'a live caption editor gets no field controls')

console.log('Field speech passed rest, disclosure, three positions, limits, reading and live captions.')
