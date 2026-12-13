'use strict'
const $ = (id) => document.getElementById(id)
const glyph = {
  studio: 'M4 11V4h7M20 13v7h-7M14 4h6v6M4 14v6h6M9 9h6v6H9Z',
  close: 'M6 6l12 12M18 6 6 18',
  plus: 'M5 12h14M12 5v14',
  cursor: 'M5 3l14 10-7 1-3 7z',
  select: 'M5 3h4M3 5v4M15 3h4M21 5v4M3 15v4M5 21h4M12 11l9 6-5 .5-2 4z',
  hide: 'M3 4h18v16H3zM14 4v16M7 9l3 3-3 3',
  help: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M9 9a3 3 0 1 1 4 2.8q-1 .4-1 2M12 17v.1',
  link: 'M9 15l6-6M10 7l2-2a5 5 0 0 1 7 7l-2 2M7 10l-2 2a5 5 0 0 0 7 7l2-2',
  export: 'M12 3v12M7 10l5 5 5-5M4 15v5h16v-5',
  mic: 'M9 6a3 3 0 0 1 6 0v6a3 3 0 1 1-6 0zM5 11v1a7 7 0 0 0 14 0v-1M12 19v3',
  edit: 'M4 20l4-1L20 7l-3-3L5 16zM14 7l3 3',
  remove: 'M5 6h14M9 6V3h6v3M7 6l1 15h8l1-15M10 10v7M14 10v7',
}
const icon = (name) =>
  '<svg aria-hidden="true" viewBox="0 0 24 24"><path d="' + glyph[name] + '"/></svg>'
