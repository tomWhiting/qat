import { Playback, Recorder } from './walkthrough.ts'

export type Cue = { text: string; question?: string }

// Accept only own, serialisable fields. In particular a missing question
// must not pick up an inherited value during playback.
function field(cue: object, name: string, max: number) {
  const descriptor = Object.getOwnPropertyDescriptor(cue, name)
  const value: unknown = descriptor?.value
  return descriptor?.enumerable && typeof value === 'string' && value.length <= max && !!value.trim()
}

export function validWalk(value: unknown, count: number): value is Cue[] {
  if (!Array.isArray(value) || value.length !== count || count < 1 || count > 32) return false
  for (let index = 0; index < count; index++) {
    const cue: unknown = Object.getOwnPropertyDescriptor(value, index)?.value
    if (!cue || typeof cue !== 'object' || Array.isArray(cue) || !field(cue, 'text', 4096)) return false
    const asks = 'question' in cue
    if (Reflect.ownKeys(cue).length !== (asks ? 2 : 1) || (asks && !field(cue, 'question', 1024))) {
      return false
    }
  }
  return Reflect.ownKeys(value).length === count + 1 // indices plus length
}

export function validAnswer(value: unknown, parentWalk: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 &&
    Array.isArray(parentWalk) && validWalk(parentWalk, parentWalk.length) &&
    value < parentWalk.length && !!parentWalk[value]?.question
}

// The room pins an ordered target list per immutable post. Resolve part
// against that list, preserving repetitions, whole pages and long mark IDs.
export function makeWalk(
  notes: readonly Cue[],
  targets: readonly { key: string; version: string; id?: string | null }[],
  id: string,
): Playback {
  if (!validWalk(notes, targets.length)) throw new RangeError('Expected one cue per mark')
  const origin = 'local'
  const walk = new Recorder({ origin, item: id, revision: '1' })
  for (const [index, cue] of notes.entries()) {
    const mark = targets[index]
    if (!mark) throw new RangeError('Missing walkthrough mark')
    walk.add(
      {
        ...cue,
        id: id + '/' + index,
        target: {
          origin,
          item: mark.key,
          revision: mark.version,
          kind: 'component',
          part: String(index),
        },
      },
      'manual',
      'staged',
    )
  }
  return new Playback(walk.release())
}
