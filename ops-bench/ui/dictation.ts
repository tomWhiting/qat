// Web Speech revises the unconfirmed tail of an ordered result list.
// Keep each provisional result attached to its own UTF-16 range. The
// keyboard may move independently, even while a phrase is being revised.
import { glyph } from './glyph.ts'

interface Results {
  readonly length: number
  readonly [index: number]: { isFinal: boolean; 0: { transcript: string } }
}

interface Recognizer {
  lang: string
  continuous: boolean
  interimResults: boolean
  onstart: () => void
  onresult: (event: { results: Results }) => void
  onerror: (event: { error: string }) => void
  onend: () => void
  start(): void
  stop(): void
  abort(): void
}

type Engine = new () => Recognizer
type Range = { from: number; to: number }
type Phrase = Range & { original: string }

export const modes = {
  caret: 'Follow the text cursor',
  anchor: 'Keep dictating at a fixed point',
  append: 'Append at the end',
}
export type Mode = keyof typeof modes

function selection(input: HTMLTextAreaElement): Range {
  return { from: input.selectionStart, to: input.selectionEnd }
}

// A collision retires a provisional phrase. A delayed correction can
// no longer replace any part of an edit the writer has taken over.
function move(span: Range, from: number, to: number, end: number): boolean {
  if (to <= span.from) {
    span.from += end - to
    span.to += end - to
  } else if (from < span.to) {
    span.from = span.to = end
    return false
  }
  return true
}

class Session {
  readonly input: HTMLTextAreaElement
  // null means an edited result. Forget its index when final or withdrawn.
  readonly pending = new Map<number, Phrase | null>()
  settled = 0
  value: string
  anchor: Range
  before: Range | undefined

  constructor(input: HTMLTextAreaElement) {
    this.input = input
    this.value = input.value
    this.anchor = selection(input)
  }

  moveOthers(from: number, to: number, end: number) {
    move(this.anchor, from, to, end)
    for (const [i, p] of this.pending) {
      if (p && !move(p, from, to, end)) this.pending.set(i, null)
    }
  }

  edited() {
    const old = this.value
    const input = this.input
    this.value = input.value
    const before = this.before
    this.before = undefined
    const end = input.selectionStart
    const to = end + old.length - this.value.length
    // The selection before an insertion disambiguates repeated text.
    // Give up the span if undo, autocorrect or a compound edit obscures it.
    if (to < (before?.to ?? 0) || old.slice(to) !== this.value.slice(end)) {
      this.moveOthers(0, old.length, end)
      this.anchor = selection(input)
      return
    }
    let from = 0
    const limit = Math.min(before?.from ?? end, end, to)
    while (from < limit && old[from] === this.value[from]) from++
    this.moveOthers(from, to, end)
  }

  replace(span: Range, words: string, follow: boolean) {
    const input = this.input
    const { from, to } = span
    const end = from + words.length
    if (input.maxLength >= 0 && this.value.length + end - to > input.maxLength) return false
    const cursor = selection(input)
    const direction = input.selectionDirection
    this.moveOthers(from, to, end)
    input.setRangeText(words, from, to, 'end')
    if (!follow) {
      // Preserve both ends of a keyboard selection, even when it spans
      // this phrase. Appending at its right edge must leave it alone.
      const { from: a, to: b } = cursor
      const left = a < from || b <= from ? a : a >= to ? a + end - to : from
      const right = b <= from ? b : b >= to ? b + end - to : end
      input.setSelectionRange(a === b ? right : left, right, direction)
    }
    this.value = input.value
    return true
  }

  withdraw(phrase: Phrase, mode: Mode) {
    const { from, to, original } = phrase
    const cursor = mode === 'anchor' ? this.anchor : selection(this.input)
    const restore = cursor.from === to && cursor.to === to
    if (!this.replace(phrase, original, false)) return false
    if (restore && mode === 'caret') this.input.setSelectionRange(from, from + original.length)
    if (restore && mode === 'anchor') this.anchor = { from, to: from + original.length }
    return true
  }

  result(results: Results, mode: Mode): string | undefined {
    const input = this.input
    if (input.readOnly || input.value !== this.value) return 'Draft changed · dictation stopped'
    // Bound work per callback regardless of how many final results the
    // browser retains. No transcript or final-result history is copied.
    if (results.length - this.settled > 64) return 'Too many speech updates · dictation stopped'
    for (const [i, phrase] of Array.from(this.pending).reverse()) {
      if (i < results.length) continue
      this.pending.delete(i)
      if (phrase && !this.withdraw(phrase, mode)) return 'No room to restore a selection'
    }
    for (let i = this.settled; i < results.length; i++) {
      const item = results[i]
      if (typeof item?.[0]?.transcript !== 'string') return 'Missing speech result · dictation stopped'
      const previous = this.pending.get(i)
      this.pending.delete(i)
      if (item.isFinal) this.settled = i + 1
      if (previous === null) {
        if (!item.isFinal) this.pending.set(i, null)
        continue
      }
      if (input.maxLength >= 0 && item[0].transcript.length > 2 * input.maxLength) {
        return 'Comment limit reached · dictation stopped'
      }
      const phrase = item[0].transcript.replace(/\r\n?/g, '\n')
      if (!phrase) {
        if (previous && !this.withdraw(previous, mode)) return 'No room to restore a selection'
        continue
      }
      const length = this.value.length
      const target = previous ??
        (mode === 'caret'
          ? selection(input)
          : mode === 'anchor'
          ? this.anchor
          : { from: length, to: length })
      const { from, to } = target
      const original = previous?.original ?? this.value.slice(from, to)
      const left = /\S/.test(this.value.charAt(from - 1)) && /^[^\s.,?!:;]/.test(phrase)
      const right = /[\p{L}\p{N}]/u.test(this.value.charAt(to)) && /\S$/.test(phrase)
      const words = (left ? ' ' : '') + phrase + (right ? ' ' : '')
      const end = from + words.length
      const follow = mode === 'caret'
        ? !previous || (input.selectionStart === to && input.selectionEnd === to)
        : mode === 'anchor' && !previous && from < to &&
          input.selectionStart === from && input.selectionEnd === to
      if ((!previous || this.value.slice(from, to) !== words) && !this.replace(target, words, follow)) {
        return 'Comment limit reached · dictation stopped'
      }
      if (!item.isFinal) this.pending.set(i, { from, to: end, original })
    }
    return undefined
  }
}

