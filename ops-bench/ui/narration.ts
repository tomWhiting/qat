// Which recogniser may narrate a walkthrough, and how browser speech
// reaches the same Transcript as local Voicecore. A configured Voicecore
// port is always preferred. Browser speech is offered only when no port was
// configured, and only after the reviewer has read where audio may go. No
// choice here opens a microphone, a socket or a recogniser by itself.
import type { Transcript } from './capture.ts'
import type { Target } from './collection.ts'

export type Narration =
  // The operator configured private local speech. Never offer another
  // recogniser here, not even after a failure.
  | { kind: 'local'; port: string }
  // No port. The browser exposes Web Speech, which may use a remote provider.
  | { kind: 'browser' }
  // No port and no Web Speech. Typing and marking still work.
  | { kind: 'none' }

export function narration(port: string | undefined, supported: boolean): Narration {
  if (port) return { kind: 'local', port }
  return supported ? { kind: 'browser' } : { kind: 'none' }
}

// idle → consent shows the disclosure. Only a second, separate activation
// starts. failed keeps its reason until the reviewer asks again.
export type Phase = 'idle' | 'consent' | 'opening' | 'listening' | 'failed'

export const disclosure =
  'Browser dictation · your browser may send audio to its speech provider. ' +
  'Words stay editable here and nothing is posted.'

/**
 * What one press of the walkthrough microphone does in a room without
 * Voicecore. `detail` is the click count. The second click of a double
 * click is never consent, since the disclosure has not been read.
 */
export function press(phase: Phase, detail: number): 'disclose' | 'start' | 'stop' | 'none' {
  if (phase === 'opening' || phase === 'listening') return 'stop'
  if (phase === 'consent') return detail > 1 ? 'none' : 'start'
  return 'disclose'
}

// state is the short line beside the mic, title its explanation and note
// a persistent status line that replaces the step summary until resolved.
export type Labels = { state: string; title: string; mic: string; hidden: boolean; note: string }

/** Text for each state. Absent, unsupported and failed stay distinct. */
export function labels(choice: Narration, phase: Phase, reason = ''): Labels {
  if (choice.kind === 'local') {
    const title = 'Local Voicecore · ' + choice.port
    return { state: 'Notes · mic off', title, mic: 'Start local mic', hidden: false, note: '' }
  }
  if (choice.kind === 'none') {
    return {
      state: 'Notes · no dictation here',
      title: 'This browser has no speech recognition and local Voicecore is not set up. ' +
        'Type captions and mark as you go.',
      mic: 'Start local mic',
      hidden: true,
      note: '',
    }
  }
  const setup = 'Local Voicecore not set up'
  if (phase === 'failed') {
    const why = reason || 'Browser dictation stopped'
    return {
      state: 'Notes · browser dictation failed',
      title: why,
      mic: 'Browser dictation…',
      hidden: false,
      note: why + ' · your words are kept',
    }
  }
  if (phase === 'consent') {
    return {
      state: 'Notes · mic off',
      title: 'Audio may go to the browser provider',
      mic: 'Start browser dictation',
      hidden: false,
      note: disclosure,
    }
  }
  if (phase === 'opening' || phase === 'listening') {
    const title = 'Browser dictation · audio may go to the browser provider'
    return {
      state: 'Browser dictation',
      title,
      mic: 'Stop browser dictation',
      hidden: false,
      note: '',
    }
  }
  return {
    state: 'Notes · mic off',
    title: setup,
    mic: 'Browser dictation…',
    hidden: false,
    note: '',
  }
}

/** The subset of Web Speech results read here. */
export interface Results {
  readonly length: number
  readonly [index: number]: { isFinal: boolean; 0: { transcript: string } } | undefined
}

export type Outcome = { changed: boolean; failure?: string; warning?: string }
type Insert = (target: Target, original: string, words: string) => string | undefined

/**
 * One browser recogniser session within a walkthrough. Each new start gets
 * a new instance with its own result index. After close or fail, late
 * events from that recogniser change nothing.
 */
export class BrowserTake {
  private readonly script: Transcript
  private settled = 0
  private closed = false

  constructor(script: Transcript) {
    this.script = script
  }

  get open() {
    return !this.closed
  }

