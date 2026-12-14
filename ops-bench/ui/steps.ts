import { Playback, type Reading, Recorder, validReadings } from './walkthrough.ts'

export type Cue = { text: string; question?: string; group?: string; readings?: Reading[] }

// The editor moves pinned targets and their cues together. Rewrite each
// citation once, including repeated references and cycles in the move.
export function remapLinks(text: string, oldToNew: readonly number[]): string {
  return text.replace(
    /\[([^\[\]\n]+)\]\(#([1-9]\d*)\)/g,
    (token, words: string, id: string) => {
      const next = oldToNew[Number(id) - 1]
      if (next === -1) return words
      return next !== undefined && Number.isInteger(next) && next >= 0 && next < oldToNew.length
        ? '[' + words + '](#' + (next + 1) + ')'
        : token
    },
  )
}

// Accept only own, serialisable fields. In particular a missing question
// must not pick up an inherited value during playback.
function field(cue: object, name: string, max: number) {
  const descriptor = Object.getOwnPropertyDescriptor(cue, name)
  const value: unknown = descriptor?.value
  return descriptor?.enumerable && typeof value === 'string' && value.length <= max &&
    !!value.trim()
}

export function validWalk(value: unknown, count: number): value is Cue[] {
  if (!Array.isArray(value) || value.length !== count || count < 1 || count > 32) return false
  for (let index = 0; index < count; index++) {
    const cue: unknown = Object.getOwnPropertyDescriptor(value, index)?.value
    if (!cue || typeof cue !== 'object' || Array.isArray(cue) || !field(cue, 'text', 4096)) {
      return false
    }
    const asks = 'question' in cue
    const grouped = 'group' in cue
    if (asks && !field(cue, 'question', 1024)) return false
    if (grouped && !field(cue, 'group', 80)) return false
    const labelled = 'readings' in cue
    if (labelled) {
      const labels = Object.getOwnPropertyDescriptor(cue, 'readings')
      if (
        !labels?.enumerable ||
        !validReadings(Object.getOwnPropertyDescriptor(cue, 'text')!.value, labels.value)
      ) return false
    }
    // Group names describe the presentation only. Raw timings, field
    // transcripts and snapshots are never part of a posted cue.
    if (Reflect.ownKeys(cue).length !== 1 + Number(asks) + Number(grouped) + Number(labelled)) {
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
