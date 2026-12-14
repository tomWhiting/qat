import {voiceSettings} from '../ui/voice-settings.ts'
import { roomScope } from '../ui/room-scope.ts'
import { type Attempt, type Intent, matchesReceipt, reserveIntent, type Slot } from '../ui/receipt.ts'
import { margin } from '../ui/margin.ts'
import { inspectSource } from '../ui/source.ts'
import { peers } from '../ui/peers.ts'
import { frameShortcuts, shortcuts } from '../ui/shortcuts.ts'
import { capture, carryEvidence, showEvidence } from '../ui/capture.ts'
import { editWalk } from '../ui/walk-editor.ts'
import { displayCaption } from '../ui/readings.ts'
import { validReadings } from '../ui/walkthrough.ts'
import { type Cue, makeWalk, remapLinks, validAnswer, validWalk } from '../ui/steps.ts'
import { placeFeedback } from '../ui/feedback.ts'
import { designDeck } from '../ui/history.ts'
import { quickActions } from '../ui/palette.ts'
import { selectionTray } from '../ui/selection.ts'
import { choices } from '../ui/choices.ts'
import {
  adoptIconButton,
  glyph,
  iconButton,
  installGlyphs,
  setIconAction,
  setIconState,
} from '../ui/glyph.ts'
import { dictation } from '../ui/dictation.ts'

import { surface } from '../ui/surface.ts'
import { split } from '../ui/split.ts'
import { collect } from '../ui/collection.ts'
import { listen } from '../ui/listen.ts'

import { fields } from '../ui/field.ts'
import { guide } from '../ui/guide.ts'
import { tree } from '../ui/tree.ts'
import { ink } from '../ui/ink.ts'
import { preview as previewStyle, propose } from '../ui/suggest.ts'
declare function reviewer(live: boolean, preview: typeof previewStyle): void
installGlyphs()
$('versions').insertAdjacentHTML('beforeend', glyph('timeForward'))

type Pin = { key: string; version: string }
type Revision = Pin & { name: string; at: number }
type Page = Revision & {
  frame: HTMLIFrameElement
  loaded?: Promise<void>
  ready?: () => void
  edited?: boolean
}
type View = Record<string, unknown>
type Mark = { id: string; label: string; state?: View | null }
type Target = Pin & { id?: string | null; label: string; state?: View | null }
type Placement = {
  number: number
  last: number
  members: number
  left: number
  right: number
  top: number
  bottom: number
}
type ReturnLink = { thread: string; step: number }
type Guided = { walk?: Cue[]; answer?: number; responds?: ReturnLink }
function validReturn(value: unknown): value is ReturnLink {
  return object(value) && named(value.thread, 36) && typeof value.step === 'number' &&
    Number.isSafeInteger(value.step) && value.step >= 0 && value.step < 32
}
type Post = Attempt & Guided & {
  at: number
  parent: string | null
  text: string
  targets: Target[]
}
type Note = Guided & {
  text: string
  targets: Target[]
  whole: Target | null
  attempt?: Intent
  separate?: boolean
}
type Draft = Note & Slot & {
  key: string
  confirmed?: string
  issue?: string
}
type Panel = keyof typeof sections | ''
const room = roomScope(new URL(location.href))

// Keep untyped frame messages, stored drafts and room snapshots at the
// boundary. The host never interprets a proposal's public view settings.
function object(value: unknown): value is View {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}
function named(value: unknown, max: number): value is string {
  return typeof value === 'string' && value.length <= max && !!value.trim()
}
function validMark(value: unknown): value is Mark {
  return object(value) && named(value.id, 1024) && named(value.label, 160) &&
    (value.state == null || object(value.state))
}
function validList(value: unknown): value is { items: Mark[]; state: View } {
  return object(value) && object(value.state) && Array.isArray(value.items) &&
    value.items.every(validMark)
}
function placement(value: unknown): value is Placement {
  return object(value) && Number.isInteger(value.number) && Number.isInteger(value.last) &&
    Number.isInteger(value.members) &&
    [value.left, value.right, value.top, value.bottom].every(Number.isFinite)
}
function validPin(value: View): boolean {
  return typeof value.key === 'string' && room.accepts(value.key) &&
    typeof value.version === 'string' && /^[a-f0-9]{64}$/.test(value.version)
}
function validRevision(value: unknown): value is Revision {
  return object(value) && validPin(value) && typeof value.name === 'string' &&
    Number.isFinite(value.at)
}
function validTarget(value: unknown): value is Target {
  return object(value) && validPin(value) && named(value.label, 160) &&
    (value.id == null || named(value.id, 1024)) && (value.state == null || object(value.state))
}
function validTargets(value: unknown): value is Target[] {
  return Array.isArray(value) && value.length <= 32 && value.every(validTarget)
}
function validAttempt(value: unknown): value is Attempt {
  return object(value) && named(value.author, 80) && named(value.id, 36)
}
function draftCues(value: unknown, count: number): value is Cue[] {
  return !!count && Array.isArray(value) && value.length === count &&
    value.every((c) =>
      object(c) &&
      typeof c.text === 'string' && c.text.length <= 4096 &&
      (c.readings === undefined || validReadings(c.text,c.readings)) &&
      (c.group === undefined || named(c.group, 80)) &&
      (c.question === undefined || typeof c.question === 'string' && c.question.length <= 1024)
    )
}
function validNote(value: unknown): value is Note {
  return object(value) && typeof value.text === 'string' && value.text.length <= 12000 &&
    validTargets(value.targets) &&
    (value.walk === undefined || draftCues(value.walk, value.targets.length)) &&
    (value.responds === undefined || !!value.walk && validReturn(value.responds)) &&
    (value.answer === undefined || Number.isSafeInteger(value.answer)) &&
    (value.whole === null || validTarget(value.whole)) &&
    (value.separate === undefined || typeof value.separate === 'boolean') &&
    (value.attempt === undefined || (validAttempt(value.attempt) &&
      (!('body' in value.attempt) || typeof value.attempt.body === 'string')))
}
function validPost(value: unknown): value is Post {
  return object(value) && named(value.text, 12000) && Number.isFinite(value.at) &&
    validTargets(value.targets) &&
    (value.walk === undefined ||
      value.parent === null && validWalk(value.walk, value.targets.length)) &&
    (value.responds === undefined || !!value.walk && validReturn(value.responds)) &&
    (value.answer === undefined || value.parent !== null && Number.isSafeInteger(value.answer)) &&
    (value.parent === null
      ? value.targets.length > 0
      : named(value.parent, 36) && !value.targets.length) &&
    validAttempt(value)
}

function $(id: 'author' | 'filter' | 'find' | 'linkFilter'): HTMLInputElement
function $(id: 'text'): HTMLTextAreaElement
function $(
  id: 'expand' | 'write' | 'inbox' | 'send' | 'insertMark' | 'mic' | 'topic' | 'older' | 'delivery',
): HTMLButtonElement
function $(id: string): HTMLElement
function $(id: string): HTMLElement {
  const el = document.getElementById(id)
  if (!el) throw Error('Missing review control ' + id)
  return el
}
const body = document.body
adoptIconButton($('inbox'), { id: 'threads', icon: 'inbox', label: 'Conversations' })
adoptIconButton($('write'), {
  id: 'comment',
  icon: 'write',
  label: 'Comment',
  shortcut: 'Control+Shift+M',
})
adoptIconButton($('expand'), { id: 'workspace', icon: 'expand', label: 'Open workspace' })
const make = <K extends keyof HTMLElementTagNameMap>(tag: K, text?: string) => {
  const el = document.createElement(tag)
  if (text !== undefined) el.textContent = text
  return el
}
function action(text: string, fn: () => void, title?: string) {
  const el = make('button', text)
  el.type = 'button'
  el.onclick = fn
  if (title) el.ariaLabel = el.title = title
  return el
}
function pressed(button: Element, yes: boolean) {
  button.setAttribute('aria-pressed', String(yes))
}
function stamp(at: number) {
  return new Date(at).toLocaleString(undefined, {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  })
}
let timer: number | undefined
function notify(message: string) {
  $('toast').textContent = message
  $('toast').classList.add('on')
  clearTimeout(timer)
  timer = setTimeout(() => $('toast').classList.remove('on'), 3800)
}

// A mark always names a snapshot. Only an unpinned page follows saves.
let revisions: Revision[] = [],
  messages: Post[] = [],
  page: Page | undefined,
  following = true,
  panel: Panel = '',
  pick = false,
  precise = false,
  lens = -1
let reply: string | null = null, unread = 0, filterPage = false, connected = false, request = 0
const rootFor = (id: string | null | undefined) => messages.find((m) => m.id === id && !m.parent)
const historyFor = (key: string) => revisions.filter((r) => r.key === key)
const latest = (key: string) => historyFor(key).at(-1)
const same = (a: Pin, b?: Pin | null) => a.key === b?.key && a.version === b.version
const revision = (mark: Pin) => revisions.findLast((r) => same(r, mark))
const text = $('text')
const theme = matchMedia('(prefers-color-scheme:dark)')
let volatile = false
function stored(key: string): unknown {
  try {
    return JSON.parse(localStorage.getItem(room.key(key)) ?? 'null')
  } catch {
    volatile = true
    return null
  }
}
function remember(key: string, data: unknown) {
  try {
    localStorage.setItem(room.key(key), JSON.stringify(data))
    return true
  } catch {
    volatile = true
    return false
  }
}
const themes = { System: 'Light', Light: 'Dark', Dark: 'System' } as const
const preferred = stored('theme')
let palette: keyof typeof themes = preferred === 'System' || preferred === 'Light'
  ? preferred
  : 'Dark'
