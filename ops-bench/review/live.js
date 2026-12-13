'use strict'
const $ = (id) => document.getElementById(id)
const body = document.body
const make = (tag, text) => {
  const el = document.createElement(tag)
  if (text !== undefined) el.textContent = text
  return el
}
function action(text, fn, title) {
  const el = make('button', text)
  el.onclick = fn
  if (title) el.ariaLabel = el.title = title
  return el
}
function pressed(button, yes) {
  button.setAttribute('aria-pressed', String(yes))
}
function stamp(at) {
  return new Date(at).toLocaleString(undefined, {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  })
}
let timer
function notify(message) {
  $('toast').textContent = message
  $('toast').classList.add('on')
  clearTimeout(timer)
  timer = setTimeout(() => $('toast').classList.remove('on'), 3800)
}

// A mark always names a snapshot. Only an unpinned page follows saves.
let revisions = [],
  messages = [],
  page,
  following = true,
  panel = '',
  pick = false,
  precise = false,
  lens = -1
let reply = null, unread = 0, filterPage = false, connected = false, request = 0
const rootFor = (id) => messages.find((m) => m.id === id && !m.parent)
const historyFor = (key) => revisions.filter((r) => r.key === key)
const latest = (key) => historyFor(key).at(-1)
const same = (a, b) => a.key === b.key && a.version === b.version
const revision = (mark) => revisions.findLast((r) => same(r, mark))
const text = $('text')
const theme = matchMedia('(prefers-color-scheme:dark)')
const storage = 'bench.room.v1.'
let volatile = false
function stored(key, fallback) {
  try {
    return JSON.parse(localStorage.getItem(storage + key) ?? 'null') ?? fallback
  } catch {
    volatile = true
    return fallback
  }
}
function remember(key, data) {
  try {
    localStorage.setItem(storage + key, JSON.stringify(data))
  } catch {
    volatile = true
  }
}
let palette = stored('theme', 'System')
function paintTheme() {
  document.documentElement.dataset.theme = palette === 'System'
    ? (theme.matches ? 'dark' : 'light')
    : palette.toLowerCase()
  $('theme').textContent = palette
}
theme.onchange = paintTheme
$('theme').onclick = () => {
  palette = { System: 'Light', Light: 'Dark', Dark: 'System' }[palette]
  remember('theme', palette)
  paintTheme()
}
paintTheme()
$('author').value = stored('author', 'Reviewer')
// Tabs keep separate reply drafts. A concurrent writer cannot replace an
// unsent edit. Keep the conflicting copy available in this session.
const empty = () => ({ text: '', targets: [], whole: null })
const drafts = new Map()
function draft(id = null) {
  if (!drafts.has(id)) {
    const key = 'draft.' + (id || 'new')
    const raw = stored(key, null)
    drafts.set(id, { ...(raw || empty()), key, previous: JSON.stringify(raw) })
  }
  return drafts.get(id)
}
const voice = dictation($, save, notify)
const pending = new Set()
function save() {
  const d = draft(reply)
  if (d.text !== text.value) {
    d.text = text.value
    delete d.attempt
  }
  if (!reply && !d.targets.length) d.whole = d.text ? d.whole ?? whole() : null
  persist(d)
  formStatus()
}
function persist(d) {
  if (d.previous !== JSON.stringify(stored(d.key, null))) d.conflict = true
  if (!d.conflict) {
    const { text, targets, whole, attempt } = d
    const record = { text, targets, whole, attempt }
    remember(d.key, record)
    d.previous = JSON.stringify(record)
  }
}
function formStatus() {
  const d = draft(reply)
  const sending = pending.has(reply)
  const missing = invalidLink(d.text, targetList().length)
  $('saving').textContent = sending
    ? 'Sending…'
    : missing
    ? 'Missing mark ' + missing
    : d.conflict
    ? 'Changed in another tab · session only'
    : volatile
    ? 'Session only'
    : d.text || d.targets.length
    ? 'Private draft'
    : ''
  $('send').disabled = sending || !!missing || voice.listening || !d.text.trim() ||
    !$('author').value.trim() ||
    d.text.length > 12000
  $('send').textContent = reply ? 'Reply' : 'Post'
  $('text').readOnly = sending
  $('mic').disabled = sending
  $('topic').disabled = sending
}
function whole() {
  return { key: page.key, version: page.version, label: 'Whole design' }
}
text.oninput = save
$('author').oninput = () => {
  remember('author', $('author').value)
  formStatus()
}
function postTo(p, kind, payload) {
  p?.frame.contentWindow?.postMessage({ kind, payload }, '*')
}
const tell = (kind, payload) => postTo(page, kind, payload)
const frames = new Map()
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
  if (lens >= 0) tell('compare', views['ABCDE'.indexOf(page.key)][lens])
}
function pinned() {
  return !following || pick || reply || draft().text || draft().targets.length || page.edited ||
    voice.listening
}
function locationFor(place, thread = null, i = 0) {
  return '#' + place.key + '/' + place.version + (thread ? '/' + thread + '/' + i : '')
}
function routeHere() {
  if (!page) return
  const targets = rootFor(reply)?.targets
  const i = targets?.findIndex((t) => same(t, page))
  history.replaceState(
    null,
    '',
    reply && i >= 0 ? locationFor(page, reply, i) : following ? '#' + page.key : locationFor(page),
  )
}
const policy =
  "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'"
