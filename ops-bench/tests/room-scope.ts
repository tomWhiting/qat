import { roomScope } from '../ui/room-scope.ts'
import { reserveIntent } from '../ui/receipt.ts'

function check(value: unknown, reason: string): asserts value {
  if (!value) throw Error(reason)
}
function rejects(run: () => unknown, reason: string) {
  try {
    run()
  } catch {
    return
  }
  throw Error(reason)
}

const origin = 'http://127.0.0.1:4317'
const digest = 'a1'.repeat(32)
const next = digest.slice(0, -1) + '0'
const version = '45'.repeat(32)
const plain = roomScope(new URL(origin + '/?x=1#A'))
const one = roomScope(new URL(origin + '/r/' + digest + '/#E'))
const two = roomScope(new URL(origin + '/r/' + next + '/#E'))
const root = 'bench.room.v1.'
const prefix = root + 'record.' + digest + '.'

for (
  const suffix of [
    'draft.new',
    'draft.reply',
    'collection',
    'lastPost',
    'delivery',
    'tree.E.1.2.' + version,
    'future',
  ]
) {
  check(plain.key(suffix) === root + suffix, 'ordinary storage changed')
  check(one.key(suffix) === prefix + suffix, 'unscoped key ' + suffix)
  check(two.key(suffix) !== one.key(suffix), 'recording collision')
}
for (
  const key of ['author', 'theme', 'accent', 'motion', 'readingRate', 'readingVoice', 'inputMeter']
) {
  check(one.key(key) === plain.key(key), 'lost preference ' + key)
}
const stop = { occurrence: 2, at: 4, walk: { thread: 'thread', index: 0, at: 1 } }
check(plain.save(stop) === stop && plain.recall(stop) === stop, 'ordinary return changed')
check(one.save(null) === null && one.recall(stop) === null, 'inherited ordinary return')
const saved = structuredClone(one.save(stop))
check(two.recall(saved) === null && plain.recall(saved) === null, 'foreign walk origin')
check(one.recall(saved) === saved, 'lost local walk origin')
check(one.recall({ ...stop, recording: null }) === null, 'empty recording')
const hash = '#E/' + version + '/thread/1'
check(plain.link(hash) === origin + '/?x=1' + hash, 'ordinary share URL changed')
for (const scope of [plain, one, two]) {
  const path = scope === plain ? '/' : '/r/' + (scope === one ? digest : next) + '/'
  check(scope.events === path + 'events', 'wrong event stream')
  check(scope.messages === path + 'messages', 'wrong publish path')
  check(scope.models === path + 'voice-models', 'wrong model path')
  check(scope.design('E', version) === path + 'design/E/' + version, 'wrong source path')
  const url = new URL(scope.link(hash))
  check(url.origin === origin && url.pathname === path && url.hash === hash, 'lost return path')
  check(roomScope(url).key('draft.new') === scope.key('draft.new'), 'link changed scope')
}
check(plain.design('A', version) === '/design/A/' + version, 'ordinary design lost')
rejects(() => one.design('A', version), 'recording admitted an unrelated design')
rejects(() => one.design('E', '../messages'), 'escaped design path')
for (
  const path of [
    '/r/',
    '/r/' + digest,
    '/r/' + digest + '//',
    '/other/',
    ...[
      digest.slice(1),
      digest + '0',
      digest.toUpperCase(),
      'z'.repeat(64),
      '%61' + digest.slice(1),
    ].map((id) => '/r/' + id + '/'),
  ]
) {
  rejects(() => roomScope(new URL(origin + path)), 'fell back at ' + path)
}

// A reused port can have an outstanding intent from a completely different
// room. Exercise the same storage and Web Lock boundary as a real submission.
const items = new Map<string, string>()
const store = {
  getItem: (key: string) => items.get(key) ?? null,
  setItem: (key: string, value: string) => {
    items.set(key, value)
  },
}
const draft = 'draft.new'
items.set(plain.key(draft), 'ordinary')
items.set(two.key(draft), 'other')
const intent = await navigator.locks.request(
  two.key(draft),
  () =>
    reserveIntent(
      one.key(draft),
      { previous: 'null' },
      'Reviewer',
      JSON.stringify,
      JSON.stringify,
      store,
    ),
)
check(items.get(one.key(draft)) === JSON.stringify(intent), 'intent stored under wrong key')
check(
  items.get(plain.key(draft)) === 'ordinary' && items.get(two.key(draft)) === 'other',
  'foreign write',
)

