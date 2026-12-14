import { chooseVoice, type ReadingOptions } from './voice-settings.ts'
// Dictation and on-device reading for the smaller text fields of a panel.
// At rest a bare microphone sits just below the focused field's lower right
// corner and stays there. Other controls open to its left only while they
// apply: Start with the disclosure, the position control while listening,
// reading while text is selected. Only final speech results are inserted,
// at the cursor, at a fixed point or at the end, so a revised phrase can
// never overwrite an edit. Every change raises `input`. Live caption
// editors own their own speech.
import { type Mode, modes } from './dictation.ts'
import { glyph } from './glyph.ts'
import { privateVoice } from './private-voice.ts'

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
type Field = HTMLInputElement | HTMLTextAreaElement
type Range = { from: number; to: number }

const audio = 'Your browser may send audio to its speech provider.'

function eligible(node: EventTarget | null): Field | undefined {
  if (node instanceof Element && node.closest('[data-live-caption]')) return undefined
  if (node instanceof HTMLTextAreaElement) {
    return node.id === 'text' || node.readOnly || node.disabled ? undefined : node
  }
  if (node instanceof HTMLInputElement) {
    return /^(text|search)$/.test(node.type) && !node.readOnly && !node.disabled ? node : undefined
  }
  return undefined
}

// With a range the keyboard selection stays where the writer left it.
// Returns the offset after the inserted words, or -1 at the field limit.
function insert(field: Field, spoken: string, at?: Range): number {
  const phrase = field instanceof HTMLInputElement ? spoken.replace(/\s*[\r\n]+\s*/g, ' ') : spoken
  const value = field.value
  const from = Math.min(at ? at.from : field.selectionStart ?? value.length, value.length)
  const to = Math.min(Math.max(at ? at.to : field.selectionEnd ?? from, from), value.length)
  const left = /\S/.test(value.charAt(from - 1)) && /^[^\s.,?!:;]/.test(phrase)
  const right = /[\p{L}\p{N}]/u.test(value.charAt(to)) && /\S$/.test(phrase)
  const words = (left ? ' ' : '') + phrase + (right ? ' ' : '')
  if (field.maxLength >= 0 && value.length - (to - from) + words.length > field.maxLength) {
    return -1
  }
  field.setRangeText(words, from, to, at ? 'preserve' : 'end')
  return from + words.length
}

/**
 * The host's `stop` runs before this module listens or speaks. Reading a
 * selection aloud is offered only while the host's `reads` allows it.
 */