function mount(p, html) {
  const frame = p.frame = make('iframe')
  frame.title = p.key + ' · ' + p.name
  frame.sandbox = 'allow-scripts'
  const prelude = '<meta http-equiv="Content-Security-Policy" content="' + policy + '"><script>(' +
    reviewer.toString() + ')(true)<\/script>'
  frame.srcdoc = '<!doctype html>' + prelude + html.replace(/^\s*<!doctype html>/i, '')
  frame.inert = true
  $('canvas').append(frame)
  return new Promise((resolve, reject) => {
    const deadline = setTimeout(() => reject(Error('Page did not start')), 8000)
    p.ready = () => {
      clearTimeout(deadline)
      resolve()
    }
  })
}
async function show(r, follow = true, target = null, restore = null) {
  if (!r) return notify('That revision is unavailable')
  const ticket = ++request
  const key = r.key + r.version
  let p = frames.get(key)
  if (!p) {
    // Keep the current page visible until its replacement can answer commands.
    p = { ...r }
    frames.set(key, p)
    p.loaded = fetch('/design/' + r.key + '/' + r.version).then((res) => {
      if (!res.ok) throw Error('Cannot open this revision')
      return res.text()
    }).then((html) => mount(p, html))
  }
  try {
    await p.loaded
  } catch (e) {
    p.frame?.remove()
    frames.delete(key)
    if (ticket === request) notify(e.message)
    return
  }
  if (ticket !== request) return
  // A save can finish loading after the reviewer has begun a selection.
  if (restore && pinned()) {
    incoming()
    return
  }
  if (page !== p) {
    $('chooser').hidden = true
    if (page) {
      page.frame.inert = true
      page.frame.classList.remove('current')
      tell('mode', { marks: [], pick: false })
    }
    page = p
    page.frame.inert = false
    page.frame.classList.add('current')
    // One warm page per proposal and a small allowance for pinned history.
    frames.delete(key)
    frames.set(key, p)
    for (const [id, old] of frames) {
      if (frames.size <= 8) break
      if (old === page || old.edited || !old.frame) continue
      old.frame.remove()
      frames.delete(id)
    }
  }
  following = follow
  if (target?.id) tell('jump', target)
  else if (restore) tell('restore', restore)
  else compare()
  routeHere()
  refresh()
}
let updateFrom = null
function incoming() {
  if (!page || same(page, latest(page.key))) return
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
    targets = roots().flatMap((m, i) => m.targets.map((t) => ({ ...t, number: i + 1, thread: m.id })))
  }
  const marks = body.classList.contains('quiet')
    ? []
    : targets.map((t, i) => ({ number: i + 1, ...t })).filter((t) => t.id && same(t, page))
  tell('mode', { marks, pick, fine: precise })
}
function jump(target, index = 0) {
  lens = -1
  show(revision(target), false, target).then(() => {
    if (reply && same(target, page)) history.replaceState(null, '', locationFor(page, reply, index))
  })
}
function choose(mark) {
  if (pending.has(null)) return notify('Posting this selection…')
  if (reply) openPanel('write')
  const d = draft()
  const i = d.targets.findIndex((t) => same(t, page) && t.id === mark.id)
  if (i >= 0) return removeTarget(i)
  else if (d.targets.length === 32) return notify('Post these 32 elements before adding more')
  else d.targets.push({ ...mark, key: page.key, version: page.version })
  d.whole = !d.targets.length && d.text ? whole() : null
  delete d.attempt
  persist(d)
  refresh()
}
addEventListener('message', (e) => {
  const sender = [...frames.values()].find((p) => p.frame?.contentWindow === e.source)
  if (!sender || !e.data) return
  const { kind, payload } = e.data
  if (kind === 'ready') sender.ready()
  if (sender !== page) return
  if (kind === 'editing') page.edited = true
  if (kind === 'snapshot' && updateFrom === page) {
    updateFrom = null
    if (!pinned()) show(latest(page.key), true, null, payload)
    else incoming()
  }
  if (kind === 'choose' && (pick || panel === 'write')) choose(payload)
  if (kind === 'list' && panel === 'write') picker(payload)
  if (kind === 'key') shortcut(payload)
  if (kind === 'cursor' && pick) $('cursor').textContent = payload
  if (kind === 'thread' && rootFor(payload)) openThread(rootFor(payload))
  if (kind === 'fault') notify(payload)
})
const sections = {
  pages: 'Designs',
  versions: 'Revisions',
  write: 'Comment',
  inbox: 'Conversations',
  guide: 'Review controls',
}
function openPanel(which = '', thread = null) {
  if (!page) return
  parked = null
  voice.stop()
  panel = which
  reply = thread
  if (panel) body.classList.remove('quiet')
  pick = false
  paletteOpen(false)
  body.classList.toggle('open', !!panel)
  $('drawer').inert = !panel
  // Leave the outgoing contents intact for the closing slide.
  if (!panel) {
    for (const name of Object.keys(sections)) pressed($(name), false)
    refresh()
    routeHere()
    return
  }
  for (const name of Object.keys(sections)) {
    $(name + 'View').hidden = panel !== name
    pressed($(name), name === panel)
  }
  $('heading').textContent = reply ? 'Conversation' : sections[panel] || ''
  $('back').hidden = !reply
  $('composer').hidden = panel !== 'write'
  $('search').hidden = $('options').hidden = !!reply
  $('chooser').hidden = true
  $('discussion').replaceChildren()
  text.value = draft(reply).text
  text.placeholder = reply ? 'Reply…' : 'Leave a comment…'
  if (panel === 'inbox' || reply) unread = 0
  if (panel === 'write') $('writeView').scrollTop = 0
  refresh()
  routeHere()
}
function refresh() {
  if (!page) return
  body.classList.toggle('picking', pick)
  if (!pick) $('cursor').textContent = ''
  launcher()
  $('letter').textContent = page.key
  $('pages').ariaLabel = 'Designs · ' + page.name
  const isCurrent = same(page, latest(page.key))
  const label = following && isCurrent ? 'Live' : isCurrent ? 'Pinned' : 'Newer available'
  const number = historyFor(page.key).findLastIndex((r) => same(r, page)) + 1
  $('basis').textContent = page.key + ' · v' + number + ' · ' + label
  $('versions').ariaLabel = 'Revisions · ' + label
  body.classList.toggle('live', connected && isCurrent && following)
  $('status').textContent = connected ? 'Local room' : 'Reconnecting…'
  $('count').textContent = draft().targets.length
  $('count').hidden = !draft().targets.length
  $('unread').textContent = unread
  $('unread').hidden = !unread
  $('write').ariaLabel = draft().targets.length
    ? 'Comment on ' + draft().targets.length + ' selected'
    : 'Comment'
  $('pick').ariaLabel = pick ? 'Finish selecting' : 'Select elements'
  pressed($('pick'), pick)
  pressed($('more'), pick)
  pressed($('precise'), precise)
  if (panel === 'pages') pageList()
  if (panel === 'versions') versions()
  if (panel === 'write') composer()
  if (panel === 'inbox') inbox()
  highlight()
}
function pageList() {
  $('proposals').replaceChildren()
  for (const key of 'ABCDE') {
    const r = latest(key)
    if (!r) continue
    const b = action('', () => show(r))
    b.append(make('b', key), make('span', r.name))
    pressed(b, key === page.key)
    if (key === page.key) b.insertAdjacentHTML('beforeend', glyph('check'))
    $('proposals').append(b)
  }
  $('lenses').replaceChildren(...['Keep each view', ...viewNames].map((name, i) => {
    const button = action(name, () => {
      lens = i - 1
      compare()
      pageList()
      $('lenses').children[i].focus()
    })
    pressed(button, lens === i - 1)
    if (lens === i - 1) button.insertAdjacentHTML('beforeend', glyph('check'))
    return button
  }))
}
function versions() {
  $('revisionTitle').textContent = page.name
  $('follow').textContent = following ? 'Pin revision' : 'Follow latest'
  const list = historyFor(page.key)
  $('history').replaceChildren(
    ...list.map((r, i) => {
      const b = action('', () => show(r, false))
      const label = make('span', stamp(r.at))
      label.append(make('small', r.version.slice(0, 10) + (i === list.length - 1 ? ' · latest' : '')))
      b.append(make('b', 'v' + (i + 1)), label)
      pressed(b, r === revision(page))
      if (r === revision(page)) b.insertAdjacentHTML('beforeend', glyph('check'))
      return b
    }).reverse(),
  )
}
$('follow').onclick = () => show(following ? page : latest(page.key), !following)
function targetList() {
  return reply ? rootFor(reply).targets : draft().targets
}
// Numbers are local to one thread's ordered, immutable targets. Never
// reinterpret user text as HTML or an external URL.
const links = /\[([^\[\]\n]+)\]\(#([1-9]\d*)\)|\[\[([^\[\]\n]+)\]\]/g
function invalidLink(value, count) {
  for (const m of value.matchAll(links)) if (+m[2] > count) return m[2]
}
function removeTarget(index) {
  if (pending.has(null)) return
  const d = draft()
  const n = index + 1
  if (Array.from(d.text.matchAll(links)).some((m) => +m[2] === n)) {
    notify('Remove the link to mark ' + n + ' from the draft first')
    return
  }
  d.text = d.text.replace(
    links,
    (match, words, id) => +id > n ? '[' + words + '](#' + (+id - 1) + ')' : match,
  )
  d.targets.splice(index, 1)
  if (!d.targets.length && d.text) d.whole = whole()
  delete d.attempt
  if (panel === 'write') text.value = d.text
  persist(d)
  refresh()
}
function cite(t, i) {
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
  if (text.value.length + token.length - (text.selectionEnd - text.selectionStart) > text.maxLength) {
    return notify('Link exceeds the comment limit')
  }
  text.setRangeText(token, text.selectionStart, text.selectionEnd, 'end')
  if (!t && !selected) text.setSelectionRange(start + 2, start + 2 + words.length)
  text.focus()
  save()
}
$('topic').onclick = () => cite()
function linkedText(value, targets) {
  const p = make('p')
  let end = 0
  for (const m of value.matchAll(links)) {
    const [, words, id, topic] = m
    const i = +id - 1, t = targets[i]
    if (!t && !topic?.trim()) continue
    p.append(value.slice(end, m.index))
    const b = t
      ? action(words, () => jump(t, i), words + ' · ' + t.key + ' · ' + t.label)
      : action(topic, () => {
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
function composer() {
  const targets = targetList()
  const wholeTarget = targets.length ? targets[0] : draft().whole || whole()
  $('scope').textContent = targets.length && wholeTarget.id
    ? targets.length + ' element' + (targets.length === 1 ? '' : 's')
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
    if (!reply) {
      const remove = action('', () => {
        removeTarget(i)
        $('more').focus()
      }, 'Remove ' + t.label)
      remove.innerHTML = glyph('close')
      row.append(remove)
    }
    return row
  }))
  if (!reply && !targets.length && draft().whole && !same(page, draft().whole)) {
    $('targets').append(action('Return to draft revision', () => jump(draft().whole)))
  }
  if (reply) {
    for (const m of messages.filter((m) => m.id === reply || m.parent === reply)) {
      if (document.getElementById('post-' + m.id)) continue
      const article = make('article')
      article.id = 'post-' + m.id
      const by = make('div')
      by.className = 'row'
      by.append(make('strong', m.author), make('small', stamp(m.at)))
      article.append(by, linkedText(m.text, targets))
      $('discussion').append(article)
    }
  }
  formStatus()
}
function picker({ items, state }) {
  $('chooser').hidden = false
  const input = $('filter')
  input.value = ''
  input.oninput = () => {
    const q = input.value.trim().toLowerCase()
    $('matches').replaceChildren(
      ...items.filter((t) => t.label.toLowerCase().includes(q)).map((t) => {
        const b = action(t.label, () => {
          // The list belongs to the view that produced it. Commit locally
          // before a quick page switch can lose a second frame round trip.
          choose({ ...t, state })
          $('chooser').hidden = true
          $('search').focus()
        })
        pressed(b, draft().targets.some((x) => same(page, x) && x.id === t.id))
        return b
      }),
    )
    if (!$('matches').children.length) $('matches').textContent = 'No matching elements'
  }
  input.onkeydown = (e) => {
    if (e.key === 'Enter') {
      e.preventDefault()
      $('matches').firstElementChild?.click()
    }
  }
  input.oninput()
  input.focus()
}
$('search').onclick = () => {
  if ($('chooser').hidden) tell('list')
  else $('chooser').hidden = true
}
function roots() {
  const q = $('find').value.trim().toLowerCase()
  const found = new Set(
    messages.filter((m) => (m.author + ' ' + m.text).toLowerCase().includes(q)).map((m) =>
      m.parent || m.id
    ),
  )
  return messages.filter((m) =>
    !m.parent && (!filterPage || m.targets.some((t) => t.key === page.key)) &&
    (found.has(m.id) || m.targets.some((t) => t.label.toLowerCase().includes(q)))
  )
}
function inbox() {
  pressed($('here'), filterPage)
  pressed($('all'), !filterPage)
  const list = $('threads')
  const buttons = new Map(Array.from(list.querySelectorAll('button'), (b) => [b.id, b]))
  const children = new Map()
  for (const m of messages) if (m.parent) children.set(m.parent, (children.get(m.parent) || 0) + 1)
  const items = roots()
  for (const [i, m] of items.entries()) {
    const id = 'root-' + m.id
    let b = buttons.get(id)
    if (!b) {
      b = action('', () => openThread(m))
      b.id = id
      b.append(
        make('strong', m.author),
        make('small'),
        make('span', m.text.replace(links, (_, words, _id, concept) => words || concept)),
        make('small', m.targets.map((t) => t.key + ' · ' + t.label).join(' / ')),
      )
      list.append(b)
    }
    b.firstChild.textContent = (i + 1) + ' · ' + m.author
    const n = children.get(m.id) || 0
    b.children[1].textContent = n ? n + ' ' + (n === 1 ? 'reply' : 'replies') : stamp(m.at)
    buttons.delete(id)
  }
  for (const b of buttons.values()) b.remove()
  list.querySelector('p')?.remove()
  if (!items.length) {
    list.append(make('p', messages.length ? 'No matching conversations' : 'No comments yet'))
  }
  highlight()
}
function openThread(m, index = 0) {
  openPanel('write', m.id)
  jump(m.targets[index] || m.targets[0], index)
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
$('back').onclick = () => openPanel('inbox')
$('composer').onsubmit = async (e) => {
  e.preventDefault()
  if ($('send').disabled) return
  const parent = reply
  const d = draft(parent)
  const author = $('author').value.trim()
  const targets = parent ? [] : d.targets.length ? d.targets : [d.whole || whole()]
  if (!d.attempt || d.attempt.author !== author) d.attempt = { id: crypto.randomUUID(), author }
  const submission = { ...d.attempt, text: d.text, parent, targets }
  pending.add(parent)
  persist(d)
  formStatus()
  try {
    const res = await fetch('/messages', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(submission),
    })
    const m = await res.json()
    if (!res.ok) throw Error(m.error)
    if (!messages.some((x) => x.id === m.id)) messages.push(m)
    Object.assign(d, empty())
    delete d.attempt
    persist(d)
    if (reply === parent && panel === 'write') {
      openPanel('write', parent || m.id)
      $('writeView').scrollTop = $('writeView').scrollHeight
      text.focus()
    }
    notify('Posted to local room')
  } catch (error) {
    notify('Draft kept · ' + error.message)
  } finally {
    pending.delete(parent)
    refresh()
  }
}
function togglePick() {
  const start = !pick
  parked = null
  if (reply) openPanel('write')
  body.classList.remove('quiet')
  paletteOpen(false)
  pick = start
  refresh()
  page.frame.focus()
}
$('more').onclick = $('pick').onclick = togglePick
$('precise').onclick = () => {
  precise = !precise
  if (!pick) togglePick()
  else refresh()
}
function close() {
  openPanel()
  $('restore').focus({ preventScroll: true })
}
$('close').onclick = close
for (const key of Object.keys(sections)) {
  $(key).onclick = () => {
    if (panel === key && !reply) return close()
    openPanel(key)
    if (key === 'write') text.focus()
    else if (key === 'inbox') $('find').focus()
  }
}
$('basis').onclick = () => openPanel('versions')
// A hover is temporary. A tap or a keyboard invocation holds the palette
// until an action, Escape or a return to the design.
const handle = $('restore'), tools = $('tools')
let held = false, parked = null
function launcher() {
  const n = draft().targets.length
  const badge = handle.querySelector('b')
  badge.hidden = !n
  badge.textContent = n
  handle.toggleAttribute('data-news', !!unread || !connected || !same(page, latest(page.key)))
  handle.ariaLabel = 'Review tools' + (n ? ' · ' + n + ' selected' : '') +
    (unread ? ' · ' + unread + ' unread' : '')
}
function paletteOpen(on, pin = false) {
  held = on && pin
  tools.inert = !panel && !on
  handle.ariaExpanded = String(!tools.inert)
  tell('palette', on && !panel)
}
for (const id of ['pick', 'write', 'hide']) {
  $(id).dataset.keys = '   ⌃ ⇧ ' + ({ pick: 'Enter', write: 'M', hide: 'Space' })[id]
}
function reveal(keyboard) {
  body.classList.remove('quiet')
  if (parked && parked.page === page) {
    const saved = parked
    openPanel(saved.panel, saved.reply)
    if (saved.reply) history.replaceState(null, '', saved.hash)
    $(panel + 'View').scrollTop = saved.scroll
    if (panel === 'write') text.setSelectionRange(saved.start, saved.end)
    const focus = saved.focus.isConnected && $('drawer').contains(saved.focus)
      ? saved.focus
      : $(panel === 'write' ? 'text' : 'close')
    focus.focus({ preventScroll: true })
    return
  }
  parked = null
  paletteOpen(true, true)
  highlight()
  if (keyboard) $('pages').focus()
}
function quiet() {
  const saved = panel
    ? {
      page,
      panel,
      reply,
      hash: location.hash,
      focus: document.activeElement,
      scroll: $(panel + 'View').scrollTop,
      start: text.selectionStart,
      end: text.selectionEnd,
    }
    : null
  openPanel()
  parked = saved
  body.classList.add('quiet')
  highlight()
  page?.frame.focus()
}
$('hide').onclick = quiet
handle.onclick = (e) => {
  if (held) paletteOpen(false)
  else reveal(e.detail === 0)
}
handle.onpointerenter = (e) => {
  if (
    e.pointerType === 'mouse' && !held && !body.classList.contains('quiet') &&
    matchMedia('(min-width:761px) and (min-height:397px)').matches
  ) paletteOpen(true)
}
$('float').onpointerleave = () => {
  if (!held && !tools.contains(document.activeElement)) paletteOpen(false)
}
tools.onfocusin = () => {
  if (!panel) held = true
}
addEventListener('blur', () => {
  if (!panel) paletteOpen(false)
})
document.addEventListener('focusin', (e) => {
  if (!$('float').contains(e.target)) paletteOpen(false)
})
$('link').onclick = async () => {
  const target = rootFor(reply)?.targets
  const i = target?.findIndex((t) => same(page, t))
  const hash = reply && i >= 0 ? location.hash : locationFor(page)
  try {
    await navigator.clipboard.writeText(new URL(hash, location.href).href)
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
function shortcut(code) {
  if (!page) return
  if (code === 'Space') return panel || !tools.inert || pick ? quiet() : reveal(true)
  if (code === 'Escape') {
    if (voice.listening) voice.stop()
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
  if (code.startsWith('Digit')) show(latest('ABCDE'[+code.at(-1) - 1]))
}
addEventListener('keydown', (e) => {
  if (e.isComposing) return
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
  const [key, version, thread, n] = location.hash.slice(1).split('/')
  const r = version ? revision({ key, version }) : latest(key)
  const m = rootFor(thread)
  const i = Number(n)
  const target = m?.targets[i]
  const matched = r && target && same(r, target)
  const invalid = key && !r || thread && !matched
  await show(r || latest('A') || revisions.at(-1), !version, matched ? target : null)
  if (matched) {
    openPanel('write', thread)
    history.replaceState(null, '', locationFor(target, thread, i))
  } else if (panel) openPanel()
  if (invalid) notify('Link unavailable in this room')
}
addEventListener('hashchange', route)
let initial = true
const events = new EventSource('/events')
events.onerror = () => {
  connected = false
  body.classList.remove('live')
  $('status').textContent = 'Reconnecting…'
  $('versions').ariaLabel = 'Disconnected · Reconnecting'
  notify('Connection interrupted · Drafts stay local')
}
events.onmessage = (e) => {
  const before = page && latest(page.key)
  const last = messages.at(-1)
  const data = JSON.parse(e.data)
  revisions = data.revisions
  messages = data.messages
  connected = true
  if (initial) {
    if (!revisions.length) return notify('Waiting for the first complete design')
    initial = false
    route()
    return
  }
  if (before && !same(before, latest(page.key))) incoming()
  const fresh = messages.slice(last ? messages.findIndex((m) => m.id === last.id) + 1 : 0)
  for (const m of fresh) {
    if (m.id === draft(m.parent).attempt?.id) continue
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
  if (panel === 'inbox') inbox()
  launcher()
  $('unread').textContent = unread
  $('unread').hidden = !unread
  if (
    !before || !same(before, latest(page.key)) || $('status').textContent !== 'Local room' ||
    panel === 'versions' || panel === 'pages'
  ) refresh()
}