  /**
   * Browser speech carries no word timing. Each final is a single phrase,
   * placed where its provisional words appeared, otherwise at the mark
   * current when it arrived (or when the mic was stopped).
   */
  results(results: Results, received: number, stopped?: number, insert?: Insert): Outcome {
    if (this.closed) return { changed: false }
    if (results.length - this.settled > 64) {
      return { changed: this.close(), failure: 'Too many speech updates · dictation stopped' }
    }
    let changed = false, warning: string | undefined
    let tail = ''
    for (let i = this.settled; i < results.length; i++) {
      const item = results[i]
      const text = item?.[0]?.transcript
      if (!item || typeof text !== 'string') {
        return {
          changed: this.close() || changed,
          failure: 'Missing speech result · dictation stopped',
        }
      }
      if (tail.length + text.length + Number(!!tail) > 65536) {
        return { changed: this.close() || changed, failure: 'Speech update too long' }
      }
      if (item.isFinal && !tail) {
        this.settled = i + 1
        if (!text.trim()) continue
        // A final always supersedes the provisional words before it.
        warning = this.script.settle({ text }, received, stopped, insert) ?? warning
        changed = true
        if (warning) break
      } else tail += (tail && !/\s$/.test(tail) && !/^\s/.test(text) ? ' ' : '') + text
    }
    if (!warning) changed = this.script.interim(tail) || changed
    return warning ? { changed, warning } : { changed }
  }

  /**
   * End, failure or abort. Provisional words that never became final stay
   * visible and reach Review as unconfirmed, never as a caption.
   */
  close(): boolean {
    if (this.closed) return false
    this.closed = true
    return this.script.hold()
  }
}

export interface Recognizer {
  lang: string
  continuous: boolean
  interimResults: boolean
  onstart: (() => void) | null
  onresult: ((event: { results: Results }) => void) | null
  onerror: ((event: { error: string }) => void) | null
  onend: (() => void) | null
  start(): void
  stop(): void
  abort(): void
}
export type Engine = new () => Recognizer

/** The page's Web Speech constructor, if any. Reading it requests nothing. */
export function engine(scope: object): Engine | undefined {
  const s = scope as { SpeechRecognition?: Engine; webkitSpeechRecognition?: Engine }
  return s.SpeechRecognition ?? s.webkitSpeechRecognition
}

const reasons: Record<string, string> = {
  'not-allowed': 'Microphone blocked for this page · check site and system access',
  'service-not-allowed': 'The browser refused its speech service here',
  'audio-capture': 'No readable microphone input',
  'network': 'The browser speech provider could not be reached',
  'no-speech': 'No speech heard',
  'language-not-supported': 'Browser speech does not support this language',
}
/** A bounded reason per Web Speech error code. Unknown codes are not echoed raw. */
export function reasonFor(error: unknown): string {
  if (typeof error === 'string' && Object.hasOwn(reasons, error)) return reasons[error]!
  return typeof error === 'string' && /^[a-z-]{1,40}$/.test(error)
    ? 'Browser dictation failed · ' + error
    : 'Browser dictation failed'
}

export type Hooks = {
  now(): number
  stopped(): number | undefined
  insert?: Insert
  started(): void
  update(outcome: Outcome): void
  ended(failure?: string): void
}

/**
 * Start one browser recogniser for a walkthrough take. Called only after
 * the reviewer chose it. ended() fires at most once, and nothing reaches
 * the transcript afterwards. abort() is silent, for discard and unload.
 */
export function browserSpeech(
  Engine: Engine,
  script: Transcript,
  lang: string,
  hooks: Hooks,
  finishMs = 10_000,
): { stop(): void; abort(): void } {
  const take = new BrowserTake(script)
  const rec = new Engine()
  let done = false
  let timer: ReturnType<typeof setTimeout> | undefined
  function end(failure?: string) {
    if (done) return
    done = true
    clearTimeout(timer)
    take.close()
    hooks.ended(failure)
  }
  rec.continuous = rec.interimResults = true
  rec.lang = lang
  rec.onstart = () => {
    if (!done) hooks.started()
  }
  rec.onresult = ({ results }) => {
    if (done) return
    const outcome = take.results(results, hooks.now(), hooks.stopped(), hooks.insert)
    if (outcome.failure) {
      end(outcome.failure)
      return rec.abort()
    }
    hooks.update(outcome)
  }
  rec.onerror = ({ error }) => end(reasonFor(error))
  rec.onend = () => end()
  try {
    rec.start()
  } catch (error) {
    done = true
    take.close()
    throw error
  }
  return {
    stop() {
      if (done || timer !== undefined) return
      // A recogniser that never ends must not hold Review open.
      timer = setTimeout(() => {
        end('Browser dictation did not finish · unconfirmed words kept')
        rec.abort()
      }, finishMs)
      rec.stop()
    },
    abort() {
      if (done) return
      done = true
      clearTimeout(timer)
      take.close()
      rec.abort()
    },
  }
}