export function fields(
  root: HTMLElement,
  notify: (s: string) => void,
  stop: () => void,
  reads: () => boolean = () => true,
  settings?: ReadingOptions,
): { stop(): void; readonly listening: boolean } {
  const browser = globalThis as { SpeechRecognition?: Engine; webkitSpeechRecognition?: Engine }
  const Recognition = browser.SpeechRecognition ?? browser.webkitSpeechRecognition
  const synth: SpeechSynthesis | undefined = globalThis.speechSynthesis

  const strip = document.createElement('div')
  strip.className = 'field-tools'
  strip.hidden = true
  strip.setAttribute('role', 'group')
  strip.setAttribute('aria-label', 'Speech for this field')
  const note = document.createElement('span')
  note.className = 'field-note'
  note.setAttribute('role', 'status')
  const begin = document.createElement('button')
  begin.textContent = 'Start'
  begin.className = 'field-start'
  begin.hidden = true
  const mic = document.createElement('button')
  const where = document.createElement('button')
  where.className = 'field-where'
  const read = document.createElement('button')
  for (const button of [begin, read, where, mic]) button.type = 'button'
  // The microphone is last so that it never moves as the others come and go.
  strip.append(note, begin, read, where, mic)

  let field: Field | undefined
  let active: Pick<Recognizer, 'stop' | 'abort'> | undefined
  let speaking: SpeechSynthesisUtterance | undefined
  let mode: Mode = 'caret'
  let anchor: Range | undefined
  let seen = ''
  const ears = document.documentElement.dataset.voicecorePort
  const endpoint = () => field?.closest('#walkView') ? ears : undefined
  const disclosure = () =>
    endpoint() === undefined ? audio : 'Audio to local Voicecore · port ' + ears

  function place() {
    if (!field || strip.hidden) return
    // Below the field's lower right corner, or above it when there is no room.
    const host = strip.offsetParent instanceof HTMLElement ? strip.offsetParent : root
    const box = host.getBoundingClientRect(), at = field.getBoundingClientRect()
    const below = at.bottom + 2
    const fits = below + strip.offsetHeight <= Math.min(box.bottom, innerHeight)
    const top = fits ? below : at.top - strip.offsetHeight - 2
    const left = Math.max(box.left + 4, at.right - strip.offsetWidth)
    strip.style.top = top - box.top - host.clientTop + host.scrollTop + 'px'
    strip.style.left = left - box.left - host.clientLeft + host.scrollLeft + 'px'
  }
  function selected(): boolean {
    return !!field && (field.selectionStart ?? 0) < (field.selectionEnd ?? 0)
  }
  function range(target: Field): Range {
    const from = target.selectionStart ?? target.value.length
    return { from, to: target.selectionEnd ?? from }
  }
  // One pass over the field per keyboard edit keeps the fixed point beside
  // the same words. An edit across the point leaves it after that edit.
  function follow(now: string) {
    if (anchor && now !== seen) {
      const limit = Math.min(seen.length, now.length)
      let head = 0, tail = 0
      while (head < limit && seen.charCodeAt(head) === now.charCodeAt(head)) head++
      while (
        tail < limit - head &&
        seen.charCodeAt(seen.length - 1 - tail) === now.charCodeAt(now.length - 1 - tail)
      ) tail++
      const was = seen.length - tail, is = now.length - tail
      const move = (at: number) => at <= head ? at : at >= was ? at + is - was : is
      anchor = { from: move(anchor.from), to: move(anchor.to) }
    }
    seen = now
  }
  function hear(target: Field, words: string): boolean {
    const end = target.value.length
    const at = mode === 'append' ? { from: end, to: end } : mode === 'anchor' ? anchor : undefined
    const next = insert(target, words, at)
    if (next < 0) return false
    if (mode === 'anchor') anchor = { from: next, to: next }
    seen = target.value
    target.dispatchEvent(new Event('input', { bubbles: true }))
    return true
  }
  function paint(text = '') {
    // Rest shows the microphone alone and draws no surface behind it.
    strip.dataset.state = active ? 'live' : text ? 'note' : 'rest'
    where.hidden = !active
    where.dataset.mode = mode
    where.innerHTML = glyph(mode)
    where.ariaLabel = where.title = 'Switch dictation mode · ' + modes[mode]
    read.hidden = !!field?.closest('#walkView') || !!active ||
      !(speaking || (selected() && reads()))
    mic.innerHTML = glyph(active ? 'stop' : 'mic')
    mic.ariaPressed = String(!!active)
    mic.ariaLabel = mic.title = active ? 'Stop dictation' : 'Dictate into this field'
    read.innerHTML = glyph(speaking ? 'stop' : 'listen')
    read.ariaPressed = String(!!speaking)
    read.ariaLabel = read.title = speaking ? 'Stop reading' : 'Read aloud on this device'
    begin.hidden = text !== disclosure()
    note.textContent = text
    // A control that goes away while focused hands focus back to the field.
    const held = document.activeElement
    if (held instanceof HTMLElement && held.hidden && strip.contains(held)) (field ?? mic).focus()
    place()
  }
  function halt(message?: string) {
    const rec = active, voice = speaking
    active = speaking = undefined
    if (rec) rec.abort()
    if (voice) synth?.cancel()
    paint()
    if (message) notify(message)
  }
  function hide() {
    halt()
    strip.hidden = true
    field = undefined
  }

  mic.onclick = () => {
    if (active) {
      note.textContent = 'Finishing…'
      active.stop()
    } else if (!Recognition && endpoint() === undefined) {
      paint('Browser speech is unavailable here. Use system dictation.')
    } else paint(begin.hidden ? disclosure() : '')
  }
  begin.onclick = () => {
    const target = field
    const port = endpoint()
    if (!target || active || begin.hidden || note.textContent !== disclosure()) return
    stop()
    halt()
    target.focus()
    anchor = mode === 'anchor' ? range(target) : undefined
    seen = target.value
    try {
      if (port !== undefined) {
        const rec = privateVoice(port, (words) => {
          if (active !== rec) return
          if (field !== target || !target.isConnected || target.readOnly || target.disabled) {
            return halt()
          }
          if (!hear(target, words)) return halt('Field limit reached · dictation stopped')
          place()
        }, () => {
          if (active === rec) paint('Listening locally…')
        }, (message) => {
          if (active === rec) halt(message)
        })
        active = rec
        paint('Connecting to Voicecore…')
        return
      }
      if (!Recognition) return
      const rec = new Recognition()
      let settled = 0
      active = rec
      rec.continuous = true
      rec.interimResults = false
      rec.lang = navigator.language
      paint('Starting…')
      rec.onstart = () => {
        if (active === rec) note.textContent = 'Listening…'
      }
      rec.onresult = ({ results }) => {
        if (active !== rec) return
        if (field !== target || !target.isConnected || target.readOnly) return halt()
        if (results.length - settled > 64) {
          return halt('Too many speech updates · dictation stopped')
        }
        for (; settled < results.length; settled++) {
          const item = results[settled]
          if (!item?.isFinal) break
          const words = item[0].transcript
          if (words && !hear(target, words)) {
            return halt('Field limit reached · dictation stopped')
          }
        }
        place()
      }
      rec.onend = () => {
        if (active === rec) halt()
      }
      rec.onerror = (event) => {
        if (active === rec) {
          halt('Dictation unavailable · ' + event.error + ' · Try system dictation')
        }
      }
      rec.start()
    } catch {
      halt('Could not start dictation · Try system dictation')
    }
  }
  where.onclick = () => {
    if (!active || !field) return
    mode = mode === 'caret' ? 'anchor' : mode === 'anchor' ? 'append' : 'caret'
    anchor = mode === 'anchor' ? range(field) : undefined
    seen = field.value
    const text = note.textContent
    paint()
    note.textContent = text
  }
  read.onclick = () => {
    if (speaking || read.hidden) return halt()
    const target = field
    if (!target) return
    stop()
    halt()
    const from = target.selectionStart ?? 0, to = target.selectionEnd ?? 0
    const text = target.value.slice(from, to).trim()
    if (!text) return
    const voices = synth?.getVoices().filter((voice) => voice.localService) ?? []
    const language = navigator.language.slice(0, 2)
    const voice = chooseVoice(voices, settings?.uri ?? '', language) ??
      (!settings?.uri ? voices[0] : undefined)
    // Without an on-device voice nothing is spoken, so no text leaves.
    if (!synth || !voice) return paint('No on-device voice here · nothing was sent')
    const utterance = new SpeechSynthesisUtterance(text)
    utterance.rate = settings?.rate ?? 1
    utterance.voice = voice
    utterance.lang = voice.lang
    utterance.onend = utterance.onerror = () => {
      if (speaking !== utterance) return
      speaking = undefined
      paint()
    }
    speaking = utterance
    paint('Reading on this device')
    synth.speak(utterance)
  }

  // Pointer use keeps the caret in the field. Tab reaches the strip next.
  strip.addEventListener('mousedown', (event) => event.preventDefault())
  document.addEventListener('visibilitychange', () => {
    if (document.hidden && active) halt()
  })
  globalThis.addEventListener('pagehide', () => halt())
  // Reading is offered only for a selection, and never while listening.
  document.addEventListener('selectionchange', () => {
    if (!field || active || speaking || field.closest('#walkView')) return
    const hidden = !(selected() && reads())
    if (read.hidden === hidden) return
    read.hidden = hidden
    place()
  })
  root.addEventListener('focusin', (event) => {
    const next = eligible(event.target)
    if (next === field || (!next && event.target instanceof Node && strip.contains(event.target))) {
      return
    }
    hide()
    if (!next) return
    field = next
    next.after(strip)
    strip.hidden = false
    synth?.getVoices()
    paint()
  })
  root.addEventListener('focusout', (event) => {
    const next = event.relatedTarget
    if (next instanceof Node && (next === field || strip.contains(next))) return
    hide()
  })
  root.addEventListener('input', (event) => {
    if (event.target !== field) return
    if (active) follow(field.value)
    place()
  })
  root.addEventListener('keydown', (event) => {
    if (event.code !== 'Escape' || !field || !(active || speaking || !begin.hidden)) return
    event.preventDefault()
    event.stopPropagation()
    const back = field
    halt()
    back.focus()
  })

  return {
    stop: () => halt(),
    get listening() {
      return !!active
    },
  }
}