const accent = $('accent') as HTMLInputElement
function paintTheme() {
  document.documentElement.dataset.theme = palette === 'System'
    ? (theme.matches ? 'dark' : 'light')
    : palette.toLowerCase()
  accent.value = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()
  $('theme').textContent = palette
  $('theme').ariaLabel = 'Theme, ' + palette
  $('appearance').textContent = 'Theme · ' + palette
}
theme.onchange = paintTheme
$('appearance').onclick = $('theme').onclick = () => {
  palette = themes[palette]
  remember('theme', palette)
  paintTheme()
}
paintTheme()
function motion(off: boolean) {
  document.documentElement.dataset.motion = off ? 'off' : 'system'
  $('animation').textContent = off ? 'Off' : 'System'
  $('animation').ariaLabel = 'Animation, ' + $('animation').textContent
  $('motion').textContent = 'Animation · ' + $('animation').textContent
}
motion(stored('motion') === 'off')
$('animation').onclick = $('motion').onclick = () => {
  motion(document.documentElement.dataset.motion !== 'off')
  remember('motion', document.documentElement.dataset.motion)
  highlight()
}
function tint(value: unknown) {
  const root = document.documentElement
  root.style.removeProperty('--accent')
  if (typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value)) {
    root.style.setProperty('--accent', value)
  }
  accent.value = getComputedStyle(root).getPropertyValue('--accent').trim()
}
tint(stored('accent'))
accent.oninput = () => {
  tint(accent.value)
  remember('accent', accent.value)
}
$('resetAccent').onclick = () => {
  remember('accent', null)
  tint(null)
}
$('extras').onclick = () => {
  $('extras').ariaExpanded = String($('composeTools').classList.toggle('extras'))
  positionNote()
}
const authorName = stored('author')
$('author').value = typeof authorName === 'string' ? authorName : ''
// Tabs keep separate reply drafts. A concurrent writer cannot replace an
// unsent edit. Keep the conflicting copy available in this session.
const empty = (): Note => ({ text: '', targets: [], whole: null })
const drafts = new Map<string | null, Draft>()
// The complete wire value is frozen before the first POST. The original
// signature and pinned revision also survive a change of page or identity.
function envelope(d: Note, parent: string | null, attempt: Attempt) {
  const targets = parent ? [] : d.targets.length ? d.targets : d.whole ? [d.whole] : []
  return JSON.stringify({
    id: attempt.id, author: attempt.author, text: d.text, parent, targets,
    walk: d.walk, answer: d.answer, responds: d.responds,
  })
}
function draft(id: string | null = null) {
  const current = drafts.get(id)
  if (current) return current
  const key = 'draft.' + (id || 'new')
  const raw = stored(key)
  const note = validNote(raw) ? raw : empty()
  const d: Draft = { ...note, key, previous: JSON.stringify(raw) }
  if (raw !== null && raw !== note) d.conflict = true
  drafts.set(id, d)
  if (d.attempt) {
    // Older drafts stored the ID and author alongside the pinned fields.
    // Never infer a missing target from whichever design is open today.
    const body = envelope(d, id, d.attempt)
    d.attempt.body ??= body
    if (body !== d.attempt.body || (!id && !d.targets.length && !d.whole)) d.conflict = true
    else recover(d)
  }
  return d
}
const source = inspectSource($('source'), room.design)
const readingOptions = voiceSettings(
  $('guideView'), stored, remember,
  (): boolean => take.active || fieldVoice.listening || voice.listening,
  room.models,
)
const playback = listen(body, notify, readingOptions)
const voice = dictation($, save, notify)
$('startVoice').addEventListener('click', () => playback.stop(), true)
body.addEventListener('click', (e) => {
  if (e.target instanceof Element && e.target.closest('[data-listen]')) pauseWalk()
  if (voice.listening && e.target instanceof Element && e.target.closest('[data-listen]')) {
    e.stopPropagation()
    notify('Finish dictation before reading aloud')
  }
}, true)
const fieldVoice = fields($('drawer'), notify, () => {
  voice.stop()
  playback.stop()
}, undefined, readingOptions)
$('startVoice').addEventListener('click', fieldVoice.stop, true)
// The slot exists before the storage lock resolves. Once the request is
// reserved, either an exact room snapshot or the HTTP receipt can finish it.
const pending = new Map<string | null, (() => void) | null>()
function edited(d: Draft) {
  if (d.attempt) d.separate = true
  delete d.attempt
  delete d.confirmed
  delete d.issue
}
function save() {
  const d = draft(reply)
  if (d.text !== text.value) {
    stagedReceipt = undefined
    d.text = text.value
    edited(d)
  }
  if (!reply && !d.targets.length) d.whole = d.text ? d.whole ?? whole() : null
  persist(d)
  formStatus()
}
function recordFor(d: Draft, attempt = d.attempt) {
  const { text, targets, whole, walk, answer, responds, separate } = d
  return { text, targets, whole, attempt, walk, answer, responds, separate }
}
function persist(d: Draft) {
  if (d.previous !== JSON.stringify(stored(d.key))) d.conflict = true
  if (d.conflict) return false
  const record = recordFor(d)
  if (!remember(d.key, record)) return false
  d.previous = JSON.stringify(record)
  return true
}
// Only acknowledge a matching server receipt. A staged note has a separate
// local outcome. An unrelated draft must not inherit a success message.
let lastPost = stored('lastPost')
let stagedReceipt: { parent: string | null; status: string } | undefined
function subject(targets: readonly Target[], count?: number) {
  const keys = [...new Set(targets.map(t => t.key))].join(' + ')
  return (count ? count + (count === 1 ? ' step · ' : ' steps · ') : '') + keys
}
function delivered(m: Post) {
  const root = m.parent ? rootFor(m.parent) : m
  return (m.parent ? 'Replied in room' : 'Posted to room') + ' · ' +
    subject(root?.targets ?? [], m.walk?.length) + ' · ' + stamp(m.at)
}
function acknowledge(d: Draft, m: Post) {
  const sent = d.attempt
  if (!sent?.body || sent.id !== m.id || !matchesReceipt(sent.body, m) ||
    sent.body !== envelope(d, m.parent, sent) || d.conflict) return false
  if (d.previous !== JSON.stringify(stored(d.key))) {
    d.conflict = true
    return false
  }
  if (stagedReceipt?.parent === m.parent) stagedReceipt = undefined
  lastPost = m.id
  remember('lastPost', lastPost)
  delete d.walk
  delete d.responds
  delete d.answer
  delete d.attempt
  delete d.separate
  delete d.issue
  Object.assign(d, empty())
  d.confirmed = m.id
  persist(d)
  return true
}
// A snapshot may arrive after an error, on reload, or before the HTTP
// handler returns. In-flight sends check that snapshot themselves.
function recover(d: Draft) {
  if (!d.attempt) return
  const m = messages.find(m => m.id === d.attempt?.id)
  return m && !pending.has(m.parent) && acknowledge(d, m) ? m : undefined
}
let staged = stored('delivery') === 'staged'
$('delivery').onclick = () => {
  staged = !staged
  remember('delivery', staged ? 'staged' : 'live')
  formStatus()
}
function formStatus() {
  const d = draft(reply)
  const sending = pending.has(reply)
  $('walkView').inert = sending && !reply
  $('detachAnswer').hidden = !d.responds && (!reply || d.answer === undefined)
  if (d.responds) {
    $('detachAnswer').textContent = 'Return walk · step ' + (d.responds.step + 1) + ' ×'
  }
  if (d.answer !== undefined) {
    $('detachAnswer').textContent = 'Answering step ' + (d.answer + 1) + ' ×'
  }
  for (const input of $('walkView').querySelectorAll<HTMLInputElement>('input, textarea')) {
    input.readOnly = sending
  }
  const missing = invalidLink(d.text, targetList().length)
  $('saving').toggleAttribute('data-attention', !sending && !!(d.conflict || d.attempt || d.issue))
  $('saving').textContent = sending
    ? 'Sending…'
    : missing
    ? 'Missing mark ' + missing
    : d.conflict
    ? 'Draft changed in another tab or invalid · copy your edits before reloading'
    : d.attempt
    ? 'Delivery unconfirmed · ' + (staged ? 'Switch to Live to retry' : 'Retry as ' + d.attempt.author) +
      ' · Editing starts a separate draft'
    : d.issue
    ? d.issue
    : d.separate && d.text
    ? staged ? 'Separate draft · Staging stays private' : 'Separate draft · The earlier post may still arrive'
    : volatile
    ? 'Session only'
    : ''

  if (
    quick.hasAttribute('data-toolbar') && d.whole && !same(d.whole, page) &&
    !$('saving').textContent
  ) {
    const index = historyFor(d.whole.key).findLastIndex((r) => same(r, d.whole))
    $('saving').textContent = 'Draft for ' + d.whole.key + (index < 0 ? '' : ' · v' + (index + 1))
  }
  if (!$('saving').textContent && !d.text && !d.targets.length) {
    const post = messages.find(m => m.id === (d.confirmed ?? lastPost))
    if (stagedReceipt?.parent === reply) $('saving').textContent = stagedReceipt.status
    else if (post && (d.confirmed === post.id || reply === (post.parent ?? post.id))) {
      $('saving').textContent = delivered(post)
    }
  }
  if (d.walk && !$('saving').textContent) {
    $('saving').textContent = (staged ? 'Stage privately' : 'Post to room') + ' · ' +
      subject(d.targets,d.walk.length)
  }
  if (staged && form.contains($('identity'))) identity()
  const delivery = $('delivery')
  delivery.disabled = sending
  delivery.textContent = staged ? 'Staged' : 'Live'
  delivery.title = delivery.ariaLabel = staged
    ? 'Staged · switch to live posting'
    : 'Live · switch to local staging'
  pressed(delivery, staged)

  const incomplete = d.walk && !validWalk(d.walk, d.targets.length)
  if (incomplete && !d.conflict) $('saving').textContent = 'Add a caption to every step'
  $('send').disabled = !!incomplete || !!d.conflict || (staged && !!d.attempt) ||
    (d.answer !== undefined && !validAnswer(d.answer, rootFor(reply)?.walk)) || sending ||
    !!missing ||
    voice.listening || !d.text.trim() ||
    d.text.length > 12000
  const send = $('send')
  const kind = staged ? 'stage' : reply ? 'reply' : 'send'
  if (send.dataset.icon !== kind) {
    send.dataset.icon = kind
    send.innerHTML = glyph(kind)
  }
  send.title = send.ariaLabel = staged
    ? 'Stage in this browser'
    : d.attempt
    ? 'Retry the same post as ' + d.attempt.author
    : reply
    ? 'Reply to room'
    : 'Post to room'
  $('insertMark').disabled = sending || voice.listening
  closeLinks()
  $('text').readOnly = sending
  $('mic').disabled = sending
  $('topic').disabled = sending || voice.listening
}
function whole(): Target {
  if (!page) throw Error('No design selected')
  return { key: page.key, version: page.version, label: 'Whole design' }
}
text.oninput = save
$('author').oninput = () => {
  remember('author', $('author').value)
  formStatus()
}
// Name the first live post here, then return the signature to Settings.
function identity() {
  const item = $('identity')
  if (item.parentElement !== $('profile')) $('profile').append(item)
}
$('help').onclick = () => {
  const copy = $('instructions')
  copy.hidden = !copy.hidden
  $('help').ariaExpanded = String(!copy.hidden)
}
function postTo(p: Page | undefined, kind: string, payload?: unknown) {
  p?.frame.contentWindow?.postMessage({ kind, payload }, '*')
}
const tell = (kind: string, payload?: unknown) => postTo(page, kind, payload)
const frames = new Map<string, Page>()
const viewNames = ['Analysis', 'Map', 'Content', 'Work', 'Chronicle']
const views = [
  ['compare', 'map', 'read', 'work', 'time'].map((view) => ({ view })),
  [0, 1, 2, 3, 4].map((view) => ({ view })),
  ['source', 'atlas', 'source', 'work', 'chronicle'].map((lens, i) => ({
    lens,
    dock: i ? 'side' : 'off',
  })),
  ['compare', 'map', 'source', 'work', 'timeline'].map((main) => ({ main })),
  ['analysis', 'atlas', 'source', 'plan', 'time'].map((main) => ({ main })),
]
function compare() {
  if (page && lens >= 0) tell('compare', views['ABCDE'.indexOf(page.key)]?.[lens])
}
function pinned() {
  return take.active || !following || pick || reply || draft().text || draft().targets.length || page?.edited ||
    voice.listening
}
function locationFor(place: Pin, thread: string | null = null, i = 0) {
  return '#' + place.key + '/' + place.version + (thread ? '/' + thread + '/' + i : '')
}
// A page can hold several marks in the same thread. A round trip
// through Quick must keep the chosen one, even if the bytes are equal.
let replyMark: { thread: string; index: number } | undefined
function routeHere(mark = replyMark?.thread === reply ? replyMark.index : -1) {
  if (!page) return
  const targets = rootFor(reply)?.targets
  const target = targets?.[mark]
  const i = target && same(target, page) ? mark : targets?.findIndex((t) => same(t, page)) ?? -1
  if (reply && i >= 0) replyMark = { thread: reply, index: i }
  // Identical bytes can occur at more than one stop. Keep the local
  // position with this history entry, outside the shared content URL.
  const stop = revisions[occurrence]
  const walk = player && reply && i >= 0 && walkOrigin
    ? { thread: reply, ...walkOrigin }
    : undefined
  const hash = reply && i >= 0 ? locationFor(page, reply, i) : following ? '#' + page.key : locationFor(page)
  history.replaceState(
    room.save(!following && stop && same(page, stop) ? { occurrence, at: stop.at, walk } : null),
    '',
    room.link(hash),
  )
}
const policy =
  "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'"
