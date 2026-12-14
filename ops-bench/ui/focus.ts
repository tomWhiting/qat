// E11 synthetic trial. One viewer, pre-resolved complete histories, one
// private answer per pinned question. No shared feed or storage adapter.
type Ref = readonly [origin: string, id: string, version: string]
export type Pin = { focus: Ref; walk: Ref; step: number; subject: Ref; occurrence: string }
type Basis = { source: string; reviews: readonly Ref[]; rules: string }
export type Saved = {
  pin: Pin
  basis: Basis
  answer: string
  selection: readonly [number, number]
  scroll: number
  paused: true
}
export type Route = { via: 'outline' | 'principle'; edge: Ref }
export type Link = { id: string; from: Pin; to: Pin }
type Access = (pin: Pin) => boolean

// Tuple order is fixed even when two callers construct objects differently.
function key(p: Pin) {
  return JSON.stringify([p.focus, p.walk, p.step, p.subject, p.occurrence])
}

// Pin is a structural type. Copy only its public fields at this boundary.
function citation({ focus, walk, step, subject, occurrence }: Pin): Pin {
  return { focus, walk, step, subject, occurrence }
}

export function focusTrial(
  history: readonly Saved[],
  initial: readonly Link[],
  allowed: Access,
  send?: (link: Link) => void,
) {
  const answers = new Map(structuredClone(history).map((s) => [key(s.pin), s]))
  if (answers.size !== history.length) throw Error('Ambiguous saved question')
  const links = structuredClone(
    initial.map(({ id, from, to }) => ({ id, from: citation(from), to: citation(to) })),
  )
  let current: { pin: Pin; route: Route } | undefined
  let ticket = Symbol()
  function invalidate() {
    ticket = Symbol()
    return ticket
  }
  function resolve(pin: Pin) {
    const saved = answers.get(key(pin))
    return saved && allowed(saved.pin) ? saved : undefined
  }
  function visible(token: symbol) {
    if (token !== ticket || !current) return
    const saved = resolve(current.pin)
    if (!saved) return
    const here = key(saved.pin)
    const related = links.filter((l) =>
      (key(l.from) === here || key(l.to) === here) && resolve(l.from) && resolve(l.to)
    )
    return { saved, here, related }
  }
  return {
    open(pin: Pin, route: Route) {
      current = structuredClone({ pin: citation(pin), route })
      return invalidate()
    },
    recheck(access: Access) {
      allowed = access
      return invalidate()
    },
    read(token: symbol) {
      const view = visible(token)
      if (!view || !current) return
      const { saved, here, related } = view
      const subjects = new Set(
        related.map((l) => JSON.stringify((key(l.from) === here ? l.to : l.from).subject)),
      )
      return structuredClone({
        saved,
        route: current.route,
        links: related,
        evidenceCount: subjects.size,
      })
    },
    exportLinks(token: symbol) {
      const view = visible(token)
      if (!view) return
      return structuredClone(view.related.filter((l) => key(l.from) === view.here))
    },
    // Explicit synthetic dispatch. Navigation never calls this operation.
    report(token: symbol, id: string, to: Pin) {
      if (token !== ticket || !current) return false
      const source = resolve(current.pin), destination = resolve(to)
      if (!source || !destination || !id) return false
      if (links.some((l) => l.id === id && key(l.from) === key(source.pin))) return false
      const link = { id, from: citation(source.pin), to: citation(destination.pin) }
      links.push(link)
      send?.(structuredClone(link))
      return true
    },
  }
}
