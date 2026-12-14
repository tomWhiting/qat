// Dictation and on-device reading for the smaller text fields of a panel.
// One quiet strip follows the focused field and sits outside its text box.
// Only final speech results are inserted, at the keyboard selection, so a
// revised phrase can never overwrite an edit. Every change raises `input`.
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

const audio = 'Your browser may send audio to its speech provider.'

function eligible(node: EventTarget | null): Field | undefined {
  if (node instanceof HTMLTextAreaElement) {
    return node.id === 'text' || node.readOnly || node.disabled ? undefined : node
  }
  if (node instanceof HTMLInputElement) {
    return /^(text|search)$/.test(node.type) && !node.readOnly && !node.disabled ? node : undefined
  }
  return undefined
}

function insert(field: Field, spoken: string): boolean {
  const phrase = field instanceof HTMLInputElement ? spoken.replace(/\s*[\r\n]+\s*/g, ' ') : spoken
  const value = field.value
  const from = field.selectionStart ?? value.length
  const to = field.selectionEnd ?? from
  const left = /\S/.test(value.charAt(from - 1)) && /^[^\s.,?!:;]/.test(phrase)
  const right = /[\p{L}\p{N}]/u.test(value.charAt(to)) && /\S$/.test(phrase)
  const words = (left ? ' ' : '') + phrase + (right ? ' ' : '')
  if (field.maxLength >= 0 && value.length - (to - from) + words.length > field.maxLength) {
    return false
  }
  field.setRangeText(words, from, to, 'end')
  field.dispatchEvent(new Event('input', { bubbles: true }))
  return true
}

/** The host's `stop` runs before this module listens or speaks. */
export function fields(
  root: HTMLElement,
  notify: (s: string) => void,
  stop: () => void,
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
  const read = document.createElement('button')
  for (const button of [begin, mic, read]) button.type = 'button'
  strip.append(note, begin, mic, read)

  let field: Field | undefined
  let active: Pick<Recognizer, 'stop' | 'abort'> | undefined
  let speaking: SpeechSynthesisUtterance | undefined
  const ears = document.documentElement.dataset.voicecorePort
  const endpoint = () => field?.closest('#walkView') ? ears : undefined
  const disclosure = () =>
    endpoint() === undefined ? audio : 'Audio to local Voicecore · port ' + ears

  function place() {
    if (!field || strip.hidden) return
    // Above the field's top edge, or below it when there is no room.
    const host = strip.offsetParent instanceof HTMLElement ? strip.offsetParent : root
    const box = host.getBoundingClientRect(), at = field.getBoundingClientRect()
    const above = at.top - strip.offsetHeight - 3
    const top = above >= Math.max(box.top, 0) ? above : at.bottom + 3
    const left = Math.max(box.left + 4, at.right - strip.offsetWidth)
    strip.style.top = top - box.top - host.clientTop + host.scrollTop + 'px'
    strip.style.left = left - box.left - host.clientLeft + host.scrollLeft + 'px'
  }
  function paint(text = '') {
    mic.innerHTML = glyph(active ? 'stop' : 'mic')
    mic.ariaPressed = String(!!active)
    mic.ariaLabel = mic.title = active ? 'Stop dictation' : 'Dictate into this field'
    read.innerHTML = glyph(speaking ? 'stop' : 'listen')
    read.ariaPressed = String(!!speaking)
    read.ariaLabel = read.title = speaking ? 'Stop reading' : 'Read aloud on this device'
    begin.hidden = text !== disclosure()
    note.textContent = text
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
    try {
      if (port !== undefined) {
        const rec = privateVoice(port, (words) => {
          if (active !== rec) return
          if (field !== target || !target.isConnected || target.readOnly || target.disabled) {
            return halt()
          }
          if (!insert(target, words)) return halt('Field limit reached · dictation stopped')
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
          if (words && !insert(target, words)) {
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
  read.onclick = () => {
    if (speaking) return halt()
    const target = field
    if (!target) return
    stop()
    halt()
    const from = target.selectionStart ?? 0, to = target.selectionEnd ?? 0
    const text = (from < to ? target.value.slice(from, to) : target.value).trim()
    if (!text) return paint('Nothing to read')
    const voices = synth?.getVoices().filter((voice) => voice.localService) ?? []
    const language = navigator.language.slice(0, 2)
    const voice = voices.find((item) => item.lang.slice(0, 2) === language) ?? voices[0]
    // Without an on-device voice nothing is spoken, so no text leaves.
    if (!synth || !voice) return paint('No on-device voice here · nothing was sent')
    const utterance = new SpeechSynthesisUtterance(text)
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
    if (event.target === field) place()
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