function mount(p: Page, html: string) {
  const frame = p.frame
  frame.title = p.key + ' · ' + p.name
  frame.sandbox.value = 'allow-scripts'
  const prelude = '<meta http-equiv="Content-Security-Policy" content="' + policy + '"><script>(' +
    frameShortcuts.toString() + ')();(' + peers.toString() + ')();(' + ink.toString() + ')();(' +
    reviewer.toString() +
    ')(true,(' + previewStyle.toString() + '))<\/script>'
  frame.srcdoc = '<!doctype html>' + prelude + html.replace(/^\s*<!doctype html>/i, '')
  frame.inert = true
  $('canvas').append(frame)
  return new Promise<void>((resolve, reject) => {
    const deadline = setTimeout(() => reject(Error('Page did not start')), 8000)
    p.ready = () => {
      clearTimeout(deadline)
      resolve()
    }
  })
}
let occurrence = -1
let loadingWalk: ReturnType<typeof makeWalk> | undefined
async function show(
  r: Revision | undefined,
  follow = true,
  target: Target | null = null,
  restore: View | null = null,
  walk?: ReturnType<typeof makeWalk>,
) {
  if (player && !target) pauseWalk()
  if (!r) return notify('That revision is unavailable')
  const savedIndex = revisions.indexOf(r)
  const ticket = ++request
  loadingWalk = walk
  const key = r.key + r.version
  let p = frames.get(key)
  if (!p) {
    // Keep the current page visible until its replacement can answer commands.
    const fresh: Page = { ...r, frame: make('iframe') }
    p = fresh
    frames.set(key, p)
    p.loaded = fetch(room.design(r.key, r.version), { redirect: 'error' }).then((res) => {
      if (!res.ok) throw Error('Cannot open this revision')
      return res.text()
    }).then((html) => mount(fresh, html))
  }
  try {
    await p.loaded
  } catch (e) {
    p.frame?.remove()
    frames.delete(key)
    if (ticket === request && (!walk || player === walk)) {
      notify(e instanceof Error ? e.message : 'Page failed to load')
    }
    return
  } finally {
    if (ticket === request) loadingWalk = undefined
  }
  // A folded walk can finish warming a frame. Only the player that
  // requested the step may publish it to the visible design.
  if (ticket !== request || (walk && player !== walk)) return
  // A save can finish loading after the reviewer has begun a selection.
  if (restore && pinned()) {
    incoming()
    return
  }
  if (page !== p) {
    stopProposal()
    // Retire keyboard focus along with the old frame. Otherwise a shortcut
    // during the crossfade can be delivered to an already retired sender.
    const carryFocus = page && document.activeElement === page.frame
    // A shortcut may have moved focus to the room since the snapshot.
    // Only A, B and E use this field as a keyboard destination. In C it
    // is a display mode and in D it identifies the selected map node.
    if (!carryFocus && restore && typeof restore.focus === 'string' && ['A', 'B', 'E'].includes(p.key)) {
      restore = { ...restore, focus: '' }
    }
    source.close()
    endNote()
    $('chooser').hidden = true
    similarId = null
    if (page) {
      page.frame.inert = true
      page.frame.classList.remove('current')
      tell('mode', { marks: [], pick: false })
    }
    page = p
    page.frame.inert = false
    page.frame.classList.add('current')
    if (carryFocus) page.frame.focus({ preventScroll: true })
    // One warm page per proposal and a small allowance for pinned history.
    frames.delete(key)
    frames.set(key, p)
    for (const [id, old] of frames) {
      if (frames.size <= 8) break
      if (old === page || old.edited || !old.frame.isConnected) continue
      old.frame.remove()
      frames.delete(id)
    }
  }
  if (savedIndex >= 0) occurrence = savedIndex
  following = follow
  tell('modifier', modifier())
  tell('palette', $('float').dataset.mode === 'quick')
  if (target?.id) tell('jump', target)
  else if (restore) tell('restore', restore)
  else compare()
  routeHere()
  refresh()
}
let updateFrom: Page | null = null
function incoming() {
  if (!page || revisions[occurrence] === latest(page.key)) return
  if (pinned()) {
    following = false
    routeHere()
    notify('New revision available · Open Revisions to follow')
    return
  }
  updateFrom = page
  tell('snapshot')
}
function highlight() {
  if (!page) return
  let targets = rootFor(reply)?.targets || draft().targets
  if (panel === 'inbox' && !pick) {
    targets = roots().flatMap((m, i) =>
      m.targets.map((t) => ({ ...t, number: i + 1, thread: m.id }))
    )
  }
  if (take.active) targets = take.targets
  const marks = !take.active && body.classList.contains('quiet')
    ? []
    : targets.map((t, i) => ({ number: i + 1, ...t })).filter((t) => t.id && same(t, page))
  tell('mode', {
    marks,
    pick: take.active ? take.pointing : pick && !body.classList.contains('quiet'),
    walking: take.active,
    recording: take.taking,
    fine: precise,
    still: document.documentElement.dataset.motion === 'off',
  })
}
function jump(target: Target, index = 0, stop = revisions[occurrence]) {
  if (player) return seekStep(index, stop)
  lens = -1
  const owner = reply
  show(stop && same(target, stop) ? stop : revision(target), false, target).then(() => {
    if (reply && reply === owner && same(target, page)) routeHere(index)
  })
}
function choose(mark: Mark) {
  if (!page) return
  if (pending.has(null)) return notify('Posting this selection…')
  if (reply) openPanel('write')
  const d = draft()
  const i = d.targets.findIndex((t) => same(t, page) && t.id === mark.id)
  if (i >= 0 && mark.state?.reviewInk) {
    const current = d.targets[i]!
    current.state = { ...current.state, reviewInk: mark.state.reviewInk }
    edited(d)
    persist(d)
    refresh()
    return
  }
  if (i >= 0) return removeTarget(i)
  else if (d.targets.length === 32) return notify('Post these 32 elements before adding more')
  else d.targets.push({ ...mark, key: page.key, version: page.version })
  if (autoSteps && !d.walk) d.walk = d.targets.map((t) => ({ text: t.label }))
  else d.walk?.push({ text: autoSteps ? mark.label : '' })
  d.whole = !d.targets.length && d.text ? whole() : null
  edited(d)
  persist(d)
  refresh()
}
addEventListener('message', (e: MessageEvent<unknown>) => {
  const sender = [...frames.values()].find((p) => p.frame?.contentWindow === e.source)
  if (!sender || !object(e.data)) return
  const { kind, payload } = e.data
  if (kind === 'ready') sender.ready?.()
  if (sender !== page) return
  if (kind === 'walkBounds' && take.active) annotations.bounds(payload, sender.frame, take.targets)
  if (kind === 'metrics' && object(payload) && inspecting && payload.request === proposalRequest) {
    const t = inspecting, m = payload.metrics
    if (
      !object(m) || typeof m.width !== 'number' || typeof m.height !== 'number' ||
      typeof m.border !== 'boolean'
    ) {
      stopProposal()
      return notify('Return to the visible element to preview a change')
    }
    const target = { label: t.label, id: t.id!, width: m.width, height: m.height, border: m.border }
    const box = $('proposal')
    box.hidden = false
    disposeProposal = propose(box, {
      target: () => target,
      preview: (change) => tell('preview', { mark: t, change }),
      add: (note) => {
        const n = draft().targets.indexOf(t) + 1
        if (!n || text.readOnly || voice.listening) return notify('Finish the current edit first')
        const value = (text.value ? '\n' : '') + note + ' [' + t.label.replace(/[\[\]\n]/g, ' ') +
          '](#' + n + ')'
        if (text.value.length + value.length > text.maxLength) return notify('Comment too long')
        text.setRangeText(value, text.value.length, text.value.length, 'end')
        save()
        text.focus()
      },
    })
    box.scrollIntoView({ block: 'nearest' })
  }
  if (kind === 'leftEdge' && typeof payload === 'number') paletteUI.leftEdge(payload)
  if (kind === 'leaveTools') {
    if (rail.dataset.mode === 'quick') {
      paletteUI.depart()
      rail.addEventListener('pointermove', resumeHover, { once: true })
    } else panelSurface.depart()
  }
  if (kind === 'editing') sender.edited = true
  if (kind === 'snapshot' && updateFrom === page && object(payload)) {
    updateFrom = null
    if (!pinned()) show(latest(page.key), true, null, payload)
    else incoming()
  }
  if (kind === 'walkMark' && take.taking && validMark(payload)) {
    take.mark({ key: sender.key, version: sender.version, id: payload.id, label: payload.label,
      state: payload.state ?? null })
  }
  if (kind === 'choose' && !take.active && !quick.inert && (pick || panel === 'write') && validMark(payload)) {
    choose(payload)
  }
  if (
    kind === 'similar' && panel === 'write' && !reply && object(payload) &&
    payload.id === similarId &&
    named(payload.reason, 256) && Array.isArray(payload.items) && payload.items.length <= 32 &&
    payload.items.every(validMark)
  ) {
    picker({ items: payload.items, state: {} }, payload.reason)
  }
  if (kind === 'list' && panel === 'write' && validList(payload)) picker(payload)
  if (kind === 'key' && typeof payload === 'string') shortcut(payload)
  if (kind === 'cursor' && pick && typeof payload === 'string') $('cursor').textContent = payload
  if (
    kind === 'placement' && !quick.inert && pick && !panel &&
    (payload === null || placement(payload))
  ) {
    placeNote(payload)
  }
  if (kind === 'thread' && typeof payload === 'string') {
    const thread = rootFor(payload)
    if (thread) openThread(thread)
  }
  if (kind === 'fault' && typeof payload === 'string') notify(payload)
})
const sections = {
  pages: 'Designs',
  versions: 'Revisions',
  write: 'Comment',
  inbox: 'Conversations',
  guide: 'Settings',
}
// The pen follows the visible bounds of the selection. Move the existing composer,
// so a mark, a multi-page comment and a dictated edit share one draft.
const quick = $('quick'), form = $('composer')
let anchor: Placement | null = null
const tray = selectionTray($('selectionTray'), {
  visit(index) {
    const target = draft().targets[index]
    if (target) jump(target, index)
  },
  remove(index) {
    removeTarget(index)
    if (!draft().targets.length) finishSelection()
  },
  clear: clearSelection,
  write() {
    if (panel) return shortcut('KeyM')
    writeHere(false, true)
  },
  emphasis(index) {
    const t = index === null ? undefined : draft().targets[index]
    tell('emphasis', t && same(t, page) && index !== null ? index + 1 : 0)
  },
})
function spansPages() {
  const targets = draft().targets
  return targets.some((t) => !same(t, targets[0]))
}
function updateSelection() {
  const targets = draft().targets
  const items = targets.map((t) => ({
    id: t.id ?? null,
    key: t.key,
    version: t.version,
    label: t.label,
    revision: historyFor(t.key).findLastIndex((r) => same(r, t)) + 1,
  }))
  tray.update(items, !take.active && !reply && panel !== 'write' && panel !== 'inbox', pending.has(null))
  $('clearMarks').hidden = take.active || !!reply || !targets.length
  $('clearMarks').toggleAttribute('disabled', pending.has(null))
}
function placeNote(rect: Placement | null) {
  if (spansPages()) rect = null
  if (rect && rect.last !== draft().targets.findLastIndex((t) => t.id && same(t, page)) + 1) return
  anchor = rect
  quick.hidden = !rect && form.parentElement !== quick
  if (!quick.hidden) positionNote()
}
function positionNote() {
  if (quick.hidden) return
  if (quick.hasAttribute('data-toolbar')) return placeFeedback(quick, rail, $('write'))
  const origin = $('canvas').getBoundingClientRect()
  if (quick.hasAttribute('data-collection')) {
    const box = $('selectionTray').getBoundingClientRect()
    const pen = $('selectionTray').querySelector('.ob-tray-pen')?.getBoundingClientRect() ?? box
    quick.style.left =
      Math.max(8, Math.min(innerWidth - quick.offsetWidth - 8, pen.right - quick.offsetWidth)) +
      'px'
    const y = box.top > innerHeight / 2 ? box.top - quick.offsetHeight - 8 : box.bottom + 8
    quick.style.top = Math.max(8, Math.min(innerHeight - quick.offsetHeight - 8, y)) + 'px'
    return
  }
  const r = anchor
    ? {
      left: anchor.left + origin.left,
      right: anchor.right + origin.left,
      top: anchor.top + origin.top,
      bottom: anchor.bottom + origin.top,
    }
    : { left: innerWidth / 2, right: innerWidth / 2, top: innerHeight / 2, bottom: innerHeight / 2 }
  const w = quick.offsetWidth, h = quick.offsetHeight
  // Prefer the lower-right corner. Keep the outline and numbered pins
  // visible even as the writing surface grows or the viewport shrinks.
  const pen = form.parentElement !== quick
  let left = pen && r.right + w + 16 <= innerWidth ? r.right + 8 : r.right - w
  let top = r.bottom + 8
  if (top + h > innerHeight - 8) {
    if (r.right + w + 16 <= innerWidth) {
      left = r.right + 8
      top = r.bottom - h
    } else if (r.left >= w + 16) {
      left = r.left - w - 8
      top = r.bottom - h
    } else if (r.top >= h + 32) {
      top = r.top - h - 24
    }
  }
  const clampX = (x: number) => Math.max(8, Math.min(x, innerWidth - w - 8))
  const clampY = (y: number) => Math.max(8, Math.min(y, innerHeight - h - 8))
  left = clampX(left)
  top = clampY(top)
  const button = $('restore').getBoundingClientRect()
  if (
    top + h >= button.top && top <= button.bottom && left + w >= button.left && left <= button.right
  ) {
    if (button.left >= w + 16) left = button.left - w - 8
    else if (button.right + w + 16 <= innerWidth) left = button.right + 8
    else top = button.top > h ? button.top - h - 8 : button.bottom + 8
  }
  quick.style.left = clampX(left) + 'px'
  quick.style.top = clampY(top) + 'px'
}
const tracking = new ResizeObserver(positionNote)
tracking.observe(quick)
tracking.observe($('selectionTray'))
new MutationObserver(positionNote).observe($('selectionTray'), { attributeFilter: ['data-dock'] })
tracking.observe($('canvas'))
function endNote() {
  anchor = null
  quick.hidden = true
  if (form.parentElement !== quick) return
  rememberCaret()
  quick.removeAttribute('data-toolbar')
  quick.removeAttribute('data-collection')
  delete quick.dataset.edge
  $('write').ariaExpanded = 'false'
  voice.stop()
  playback.stop()
  identity()
  form.hidden = true
  $('drawer').querySelector('footer')!.before(form)
  $('commentHere').hidden = false
}
function rememberCaret() {
  positions.set(reply, [
    text.selectionStart,
    text.selectionEnd,
    text.selectionDirection,
    $('writeView').scrollTop,
  ])
}
function writeHere(toolbar = false, collection = false) {
  if (take.active) return notify('Review or discard the walk first')
  if (panel || !page || (!toolbar && !collection && (!pick || !draft().targets.length))) return
  if (form.parentElement === quick && !toolbar) return text.focus()
  quick.toggleAttribute('data-collection', collection || (!toolbar && spansPages()))
  if (toolbar) {
    quick.dataset.edge = rail.dataset.edge ?? 'right'
    paletteUI.holdOpen()
    if (quick.hasAttribute('data-toolbar')) return foldNote()
    quick.dataset.toolbar = ''
    $('write').ariaExpanded = 'true'
  }
  quick.hidden = false
  $('commentHere').hidden = true
  quick.append(form)
  identity()
  form.hidden = false
  text.value = draft().text
  const previous = positions.get(null)
  if (previous) text.setSelectionRange(previous[0], previous[1], previous[2])
  text.placeholder = 'Leave a comment…'
  formStatus()
  positionNote()
  text.focus({ preventScroll: true })
}
$('commentHere').onclick = () => writeHere()
function foldNote() {
  const toolbar = quick.hasAttribute('data-toolbar')
  const collection = quick.hasAttribute('data-collection')
  endNote()
  highlight()
  if (toolbar) $('write').focus({ preventScroll: true })
  else if (collection && draft().targets.length) {
    $('selectionTray').querySelector<HTMLButtonElement>('.ob-tray-pen')?.focus()
  } else page?.frame.focus()
}
$('returnToMarks').onclick = foldNote
$('expandNote').onclick = () => shortcut('KeyM')
// Only a companion can offer the way back. The thread owns its draft.
// Never copy words into the separate whole-design comment.
type ReplyReturn = { thread: string; mark: number; stop: number; at: number; view: Panel }
let replyReturn: ReplyReturn | undefined
function resumable() {
  if (!replyReturn || !panel || panel !== replyReturn.view) return
  const { thread, mark, stop, at } = replyReturn
  const target = rootFor(thread)?.targets[mark]
  if (
    stop === occurrence && revisions[stop]?.at === at && target && same(target, page) &&
    draft(thread).text && !pending.has(thread)
  ) return replyReturn
  return undefined
}
function openWritingTab() {
  const saved = resumable()
  openPanel('write', saved?.thread, 'resume')
  if (saved && !player) routeHere(saved.mark)
}
function openPanel(which: Panel = '', thread: string | null = null, via?: 'tab' | 'resume') {
  if (which && take.active) {
    return notify('Review or discard the walk before opening the panel')
  }
  stopProposal()
  fieldVoice.stop()
  stopWalk()
  source.close()
  similarId = null
  if (!page) return
  if (panel === 'write') rememberCaret()
  endNote()
  untuck(false)
  playback.stop()
  voice.stop()
  if (which && which !== replyReturn?.view) replyReturn = undefined
  if (via === 'tab' && which && which !== panel && paired() && pair?.includes(which)) {
    const stop = revisions[occurrence]
    if (reply && replyMark?.thread === reply && stop && draft(reply).text && !pending.has(reply)) {
      replyReturn = {
        thread: reply,
        mark: replyMark.index,
        stop: occurrence,
        at: stop.at,
        view: which,
      }
    }
    clearPair()
  }
  panel = which
  reply = thread
  identity()
  layoutPanels()
  if (panel) body.classList.remove('quiet')
  if (!thread && panel) historyReturn = null
  pick = false
  paletteOpen(false)
  $('drawer').inert = !panel
  // Leave the outgoing contents intact for the closing slide.
  if (!panel) {
    for (const name of Object.keys(sections)) pressed($(name), false)
    refresh()
    routeHere()
    return
  }
  for (const name of Object.keys(sections)) {
    $(name + 'View').hidden = !shown(name)
    pressed($(name), name === panel)
  }
  $('heading').textContent = reply ? 'Conversation' : sections[panel] || ''
  $('back').hidden = !reply
  $('back').ariaLabel = historyReturn?.key === page.key ? 'Back to revisions' : 'All conversations'
  $('composer').hidden = panel !== 'write'
  $('collection').hidden = false
  $('search').hidden = $('options').hidden = !!reply
  $('chooser').hidden = true
  $('discussion').replaceChildren()
  text.value = draft(reply).text
  const previous = positions.get(thread)
  if (which === 'write' && previous) {
    text.setSelectionRange(previous[0], previous[1], previous[2])
  }
  text.placeholder = reply ? 'Reply…' : 'Leave a comment…'
  if (panel === 'inbox' || reply) unread = 0
  refresh()
  if (panel === 'write') {
    if (via === 'resume') restoreWalk()
    pausedWalk = undefined
  }
  if (panel === 'write') $('writeView').scrollTop = previous?.[3] ?? 0
  routeHere()
}
function refresh() {
  if (!page) return
  const count = draft().targets.length
  updateSelection()
  if (quick.hasAttribute('data-collection') && !spansPages()) endNote()
  if (quick.hasAttribute('data-toolbar') || quick.hasAttribute('data-collection')) positionNote()
  else if (!pick || !count || spansPages()) endNote()
  else {
    $('noteScope').textContent = count === 1
      ? 'Comment on mark 1'
      : 'Comment on ' + count + ' marks'
  }
  body.classList.toggle('picking', pick)
  if (!pick) $('cursor').textContent = ''
  launcher()
  $('pages').ariaLabel = 'Designs · ' + page.name
  const isCurrent = revisions[occurrence] === latest(page.key)
  const label = following && isCurrent ? 'Latest' : isCurrent ? 'Pinned' : 'Newer available'
  const number = position() + 1
  $('basis').textContent = page.key + ' · v' + number + ' · ' + label
  quickChoices()
  body.classList.toggle('live', connected && isCurrent && following)
  // A page exists only after the first snapshot, so the stream is defined.
  $('status').textContent = connected
    ? ''
    : events.readyState === EventSource.CLOSED
    ? 'Disconnected'
    : 'Reconnecting…'
  $('status').hidden = connected
  if (replyReturn && replyReturn.stop !== occurrence) replyReturn = undefined
  const writingTab = $('write')
  const resume = resumable()
  if (resume && writingTab.dataset.action !== 'resumeReply') {
    writingTab.dataset.commentKeys = writingTab.ariaKeyShortcuts || ''
    setIconAction(writingTab, { id: 'resumeReply', icon: 'reply', label: 'Resume reply' })
  } else if (!resume && writingTab.dataset.action === 'resumeReply') {
    setIconAction(writingTab, {
      id: 'comment',
      icon: 'write',
      label: 'Comment',
      shortcut: writingTab.dataset.commentKeys || '',
    })
    delete writingTab.dataset.commentKeys
  }
  setIconState(writingTab, {
    badge: panel === 'write' || resume ? 0 : count,
    badgeLabel: 'selected',
  })
  updateUnread()
  writingTab.dataset.hint = resume ? 'Resume reply' : 'Comment'
  $('pick').dataset.hint = pick ? 'Finish selecting' : 'Select'
  $('pick').ariaLabel = pick ? 'Finish selecting' : 'Select elements'
  pressed($('pick'), pick)
  pressed($('more'), pick)
  pressed($('inspect'), pick)
  pressed($('precise'), precise)
  if (shown('pages')) pageList()
  if (shown('versions') || inlineHistory && shown('pages')) versions()
  if (panel === 'write') composer()
  if (shown('inbox')) inbox()
  highlight()
}
// A revert can visit identical bytes twice. Feedback cites the bytes,
// while stepping through history follows each occurrence in save order.
function position() {
  if (!page) return -1
  return historyFor(page.key).findIndex((r) => r === revisions[occurrence])
}
// The root keeps its position and focus at either end of the sequence.
function rootStep() {
  return rail.dataset.edge === 'left' ? -1 : 1
}
function directions() {
  if (!page) return
  const list = historyFor(page.key), index = position()
  const forward = index >= 0 && index + 1 < list.length
  const root = $('versions'), other = $('older')
  const right = rootStep() === 1
  root.dataset.canAdvance = String(forward)
  const unavailable = right ? index <= 0 : !forward
  if (unavailable && document.activeElement === other) root.focus()
  other.disabled = unavailable
  other.ariaLabel = right ? 'Previous revision' : 'Next revision'
  if (root.ariaExpanded === 'true') {
    root.ariaDisabled = String(right ? !forward : index <= 0)
    root.ariaLabel = (right ? 'Next revision' : 'Previous revision') + ' · ' + (index + 1) +
      ' of ' +
      list.length
  } else {
    root.removeAttribute('aria-disabled')
    root.ariaLabel = 'Revisions · ' + $('basis').textContent
  }
}
function stepRevision(delta: number) {
  if (!page) return
  const next = historyFor(page.key)[position() + delta]
  if (next) show(next, false)
}
const deck = designDeck($('variants'), {
  choose: (key) => void show(latest(key)),
  save(index) {
    paletteUI.dismiss()
    $('pages').focus()
    void show(revisions[index], false)
  },
  full() {
    openPanel('versions')
    $('versions').focus()
  },
})
function quickChoices() {
  if (!page) return
  directions()
  const designs = new Map<string, { key: string; name: string; saves: number[] }>()
  revisions.forEach(({ key, name }, index) => {
    const item = designs.get(key)
    if (item) {
      item.name = name
      item.saves.push(index)
    } else designs.set(key, { key, name, saves: [index] })
  })
  deck.update(
    [...designs.values()].sort((a, b) => a.key.localeCompare(b.key)),
    page.key,
    occurrence,
  )
}
$('older').onclick = () => stepRevision(-rootStep())
function pageList() {
  if (!page) return
  $('proposals').replaceChildren()
  for (const key of 'ABCDE') {
    const r = latest(key)
    if (!r) continue
    const b = action('', () => show(latest(key)))
    b.append(make('b', key), make('span', r.name))
    pressed(b, key === page.key)
    if (key === page.key) b.insertAdjacentHTML('beforeend', glyph('check'))
    $('proposals').append(b)
  }
  if (room.recording) {
    $('pagesView').querySelector('h2')!.hidden = true
    $('lenses').hidden = true
    return
  }
  $('lenses').replaceChildren(...['Keep each view', ...viewNames].map((name, i) => {
    const button = action(name, () => {
      lens = i - 1
      compare()
      pageList()
      $('lenses').querySelectorAll('button')[i]?.focus()
    })
    pressed(button, lens === i - 1)
    if (lens === i - 1) button.insertAdjacentHTML('beforeend', glyph('check'))
    return button
  }))
}
// Group feedback by cited content. A later save of identical bytes points
// to the original group, never duplicating the discussion or implying its date.
function versions() {
  if (!page) return
  tree($('tree'), revisions, occurrence, (r) => void show(r, false), room)
  const key = page.key
  $('revisionTitle').textContent = page.key + ' · ' + page.name
  $('follow').textContent = following ? 'Pin revision' : 'Follow latest'
  const list = historyFor(page.key)
  const threads = new Map<string, Map<string, { m: Post; i: number }>>()
  const replies = new Map<string, number>(), first = new Map<string, number>()
  for (const m of messages) {
    if (m.parent) {
      replies.set(m.parent, (replies.get(m.parent) || 0) + 1)
      continue
    }
    m.targets.forEach((t, i) => {
      if (t.key !== key) return
      const group = threads.get(t.version) ?? new Map<string, { m: Post; i: number }>()
      threads.set(t.version, group)
      if (!group.has(m.id)) group.set(m.id, { m, i })
    })
  }
  const focus = $('history').contains(document.activeElement) ? document.activeElement?.id : null
  const rows = list.map((r, i) => {
    const current = r === revisions[occurrence]
    const row = make('section')
    const b = action('', () => show(historyFor(key)[i], false))
    b.id = 'save-' + r.key + '-' + i
    b.className = 'save'
    const label = make('span', r.name)
    label.append(make('small', stamp(r.at) + ' · ' + r.version.slice(0, 7)))
    b.append(make('b', 'v' + (i + 1)), label)
    if (i === list.length - 1) b.append(make('small', 'Latest'))
    pressed(b, current)
    row.append(b)
    const original = first.get(r.version)
    if (original !== undefined) {
      const samePage = action(
        'Same page as v' + (original + 1),
        () => $('save-' + r.key + '-' + original).focus(),
      )
      samePage.className = 'repeat'
      row.append(samePage)
    } else {
      first.set(r.version, i)
      for (const { m, i: target } of threads.get(r.version)?.values() || []) {
        const entry = action('', () => openThread(m, target, { row: entry.id, stop: r }))
        entry.id = 'thread-' + r.key + '-' + i + '-' + m.id
        entry.className = 'feedback'
        const n = replies.get(m.id) || 0
        entry.append(
          make(
            'small',
            m.author + ' · ' + stamp(m.at) +
              (n ? ' · ' + n + (n === 1 ? ' reply' : ' replies') : ''),
          ),
          make('span', preview(m)),
        )
        row.append(entry)
      }
    }
    return row
  })
  $('history').replaceChildren(...rows.reverse())
  if (focus) document.getElementById(focus)?.focus({ preventScroll: true })
}
$('follow').onclick = () => page && show(following ? page : latest(page.key), !following)
function targetList() {
  return reply ? rootFor(reply)?.targets ?? [] : draft().targets
}
// Numbers are local to one thread's ordered, immutable targets. Never
// reinterpret user text as HTML or an external URL.
const links = /\[([^\[\]\n]+)\]\(#([1-9]\d*)\)|\[\[([^\[\]\n]+)\]\]/g
function invalidLink(value: string, count: number) {
  for (const m of value.matchAll(links)) if (Number(m[2]) > count) return m[2]
  return undefined
}
function finishSelection() {
  notify('Selection cleared')
  if (panel === 'write' || form.parentElement === quick) text.focus({ preventScroll: true })
  else if (pick) page?.frame.focus()
  else $('restore').focus({ preventScroll: true })
}
$('clearMarks').onclick = clearSelection
function clearSelection() {
  if (take.active) return
  const d = draft()
  if (!page || reply || pending.has(null) || !d.targets.length) return
  if (voice.listening) return notify('Finish dictation before changing the selection')
  const unlinked = d.text.replace(links, (token, words: string, id: string) => id ? words : token)
  const cues = d.walk?.flatMap((c) => [c.text, c.question]).filter(Boolean) ?? []
  const kept = [unlinked, ...cues].filter(Boolean).join('\n')
  if (kept.length > text.maxLength) {
    return notify('Stage the walkthrough first to keep all its words')
  }
  const snapshot = JSON.stringify(d)
  const target = whole()
  function clear() {
    if (pending.has(null) || JSON.stringify(d) !== snapshot || !same(target, page)) {
      return notify('Selection changed. Review the marks again.')
    }
    stopProposal()
    fieldVoice.stop()
    source.close()
    d.targets = []
    d.text = kept
    d.whole = kept ? target : null
    delete d.walk
    delete d.responds
    edited(d)
    if (panel === 'write' || form.parentElement === quick) text.value = kept
    persist(d)
    refresh()
    formStatus()
    finishSelection()
  }
  if (kept === d.text && !d.responds) return clear()
  const prompt = $('clearPrompt') as HTMLDialogElement
  prompt.returnValue = ''
  prompt.onclose = () => {
    if (prompt.returnValue === 'clear') clear()
  }
  prompt.showModal()
}
function removeTarget(index: number) {
  if (take.active) return
  stopProposal()
  fieldVoice.stop()
  source.close()
  const cue = draft().walk?.[index]
  if (cue && (cue.text || cue.question)) {
    return notify('Clear that step’s caption and question before removing it')
  }
  if (pending.has(null)) return
  if (voice.listening) return notify('Finish dictation before changing the selection')
  const d = draft()
  const n = index + 1
  if (Array.from(d.text.matchAll(links)).some((m) => Number(m[2]) === n)) {
    notify('Remove the link to mark ' + n + ' from the draft first')
    return
  }
  d.text = d.text.replace(
    links,
    (match, words: string, id: string) => +id > n ? '[' + words + '](#' + (+id - 1) + ')' : match,
  )
  d.walk?.splice(index, 1)
  if (!d.walk?.length) {
    delete d.walk
    delete d.responds
  }
  d.targets.splice(index, 1)
  if (!d.targets.length && d.text) d.whole = whole()
  edited(d)
  if (panel === 'write' || form.parentElement === quick) {
    text.value = d.text
    formStatus()
  }
  persist(d)
  refresh()
}
function cite(t?: Target, i = 0) {
  if (text.readOnly) return
  const start = text.selectionStart
  const selected = text.value.slice(start, text.selectionEnd)
  const words = selected || (t ? t.label.replace(/[\[\]\n]/g, ' ') : 'concept')
  const inside = Array.from(text.value.matchAll(links)).some((m) =>
    start < m.index + m[0].length && text.selectionEnd > m.index
  )
  if (inside || /[\[\]\n]/.test(words)) {
    return notify('Select words within a single line, outside other links')
  }
  const token = t ? '[' + words + '](#' + (i + 1) + ')' : '[[' + words + ']]'
  if (
    text.value.length + token.length - (text.selectionEnd - text.selectionStart) > text.maxLength
  ) {
    return notify('Link exceeds the comment limit')
  }
  text.setRangeText(token, text.selectionStart, text.selectionEnd, 'end')
  if (!t && !selected) text.setSelectionRange(start + 2, start + 2 + words.length)
  text.focus()
  save()
}
function closeLinks() {
  $('citations').hidden = true
  $('insertMark').ariaExpanded = 'false'
}
$('topic').onclick = () => {
  closeLinks()
  cite()
}
$('insertMark').onclick = () => {
  if (!$('citations').hidden) {
    closeLinks()
    return text.focus()
  }
  const targets = targetList().slice()
  $('citations').hidden = false
  $('insertMark').ariaExpanded = 'true'
  $('linkFilter').hidden = $('linkResults').hidden = !targets.length
  if (!targets.length) return $('topic').focus()
  choices($('linkFilter'), $('linkResults'), targets.map((t) => t.label), (i) => {
    const mark = targets[i]!
    const b = action(mark.key + ' · ' + (i + 1) + '  ' + mark.label, () => {
      closeLinks()
      if (targetList()[i] !== mark) {
        text.focus()
        return notify('Selection changed. Choose the mark again.')
      }
      cite(mark, i)
    })
    b.dataset.cite = String(i + 1)
    return b
  })
}
const stageNote = collect({
  root: $('collection'),
  storage: room.key('collection'),
  staged(note) {
    stagedReceipt = { parent: note.parent ?? null,
      status: 'Staged privately · not posted · ' + stamp(Date.now()) }
    formStatus()
  },
  notify,
  lookup: (id) => rootFor(id),
  take() {
    const d = draft(reply)
    if (
      d.attempt || pending.has(reply) || voice.listening || fieldVoice.listening || d.conflict ||
      d.previous !== JSON.stringify(stored(d.key))
    ) {
      throw Error('Draft changed or in use. Review it before staging.')
    }
    return {
      text: d.text,
      targets: reply ? [] : d.targets.length ? d.targets : d.text ? [d.whole ?? whole()] : [],
      ...(reply ? { parent: reply } : {}),
      ...(d.walk ? { walk: d.walk } : {}),
      ...(d.responds ? { responds: d.responds } : {}),
      ...(d.answer !== undefined ? { answer: d.answer } : {}),
    }
  },
  accept(note) {
    const { parent = null, ...data } = note, d = draft(parent)
    if (
      parent !== reply &&
      (d.text || d.targets.length || d.walk || d.answer !== undefined || d.responds || d.conflict ||
        pending.has(parent) || d.previous !== JSON.stringify(stored(d.key)))
    ) throw Error('Destination draft in use')
    stopProposal()
    delete d.walk
    delete d.answer
    delete d.responds
    edited(d)
    delete d.separate
    Object.assign(d, data, { whole: null })
    persist(d)
    if (parent !== reply) openPanel('write', parent)
    text.value = d.text
    refresh()
    if (form.parentElement === quick) foldNote()
    if (panel === 'write') text.focus()
  },
})
function linkedText(value: string, targets: Target[]) {
  const p = make('p')
  let end = 0
  for (const m of value.matchAll(links)) {
    const [, , id, topic] = m
    const i = Number(id) - 1, t = targets[i]
    if (!t && !topic?.trim()) continue
    p.append(value.slice(end, m.index))
    const words = m[1] ?? m[3] ?? m[0]
    const b = t
      ? action(words, () => jump(t, i), words + ' · ' + t.key + ' · ' + t.label)
      : action(words, () => {
        filterPage = false
        $('find').value = m[0]
        openPanel('inbox')
        $('find').focus()
      }, 'Find conversations about ' + topic)
    b.className = t ? 'citation' : 'citation concept'
    if (t) {
      b.onpointerenter = b.onfocus = () => tell('emphasis', same(t, page) ? i + 1 : 0)
      b.onpointerleave = b.onblur = () => tell('emphasis', 0)
    }
    p.append(b)
    end = m.index + m[0].length
  }
  p.append(value.slice(end))
  return p
}
// A walkthrough is a projection over a thread's immutable mark order. Keep
// partially authored steps private, including empty captions during editing.
let player: ReturnType<typeof makeWalk> | undefined
// A shared step addresses content. The local walk remembers which save
// opened it, including across a detour to another design. Snapshots replace
// revision objects, so validate the original index and time on each return.
let walkOrigin: { index: number; at: number } | undefined
// One local return point. No timer, audio or completion token survives
// a layout change. The selected step may still be waiting for a frame.
let pausedWalk: {
  thread: string
  step: number
  origin: typeof walkOrigin
  interruptedAt: number | undefined
} | undefined
let advanceTimer: number | undefined
function pauseWalk() {
  clearTimeout(advanceTimer)
  player?.pause()
  const button = document.getElementById('playWalk')
  if (button) button.textContent = 'Play'
}
function stopWalk() {
  if (player && reply) {
    pausedWalk = {
      thread: reply,
      step: Number(player.current.target.part),
      origin: walkOrigin,
      interruptedAt: loadingWalk === player ? occurrence : undefined,
    }
  }
  pauseWalk()
  player = undefined
  walkOrigin = undefined
  $('walkView').replaceChildren()
}
function restoreWalk() {
  if (!player || !pausedWalk || pausedWalk.thread !== reply) return
  const { step, origin, interruptedAt } = pausedWalk
  if (!targetList()[step]) return
  walkOrigin = origin
  player.seek(step)
  // A settled step only needs its controls back. Replaying its jump
  // would scroll the design even if the reader moved while in Quick.
  if (interruptedAt === occurrence) projectStep()
  else paintStep(player)
}
document.addEventListener('visibilitychange', () => {
  if (document.hidden) pauseWalk()
})
function seekStep(i: number, stop = revisions[occurrence]) {
  if (!player || !targetList()[i]) return
  pauseWalk()
  player.seek(i)
  projectStep(stop)
}
function returnWalk() {
  if (!reply || !player?.current.question) return
  pauseWalk()
  const d = draft(), step = Number(player.current.target.part), target = targetList()[step]
  if (!target || d.text || d.targets.length || d.conflict || pending.has(null)) {
    return notify('Finish or stage the current comment first. Your reply stays here.')
  }
  d.responds = { thread: reply, step }
  d.targets = [structuredClone(target)]
  d.walk = [{ text: '' }]
  d.whole = null
  edited(d)
  persist(d)
  openPanel('write')
  $('walkView').querySelector('textarea')?.focus()
}
function paintStep(run: ReturnType<typeof makeWalk>) {
  const step = run.current
  const i = Number(step.target.part)
  const targets = targetList()
  const mark = targets[i]
  if (!mark) return
  displayCaption($('caption'),step)
  $('question').textContent = step.question || ''
  $('answerStep').hidden = $('returnWalk').hidden = !step.question
  $('stepNumber').textContent = (step.group ? step.group + ' · ' : '') + (i + 1) + ' / ' + targets.length + ' · ' + mark.label
  $('playWalk').textContent = run.pending ? 'Pause' : 'Play'
  ;($('prevStep') as HTMLButtonElement).disabled = i === 0
  ;($('nextStep') as HTMLButtonElement).disabled = i + 1 === targets.length
}
function projectStep(stop = revisions[occurrence]) {
  const run = player
  if (!run) return
  const step = run.current
  const i = Number(step.target.part)
  const mark = targetList()[i]
  if (!mark) return
  const value = run.pending
  const owner = reply
  const key = step.at.id
  paintStep(run)
  playback.stop()
  lens = -1
  const origin = walkOrigin && revisions[walkOrigin.index]
  const selected = origin && origin.at === walkOrigin?.at && same(mark, origin)
    ? origin
    : stop && same(mark, stop)
    ? stop
    : revision(mark)
  if (!walkOrigin && selected) walkOrigin = { index: revisions.indexOf(selected), at: selected.at }
  show(selected, false, mark, null, run).then(() => {
    if (player !== run || run.current.at.id !== key || reply !== owner) return
    if (!page || !same(mark, page)) return pauseWalk()
    if (owner) routeHere(i)
    else history.replaceState(null, '', room.link(locationFor(page)))
    tell('emphasis', i + 1)
    if (value && run.pending === value) {
      advanceTimer = setTimeout(() => {
        if (player === run && run.complete(value)) {
          if (run.current.at.id === key) pauseWalk()
          else projectStep()
        }
      }, Math.max(3000, step.text.split(/\s+/).length * 380))
    }
  })
}
function walkthrough() {
  const view = $('walkView'), d = draft(reply), root = rootFor(reply)
  const cues = root?.walk ?? d.walk
  $('recordWalkPanel').hidden = !!reply || take.active
  $('walk').hidden = !!reply || !d.targets.length || take.active
  $('walk').textContent = cues ? 'Remove steps' : 'Edit as steps'
  pressed($('walk'), !!cues)
  view.hidden = !cues
  if (!cues) {
    view.replaceChildren()
    return
  }
  if (root) {
    if (!player) {
      player = makeWalk(cues, root.targets, root.id)
      const index = () => Number(player?.current.target.part)
      const nav = make('div')
      nav.className = 'row'
      const prev = action('', () => seekStep(index() - 1), 'Previous step')
      prev.innerHTML = glyph('back')
      prev.id = 'prevStep'
      const play = action('Play', () => {
        if (!player || player.pending) return pauseWalk()
        const restart = index() === cues.length - 1
        if (restart) player.seek(0)
        if (!restart || !player.current.question) player.play()
        projectStep()
      })
      play.id = 'playWalk'
      const next = action('', () => seekStep(index() + 1), 'Next step')
      next.innerHTML = glyph('forward')
      next.id = 'nextStep'
      const counter = make('strong')
      counter.id = 'stepNumber'
      nav.append(counter, prev, play, next)
      const caption = make('span'), question = make('strong')
      caption.id = 'caption'
      question.id = 'question'
      const answer = action('Answer this step', () => {
        if (!player || pending.has(reply)) return
        pauseWalk()
        d.answer = index()
        edited(d)
        persist(d)
        formStatus()
        text.focus()
      })
      answer.id = 'answerStep'
      const respond = action('Return walkthrough', returnWalk, 'Answer with a new walkthrough')
      respond.id = 'returnWalk'
      const read = make('button')
      read.dataset.listen = 'step'
      read.ariaLabel = read.title = 'Read step aloud'
      read.innerHTML = glyph('listen')
      nav.append(read)
      view.setAttribute('aria-live', 'polite')
      const narrative = make('p')
      narrative.id = 'narrative'
      narrative.append(caption, document.createTextNode(' '), question)
      view.append(nav, narrative, answer, respond)
      paintStep(player)
      play.hidden = cues.length === 1
    }
    return
  }
  if (view.childElementCount === cues.length) return
  const before = d.targets.slice()
  const backup = structuredClone(cues)
  editWalk(view, d.targets, cues, i => {
    const mark = d.targets[i]
    if (mark) jump(mark, i)
  }, (structural, order) => {
    if (order) {
      const changed = remapLinks(d.text, order)
      if (changed.length > text.maxLength) {
        d.targets = before
        d.walk = backup
        notify('Shorten the comment to keep all citations after this move')
        return refresh()
      }
      carryEvidence(before, d.targets, order)
      d.text = text.value = changed
    }
    edited(d)
    persist(d)
    if (structural) {
      fieldVoice.stop()
      refresh()
    } else {
      backup.splice(0, backup.length, ...structuredClone(cues))
      formStatus()
    }
  })
  showEvidence(view, d.targets)
}

// A take has no post action. Review transfers only its editable captions
// and public marks to the ordinary draft. Discard leaves that draft intact.
const annotations = margin((i, value): void => { take.edit(i, value) })
const take = capture({
  preview: annotations.preview,
  insert: annotations.insert,
  redraw: highlight,
  notify,
  end(targets, cues) {
    if (!targets.length) {
      updateSelection()
      highlight()
      $('restore').focus({ preventScroll: true })
      return
    }
    const d = draft()
    d.walk ??= d.targets.map(t => ({ text: t.label }))
    d.targets.push(...targets)
    d.walk.push(...cues)
    if (!d.text.trim()) d.text = 'Walkthrough · ' + targets[0]!.label
    d.whole = null
    edited(d)
    persist(d)
    openPanel('write')
    $('writeView').scrollTop = 0
    $('walkView').querySelector('textarea')?.focus({ preventScroll: true })
  },
})
function beginWalk() {
  if (!page || pending.has(null)) return
  if (take.active) return $('walkPoint').focus()
  const d = draft()
  if (d.attempt || d.conflict || d.targets.length >= 32) {
    return notify('Resolve or stage this draft before starting a walk')
  }
  openPanel()
  body.classList.remove('quiet')
  take.begin(32 - d.targets.length, whole())
  updateSelection()
}
$('recordWalk').onclick = $('recordWalkPanel').onclick = beginWalk
let autoSteps = false
$('autoSteps').onclick = () => {
  autoSteps = !autoSteps
  pressed($('autoSteps'), autoSteps)
  if (autoSteps && !pick) togglePick()
}
$('walk').onclick = () => {
  const d = draft()
  if (reply || !d.targets.length || pending.has(null)) return
  if (d.walk) {
    if (d.walk.some((c) => c.text || c.question || c.group)) {
      return notify('Clear your captions and questions to remove the walkthrough')
    }
    delete d.walk
    delete d.responds
    autoSteps = false
    pressed($('autoSteps'), false)
  } else d.walk = d.targets.map(() => ({ text: '' }))
  edited(d)
  persist(d)
  refresh()
  $('walkView').querySelector('textarea')?.focus()
}
$('detachAnswer').onclick = () => {
  const d = draft(reply)
  if (pending.has(reply)) return
  delete d.responds
  delete d.answer
  edited(d)
  persist(d)
  formStatus()
}

let inspecting: Target | undefined, disposeProposal: (() => void) | undefined, proposalRequest = 0
function stopProposal() {
  inspecting = undefined
  disposeProposal?.()
  disposeProposal = undefined
  $('proposal').hidden = true
}
function composer() {
  const targets = targetList()
  for (const b of $('matches').querySelectorAll<HTMLButtonElement>('button')) {
    pressed(
      b,
      targets.some((t) => same(t, page) && t.id === b.dataset.mark),
    )
  }
  walkthrough()
  const wholeTarget = targets[0] ?? draft().whole ?? whole()
  $('scope').textContent = targets.length > 1 || wholeTarget.id
    ? targets.length + ' mark' + (targets.length === 1 ? '' : 's')
    : 'Whole design · ' + wholeTarget.key
  $('targets').replaceChildren(...targets.map((t, i) => {
    const row = make('div')
    row.className = 'row'
    const rev = historyFor(t.key).findLastIndex((r) => same(r, t)) + 1
    const go = action('', () => jump(t, i), t.label + ' · ' + t.key + ' v' + rev)
    go.onpointerenter = go.onfocus = () => tell('emphasis', same(t, page) ? i + 1 : 0)
    go.onpointerleave = go.onblur = () => tell('emphasis', 0)
    const tag = make('span', t.key + ' · ' + (i + 1))
    tag.className = 'tag'
    go.append(tag, make('span', t.label))
    row.append(go)
    const link = action('', () => cite(t, i), 'Link words to ' + t.label)
    link.className = 'cite'
    link.innerHTML = glyph('link')
    row.append(link)
    if (t.id && !t.id.startsWith('@')) {
      const inspect = action(
        '',
        () => source.inspect(t, inspect),
        'Inspect archived source for ' + t.label,
      )
      inspect.dataset.source = t.id
      inspect.innerHTML = glyph('source')
      row.append(inspect)
    }
    if (!reply) {
      if (t.id && !t.id.startsWith('@') && same(t, page)) {
        const similar = action('', () => {
          similarId = t.id ?? null
          tell('similar', { id: t.id })
        }, 'Find elements like ' + t.label)
        similar.dataset.similar = t.id
        similar.innerHTML = glyph('similar')
        const suggest = action('', () => {
          const closing = inspecting === t
          stopProposal()
          if (closing) return
          inspecting = t
          tell('preview', { mark: t, request: ++proposalRequest, change: null })
        }, 'Preview size and border changes for ' + t.label)
        suggest.dataset.suggest = t.id
        suggest.innerHTML = glyph('float')
        row.append(similar, suggest)
      }
      const remove = iconButton({
        id: 'selection.remove',
        icon: 'unmark',
        label: 'Remove ' + t.label,
      })
      remove.onclick = () => {
        removeTarget(i)
        $('more').focus()
      }
      row.append(remove)
    }
    return row
  }))
  const related = $('related')
  related.replaceChildren()
  for (const m of messages) {
    if (m.parent || m.id === reply) continue
    const index = m.targets.findIndex((mark) =>
      mark.id && !mark.id.startsWith('@') &&
      targets.some((t) => t.key === mark.key && t.id === mark.id)
    )
    if (index < 0) continue
    if (!related.childElementCount) related.append(make('h2', 'Same element across revisions'))
    const mark = m.targets[index]!
    related.append(
      action(
        mark.key + ' · ' + mark.version.slice(0, 7) + ' · ' + preview(m),
        () => openThread(m, index),
      ),
    )
  }
  const original = draft().whole
  if (!reply && !targets.length && original && !same(original, page)) {
    $('targets').append(action('Return to draft revision', () => jump(original)))
  }
  if (reply) {
    for (
      const m of messages.filter((m) =>
        m.id === reply || m.parent === reply || m.responds?.thread === reply
      )
    ) {
      if (document.getElementById('post-' + m.id)) continue
      if (m.responds?.thread === reply) {
        const step = m.responds.step
        const returned = action(
          m.author + ' · Return walk for step ' + (step + 1),
          () => openThread(m),
        )
        returned.id = 'post-' + m.id
        returned.dataset.returned = String(step)
        $('discussion').append(returned)
        continue
      }
      const article = make('article')
      article.id = 'post-' + m.id
      const by = make('div')
      by.className = 'row'
      const read = make('button')
      read.type = 'button'
      read.dataset.listen = 'comment'
      read.title = read.ariaLabel = 'Read comment aloud'
      read.innerHTML = glyph('listen')
      by.append(make('strong', m.author), make('small', stamp(m.at)), read)
      article.append(by)
      if (m.responds) {
        const { thread, step } = m.responds
        const origin = rootFor(thread)
        if (origin) {
          article.append(
            action(
              '↳ ' + origin.author + ' · ' + origin.walk?.[step]?.question,
              () => openThread(origin, step),
            ),
          )
        }
      }
      const walk = rootFor(reply)?.walk
      if (walk && validAnswer(m.answer, walk)) {
        const step = m.answer
        article.append(
          action('↳ ' + (step + 1) + ' · ' + walk[step]?.question, () => seekStep(step)),
        )
      }
      article.append(linkedText(m.text, targets))
      $('discussion').append(article)
    }
  }
  formStatus()
}
let similarId: string | null = null
function picker({ items, state }: { items: Mark[]; state: View }, reason = '') {
  $('chooser').hidden = false
  choices($('filter'), $('matches'), items.map((t) => t.label), (index) => {
    const t = items[index]!
    const b = action(t.label, () => {
      // The list belongs to the view that produced it. Commit locally
      // before a quick page switch can lose a second frame round trip.
      if (reason) {
        tell('select', t)
        return
      }
      choose({ ...t, state })
      $('chooser').hidden = true
      $('search').focus()
    })
    b.dataset.mark = t.id
    pressed(b, draft().targets.some((x) => same(x, page) && x.id === t.id))
    return b
  }, (summary) => {
    $('reason').textContent = [reason, summary].filter(Boolean).join(' · ')
  })
}
$('search').onclick = () => {
  if ($('chooser').hidden) tell('list')
  else $('chooser').hidden = true
}
function roots() {
  const q = $('find').value.trim().toLowerCase()
  const found = new Set(
    messages.filter((m) =>
      (m.author + ' ' + m.text).toLowerCase().includes(q) ||
      m.walk?.some((c) => (c.text + ' ' + (c.question ?? '')).toLowerCase().includes(q))
    ).map((m) => m.parent || m.id),
  )
  return messages.filter((m) =>
    !m.parent && (!filterPage || m.targets.some((t) => t.key === page?.key)) &&
    (found.has(m.id) || m.targets.some((t) => t.label.toLowerCase().includes(q)))
  )
}
function preview(m: Post) {
  return m.text.replace(links, (_, words: string, _id: string, concept: string) => words || concept)
}
function inbox() {
  pressed($('here'), filterPage)
  pressed($('all'), !filterPage)
  const list = $('threads')
  const buttons = new Map(Array.from(list.querySelectorAll('button'), (b) => [b.id, b]))
  const children = new Map<string, number>()
  for (const m of messages) if (m.parent) children.set(m.parent, (children.get(m.parent) || 0) + 1)
  const items = roots()
  const last = messages.find(post => post.id === lastPost)
  for (const [i, m] of items.entries()) {
    const id = 'root-' + m.id
    let b = buttons.get(id)
    if (!b) {
      b = action('', () => openThread(m))
      b.id = id
      b.append(
        make('strong', m.author),
        make('small'),
        make('span', preview(m)),
        make('small', m.targets.map((t) => t.key + ' · ' + t.label).join(' / ')),
      )
      list.append(b)
    }
    if (b.firstChild) b.firstChild.textContent = (i + 1) + ' · ' + m.author
    const n = children.get(m.id) || 0
    if (b.children[1]) {
      b.children[1].textContent = n ? n + ' ' + (n === 1 ? 'reply' : 'replies') : stamp(m.at)
    }
    if (last && (last.parent ?? last.id) === m.id && b.children[1]) {
      b.children[1].textContent = delivered(last)
    }
    buttons.delete(id)
  }
  for (const b of buttons.values()) b.remove()
  list.querySelector('p')?.remove()
  if (!items.length) {
    list.append(make('p', messages.length ? 'No matching conversations' : 'No comments yet'))
  }
  highlight()
}
let historyReturn: { key: string; id: string; scroll: number; view: ViewName } | null = null
function openThread(m: Post, index = 0, origin?: { row: string; stop: Revision }) {
  if (take.active) return notify('Review or discard the walk first')
  const target = m.targets[index] || m.targets[0]
  if (!page || !target) return
  historyReturn = origin
    ? {
      key: origin.stop.key,
      id: origin.row,
      scroll: $('versionsView').scrollTop,
      view: panel && panel !== 'write' ? panel : 'versions',
    }
    : null
  openPanel('write', m.id)
  if (m.walk) seekStep(index, origin?.stop)
  else jump(target, index, origin?.stop)
}
$('find').oninput = inbox
$('here').onclick = () => {
  filterPage = true
  inbox()
}
$('all').onclick = () => {
  filterPage = false
  inbox()
}
$('back').onclick = () => {
  if (!historyReturn || historyReturn.key !== page?.key) return openPanel('inbox')
  const saved = historyReturn
  openPanel(saved.view)
  $('versionsView').scrollTop = saved.scroll
  document.getElementById(saved.id)?.focus({ preventScroll: true })
}
function submitIntent(parent: string | null, intent: Required<Intent>): Promise<Post> {
  const known = () => messages.find(m => m.id === intent.id && matchesReceipt(intent.body, m))
  const confirmed = known()
  if (confirmed) return Promise.resolve(confirmed)
  const snapshot = new Promise<Post>(resolve => {
    pending.set(parent, () => {
      const match = known()
      if (match) resolve(match)
    })
  })
  const response = fetch(room.messages, {
    method: 'POST',
    redirect: 'error',
    headers: { 'Content-Type': 'application/json' },
    body: intent.body,
    signal: AbortSignal.timeout(12000),
  }).then(async res => {
    const result: unknown = await res.json()
    if (!res.ok) throw Error(object(result) && named(result.error, 240) ? result.error : 'Post refused')
    if (!validPost(result) || !matchesReceipt(intent.body, result)) throw Error('Unexpected post receipt')
    return result
  })
  // The slower path can never clear a later draft or move the reader.
  return Promise.race([snapshot, response])
}
$('composer').onsubmit = async (e) => {
  e.preventDefault()
  if (take.active) return notify('Review or discard the walk first')
  if (fieldVoice.listening) return notify('Finish dictation before submitting')
  if ($('send').disabled) return
  if (staged) {
    await stageNote()
    return
  }
  const parent = reply
  const d = draft(parent)
  const author = d.attempt?.author ?? $('author').value.trim()
  if (!author) {
    form.append($('identity'))
    $('author').focus()
    return
  }
  identity()
  if (d.conflict || pending.has(parent)) return
  if (!parent && !d.targets.length && !d.whole) d.whole = whole()
  pending.set(parent, null)
  delete d.issue
  updateSelection()
  formStatus()
  try {
    const intent = await reserveIntent(
      room.key(d.key), d, author,
      identity => envelope(d, parent, identity),
      intent => JSON.stringify(recordFor(d, intent)),
    )
    // The lock covers the durable intent only. A second tab can now see
    // and explicitly retry that exact ID, never mint a second one for it.
    if (d.conflict || d.attempt !== intent || d.previous !== JSON.stringify(stored(d.key))) {
      d.conflict = true
      return
    }
    const m = await submitIntent(parent, intent)
    const index = messages.findIndex((x) => x.id === m.id)
    if (index < 0) messages.push(m)
    else messages[index] = m
    if (!acknowledge(d, m)) return
    if (reply === parent && panel === 'write') {
      openPanel('write', parent || m.id)
      if (m.walk) seekStep(0)
      else if (player && m.answer !== undefined) seekStep(m.answer)
      if (!player) {
        $('writeView').scrollTop = $('writeView').scrollHeight
        text.focus()
      }
    } else if (parent === null && form.parentElement === quick) {
      pick = false
      foldNote()
    }
    notify(delivered(m))
  } catch (error) {
    const reason = error instanceof Error && !(error instanceof DOMException)
      ? error.message : 'Check room access and browser storage'
    if (!d.attempt) d.issue = 'Not sent · ' + reason
    notify((d.attempt ? 'Delivery unconfirmed · ' : 'Not sent · ') + reason)
  } finally {
    pending.delete(parent)
    refresh()
    if (parent === null && form.parentElement === quick) formStatus()
  }
}
function togglePick() {
  if (take.active) return $('walkPoint').click()
  stopProposal()
  fieldVoice.stop()
  const start = !pick
  untuck(false)
  if (reply) openPanel('write')
  body.classList.remove('quiet')
  paletteOpen(false)
  pick = start
  refresh()
  page?.frame.focus()
}
$('inspect').onclick = $('more').onclick = $('pick').onclick = togglePick
$('precise').onclick = () => {
  precise = !precise
  if (!pick) togglePick()
  else refresh()
}
function close() {
  openPanel()
  $('restore').focus({ preventScroll: true })
}
const rail = $('float')
const panelSurface = surface(rail, $('canvas'))
// Crossing directly into a design can skip pointerleave. Arm the same
// one-shot departure signal as Quick without enabling its shortcuts.
rail.addEventListener('pointerover', (event) => {
  if (event.target instanceof Element && event.target.closest('#side,#surfaceEdges')) {
    tell('watchTools')
  }
})
tracking.observe(rail)
rail.addEventListener('transitionend', (e) => {
  if (e.target === $('write') && quick.hasAttribute('data-toolbar')) positionNote()
})
const positions = new Map<
  string | null,
  [number, number, 'forward' | 'backward' | 'none', number]
>()
type ViewName = keyof typeof sections
let divider: ReturnType<typeof split> | undefined
let pair: [ViewName, ViewName] | undefined
let lastPanel: Panel = 'pages'
let lastReply: string | null = null
let inlineHistory = false
const paired = () =>
  !!panel && !!pair?.includes(panel) &&
  (panel === 'write' || !pair.includes('write'))
const shown = (name: string) => panel === name || !!(paired() && pair?.some((n) => n === name))
function layoutPanels() {
  dismissSplit()
  if (panel) {
    lastPanel = panel
    lastReply = reply
  }
  const related = panel === 'pages' || panel === 'versions'
  $('divide').hidden = !related && !paired()
  $('divide').title = paired() ? 'Return to one pane' : 'Show designs and revisions together'
  setIconAction($('divide') as HTMLButtonElement, {
    id: paired() ? 'pane.join' : 'pane.split',
    icon: paired() ? 'joinRows' : 'splitRows',
    label: $('divide').title,
  })
  pressed($('divide'), paired())
  // Keep both panes at their reading heights behind Quick. Removing
  // the divider here expands the shorter pane and clamps its scroll.
  if (panel) divider?.show(paired())
  else divider?.cancel()
  $('integrate').hidden = !related
  const inline = inlineHistory && shown('pages') && !shown('versions')
  pressed($('integrate'), inline)
  const host = inline ? $('inlineHistory') : $('savedTree')
  if ($('tree').parentElement !== host) host.append($('tree'))
  setIconAction(
    $('expand'),
    panel
      ? { id: 'quick', icon: 'collapse', label: 'Quick actions' }
      : { id: 'workspace', icon: 'expand', label: 'Open workspace' },
  )
  if (panel) $('write').removeAttribute('aria-expanded')
  else $('write').ariaExpanded = 'false'
  $('expand').dataset.hint = $('expand').ariaLabel ?? ''
  for (const name of Object.keys(sections) as (keyof typeof sections)[]) {
    $(name).dataset.label = panel === name
      ? (reply ? 'Reply' : name === 'inbox' ? 'Threads' : sections[name])
      : ''
    if (panel && name !== panel) {
      $(name).setAttribute(
        'aria-description',
        paired() && pair?.includes(name)
          ? 'Shift Enter keeps only the active pane.'
          : 'Shift Enter splits this view with the active pane.',
      )
    } else $(name).removeAttribute('aria-description')
  }
}
function clearPair() {
  divider?.show(false)
  divider = undefined
  pair = undefined
}
function pairWith(name: ViewName) {
  if (!panel) return
  clearPair()
  if (name !== panel) {
    const first = name === 'write' || (name === 'versions' && panel === 'pages') ? panel : name
    const second = first === name ? panel : name
    pair = [first, second]
    const top = $(first + 'View'), bottom = $(second + 'View')
    bottom.before(top)
    divider = split(top, bottom)
  }
  if (name === 'write' && panel !== 'write') return openWritingTab()
  layoutPanels()
  for (const view of Object.keys(sections)) $(view + 'View').hidden = !shown(view)
  refresh()
}
$('integrate').onclick = () => {
  inlineHistory = !(inlineHistory && panel === 'pages' && !paired())
  pairWith(panel as ViewName)
  if (panel !== 'pages') openPanel('pages')
  if (inlineHistory) $('tree').scrollIntoView({ block: 'nearest' })
}
$('divide').onclick = () => {
  const current = panel
  if (!current) return
  if (paired()) return pairWith(current)
  pairWith(current === 'pages' ? 'versions' : 'pages')
}
// Keep the second action outside the row so Left and Right still visit
// only destinations. Joining keeps the active view, including a reply.
const tabSplit = iconButton({ id: 'tabs.split', icon: 'splitRows', label: 'Split panes' })
const splitLabel = make('span')
tabSplit.id = 'tabSplit'
tabSplit.classList.add('ob-mist')
tabSplit.tabIndex = -1
tabSplit.hidden = true
tabSplit.append(splitLabel)
rail.append(tabSplit)
let offered: ViewName | undefined
let splitPreview = 0
function dismissSplit() {
  clearTimeout(splitPreview)
  offered = undefined
  tabSplit.hidden = true
}
function returnToTab() {
  if (offered && document.activeElement === tabSplit) $(offered).focus({ preventScroll: true })
  dismissSplit()
}
function placeSplit() {
  if (!offered) return
  const tab = $(offered).getBoundingClientRect()
  const box = rail.getBoundingClientRect()
  const left = tab.left - box.left + (tab.width - tabSplit.offsetWidth) / 2
  tabSplit.style.left =
    Math.round(Math.max(6, Math.min(left, box.width - tabSplit.offsetWidth - 6))) + 'px'
}
function offerSplit(name: ViewName) {
  clearTimeout(splitPreview)
  if (!panel || name === panel || rail.matches('[data-ob-guide],[data-tucked],[data-drag]')) {
    return false
  }
  offered = name
  const join = paired() && pair?.includes(name)
  const label = join
    ? 'Keep ' + (reply ? 'Reply' : sections[panel]) + ' only'
    : 'Split with ' + (name === 'write' && resumable() ? 'Reply' : sections[name])
  setIconAction(tabSplit, {
    id: join ? 'tabs.join' : 'tabs.split',
    icon: join ? 'joinRows' : 'splitRows',
    label,
  })
  splitLabel.textContent = label
  tabSplit.hidden = false
  placeSplit()
  return true
}
function togglePane(name: ViewName) {
  if (panel) pairWith(paired() && pair?.includes(name) ? panel : name)
}
function leaveSplit(e: FocusEvent | PointerEvent) {
  clearTimeout(splitPreview)
  if (!offered) return
  if (e.currentTarget !== tabSplit && e.currentTarget !== $(offered)) return
  const tab = $(offered)
  const next = e.relatedTarget
  if (next instanceof Node && (tab.contains(next) || tabSplit.contains(next))) return
  if (e.type === 'pointerleave' && document.activeElement === tabSplit) return
  dismissSplit()
}
tabSplit.onpointerleave = leaveSplit
tabSplit.onblur = leaveSplit
tabSplit.onkeydown = (event) => {
  if (
    !offered ||
    (event.key !== 'Escape' &&
      event.key !== (rail.dataset.edge === 'top' ? 'ArrowUp' : 'ArrowDown'))
  ) return
  event.preventDefault()
  event.stopPropagation()
  returnToTab()
}
tabSplit.onclick = () => {
  if (!offered) return
  const name = offered
  togglePane(name)
  $(name).focus({ preventScroll: true })
  dismissSplit()
}
new ResizeObserver(placeSplit).observe(rail)
rail.addEventListener('transitionend', placeSplit)
for (const name of Object.keys(sections) as ViewName[]) {
  const tab = $(name)
  tab.draggable = true
  tab.addEventListener('pointerenter', (event) => {
    // A crossing pointer must be able to reach the footer. Keyboard
    // focus opens the action directly, without the hover delay.
    if (
      !panel || event.pointerType !== 'mouse' || event.buttons ||
      document.activeElement === tabSplit
    ) return
    clearTimeout(splitPreview)
    splitPreview = setTimeout(() => offerSplit(name), 200)
  })
  tab.addEventListener('pointerleave', leaveSplit)
  tab.addEventListener('focus', () => {
    if (tab.matches(':focus-visible')) offerSplit(name)
  })
  tab.addEventListener('blur', leaveSplit)
  tab.addEventListener('keydown', (event) => {
    if (
      panel && event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey &&
      event.key === 'Enter'
    ) {
      event.preventDefault()
      togglePane(name)
    } else if (
      event.key === (rail.dataset.edge === 'top' ? 'ArrowDown' : 'ArrowUp') && offerSplit(name)
    ) {
      event.preventDefault()
      event.stopPropagation()
      tabSplit.focus({ preventScroll: true })
    }
  })
  tab.ondragstart = (e) => {
    if (!e.dataTransfer || !panel) return e.preventDefault()
    dismissSplit()
    e.dataTransfer.setData('text/plain', name)
    rail.dataset.drag = name
  }
  tab.ondragend = () => {
    delete rail.dataset.drag
  }
}
$('drawer').ondragover = (e) => {
  if (rail.dataset.drag) e.preventDefault()
}
$('drawer').ondrop = (e) => {
  if (!rail.dataset.drag) return
  e.preventDefault()
  const name = rail.dataset.drag
  delete rail.dataset.drag
  if (Object.hasOwn(sections, name)) pairWith(name as ViewName)
}
$('expand').dataset.hint = 'Open workspace'
$('expand').onclick = () => {
  if (panel) {
    openPanel()
    reveal(false)
  } else if (form.parentElement === quick) {
    return shortcut('KeyM')
  } else {
    openPanel(lastPanel, lastReply, 'resume')
    if (lastPanel === 'write') return text.focus({ preventScroll: true })
  }
  $('expand').focus({ preventScroll: true })
}
// Take a snapshot when the menu opens. Incoming replies must not
// move a thread out from under the pointer or replace a focused row.
function recentThreads() {
  const all = $('allThreads')
  const recent = $('recent')
  recent.replaceChildren(all)
  const shown = new Set<string>()
  for (let i = messages.length - 1; i >= 0 && shown.size < 3; i--) {
    const m = messages[i]
    if (!m) continue
    const id = m.parent || m.id
    if (shown.has(id)) continue
    const root = rootFor(id)
    if (!root) continue
    shown.add(id)
    const button = action('', () => {
      openThread(root)
      text.focus({ preventScroll: true })
    })
    button.append(make('strong', m.author), document.createTextNode(preview(m)))
    all.before(button)
  }
}
$('allThreads').onclick = () => {
  openPanel('inbox')
  $('find').focus()
}
$('allSettings').onclick = () => {
  openPanel('guide')
  $('guide').focus()
}
$('quickHelp').onclick = () => {
  paletteUI.dismiss()
  $('guide').focus()
  tour.toggle()
}
for (const key of Object.keys(sections) as (keyof typeof sections)[]) {
  $(key).dataset.hint = key === 'inbox' ? 'Threads' : sections[key]
  $(key).onclick = (event) => {
    if (panel && event.shiftKey) return togglePane(key)
    if (rail.dataset.mode === 'quick') {
      if (key === 'write') return writeHere(true)
      if (quick.hasAttribute('data-toolbar')) endNote()
      const button = $(key) as HTMLButtonElement
      if (key === 'versions') {
        if (button.ariaExpanded !== 'true') paletteUI.fly(button, false)
        else stepRevision(rootStep())
        return
      }
      return paletteUI.hold(button, event.detail === 0)
    }
    if (panel === key && !reply) return
    if (key === 'write') {
      openWritingTab()
      text.focus({ preventScroll: true })
    } else {
      openPanel(key, null, 'tab')
      if (key === 'inbox') $('find').focus()
    }
  }
}
$('basis').onclick = () => openPanel('versions')
// A hover is temporary. A tap or a keyboard invocation holds the palette
// until an action, Escape or a return to the design.
const handle = $('restore'), tools = $('tools')
let parked: HTMLElement | null = null
const paletteUI = quickActions(rail, {
  choices(id, open) {
    if (id === 'versions') directions()
    if (id === 'pages' && !open) deck.reset()
    if (id === 'inbox' && open) recentThreads()
  },
  activate: reveal,
  close,
  changed(mode) {
    if (mode === 'closed' && quick.hasAttribute('data-toolbar')) endNote()
    tell('palette', mode === 'quick' && !rail.hasAttribute('data-tucked'))
  },
})
function resumeHover() {
  if (rail.dataset.mode !== 'quick' || rail.hasAttribute('data-tucked')) return
  paletteUI.resume()
  tell('palette', true)
}
function updateUnread() {
  setIconState($('inbox'), { badge: unread, badgeLabel: 'unread' })
}
function launcher() {
  const n = draft().targets.length
  if (!page) return
  handle.toggleAttribute('data-news', !!unread)
  handle.ariaLabel = 'Review tools' + (n ? ' · ' + n + ' selected' : '') +
    (unread ? ' · ' + unread + ' unread' : '')
}
function paletteOpen(on: boolean, pin = false) {
  paletteUI.set(panel ? 'panel' : on ? 'quick' : 'closed', pin)
}
const modifier = shortcuts($('modifier') as HTMLSelectElement, shortcut, (mode) => {
  for (const p of frames.values()) postTo(p, 'modifier', mode)
}, () => take.taking)
function untuck(focus: boolean) {
  if (!rail.hasAttribute('data-tucked')) return
  quick.inert = false
  quick.style.visibility = ''
  rail.removeAttribute('data-tucked')
  tell('watchEdge', '')
  body.classList.remove('quiet')
  $('drawer').inert = !panel
  handle.inert = false
  paletteOpen(rail.dataset.mode === 'quick', true)
  if (focus) (parked?.isConnected ? parked : handle).focus({ preventScroll: true })
  parked = null
  $('hide').ariaLabel = 'Tuck review tools'
  highlight()
}
function reveal(keyboard: boolean) {
  if (rail.hasAttribute('data-tucked')) return untuck(keyboard)
  paletteOpen(true, true)
  highlight()
  if (keyboard) $('pages').focus()
}
function quiet() {
  stopProposal()
  fieldVoice.stop()
  pauseWalk()
  if (rail.hasAttribute('data-tucked')) return untuck(true)
  returnToTab()
  tour.close()
  // A tap focuses the grip before its click arrives. Return an open
  // editor to its field, keeping the browser's selection and direction.
  const focus = document.activeElement
  parked = focus === $('hide') && (panel === 'write' || quick.contains(text))
    ? text
    : focus instanceof HTMLElement && (rail.contains(focus) || quick.contains(focus))
    ? focus
    : panel === 'write' || quick.contains(text)
    ? text
    : handle
  quick.inert = true
  quick.style.visibility = 'hidden'
  playback.stop()
  voice.stop()
  rail.setAttribute('data-tucked', '')
  tell('watchEdge', rail.dataset.edge)
  body.classList.add('quiet')
  $('drawer').inert = handle.inert = true
  $('hide').ariaLabel = 'Restore review tools'
  paletteUI.set(panel ? 'panel' : tools.inert ? 'closed' : 'quick')
  highlight()
  page?.frame.focus()
}
$('hide').onclick = quiet
$('link').onclick = async () => {
  if (!page) return
  const target = rootFor(reply)?.targets
  const i = target?.findIndex((t) => same(t, page)) ?? -1
  const hash = reply && i >= 0 ? location.hash : locationFor(page)
  try {
    await navigator.clipboard.writeText(room.link(hash))
    notify('Revision link copied')
  } catch {
    notify('Clipboard unavailable · Copy the browser address')
    following = false
    routeHere()
    refresh()
  }
}
$('download').onclick = () => {
  const a = make('a')
  a.href = URL.createObjectURL(
    new Blob([JSON.stringify({ messages, revisions }, null, 2)], { type: 'application/json' }),
  )
  a.download = 'review.json'
  a.click()
  setTimeout(() => URL.revokeObjectURL(a.href), 1000)
}
const tour = guide(rail, (topic) => {
  tour.close()
  if (panel !== 'guide') openPanel('guide')
  if (topic === 'help' && $('instructions').hidden) $('help').click()
  $(topic).focus()
  $(topic).scrollIntoView({ block: 'nearest' })
})
$('tour').onclick = () => shortcut('Guide')
function shortcut(code: string) {
  if (code === 'Period') return take.next()
  if (code === 'Escape' && take.taking) {
    take.suspend()
    return $('walkPause').focus({ preventScroll: true })
  }
  if (code === 'Escape' && tour.close()) return
  if (code === 'Escape' && inspecting) {
    stopProposal()
    return
  }
  if (code === 'Guide') {
    untuck(false)
    returnToTab()
    if (!panel) reveal(true)
    tour.toggle()
    return
  }
  if (!page) return
  if (rail.hasAttribute('data-tucked')) {
    untuck(true)
    if (code === 'Space' || code === 'Escape') return
  }
  if (code === 'KeyC') return writeHere()
  if (code === 'Space') return panel || !tools.inert || pick ? quiet() : reveal(true)
  if (code === 'Escape') {
    if (voice.listening) voice.stop()
    else if (!$('source').hidden) {
      source.close(true)
      if (document.activeElement === body) $('write').focus()
    } else if (!$('citations').hidden) {
      closeLinks()
      text.focus()
    } else if (form.parentElement === quick) foldNote()
    else if (paletteUI.dismiss()) return
    else if (!panel && !tools.inert) {
      paletteOpen(false)
      handle.focus()
    } else if (!$('chooser').hidden) $('chooser').hidden = true
    else if (pick) {
      pick = false
      refresh()
    } else if (panel) close()
    return
  }

  if (code === 'Enter') togglePick()
  if (code === 'KeyM') {
    if (panel !== 'write' || reply) openPanel('write')
    if (pick) togglePick()
    text.focus()
  }
  if (/^Digit[1-5]$/.test(code)) {
    // A digit for a design this room lacks must not reach show, which
    // pauses a playing walkthrough before it reports the absence.
    const key = 'ABCDE'.charAt(Number(code.at(-1)) - 1)
    const r = room.accepts(key) ? latest(key) : undefined
    if (r) show(r)
    else notify('Design ' + key + ' is unavailable in this room')
  }
}
addEventListener('keydown', (e) => {
  if (e.isComposing || $('clearPrompt').hasAttribute('open')) return
  if (
    e.key === '?' &&
    !(e.target instanceof Element && e.target.closest('input,textarea,[contenteditable]'))
  ) {
    e.preventDefault()
    shortcut('Guide')
    return
  }
  if (
    pick && e.target === body && !e.ctrlKey && !e.metaKey &&
    /^(Arrow(Left|Right|Up|Down)|Enter|Space)$/.test(e.code)
  ) {
    e.preventDefault()
    tell('browse', e.code)
  } else if (
    e.code === 'Escape' || e.ctrlKey && e.shiftKey && /^(Space|KeyM|Enter|Digit[1-5])$/.test(e.code)
  ) {
    e.preventDefault()
    shortcut(e.code)
  } else if (e.target === text && e.code === 'Enter' && (e.ctrlKey || e.metaKey)) {
    e.preventDefault()
    $('send').click()
  }
})
async function route() {
  const [key = '', version, thread, n] = location.hash.slice(1).split('/')
  const local = room.recall(history.state)
  const stop = object(local) && typeof local.occurrence === 'number' &&
      Number.isSafeInteger(local.occurrence)
    ? revisions[local.occurrence]
    : undefined
  const r = !version
    ? latest(key)
    : stop && object(local) && local.at === stop.at && same({ key, version }, stop)
    ? stop
    : revision({ key, version })
  const m = rootFor(thread)
  const i = Number(n)
  const target = m?.targets[i]
  const matched = r && target && same(r, target)
  const invalid = key && !r || thread && !matched
  await show(r || latest('A') || revisions.at(-1), !version, matched ? target : null)
  if (matched && target) {
    openPanel('write', thread)
    if (m?.walk) {
      const saved = object(local) && local.at === stop?.at && stop === r ? local.walk : null
      if (
        object(saved) && saved.thread === thread && typeof saved.index === 'number' &&
        Number.isSafeInteger(saved.index)
      ) {
        const start = revisions[saved.index]
        if (start && start.at === saved.at && m.targets.some((t) => same(t, start))) {
          walkOrigin = { index: saved.index, at: start.at }
        }
      }
      seekStep(i, r)
    }
    routeHere(i)
  } else if (panel) openPanel()
  if (invalid) notify('Link unavailable in this room')
}
addEventListener('hashchange', route)
let initial = true
const events = new EventSource(room.events)
events.onerror = () => {
  connected = false
  body.classList.remove('live')
  $('status').hidden = false
  // The browser retries by itself unless the stream was refused. A closed
  // stream stays closed, so do not promise a reconnection or name a cause.
  const ended = events.readyState === EventSource.CLOSED
  $('status').textContent = ended ? 'Disconnected' : 'Reconnecting…'
  $('versions').ariaLabel = 'Disconnected · ' + (ended ? 'Not reconnecting' : 'Reconnecting')
  notify(
    !ended
      ? 'Connection interrupted · Drafts stay local'
      : volatile
      ? 'Connection closed · Drafts stay in this tab only'
      : 'Connection closed · Drafts stay local · Reload to try again',
  )
}
events.onmessage = (e) => {
  const before = page && latest(page.key)
  const last = messages.at(-1)
  let data: unknown
  try {
    data = JSON.parse(e.data)
  } catch {
    return notify('Unreadable review snapshot · Previous view retained')
  }
  if (
    !object(data) || !Array.isArray(data.revisions) || !data.revisions.every(validRevision) ||
    !Array.isArray(data.messages) || !data.messages.every(validPost)
  ) {
    return notify('Invalid review snapshot · Previous view retained')
  }
  revisions = data.revisions
  messages = data.messages
  connected = true
  for (const observe of pending.values()) observe?.()
  for (const [parent, d] of drafts) {
    if (!d.attempt) continue
    const receipt = recover(d)
    if (!receipt || !page) continue
    if (reply === parent && (panel === 'write' || form.parentElement === quick)) {
      text.value = ''
      formStatus()
    }
    notify(delivered(receipt))
    refresh()
  }
  if (initial) {
    if (!revisions.length) return notify('Waiting for the first complete design')
    initial = false
    route()
    return
  }
  if (before && !same(before, latest(before.key))) incoming()
  const fresh = messages.slice(last ? messages.findIndex((m) => m.id === last.id) + 1 : 0)
  for (const m of fresh) {
    const local = draft(m.parent)
    if (m.id === local.confirmed || m.id === local.attempt?.id) continue
    if (!reply || m.parent !== reply) unread++
    notify(m.author + (m.parent ? ' replied' : ' commented'))
  }
  // Keep a writer's caret, the list under the pointer and the active page.
  if (!page) return
  if (panel === 'write' && reply && fresh.length) {
    const view = $('writeView')
    const tail = view.scrollHeight - view.scrollTop - view.clientHeight < 8
    composer()
    if (tail) view.scrollTop = view.scrollHeight
  }
  if (shown('inbox')) inbox()
  launcher()
  updateUnread()
  if (
    !before || !same(before, latest(page.key)) || !$('status').hidden ||
    panel === 'versions' || panel === 'pages'
  ) refresh()
}
