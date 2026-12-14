// Only for JSON from the room boundary. Compare the bytes we submitted
// semantically, so object key order may vary while array order cannot.
// Walk iteratively because a target can carry deeply nested public state.
function container(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object'
}
export function matchesReceipt(body: string, received: unknown): boolean {
  if (!container(received) || Array.isArray(received) || !Number.isSafeInteger(received.at)) {
    return false
  }
  let sent: unknown
  try {
    sent = JSON.parse(body)
  } catch {
    return false
  }
  if (!container(sent) || Array.isArray(sent) || Object.hasOwn(sent, 'at')) return false
  const expected: unknown[] = [sent], actual: unknown[] = [received]
  while (expected.length) {
    const a = expected.pop(), b = actual.pop()
    if (Object.is(a, b)) continue
    if (!container(a) || !container(b) || Array.isArray(a) !== Array.isArray(b)) return false
    const keys = Object.keys(a)
    const extra = b === received ? 1 : 0
    if (keys.length + extra !== Object.keys(b).length) return false
    for (const key of keys) {
      if (!Object.hasOwn(b, key)) return false
      expected.push(a[key])
      actual.push(b[key])
    }
  }
  return true
}

export type Attempt = { readonly id: string; readonly author: string }
// Older rooms stored just the identity alongside the fields.
export type Intent = Attempt & { body?: string }
export type Slot = { previous: string; attempt?: Intent; conflict?: boolean }

// Reserve an immutable request against the exact draft read by this tab.
// Nothing asynchronous, including transport, runs inside the storage lock.
export function reserveIntent(
  key: string,
  slot: Slot,
  author: string,
  envelope: (identity: Attempt) => string,
  record: (intent: Required<Intent>) => string,
  store: Pick<Storage, 'getItem' | 'setItem'> = localStorage,
) {
  if (!navigator.locks) throw Error('Posting requires browser storage locks')
  const before = slot.previous
  function write(lock: Lock | null) {
    if (!lock) throw Error('Draft busy in another tab')
    if (before !== slot.previous) throw Error('Review the changed draft')
    if (slot.conflict || before !== (store.getItem(key) ?? 'null')) {
      slot.conflict = true
      throw Error('Draft changed in another tab')
    }
    const prior = slot.attempt
    const identity = { id: prior?.id ?? crypto.randomUUID(), author: prior?.author ?? author }
    const body = envelope(identity)
    if (prior && body !== prior.body) throw Error('Review the changed draft')
    const intent = { ...identity, body }
    const next = record(intent)
    store.setItem(key, next)
    if (store.getItem(key) !== next) throw Error('Could not save the request in this browser')
    slot.previous = next
    slot.attempt = intent
    return intent
  }
  return navigator.locks.request(key, { ifAvailable: true }, (lock) => {
    // A synchronous throw from the callback can strand a Node 26 lock.
    // Reject the request through its promise on every failure path.
    try {
      return write(lock)
    } catch (error) {
      return Promise.reject(error)
    }
  })
}