/** Call stop() before reusing the editor for a different draft. */
export function dictation(
  $: (id: string) => HTMLElement,
  save: () => void,
  notify: (message: string) => void,
): { stop: () => void; readonly listening: boolean } {
  const browser = globalThis as { SpeechRecognition?: Engine; webkitSpeechRecognition?: Engine }
  const Recognition = browser.SpeechRecognition ?? browser.webkitSpeechRecognition
  const input = $('text') as HTMLTextAreaElement
  const mic = $('mic'), status = $('interim'), button = $('speechMode')
  let active: { rec: Recognizer; session: Session } | undefined
  let mode: Mode = 'caret'

  function report(session: Session) {
    const message = [...session.pending.values()].includes(null)
      ? 'Listening · keeping your edit to this phrase'
      : session.pending.size
      ? 'Listening · provisional text'
      : 'Listening…'
    if (status.textContent !== message) status.textContent = message
  }

  function change(next: Mode) {
    mode = next
    if (active && mode === 'anchor') active.session.anchor = selection(input)
    button.dataset['mode'] = mode
    button.innerHTML = glyph(mode)
    button.ariaLabel = button.title = 'Switch dictation mode · ' + modes[mode]
    if (active) status.textContent = modes[mode]
  }
  change('caret')
  // The position switch is offered only while dictation can use it.
  button.hidden = true
  button.onclick = () => change(mode === 'caret' ? 'anchor' : mode === 'anchor' ? 'append' : 'caret')
  input.addEventListener('beforeinput', () => {
    if (active) active.session.before = selection(input)
  })
  input.addEventListener('input', () => {
    if (!active) return
    active.session.edited()
    report(active.session)
  })
  input.addEventListener('compositionstart', () => {
    if (active) stop('Keyboard composition · dictation stopped')
  })

  function finish(message?: string) {
    active = undefined
    button.hidden = true
    mic.ariaPressed = 'false'
    mic.ariaLabel = mic.title = 'Dictate'
    status.hidden = true
    save()
    if (message) notify(message)
  }

  function stop(message?: string) {
    $('voice').hidden = true
    if (!active) return
    const { rec } = active
    finish(message)
    rec.abort()
  }

  mic.onclick = () => {
    if (active) {
      status.textContent = 'Finishing…'
      active.rec.stop()
      return
    }
    $('voice').hidden = !$('voice').hidden
    $('startVoice').hidden = !Recognition
    const disclosure = $('voice').querySelector('p')
    if (disclosure) {
      disclosure.textContent = Recognition
        ? 'Your browser may send audio to its speech provider. You can edit the transcript before posting.'
        : 'Use system dictation in the comment field. Browser speech is unavailable here.'
    }
  }
  $('dismissVoice').onclick = () => {
    stop()
    input.focus()
  }

  $('startVoice').onclick = () => {
    if (!Recognition || active || input.readOnly) return
    $('voice').hidden = true
    input.focus()
    try {
      const rec = new Recognition()
      const session = new Session(input)
      active = { rec, session }
      button.hidden = false
      rec.continuous = rec.interimResults = true
      rec.lang = navigator.language
      mic.ariaPressed = 'true'
      mic.ariaLabel = mic.title = 'Stop dictation'
      status.hidden = false
      status.textContent = 'Starting…'
      save()
      rec.onstart = () => {
        if (active?.rec === rec) status.textContent = 'Listening · ' + modes[mode]
      }
      rec.onresult = ({ results }) => {
        if (active?.rec !== rec) return
        const before = session.value
        const failure = session.result(results, mode)
        if (failure) return stop(failure)
        report(session)
        if (before !== session.value) save()
      }
      rec.onend = () => {
        if (active?.rec === rec) finish()
      }
      rec.onerror = (e) => {
        if (active?.rec === rec) finish('Dictation unavailable · ' + e.error + ' · Try system dictation')
      }
      rec.start()
    } catch {
      finish('Could not start dictation · Try system dictation')
    }
  }
  return {
    stop,
    get listening() {
      return !!active
    },
  }
}