// Drive the real staging caller in a recording. Staged notes from the
// ordinary room and from a sibling recording share the browser's storage
// and lock manager. They must neither appear in this room nor change.
class Stub {
  children: Stub[] = []
  dataset: Record<string, string> = {}
  style = { cssText: '' }
  textContent = ''
  innerHTML = ''
  title = ''
  ariaLabel: string | null = null
  onclick: (() => unknown) | null = null
  append(...nodes: Stub[]) {
    this.children.push(...nodes)
  }
  replaceChildren(...nodes: Stub[]) {
    this.children = nodes
  }
  querySelectorAll(selector: string) {
    const name = /^\[data-(\w+)\]$/.exec(selector)?.[1]
    return name === undefined ? [] : tree(this).filter((n) => Object.hasOwn(n.dataset, name))
  }
  focus() {}
}
const tree = (node: Stub): Stub[] => [node, ...node.children.flatMap(tree)]
const words = (node: Stub) =>
  tree(node).map((n) => [n.textContent, n.title, n.ariaLabel].join(' ')).join(' ')
const shelf = new Map<string, string>()
Object.assign(globalThis, {
  document: { createElement: () => new Stub() },
  localStorage: {
    getItem: (key: string) => shelf.get(key) ?? null,
    setItem: (key: string, value: string) => {
      shelf.set(key, String(value))
    },
    removeItem: (key: string) => {
      shelf.delete(key)
    },
  },
})
const { collect } = await import('../ui/collection.ts')
type Staged = { text: string; targets: { key: string; version: string; label: string }[] }
const mark = { key: 'E', version, label: 'Heading' }
const ordinaryWords = 'ordinary staged words', siblingWords = 'sibling staged words'
shelf.set(plain.key('collection'), JSON.stringify([{ text: ordinaryWords, targets: [mark] }]))
shelf.set(two.key('collection'), JSON.stringify([{ text: siblingWords, targets: [mark] }]))
shelf.set(plain.key(draft), 'ordinary draft')
const foreign = new Map(shelf)
const unchanged = () =>
  [...foreign].every(([key, value]) => shelf.get(key) === value) &&
  [...shelf.keys()].every((key) => foreign.has(key) || key === one.key('collection'))
const leaked = (node: Stub) => [ordinaryWords, siblingWords].some((w) => words(node).includes(w))

const tray = new Stub()
const said: string[] = []
let current: Staged = { text: 'recording words', targets: [mark] }
// Same storage key and draft contract as the room's own caller.
const stage = collect({
  root: tray as never,
  storage: one.key('collection'),
  lookup: () => undefined,
  take: () => structuredClone(current),
  accept: (note) => {
    current = { text: note.text, targets: note.targets }
  },
  notify: (message) => said.push(message),
})
check(!tray.children.length && !leaked(tray), 'recording rendered foreign staged notes')

// A held sibling lock must not block or redirect this room's write.
await navigator.locks.request(two.key('collection'), () => stage())
check(said.at(-1) === 'Staged privately · not posted', 'recording stage refused: ' + said.at(-1))
const kept = JSON.parse(shelf.get(one.key('collection')) ?? '[]') as Staged[]
check(kept.length === 1 && kept[0]?.text === 'recording words', 'staged under the wrong key')
check(unchanged(), 'staging changed ordinary or sibling storage')
check(words(tray).includes('recording words') && !leaked(tray), 'tray mixed rooms')
check(current.text === '' && !current.targets.length, 'draft not handed back')

// Holding this room's own key proves the lock is the scoped record key.
current = { text: 'second words', targets: [mark] }
await navigator.locks.request(one.key('collection'), () => stage())
check(said.at(-1) === 'Staged notes are busy. Try again.', 'lock not scoped: ' + said.at(-1))
check(JSON.parse(shelf.get(one.key('collection')) ?? '[]').length === 1, 'busy stage wrote')
check(current.text === 'second words', 'busy stage cleared the draft')

// Removing the only local note leaves the other rooms' notes intact.
const remove = tray.querySelectorAll('[data-delete]')
check(remove.length === 1, 'expected one removable staged note')
await remove[0]?.onclick?.()
check(shelf.get(one.key('collection')) === '[]', 'local note not removed')
check(unchanged() && !leaked(tray), 'removal changed ordinary or sibling storage')
