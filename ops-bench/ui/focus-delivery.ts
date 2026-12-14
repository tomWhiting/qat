// E11 synthetic client. The trusted host signals each policy change locally.
// The wire carries neither permissions nor a client generation.
type Focus = 'tools' | 'philosophy'
type Basis = 'saved' | 'head'
type Request = Readonly<{ action: 'focus'; focus: Focus; basis: Basis }>
type Link = {
  id: 'obstruction' | 'fixture'
  focus: Focus | 'evidence'
  occurrence: 'save-1'
}
type Reply =
  | { result: 'refused'; reason: 'focus unavailable' }
  | {
    result: 'ok'
    focus: Focus
    basis: Basis
    walk: 'walk'
    step: 2
    occurrence: 'save-1' | 'save-3'
    links: Link[]
  }

function fields(value: unknown, names: string[]): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value) &&
    Object.keys(value).length === names.length && names.every((name) => Object.hasOwn(value, name))
}

// Only accept the station's exact synthetic projection. Do not retain a
// caller's mutable object or copy extra private fields into a citation.
function decode({ focus, basis }: Request, input: unknown): Reply | undefined {
  if (
    fields(input, ['result', 'reason']) && input.result === 'refused' &&
    input.reason === 'focus unavailable'
  ) return { result: 'refused', reason: input.reason }
  if (
    !fields(input, ['result', 'focus', 'basis', 'walk', 'step', 'occurrence', 'links']) ||
    input.result !== 'ok' || input.focus !== focus || input.basis !== basis ||
    input.walk !== 'walk' || input.step !== 2
  ) return
  const { occurrence, links } = input
  if (!Array.isArray(links) || links.length > 2) return
  if (
    occurrence !== 'save-1' &&
    !(occurrence === 'save-3' && basis === 'head' && !links.length)
  ) return
  const peer = focus === 'tools' ? 'philosophy' : 'tools'
  const checked: Link[] = []
  for (const link of links) {
    if (!fields(link, ['id', 'focus', 'occurrence']) || link.occurrence !== 'save-1') return
    const { id } = link
    if (checked.some((other) => other.id === id)) return
    if (id === 'obstruction' && link.focus === peer) {
      checked.push({ id, focus: peer, occurrence: 'save-1' })
    } else if (id === 'fixture' && focus === 'tools' && link.focus === 'evidence') {
      checked.push({ id, focus: 'evidence', occurrence: 'save-1' })
    } else return
  }
  // Tools always ends with the independent fixture at the first save.
  if (focus === 'tools' && occurrence === 'save-1' && checked.at(-1)?.id !== 'fixture') return
  return { result: 'ok', focus, basis, walk: 'walk', step: 2, occurrence, links: checked }
}

export function focusDelivery() {
  let epoch = Symbol(), generation = Symbol()
  let pending: Reply | undefined, shown: Reply | undefined

  return {
    policyChanged() {
      epoch = Symbol()
      pending = shown = undefined
    },
    begin(focus: Focus, basis: Basis) {
      generation = Symbol()
      pending = shown = undefined
      const permission = epoch, requestId = generation
      const current = () => permission === epoch && requestId === generation
      const request: Request = Object.freeze({ action: 'focus', focus, basis })
      let received = false
      return {
        request,
        receive(input: unknown) {
          if (received || !current()) return false
          received = true
          const reply = decode(request, input)
          if (!reply || !current()) return false
          pending = reply
          return true
        },
        // A queued paint retains no response. Check access and identity
        // again after yielding, immediately before publication.
        publish() {
          if (!current() || !pending) return false
          shown = pending
          pending = undefined
          return true
        },
      }
    },
    read() {
      return structuredClone(shown)
    },
  }
}