for (const el of document.querySelectorAll('[data-icon]')) el.innerHTML = icon(el.dataset.icon)
function el(tag, text, cls) {
  const v = document.createElement(tag)
  if (text !== undefined) v.textContent = text
  if (cls) v.className = cls
  return v
}
function btn(text, action, title) {
  const b = el('button', text)
  b.onclick = action
  if (title) {
    b.title = title
    b.ariaLabel = title
  }
  return b
}
const proposals = Array.from(document.querySelectorAll('textarea.proposal'), (t, i) => {
  const src = t.value
  const name = src.match(/<title[^>]*>([^<]*)/i)?.[1].replace(/&amp;/g, '&') || 'Untitled'
  t.remove()
  return { src, name, key: 'ABCDE'[i] }
})
const current = () => proposals[index]
const text = $('text'), dialog = document.querySelector('dialog')
const storeKey = 'ops.bench.review.v1'
const blank = () => ({ notes: [], targets: [], draft: '', editing: null, whole: null })
function whole() {
  const { key, version, name } = current()
  return { key, version, name, label: 'Whole design' }
}
let state = blank(), saved = null, readonly = false, index = 0, picking = false, viewed, filter = false
let speech, timer, conflict = false
function notify(s) {
  $('notice').textContent = s
  $('notice').hidden = false
  clearTimeout(timer)
  timer = setTimeout(() => $('notice').hidden = true, 4100)
}
function modal(title, ...children) {
  $('heading').textContent = title
  $('body').replaceChildren(...children)
  if (!dialog.open) dialog.showModal()
}
$('close').onclick = () => dialog.close()
dialog.onclick = (e) => {
  if (e.target === dialog) dialog.close()
}
function persist() {
  state.draft = text.value
  let status
  try {
    if (readonly || conflict) throw Error()
    if (localStorage.getItem(storeKey) !== saved) {
      conflict = true
      throw Error()
    }
    const value = JSON.stringify(state)
    localStorage.setItem(storeKey, value)
    saved = value
    status = 'Saved locally'
  } catch {
    readonly = true
    status = conflict ? 'Newer copy in another tab · export edits' : 'Session only · export edits'
  }
  $('save').textContent = readonly ? 'Unsaved' : state.draft || state.targets.length ? 'Draft saved' : ''
  $('local').textContent = status
  $('local').classList.toggle('alert', readonly)
  $('add').disabled = !text.value.trim() || !!speech
}
function load() {
  try {
    saved = localStorage.getItem(storeKey)
    if (saved) {
      const data = JSON.parse(saved)
      if (!Array.isArray(data.notes) || !Array.isArray(data.targets) || typeof data.draft !== 'string') {
        throw Error()
      }
      state = data
    }
  } catch {
    readonly = true
  }
  text.value = state.draft
}
function send(kind, payload, design = current()) {
  design.frame?.contentWindow.postMessage({ kind, payload }, '*')
}
const selected = () => viewed?.targets || state.targets
function highlight() {
  const d = current()
  if (!d.ready) return
  const marks = selected().map((m, i) => ({ ...m, number: i + 1 })).filter((m) =>
    m.key === d.key && m.version === d.version && m.id
  )
  send('mode', { marks: document.body.classList.contains('closed') ? [] : marks, pick: picking })
}
function jump(m) {
  $('lens').value = ''
  if (current().key !== m.key) show(proposals.findIndex((d) => d.key === m.key))
  else compare()
  const d = current()
  if (m.version !== d.version) {
    notify('This note belongs to another version of ' + m.key)
    return
  }
  if (!d.ready) {
    d.pending = m
    return
  }
  if (m.id) send('jump', m)
}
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
  const lens = $('lens').value
  history.replaceState(null, '', '#' + current().key + (lens ? '/' + lens : ''))
  if (lens && current().ready) send('compare', views[index][+lens])
}
$('lens').onchange = compare
function show(n) {
  if (n < 0 || n >= proposals.length) return
  index = n
  const d = current()
  $('title').textContent = d.name
  $('title').title = d.name
  $('restore').lastElementChild.textContent = d.key
  proposals.forEach((item) => {
    item.tab.ariaPressed = String(item === d)
    if (item.frame) item.frame.hidden = item !== d
  })
  if (!d.frame) {
    const frame = el('iframe')
    frame.title = d.key + ' · ' + d.name
    frame.sandbox = 'allow-scripts'
    // Intercept before prototype scripts without granting them the host origin.
    const prelude =
      "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; font-src data:\"><script>(" +
      reviewer.toString() + ')()<\/script>'
    frame.srcdoc = d.src.replace(
      /<head(?:\s[^>]*)?>|<html(?:\s[^>]*)?>(?!\s*<head)/i,
      (m) => m + prelude,
    )
    d.frame = frame
    $('canvas').append(frame)
  }
  compare()
  render()
}
function collapse(hide) {
  document.body.classList.toggle('closed', hide)
  $('panel').inert = hide
  if (hide) {
    stopVoice()
    setMode(false)
    $('restore').focus()
  } else {
    highlight()
    $('hide').focus()
  }
}
$('restore').onclick = () => collapse(false)
$('hide').onclick = () => collapse(true)
function setMode(value) {
  if (value && document.body.classList.contains('closed')) collapse(false)
  if (value) viewed = null
  picking = value
  $('pick').ariaPressed = String(value)
  $('explore').ariaPressed = String(!value)
  render()
}
function choose(mark) {
  const d = current()
  const i = state.targets.findIndex((t) =>
    t.key === d.key && t.id === mark.id && t.version === d.version
  )
  if (i >= 0) state.targets.splice(i, 1)
  else if (state.targets.length < 32) {
    state.targets.push({ ...mark, key: d.key, name: d.name, version: d.version })
  } else return notify('32 targets selected. Save this group before adding more.')
  viewed = null
  persist()
  render()
}
function shortcut(code) {
  if (code === 'Escape') {
    setMode(false)
    return
  }
  if (code === 'Space') collapse(!document.body.classList.contains('closed'))
  if (code === 'Enter') setMode(!picking)
  if (code.startsWith('Digit')) show(+code.slice(5) - 1)
}
addEventListener('message', (e) => {
  const d = proposals.find((p) => p.frame?.contentWindow === e.source)
  if (!d || !e.data) return
  const { kind, payload } = e.data
  if (kind === 'ready') {
    d.ready = true
    if (d === current()) {
      highlight()
      if (d.pending) {
        jump(d.pending)
        d.pending = null
      } else compare()
    }
    return
  }
  if (d !== current()) return
  if (kind === 'choose') choose(payload)
  if (kind === 'key') shortcut(payload)
  if (kind === 'fault') notify(payload)
  if (kind === 'list') picker(payload)
})
$('explore').onclick = () => setMode(false)
$('pick').onclick = () => setMode(true)
$('elements').onclick = () => send('list')
function picker(items) {
  const input = el('input')
  input.placeholder = 'Find an element…'
  input.ariaLabel = 'Filter elements'
  const list = el('div', undefined, 'matches')
  function populate() {
    list.replaceChildren()
    for (const item of items) {
      if (!item.label.toLowerCase().includes(input.value.toLowerCase())) continue
      list.append(btn(item.label, () => {
        dialog.close()
        send('select', item)
        $('elements').focus()
      }, item.label + ' · ' + item.id))
    }
    if (!list.children.length) list.textContent = 'No matching elements in this view.'
  }
  input.oninput = populate
  input.onkeydown = (e) => {
    if (e.key === 'Enter') list.querySelector('button')?.click()
  }
  populate()
  modal('Elements in ' + current().key, input, list)
  input.focus()
}
function chip(target, i, editable, note) {
  const row = el('div', undefined, 'chip')
  const b = btn('', () => {
    if (note) {
      viewed = note
      picking = false
      setMode(false)
    } else {
      viewed = null
      render()
    }
    jump(target)
  }, 'Show ' + target.label + ' in ' + target.key)
  b.append(el('b', target.key + (target.id ? ' · ' + (i + 1) : '')), el('span', target.label))
  row.append(b)
  if (editable) {
    const x = btn('', () => {
      state.targets.splice(i, 1)
      persist()
      render()
      $('elements').focus()
    }, 'Remove ' + target.label)
    x.innerHTML = icon('close')
    row.append(x)
  }
  return row
}
function render() {
  const n = state.targets.length
  $('context').textContent = n ? n + ' selected' : 'Whole design · ' + (state.whole || current()).key
  $('targets').replaceChildren(...state.targets.map((m, i) => chip(m, i, true)))
  $('add').textContent = state.editing ? 'Update' : 'Add note'
  $('cancel').hidden = !state.editing
  $('count').textContent = state.notes.length
  $('filter').textContent = filter ? 'Only ' + current().key : 'All designs'
  const notes = $('notes')
  notes.replaceChildren()
  for (const d of proposals) {
    d.tab.classList.toggle(
      'noted',
      state.notes.some((note) => note.targets.some((t) => t.key === d.key)),
    )
  }
  for (const note of state.notes) {
    if (filter && !note.targets.some((t) => t.key === current().key)) continue
    const row = el('article')
    if (note === viewed) row.className = 'active'
    const links = el('div', undefined, 'links')
    note.targets.forEach((m, i) => links.append(chip(m, i, false, note)))
    const actions = el('div', undefined, 'line')
    const edit = btn('', () => {
      if (speech) return notify('Stop dictation before editing a note.')
      if (state.editing || text.value || state.targets.length) {
        return notify('Finish the current draft before editing a note.')
      }
      state.editing = note.id
      text.value = note.text
      state.targets = note.targets.filter((m) => m.id)
      state.whole = note.targets[0].id ? null : note.targets[0]
      viewed = null
      jump(note.targets[0])
      persist()
      render()
      text.focus()
    }, 'Edit note')
    edit.innerHTML = icon('edit')
    const del = btn('', () => {
      if (state.editing === note.id) return notify('Finish editing this note first.')
      modal(
        'Delete note?',
        el('p', note.text),
        btn('Delete note', () => {
          state.notes = state.notes.filter((x) => x !== note)
          if (viewed === note) viewed = null
          dialog.close()
          persist()
          render()
          $('filter').focus()
        }),
      )
    }, 'Delete note')
    del.innerHTML = icon('remove')
    actions.append(
      el(
        'small',
        new Date(note.date).toLocaleString(undefined, {
          month: 'short',
          day: 'numeric',
          hour: 'numeric',
          minute: '2-digit',
        }),
      ),
      edit,
      del,
    )
    row.append(links, el('p', note.text), actions)
    notes.append(row)
  }
  if (!notes.children.length) {
    notes.append(el('p', filter ? 'No notes on this design.' : 'No notes yet.', 'empty'))
  }
  highlight()
}
$('filter').onclick = () => {
  filter = !filter
  render()
}
text.oninput = () => {
  if (!state.whole && text.value && !state.targets.length) state.whole = whole()
  if (!text.value && !state.editing) state.whole = null
  if (viewed) {
    viewed = null
    highlight()
  }
  if (!state.targets.length) {
    $('context').textContent = 'Whole design · ' + (state.whole || current()).key
  }
  persist()
}
function clear() {
  text.value = ''
  state.targets = []
  state.whole = null
  state.editing = null
  persist()
  render()
}
$('cancel').onclick = () => {
  stopVoice()
  clear()
}
$('add').onclick = () => {
  if (!text.value.trim() || speech) return
  const targets = state.targets.length ? state.targets : [state.whole || whole()]
  const note = {
    date: new Date().toISOString(),
    text: text.value,
    targets,
    id: state.editing || crypto.randomUUID(),
  }
  if (state.editing) state.notes = state.notes.map((x) => x.id === note.id ? note : x)
  else state.notes.unshift(note)
  viewed = note
  clear()
  $('notes').querySelector('article button')?.focus({ preventScroll: true })
}
const Recognition = window.SpeechRecognition || window.webkitSpeechRecognition
function endVoice(rec, message) {
  if (rec !== speech) return
  speech = null
  $('interim').hidden = true
  $('mic').ariaPressed = 'false'
  $('mic').title = $('mic').ariaLabel = 'Dictate feedback'
  $('cancel').disabled = false
  persist()
  if (message) notify(message)
}
function stopVoice() {
  if (!speech) return
  const rec = speech
  rec.stop()
  $('interim').textContent = 'Finishing dictation…'
}
function startVoice() {
  dialog.close()
  text.focus()
  const rec = new Recognition()
  rec.interimResults = true
  rec.continuous = true
  rec.lang = navigator.language || 'en-AU'
  speech = rec
  $('mic').ariaPressed = 'true'
  $('mic').title = $('mic').ariaLabel = 'Stop dictation'
  $('cancel').disabled = true
  $('interim').hidden = false
  $('interim').textContent = 'Starting microphone…'
  $('add').disabled = true
  rec.onstart = () => {
    if (rec === speech) $('interim').textContent = 'Listening…'
  }
  rec.onresult = (e) => {
    if (rec !== speech) return
    let waiting = ''
    for (let i = e.resultIndex; i < e.results.length; i++) {
      const phrase = e.results[i][0].transcript
      if (!e.results[i].isFinal) {
        waiting += phrase
        continue
      }
      const start = text.selectionStart
      const space = start && !/\s$/.test(text.value.slice(0, start)) && !/^\s/.test(phrase)
      text.setRangeText((space ? ' ' : '') + phrase, start, text.selectionEnd, 'end')
      text.oninput()
    }
    $('interim').textContent = waiting || 'Listening…'
  }
  rec.onerror = (e) =>
    endVoice(rec, 'Speech unavailable (' + e.error + '). Use keyboard dictation in the note.')
  rec.onend = () => endVoice(rec)
  try {
    rec.start()
  } catch {
    endVoice(rec, 'Could not start dictation. Try keyboard dictation.')
  }
}
$('mic').onclick = () => {
  if (speech) return stopVoice()
  const fallback = btn('Use keyboard dictation', () => {
    dialog.close()
    text.focus()
  })
  const intro = el(
    'p',
    'Focus the note and use system dictation. On macOS, use your Dictation shortcut. You can edit the text before saving.',
  )
  if (!Recognition) {
    return modal(
      'Dictation',
      intro,
      el('p', 'This browser has no built-in speech recognition available to this page.'),
      fallback,
    )
  }
  const start = btn('Start microphone', startVoice)
  start.className = 'solid'
  modal(
    'Dictate a note',
    el(
      'p',
      'Your browser may send microphone audio to its speech provider. This app keeps only text. Press the microphone again to stop, then edit the transcript.',
    ),
    start,
    intro,
    fallback,
  )
}
document.addEventListener('visibilitychange', () => {
  if (document.hidden) stopVoice()
})
function report() {
  const lines = ['# Ops Bench design review']
  for (const note of state.notes.slice().reverse()) {
    lines.push('', '## ' + note.date, '')
    for (const m of note.targets) {
      lines.push(
        '- ' + m.key + ' · ' + m.name + ' · ' + m.label + (m.id ? ' [' + m.id + ']' : '') + ' · ' +
          m.version.slice(0, 12),
      )
      if (m.state != null) lines.push('  - View `' + JSON.stringify(m.state) + '`')
    }
    lines.push('', note.text)
  }
  return lines.join('\n') + '\n'
}
function download(ext, content) {
  const url = URL.createObjectURL(
    new Blob([content], { type: ext === 'json' ? 'application/json' : 'text/markdown' }),
  )
  const a = el('a')
  a.href = url
  a.download = 'ops-bench-feedback.' + ext
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 10000)
}
async function copy(value) {
  try {
    await navigator.clipboard.writeText(value)
    dialog.close()
    notify('Copied')
  } catch {
    const out = el('textarea')
    out.readOnly = true
    out.value = value
    modal('Copy selection', out)
    out.select()
  }
}
$('link').onclick = () => copy(location.href)
$('export').onclick = () => {
  const output = {
    format: 1,
    designs: proposals.map(({ key, name, version }) => ({ key, name, version })),
    notes: state.notes,
  }
  const actions = [
    el(
      'p',
      'Saved notes include design versions, target names and view settings. Review them before sharing. Unfinished drafts stay here.',
    ),
    btn('Copy notes', () => copy(report())),
    btn('Download Markdown', () => download('md', report())),
    btn('Download JSON', () => download('json', JSON.stringify(output, null, 2))),
  ]
  if (state.draft || state.targets.length) {
    actions.push(btn('Back up including draft', () =>
      download(
        'json',
        JSON.stringify(
          {
            ...output,
            unfinished: {
              body: state.draft,
              targets: state.targets,
              editing: state.editing,
              proposal: (state.whole || current()).key,
            },
          },
          null,
          2,
        ),
      )))
  }
  modal('Export feedback', ...actions)
}
$('guide').onclick = () => {
  const keys = el('dl')
  for (
    const [key, action] of [
      ['Ctrl Shift 1–5', 'Switch design'],
      ['Ctrl Shift Space', 'Toggle review tools'],
      ['Ctrl Shift Enter', 'Toggle selection'],
      ['Esc', 'Explore again'],
      ['⌘ or Ctrl Enter', 'Add or update note'],
    ]
  ) {
    keys.append(el('dt', key), el('dd', action))
  }
  modal(
    'Review a design',
    el(
      'p',
      'Choose a view beside the design name to compare it across A–E. Any view lets each design keep its own place.',
    ),
    el(
      'p',
      'Explore each design, then choose Select. Click several elements, even across designs. Click again to remove one. Elements opens a searchable keyboard list.',
    ),
    el(
      'p',
      'Choose a numbered tag to revisit its view. Add a note without selecting anything for the whole design.',
    ),
    keys,
    el(
      'p',
      'Notes and drafts stay in this browser. Export before moving the file or clearing browser data. The link button copies only the design address.',
    ),
  )
}
document.addEventListener('keydown', (e) => {
  if (dialog.open) return
  if (e.ctrlKey && e.shiftKey) {
    e.preventDefault()
    shortcut(e.code)
  } else if (e.target === text && e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
    e.preventDefault()
    $('add').click()
  } else if (e.key === 'Escape') {
    if (speech) stopVoice()
    else if (picking || viewed) {
      viewed = null
      setMode(false)
    }
  }
})
async function start() {
  load()
  await Promise.all(proposals.map(async (d, i) => {
    d.tab = btn(d.key, () => show(i), d.key + ' · ' + d.name)
    $('designs').append(d.tab)
    const bytes = new TextEncoder().encode(d.src)
    const digest = await crypto.subtle.digest('SHA-256', bytes)
    d.version = Array.from(new Uint8Array(digest), (v) => v.toString(16).padStart(2, '0')).join('')
  }))
  const route = () => {
    const [key, lens] = location.hash.slice(1).split('/')
    $('lens').value = /^[0-4]$/.test(lens) ? lens : ''
    show(Math.max(0, proposals.findIndex((d) => d.key === key)))
  }
  route()
  addEventListener('hashchange', route)
  setMode(false)
  if (matchMedia('(max-width:840px)').matches) collapse(true)
  persist()
}
start().catch(() =>
  notify('Open the downloaded HTML locally or on localhost to enable design versioning.')
)
