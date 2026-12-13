// Exercise the exported wiring with synthetic browser events. No microphone.
import { dictation } from '../ui/dictation.ts'

function expect(value: unknown, wanted: unknown, reason: string) {
  if (JSON.stringify(value) !== JSON.stringify(wanted)) {
    throw Error(reason + ' · saw ' + JSON.stringify(value) + ' · expected ' + JSON.stringify(wanted))
  }
}

class ElementStub extends EventTarget {
  dataset = {}
  hidden = false
  onclick = () => {}
  focus() {}
  querySelector() {
    return this
  }
}

class Editor extends ElementStub {
  value = ''
  maxLength = 12000
  selectionStart = 0
  selectionEnd = 0
  selectionDirection = 'none'

  setSelectionRange(start: number, end = start, direction = 'none') {
    this.selectionStart = start
    this.selectionEnd = end
    this.selectionDirection = direction
  }

  setRangeText(s: string, start: number, end: number) {
    this.value = this.value.slice(0, start) + s + this.value.slice(end)
    this.setSelectionRange(start + s.length)
  }

  state() {
    return [this.value, this.selectionStart, this.selectionEnd, this.selectionDirection]
  }

  type(s: string) {
    this.dispatchEvent(new Event('beforeinput'))
    this.setRangeText(s, this.selectionStart, this.selectionEnd)
    this.dispatchEvent(new Event('input'))
  }
}

class Speech {
  static current: Speech
  onstart = () => {}
  onend = () => {}
  onresult!: (event: unknown) => void
  start() {
    Speech.current = this
    this.onstart()
  }
  stop() {
    this.onend()
  }
  abort() {
    this.onend()
  }
  say(final: number, ...phrases: string[]) {
    this.onresult({
      results: phrases.map((transcript, i) => ({ isFinal: i < final, 0: { transcript } })),
    })
  }
}
Object.assign(globalThis, { SpeechRecognition: Speech })

const text = new Editor()
const buttons = {
  text,
  speechMode: new ElementStub(),
  startVoice: new ElementStub(),
  mic: new ElementStub(),
}
const notices: string[] = []
let saved = ''
let writes = 0
function save() {
  saved = text.value
  writes++
}
const voice = dictation(
  (id) => (buttons[id as keyof typeof buttons] ?? new ElementStub()) as unknown as HTMLElement,
  save,
  (msg) => notices.push(msg),
)
// The host owns ordinary input. Speech range replacements have no native input event.
text.addEventListener('input', save)
function start(value: string, from = 0, to = from) {
  voice.stop()
  text.value = value
  text.setSelectionRange(from, to)
  buttons.startVoice.onclick()
  return Speech.current
}

// Move the keyboard while a provisional result settles. The next result
// follows it. Re-delivery cannot duplicate an already settled phrase.
const first = start('wrong result', 0, 5)
first.say(0, 'draft')
expect(text.value, 'draft result', 'interim is editable in the field')
text.setSelectionRange(6, 12, 'backward')
first.say(1, 'better')
expect(text.state(), ['better result', 7, 13, 'backward'], 'selection rebased')
first.say(2, 'better', 'example')
const count = writes
first.say(2, 'better', 'example')
expect(text.value, 'better example', 'next phrase follows selected words')
expect(writes, count, 'duplicate delivery needs no storage write')

const correction = start('Use ', 4)
correction.say(0, '2026', 'in the title')
text.setSelectionRange(7, 8)
text.type('7')
correction.say(2, '2026', 'in the heading')
expect(saved, 'Use 2027 in the heading', 'human correction wins while other results settle')
text.setSelectionRange(4)
text.type('late ')
correction.say(3, '2026', 'in the heading', 'October')
expect(saved, 'Use late October 2027 in the heading', 'insert between words')

buttons.speechMode.onclick()
const fixed = start('Lead old tail', 5, 8)
text.setSelectionRange(0, 4)
text.type('Edit the')
fixed.say(0, 'new')
expect(text.state(), ['Edit the new tail', 8, 8, 'none'], 'anchor follows prefix edit')
text.setSelectionRange(13, 17, 'backward')
fixed.say(1, 'much better', 'result')
expect(
  text.state(),
  ['Edit the much better result tail', 28, 32, 'backward'],
  'fixed point and independent selection',
)
text.setSelectionRange(0, text.value.length)
fixed.say(2, 'much better', 'choice')
expect(
  text.state(),
  ['Edit the much better choice tail', 0, 32, 'none'],
  'selection spanning a speech range',
)

buttons.speechMode.onclick()
const end = start('Keep text', 0, 4)
end.say(0, 'old')
expect(text.state(), ['Keep text old', 0, 4, 'none'], 'append mode preserves selection')
text.type('Type')
end.say(1, 'new')
expect(text.state(), ['Type text new', 4, 4, 'none'], 'append while typing')
end.say(1, 'new', 'withdrawn')
end.say(1, 'new')
expect(saved, 'Type text new', 'withdraw interim')
buttons.mic.onclick()
expect(voice.listening, false, 'finish releases session')

buttons.speechMode.onclick()
const same = start('Old', 0, 3)
same.say(1, 'Old', 'and new')
expect(saved, 'Old and new', 'unchanged first word still consumes selection')
const restored = start('Ask yes?', 4, 7)
restored.say(0, 'maybe', 'again')
restored.say(0)
restored.say(1, 'no')
expect(saved, 'Ask no?', 'withdrawal restores original selection for next result')
const crossing = start('Maybe ', 6)
crossing.say(0, 'thirty', 'years')
text.setSelectionRange(5, text.value.length)
text.type(' now')
crossing.say(2, 'thirteen', 'months')
expect(saved, 'Maybe now', 'replace multiple interim results by hand')
const limited = start('text', 4)
text.maxLength = 6
limited.say(1, 'a')
expect(text.value, 'text a', 'inclusive limit')
limited.say(2, 'a', 'b')
expect([text.value, voice.listening], ['text a', false], 'reject entire oversized phrase')
const fresh = start('text', 4)
limited.say(3, 'a', 'b', 'c')
limited.onend()
expect([text.value, voice.listening], ['text', true], 'old callbacks cannot affect next draft')
fresh.say(0, ...Array(65).fill('x'))
expect([text.value, voice.listening], ['text', false], 'bounded pending results')
const invalid = start('old')
invalid.onresult({ results: [{}] })
expect([text.value, voice.listening], ['old', false], 'missing alternative')
const stale = start('old')
text.value = 'new'
stale.say(1, 'old')
expect([text.value, voice.listening], ['new', false], 'programmatic change without an input event')
expect(notices.length, 4, 'failures visible')
console.log('Dictation passed synthetic speech, keyboard edits, stale sessions and limits.')
