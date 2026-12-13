// One simulated review room supplies unique occurrence pins and an already
// authorised set of declarations in dependency order. Never derive a pin
// or a relationship from content, location, naming or save order.
type Contract = Readonly<{ inputs: string; state: string; host: string }>
type Part = Readonly<{ frame: string; contract: Contract }>
export type Version =
  & Readonly<{
    pin: string
    bytes: string
    parents: readonly string[]
    influence: readonly string[]
  }>
  & (Part | { frame?: never; contract?: never })

export class Lineage {
  readonly #versions = new Map<string, Version>()

  #get(pin: string) {
    const found = this.#versions.get(pin)
    if (!found) throw new RangeError('Unknown version')
    return found
  }

  add(version: Version) {
    const { pin, bytes, parents, influence, frame } = version
    if (this.#versions.has(pin)) throw new RangeError('Duplicate version')
    if (this.#versions.size === 128 || parents.length + influence.length > 8) {
      throw new RangeError('Declaration limit')
    }
    const part = frame !== undefined
    const fields = [pin, bytes]
    if (part) fields.push(frame, version.contract.inputs, version.contract.state, version.contract.host)
    if (fields.some((s) => !s?.trim() || s.length > 128)) throw new RangeError('Invalid field')
    if (part && this.#get(frame).frame !== undefined) throw new RangeError('Expected proposal')
    for (const parent of parents) {
      if ((this.#get(parent).frame !== undefined) !== part) throw new RangeError('Invalid parent')
    }
    for (const source of influence) this.#get(source)
    const entry = { pin, bytes, parents: [...parents], influence: [...influence] }
    if (part) {
      const { inputs, state, host } = version.contract
      this.#versions.set(pin, { ...entry, frame, contract: { inputs, state, host } })
    } else this.#versions.set(pin, entry)
  }

  influence(pin: string) {
    return [...this.#get(pin).influence]
  }

  // Keep all direct candidates in the selected frame, including a split.
  successors(pin: string, frame: string) {
    if (!this.#get(pin).frame) throw new RangeError('Expected component')
    if (this.#get(frame).frame) throw new RangeError('Expected proposal')
    return [...this.#versions.values()]
      .filter((v) => v.frame === frame && v.parents.includes(pin))
      .map((v) => v.pin)
  }

  history(pin: string, budget = 128) {
    if (!Number.isInteger(budget) || budget < 1) throw new RangeError('History incomplete')
    const seen = new Set([pin])
    for (const current of seen) {
      if (seen.size > budget) throw new RangeError('History incomplete')
      for (const parent of this.#get(current).parents) seen.add(parent)
    }
    return [...seen]
  }

  feedback(pin: string, comments: readonly { on: string; text: string }[]) {
    const history = new Set(this.history(pin))
    return comments.filter((comment) => history.has(comment.on))
  }

  // A preview describes one local substitution. It never edits the frame
  // or registers a synthetic historical build.
  tryPart(slot: string, substitute: string) {
    const current = this.#get(slot), candidate = this.#get(substitute)
    if (!current.contract || !candidate.contract) throw new RangeError('Expected component')
    for (const key of ['inputs', 'state', 'host'] as const) {
      if (current.contract[key] !== candidate.contract[key]) throw new RangeError('Incompatible ' + key)
    }
    return { kind: 'experiment', frame: current.frame, slot, substitute } as const
  }
}
