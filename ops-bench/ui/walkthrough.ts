// B5 design probe. The host assigns unique immutable revisions, checks access
// and supplies settled events. No recording devices, wall clock or transport.
type Version = Readonly<{ origin: string; item: string; revision: string }>
type Address = Version & Readonly<{ id: string }>
type Target = Version & Readonly<{ kind: 'component' | 'service' | 'function'; part: string }>
type Capture = 'manual' | 'automatic'
// Authored annotations, never inferred identities. Offsets address the
// exact caption in the same UTF-16 units as textarea selections.
export type Reading = Readonly<{ start: number; end: number; speaker?: string; tone?: string }>
export function validReadings(text: string, items: unknown): items is Reading[] {
  if (
    !Array.isArray(items) || !items.length || items.length > 32 ||
    Reflect.ownKeys(items).length !== items.length + 1
  ) return false
  let previous = 0
  for (let i = 0; i < items.length; i++) {
    const item: unknown = Object.getOwnPropertyDescriptor(items, i)?.value
    if (!item || typeof item !== 'object' || Array.isArray(item)) return false
    const own = (key: string): unknown => {
      const d = Object.getOwnPropertyDescriptor(item, key)
      return d?.enumerable ? d.value : undefined
    }
    const start = own('start'), end = own('end')
    if (
      typeof start !== 'number' || typeof end !== 'number' || !Number.isInteger(start) ||
      !Number.isInteger(end) || start < previous || end <= start || end > text.length ||
      !text.slice(start, end).trim() || /[\uD800-\uDFFF]/u.test(text.slice(start, end))
    ) return false
    let labels = 0
    for (const key of ['speaker', 'tone']) {
      if (!(key in item)) continue
      const label = own(key)
      if (typeof label !== 'string' || !label.trim() || label.length > 80 || /[\r\n]/.test(label)) {
        return false
      }
      labels++
    }
    if (!labels || Reflect.ownKeys(item).length !== 2 + labels) return false
    previous = end
  }
  return true
}
export type Step = Readonly<{
  at: Address
  target: Target
  text: string
  group?: string
  readings?: readonly Reading[]
  criterion: Version | null
  question: string | null
  answers: Address | null
  capture: Capture
}>
type Note = {
  id: string
  target: Target
  text: string
  group?: string
  readings?: readonly Reading[]
  criterion?: Version
  question?: string
  answers?: Step
}
type Walkthrough = readonly [Step, ...Step[]]

function field(value: string, limit = 256) {
  if (value.length > limit || !value.trim()) throw new RangeError('Empty or oversized field')
  return value
}
function pin({ origin, item, revision }: Version) {
  return { origin: field(origin), item: field(item), revision: field(revision) }
}
function address(walk: Version, id: string): Address {
  return Object.freeze({ ...pin(walk), id: field(id) })
}

export class Recorder {
  readonly #walk: Version
  readonly #steps: Step[] = []

  constructor(walk: Version) {
    this.#walk = pin(walk)
  }

  // Returning a live step exposes only that step. Never issue a partial walk
  // whose order could reveal a withheld observation.
  add(note: Note, capture: Capture, delivery: 'staged' | 'live'): Step | undefined {
    if (Object.isFrozen(this.#steps)) throw new RangeError('Already released')
    if (this.#steps.length >= 64) throw new RangeError('Walkthrough full')
    if (this.#steps.some((step) => step.at.id === note.id)) throw new RangeError('Repeated step ID')
    const { target, answers } = note
    if (answers && !answers.question) throw new RangeError('Expected a question')
    if (note.readings && !validReadings(note.text, note.readings)) {
      throw new RangeError('Invalid caption labels')
    }
    const step = Object.freeze({
      at: address(this.#walk, note.id),
      target: Object.freeze({ ...pin(target), kind: target.kind, part: field(target.part) }),
      text: field(note.text, 4096),
      ...(note.group === undefined ? {} : { group: field(note.group, 80) }),
      ...(note.readings
        ? { readings: Object.freeze(note.readings.map((item) => Object.freeze({ ...item }))) }
        : {}),
      criterion: note.criterion ? Object.freeze(pin(note.criterion)) : null,
      question: note.question === undefined ? null : field(note.question, 1024),
      answers: answers ? address(answers.at, answers.at.id) : null,
      capture,
    })
    this.#steps.push(step)
    return delivery === 'live' ? step : undefined
  }

  // Explicit release gives the final order including live steps at their
  // original addresses. Receivers can recognise them without text matching.
  release(): Walkthrough {
    const [first, ...rest] = this.#steps
    if (!first) throw new RangeError('Empty walkthrough')
    Object.freeze(this.#steps)
    return Object.freeze([first, ...rest])
  }
}

// Each utterance has a local, single-use completion token. Autoplay stops
// upon reaching a question. Explicit play continues, or seek steps by hand.
export class Playback {
  readonly #steps: Walkthrough
  #current: Step
  #next = 1
  #pending: symbol | undefined

  constructor(steps: Walkthrough) {
    this.#steps = steps
    this.#current = steps[0]
  }

  get current(): Step {
    return this.#current
  }
  get pending() {
    return this.#pending
  }
  play() {
    this.#pending = Symbol()
    return this.#pending
  }
  pause() {
    this.#pending = undefined
  }
  seek(index: number) {
    const step = this.#steps[index]
    if (!Number.isInteger(index) || !step) throw new RangeError('Unknown step')
    this.pause()
    this.#current = step
    this.#next = index + 1
  }
  complete(token: symbol) {
    if (!this.#pending || token !== this.#pending) return false
    if (this.#next === this.#steps.length) this.pause()
    else {
      this.seek(this.#next)
      if (!this.current.question) this.play()
    }
    return true
  }
}
