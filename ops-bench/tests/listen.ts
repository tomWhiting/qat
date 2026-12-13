// node ops-bench/tests/listen.ts. Exercise the delegated listener without opening an audio device.
import { listen } from '../ui/listen.ts'

function check(ok: boolean, message: string) {
  if (!ok) throw new Error(message)
}
class Utterance {
  text: string
  voice?: { localService: boolean }
  onstart?: () => void
  onend?: () => void
  onerror?: () => void
  onboundary?: (e: { charIndex: number; charLength: number }) => void
  constructor(text: string) {
    this.text = text
  }
}
let voices = [{ localService: false, lang: 'en' }]
const spoken: Utterance[] = []
let cancellations = 0
const synth = {
  getVoices: () => voices,
  speak: (u: Utterance) => spoken.push(u),
  cancel() {
    cancellations++
    spoken.at(-1)?.onerror?.() // a synchronous event must already be stale
  },
}
let selection = ''
class FakeRange {
  start = 0
  end = 0
  setStart(node: { base: number }, offset: number) {
    this.start = node.base + offset
  }
  setEnd(node: { base: number }, offset: number) {
    this.end = node.base + offset
  }
  selectNodeContents(p: { textContent: string }) {
    this.end = p.textContent.length
  }
}
const passage = {
  textContent: 'A 🔎 nested loss',
  ownerDocument: {
    createRange: () => new FakeRange(),
    createTreeWalker() {
      const nodes = [{ base: 0, length: 5 }, { base: 5, length: 6 }, { base: 11, length: 5 }]
      return { nextNode: () => nodes.shift() ?? null }
    },
  },
}
const draft = { value: 'Private draft', selectionStart: 3 }
class Button {
  dataset: { listen: string }
  ariaPressed = 'false'
  innerHTML = ''
  constructor(source: string) {
    this.dataset = { listen: source }
  }
  closest(selector: string) {
    return selector === 'article' ? { querySelector: () => passage } : this
  }
}
let click: (e: { target: Button }) => void = () => {
  throw new Error('No click handler')
}
const root = {
  ownerDocument: { documentElement: { lang: 'en' } },
  querySelector: () => draft,
  contains: () => true,
  addEventListener: (_: string, fn: typeof click) => click = fn,
}
Object.assign(globalThis, {
  speechSynthesis: synth,
  SpeechSynthesisUtterance: Utterance,
  Element: Button,
  NodeFilter: { SHOW_TEXT: 4 },
  Highlight: class {
    constructor(r: FakeRange) {
      selection = passage.textContent.slice(r.start, r.end)
    }
  },
  CSS: { highlights: { set() {}, delete: () => selection = '' } },
})
const errors: string[] = []
const playback = listen(root as unknown as HTMLElement, (s) => errors.push(s))
const target = new Button('draft'), comment = new Button('comment')
click({ target })
check(errors.length === 1 && !spoken.length, 'Must refuse remote-only speech')
voices = [...voices, { localService: true, lang: 'en-AU' }]
click({ target })
const first = spoken[0]
if (!first?.voice?.localService || first.text !== draft.value) throw new Error('Wrong voice or text')
draft.value = 'Keep my edits'
click({ target: comment })
const current = spoken[1]
if (!current || current.text !== passage.textContent) throw new Error('Missing article')
check(cancellations === 1 && errors.length === 1, 'Cancellation produced an error')
current.onstart?.()
current.onboundary?.({ charIndex: 5, charLength: 6 })
check(selection === 'nested', 'Word highlight lost a citation boundary')
first.onend?.()
check(comment.ariaPressed === 'true' && selection === 'nested', 'Stale end stopped current speech')
current.onboundary?.({ charIndex: 5, charLength: 0 })
check(selection === passage.textContent, 'Guessed a word from an incomplete boundary')
current.onboundary?.({ charIndex: 5, charLength: 11 })
check(selection === 'nested loss', 'Lost the tail across a text node')
current.onboundary?.({ charIndex: 15, charLength: 8 })
check(selection === passage.textContent, 'Out-of-range word should fall back to passage')
click({ target: comment })
check(!selection && comment.ariaPressed === 'false' && cancellations === 2, 'Stop left cues behind')
click({ target: comment })
current.onboundary?.({ charIndex: 5, charLength: 6 })
current.onerror?.()
check(!selection && errors.length === 1 && comment.ariaPressed === 'true', 'Stale return to same cue')
playback.stop()
playback.stop()
check(cancellations === 3 && comment.ariaPressed === 'false', 'Stop must be idempotent')
check(draft.value === 'Keep my edits' && draft.selectionStart === 3, 'Speech disturbed editing')
click({ target })
spoken.at(-1)?.onerror?.()
check(errors.length === 2 && target.ariaPressed === 'false', 'Missing device failure')
click({ target: comment })
spoken.at(-1)?.onstart?.()
check(selection === passage.textContent, 'Passage missing before first real boundary')
spoken.at(-1)?.onend?.()
check(!selection && comment.ariaPressed === 'false', 'Cues persisted after completion')
