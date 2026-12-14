// Voicecore speech::Rendered, Timed and Outcome projected by the local host.
// frame.samples is the mono slice length. PCM and the playback clock stay
// with the host. This is a typed callback boundary, not a socket protocol.
import type { Playback, Step } from './walkthrough.ts'

export type VoiceRequest = Readonly<{ token: symbol; text: string }>
export type VoiceTiming = Readonly<{
  word: string
  start_ms: number
  end_ms: number
  is_word: boolean
  estimated: boolean
}>
export type VoiceChunk = Readonly<{
  index: number
  sentence: number
  text: string
  frame: Readonly<{ at: number; rate: number; samples: number }>
  timings: readonly VoiceTiming[]
}>
export type VoiceOutcome = Readonly<{
  ending: 'Complete' | 'Cancelled'
  delivered: Readonly<{ chunks: number; samples: number }>
}>

// Half-open UTF-16 offsets in the immutable step text. Timing remains
// relative to frame.at in the voice's original sample clock.
export type VoiceCue = Readonly<{
  at: Step['at']
  target: Step['target']
  start: number
  end: number
  precision: 'word' | 'chunk'
  frame: VoiceChunk['frame']
  timing: VoiceTiming | null
}>

type Mark = { start: number; end: number; timing: VoiceTiming; first: number; past: number }
type Chunk = {
  start: number
  end: number
  sentence: number
  frame: VoiceChunk['frame']
  marks: Mark[]
}

function uint(n: number) {
  return Number.isInteger(n) && n >= 0 && n <= 0xffff_ffff
}

function skip(text: string, at: number) {
  while (at < text.length && /\p{White_Space}/u.test(text.charAt(at))) at++
  return at
}

// AsWritten may trim or collapse whitespace during chunking. Consume every
// timed item exactly once in both texts. Never search ahead for a match.
function align(source: string, offset: number, chunk: VoiceChunk): Chunk | undefined {
  const { frame, text, timings, sentence } = chunk
  if (
    typeof text !== 'string' || text.length > 4096 || !Array.isArray(timings) ||
    !timings.length || timings.length > text.length
  ) return
  const start = skip(source, offset)
  let end = start
  let local = 0
  let last = 0
  const marks: Mark[] = []
  // Floor each edge independently on the native clock. The duration
  // check below bounds ms * rate by samples * 1000 + rate (safe integers).
  const sample = (ms: number) => frame.at + Math.floor(ms * frame.rate / 1000)
  for (const item of timings) {
    if (!item) return
    const { word, start_ms, end_ms, is_word, estimated } = item
    if (
      typeof word !== 'string' || !word || word.length > text.length ||
      /[\p{White_Space}\uD800-\uDFFF]/u.test(word) ||
      typeof is_word !== 'boolean' || typeof estimated !== 'boolean' ||
      !uint(start_ms) || !uint(end_ms) || start_ms < last || end_ms < start_ms ||
      end_ms > Math.ceil(frame.samples * 1000 / frame.rate)
    ) return
    const from = skip(source, end)
    local = skip(text, local)
    if (!source.startsWith(word, from) || !text.startsWith(word, local)) return
    local += word.length
    end = from + word.length
    last = end_ms
    const timing = Object.freeze({ word, start_ms, end_ms, is_word, estimated })
    marks.push({ start: from, end, timing, first: sample(start_ms), past: sample(end_ms) })
  }
  if (skip(text, local) !== text.length) return
  const { at, rate, samples } = frame
  return { start, end, sentence, frame: Object.freeze({ at, rate, samples }), marks }
}

// One adapter per Playback. The host starts, seeks and pauses on Playback,
// binds the token once per render, and retires its own sink on interruption.
export class WalkVoice {
  readonly #player: Playback
  readonly #chunks: Chunk[] = []
  #token: symbol | undefined
  #samples = 0
  #complete = false

  constructor(player: Playback) {
    this.#player = player
  }

  request(): VoiceRequest | undefined {
    const token = this.#player.pending
    if (token === this.#token) return
    this.#token = token
    this.#chunks.length = 0
    this.#samples = 0
    this.#complete = false
    return token ? Object.freeze({ token, text: this.#player.current.text }) : undefined
  }

  #active(token: symbol) {
    return token !== undefined && token === this.#token && token === this.#player.pending
  }

  // A failed current render stops on its step. Stale callbacks do nothing.
  fail(token: symbol): boolean {
    if (!this.#active(token)) return false
    this.#player.pause()
    this.#chunks.length = 0
    return true
  }

  chunk(token: symbol, rendered: VoiceChunk): boolean {
    if (!this.#active(token) || this.#complete) return false
    const prior = this.#chunks.at(-1)
    const frame = rendered?.frame
    if (
      frame && rendered.index === this.#chunks.length &&
      (prior
        ? rendered.sentence === prior.sentence || rendered.sentence === prior.sentence + 1
        : rendered.sentence === 0) &&
      uint(frame.rate) && frame.rate > 0 && (!prior || prior.frame.rate === frame.rate) &&
      frame.at === this.#samples && uint(frame.samples) && frame.samples > 0
    ) {
      // Each retained mark consumes at least one of Recorder's 4096 text units.
      const chunk = align(this.#player.current.text, prior?.end ?? 0, rendered)
      if (chunk) {
        this.#chunks.push(chunk)
        this.#samples += chunk.frame.samples
        return true
      }
    }
    this.fail(token)
    return false
  }

  finish(token: symbol, outcome: VoiceOutcome): boolean {
    if (!this.#active(token) || this.#complete) return false
    const source = this.#player.current.text
    const last = this.#chunks.at(-1)
    if (
      !last || outcome?.ending !== 'Complete' ||
      outcome.delivered?.chunks !== this.#chunks.length ||
      outcome.delivered.samples !== this.#samples || skip(source, last.end) !== source.length
    ) {
      this.fail(token)
      return false
    }
    this.#complete = true
    return true
  }

  // Query the sample at the speaker relative to this render's start.
  // The host subtracts the render base, never the chunk origin.
  cue(token: symbol, sample: number): VoiceCue | undefined {
    if (
      !this.#active(token) || !Number.isSafeInteger(sample) || sample < 0 || sample >= this.#samples
    ) return
    const chunk = this.#chunks.find(({ frame }) => sample < frame.at + frame.samples)
    if (!chunk) return
    const { frame } = chunk
    const mark = chunk.marks.find(({ first, past }) => first <= sample && sample < past)
    const timing = mark?.timing ?? null
    const precise = mark && timing?.is_word && !timing.estimated
    const { start, end } = precise ? mark : chunk
    const { at, target } = this.#player.current
    return { at, target, start, end, precision: precise ? 'word' : 'chunk', frame, timing }
  }

  // Rendering the final sample and hearing it are separate events.
  drained(token: symbol, playedSamples: number): boolean {
    if (!this.#active(token) || !this.#complete || playedSamples !== this.#samples) return false
    this.#chunks.length = 0
    return this.#player.complete(token)
  }
}
