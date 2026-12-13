const rail = $('#rail'), drawer = $('#drawer'), desk = $('#desk'), seam = $('#seam')
const panes = [$('#primary'), $('#secondary')]
const routes = [atlas, library, plan, analysis, chronicle]
const compact = matchMedia('(max-width: 720px)')
const calm = matchMedia('(prefers-reduced-motion: reduce)')
const stateFor = (view) => ({
  view,
  file: 'r52',
  zoom: 0,
  node: 'r52',
  scope: 0,
  plane: false,
  layout: 1,
  task: 1,
  event: 1,
  scroll: 0,
})
const saved = views.map(stateFor), side = views.map(stateFor)
let home = saved[0],
  other = side[1],
  mode = 'one',
  selection = 2,
  focused = 0,
  previousFocus,
  origin,
  ratio = 50
let noticeTimer, activePanel = '', speech
const page = (i) => i ? other : home
const role = (v) => names[views.indexOf(v)]
const rowAction = (key, title, act, hot = '') =>
  cmd(
    act,
    icon(key) + '<span>' + title + '</span><kbd>' + hot + '</kbd>',
    'navitem',
    'aria-label="' + title + '" title="' + title + (hot ? ' (' + hot + ')' : '') + '"',
  )
rail.innerHTML = rowAction('expand', 'Labels', 'labels', 'L') +
  rowAction('search', 'Search', 'search', '/') +
  '<hr>' + views.map((v, i) => rowAction(v, names[i], 'go:' + v, i + 1)).join('') +
  '<div class="space"></div>' + rowAction('listen', 'Listen', 'listen', 'R') +
  rowAction('split', 'Split', 'split', 'S') + rowAction('detach', 'Float', 'float', 'F') +
  '<hr>' + rowAction('accent', 'Accent', 'color') + rowAction('theme', 'Theme', 'theme', 'T') +
  rowAction('help', 'Help', 'help', '?') + rowAction('hide', 'Hide', 'rail', 'H')
$('#recall').innerHTML = icon('show')
function message(text) {
  $('#status').textContent = text
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => $('#status').textContent = '', 3000)
}
function sync() {
  for (const b of $$('.navitem', rail)) {
    const act = b.dataset.do
    b.setAttribute(
      'aria-pressed',
      act === 'go:' + home.view || act === activePanel || act === mode ||
        act === 'listen' && !!speech || act === 'labels' && document.body.classList.contains('wide'),
    )
  }
  const query = new URLSearchParams({ row: selection + 1 })
  for (let i = 0; i <= (mode === 'one' ? 0 : 1); i++) {
    const p = page(i)
    query.set(i ? 'beside' : 'view', p.view)
    for (const [k, v] of Object.entries(p)) {
      if (!['view', 'scroll'].includes(k) && v !== false && v !== stateFor(p.view)[k]) {
        query.set(i + k, Number.isInteger(v) || typeof v === 'string' ? v : +v)
      }
    }
  }
  if (mode !== 'one') query.set('mode', mode)
  query.sort()
  const hash = '#' + query
  if (location.hash !== hash) history.replaceState(null, '', hash)
}
function hydrate() {
  const q = new URLSearchParams(location.hash.slice(1))
  selection = rows[Number(q.get('row')) - 1]?.id ?? 2
  mode = ['split', 'float'].includes(q.get('mode')) ? q.get('mode') : 'one'
  function parse(i, v, list) {
    const p = list[views.indexOf(v)] || list[i]
    Object.assign(p, stateFor(p.view))
    const get = (k) => q.get(i + k)
    if (files.includes(get('file'))) p.file = get('file')
    if (place(get('node'))) p.node = get('node')
    for (
      const [k, n] of [['zoom', 3], ['event', 4], ['task', tasks.length], ['scope', scopes.length], [
        'layout',
        layouts.length,
      ]]
    ) {
      if (/^\d$/.test(get(k)) && +get(k) < n) p[k] = +get(k)
    }
    for (const k of ['sorted', 'raw', 'cpu', 'pair', 'percent', 'reverse', 'plane']) {
      p[k] = get(k) === '1'
    }
    return p
  }
  home = parse(0, q.get('view'), saved)
  other = parse(1, q.get('beside'), side)
  layout()
  paint(0)
  if (mode !== 'one') paint(1)
  sync()
  if (home.view === 'library' && home.file === 'r52') reveal(0, true)
  if (mode !== 'one' && other.view === 'library' && other.file === 'r52') reveal(1, true)
}
function shift(el, frames, duration = 280) {
  if (!calm.matches) el.animate(frames, { duration, easing: 'cubic-bezier(.22,.71,.2,1)' })
}
function layout() {
  desk.dataset.mode = mode
  panes[1].inert = mode === 'one'
  seam.tabIndex = mode === 'split' ? 0 : -1
  seam.setAttribute('aria-orientation', compact.matches ? 'horizontal' : 'vertical')
  desk.style.setProperty('--ratio', ratio + '%')
  seam.setAttribute('aria-valuenow', ratio)
}
function focusOn(i, act) {
  const node = $$('[data-do]', panes[i]).find((b) => b.dataset.do === act && b.getClientRects().length)
  ;(node || panes[i]).focus({ preventScroll: true })
}
function paint(i, animate = false) {
  const p = page(i), el = panes[i], v = p.view
  el.dataset.source = v === 'library' ? p.file : ''
  const action = el.contains(document.activeElement) ? document.activeElement.dataset.do : null
  const buttons = i
    ? tool(
      mode === 'float' ? 'dock' : 'detach',
      mode === 'float' ? 'Dock (S)' : 'Float (F)',
      mode === 'float' ? 'split' : 'float',
    ) + tool('swap', 'Swap panes', 'swap') + tool('close', 'Close pane (Escape)', 'close')
    : tool('link', 'Copy workspace link', 'copy') +
      tool('split', 'Open selected source beside (C)', 'cite')
  el.setAttribute('aria-label', role(v) + (i ? ' companion' : ''))
  el.innerHTML = '<div class="tools"><div class="crumb">' +
    (i ? '<span class="grip" data-drag="move">⠿</span>' : '') +
    '<span class="root">qat</span><span class="slash">/</span><strong>' + role(v) + '</strong>' +
    '<span class="context">JSONL filtering</span></div><div class="actions">' +
    (i
      ? '<select aria-label="Companion view">' + views.map((key, n) =>
        '<option value="' + key + '" ' + (key === v ? 'selected' : '') + '>' + names[n] + '</option>'
      ).join('') + '</select>'
      : '') +
    buttons + '</div></div>' +
    '<div class="scroll" tabindex="0" aria-label="' + role(v) + ' content">' +
    routes[views.indexOf(v)](p) + '</div>'
  // A leading newline is meaningful in notes. HTML parsing would consume it.
  const editor = $('textarea', el)
  if (editor) editor.value = work.notes[p.task]
  linkTargets(el)
  const sc = $('.scroll', el)
  sc.scrollTop = p.scroll
  sc.onscroll = () => {
    if (sc.isConnected) p.scroll = sc.scrollTop
  }
  if (animate) {
    shift(sc, [{ opacity: .25, transform: 'translateY(9px)' }, { opacity: 1, transform: 'none' }])
  }
  if (action) focusOn(i, action)
  highlightSpeech()
}
function dock(next) {
  if (mode === 'one') {
    origin = document.activeElement
    other = side[home.view === 'library' ? 3 : 1]
  }
  const old = mode !== 'one' ? panes[1].getBoundingClientRect() : null
  mode = next
  layout()
  if (next === 'one') {
    focused = 0
    if (origin?.isConnected && origin !== document.body && !origin.closest('[inert]')) {
      origin.focus({ preventScroll: true })
    } else focusOn(0, 'pick:' + selection)
  } else {
    paint(1)
    if (old) {
      const r = panes[1].getBoundingClientRect()
      shift(panes[1], [{ transform: 'translate(' + (old.x - r.x) + 'px,' + (old.y - r.y) + 'px)' }, {
        transform: 'none',
      }])
    }
    focusOn(1)
  }
  sync()
}
function go(i, v, file) {
  if (!views.includes(v)) return
  if (i && mode === 'one') dock('split')
  const next = (i ? side : saved)[views.indexOf(v)]
  if (i) other = next
  else home = next
  if (file) {
    next.file = file
    next.scroll = 0
  }
  paint(i, true)
  sync()
  focusOn(i, 'pick:' + selection)
  if (file === 'r52') reveal(i, true)
}
function reveal(i, center = false) {
  const el = panes[i], sc = $('.scroll', el)
  const hit = $$('[data-do="pick:' + selection + '"],[data-line="' + rows[selection].line + '"]', el)
    .find((n) => n.getClientRects().length)
  if (!hit) return
  const a = hit.getBoundingClientRect(), b = sc.getBoundingClientRect()
  if (center || a.bottom > b.bottom || a.top < b.top) {
    sc.scrollTop += a.top - b.top - b.height / 2 + a.height / 2
  }
}
// Narration belongs to one measured comparison, independent of keyboard focus.
// A cancelled utterance cannot clear the mark of a later one.
function highlightSpeech() {
  for (const row of $$('[data-do^="pick:"],[data-source=r52] [data-line]')) {
    row.classList.toggle(
      'spoken',
      !!speech &&
        (row.dataset.do === 'pick:' + speech.id || Number(row.dataset.line) === rows[speech.id].line),
    )
  }
}
function listen() {
  const engine = window.speechSynthesis
  if (speech) {
    speech = null
    engine.cancel()
    highlightSpeech()
    sync()
    return
  }
  const voice = engine?.getVoices().find((v) => v.localService && /^en/i.test(v.lang))
  if (!voice) return message('No local English voice available')
  const row = rows[selection]
  const words = row.label + '. Compared with Paired, Shared took ' + price(Math.abs(row.d)) +
    ' milliseconds ' + direction(row.d) +
    ' to settle. Paired, ' + price(row.paired) + ' milliseconds. Shared, ' + price(row.shared) +
    ' milliseconds.'
  const cue = new SpeechSynthesisUtterance(words)
  cue.voice = voice
  speech = { id: selection, cue }
  sync()
  cue.onstart = () => {
    if (speech?.cue === cue) highlightSpeech()
  }
  cue.onend = cue.onerror = (e) => {
    if (speech?.cue !== cue) return
    speech = null
    highlightSpeech()
    sync()
    if (e.type === 'error') message('Speech unavailable')
  }
  engine.speak(cue)
}
function pick(n) {
  selection = (n + rows.length) % rows.length
  for (let i = 0; i <= (mode === 'one' ? 0 : 1); i++) {
    const p = page(i)
    if (p.view === 'plan' || (p.view === 'library' && p.file !== 'r52')) continue
    const wasFocused = panes[i].contains(document.activeElement) &&
      document.activeElement.dataset.do?.startsWith('pick:')
    paint(i)
    if (wasFocused) focusOn(i, 'pick:' + selection)
    reveal(i)
  }
  sync()
}
function panels(name) {
  if (activePanel === name) name = ''
  if (!activePanel && name) previousFocus = document.activeElement
  activePanel = name
  drawer.hidden = !name
  document.body.classList.toggle('drawer', !!name)
  sync()
  if (!name) {
    if (previousFocus?.isConnected) previousFocus.focus({ preventScroll: true })
    return
  }
  document.body.classList.remove('quiet')
  drawer.innerHTML = '<div class="foot"><strong>' + (name === 'help' ? 'Keys' : 'Find') + '</strong>' +
    tool('close', 'Dismiss', 'panelClose') + '</div>' +
    (name === 'help'
      ? '<div class="hints">' + [
        ['1–5', 'Open view'],
        ['Shift + 1–5', 'Open beside'],
        ['[  ]', 'Previous / next row'],
        ['−  +', 'Map scale'],
        ['← ↑ ↓ →', 'Move card'],
        ['← →', 'Move Gantt bar'],
        ['Shift + ← →', 'Resize bar'],
        ['C', 'Inspect row beside'],
        ['R', 'Read or stop R52 row'],
        ['S / F', 'Dock / float'],
        ['Esc', 'Dismiss'],
        ['/', 'Find'],
        ['L / H', 'Labels / hide tools'],
        ['T', 'Light / dark'],
        ['↔', 'Resize at divider'],
        ['?', 'Close guide'],
      ].map(([key, s]) => '<p><kbd>' + key + '</kbd>' + s + '</p>').join('') + '</div>'
      : '<input type="search" aria-label="Search workloads, tasks and sources" placeholder="Find in project"><div id="matches"></div>')
  if (name === 'search') {
    const input = $('input', drawer)
    const items = [
      ...rows.map((r) => [r.label, 'pick:' + r.id, 'L' + r.line]),
      ...tasks.map(([title], n) => [title, 'findTask:' + n, 'Plan']),
      ...files.map((f) => [sources[f], 'findFile:' + f, f.toUpperCase(), $('#' + f).textContent]),
    ]
    input.oninput = () => {
      const shown = items.filter((item) =>
        item.join(' ').toLowerCase().includes(input.value.toLowerCase())
      )
      $('#matches').innerHTML = shown.map(([title, act, key]) =>
        cmd(act, '<small>' + key + '</small>' + escapeText(title), 'match')
      ).join('') || '<p>No results</p>'
    }
    input.oninput()
    input.focus()
  } else $('[data-do="panelClose"]', drawer).focus()
  shift(drawer, [{ opacity: 0, transform: 'translateX(-14px)' }, { opacity: 1, transform: 'none' }])
}
function toggleRail() {
  if (activePanel) panels('')
  document.body.classList.toggle('quiet')
  if (document.body.classList.contains('quiet')) {
    if (
      !panes.some((p) =>
        p.contains(document.activeElement) && document.activeElement.closest('.scroll')
      )
    ) focusOn(focused, 'pick:' + selection)
  } else if (document.activeElement === $('#recall')) $('button', rail).focus()
}
function act(a, i = 0, beside = false) {
  const [key, arg] = a.split(':'), n = Number(arg), p = page(i)
  if (activePanel && ['pick', 'findTask', 'findFile', 'go'].includes(key)) panels('')
  switch (key) {
    case 'listen':
      return listen()
    case 'go':
      return go(beside ? 1 : i, arg)
    case 'pick':
      return pick(n)
    case 'findTask':
      saved[2].task = n
      return go(0, 'plan')
    case 'findFile':
      return go(0, 'library', arg)
    case 'file':
      return go(1 - i, 'library', arg)
    case 'cite':
      return go(1, 'library', 'r52')
    case 'doc':
      p.file = arg
      p.scroll = 0
      break
    case 'turn':
      p.plane = !p.plane
      break
    case 'scope':
      p.scope = n
      break
    case 'node':
      p.node = arg
      if (!contains(place(arg)[1], p.scope)) p.scope = 0
      break
    case 'layout':
      p.layout = n
      p.scroll = 0
      break
    case 'related':
      return follow(i, 'plan', {})
    case 'openTask':
      return follow(i, 'plan', { task: n })
    case 'mapto':
      return follow(i, 'atlas', { node: arg, zoom: 0, scope: 0 })
    case 'history':
      return follow(i, 'chronicle', { event: eventFor(arg) })
    case 'measure':
      pick(n)
      return follow(i, 'analysis', { pair: false, cpu: false, percent: false })
    case 'zoom':
      p.zoom = n
      break
    case 'sort': {
      const marks = () => $$('[data-do^="pick:"]', panes[i]).filter((el) => el.getClientRects().length)
      const top = new Map(marks().map((el) => [el.dataset.do, el.getBoundingClientRect().top]))
      p.sorted = !p.sorted
      paint(i)
      sync()
      for (const el of marks()) {
        const offset = top.get(el.dataset.do) - el.getBoundingClientRect().top
        if (offset) shift(el, [{ translate: '0 ' + offset + 'px' }, { translate: '0 0' }])
      }
      return
    }
    case 'unit':
      p.percent = !p.percent
      break
    case 'cpu':
      p.cpu = !!n
      break
    case 'pair':
      p.pair = !!n
      break
    case 'raw':
      p.raw = !p.raw
      p.scroll = 0
      break
    case 'event':
      p.event = n
      break
    case 'reverse':
      p.reverse = !p.reverse
      break
    case 'task':
      p.task = n
      break
    case 'stage':
      work.stages[p.task] = n
      return updatePlan(i, p.task, 'stage:' + n)
    case 'labels':
      document.body.classList.toggle('wide')
      return sync()
    case 'theme':
      document.body.classList.toggle('night')
      return
    case 'color':
      document.body.dataset.hue =
        ({ violet: 'blue', blue: '', '': 'violet' })[document.body.dataset.hue || '']
      return
    case 'search':
    case 'help':
      return panels(key)
    case 'panelClose':
      return panels('')
    case 'rail':
      return toggleRail()
    case 'split':
    case 'float':
      return dock(mode === key ? 'one' : key)
    case 'close':
      return dock('one')
    case 'swap': {
      const old = { ...home }
      home = Object.assign(saved[views.indexOf(other.view)], { ...other })
      other = Object.assign(side[views.indexOf(old.view)], old)
      paint(0, true)
      paint(1, true)
      focusOn(0)
      return sync()
    }
    case 'copy':
      return navigator.clipboard?.writeText(location.href).then(
        () => message('Workspace link copied'),
        () => message('Copy the address from your browser'),
      ) ?? message('Copy the address from your browser')
    default:
      return
  }
  paint(i, ['zoom', 'scope', 'turn', 'layout', 'doc', 'raw', 'reverse'].includes(key))
  sync()
  if (key === 'raw') reveal(i)
}
document.addEventListener('click', (e) => {
  const b = e.target.closest('[data-do]')
  if (!b) return
  if (b.tagName === 'A') {
    if (e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return
    e.preventDefault()
  }
  act(b.dataset.do, Number(panes[1].contains(b)), e.shiftKey)
})
document.addEventListener('focusin', (e) => {
  panes.forEach((p, i) => {
    if (p.contains(e.target)) focused = i
  })
})
document.addEventListener('input', (e) => {
  if (e.target.matches('textarea')) {
    work.notes[e.target.dataset.note] = e.target.value
    save()
    for (const t of $$('textarea')) {
      if (t !== e.target && t.dataset.note === e.target.dataset.note) t.value = e.target.value
    }
  }
})
document.addEventListener('change', (e) => {
  if (e.target.matches('[data-field]')) {
    planField(Number(panes[1].contains(e.target)), e.target.dataset.field, +e.target.value)
  } else if (e.target.matches('.actions select')) go(1, e.target.value)
})
document.addEventListener('pointerdown', (e) => {
  const el = e.target.closest('[data-move]')
  if (e.button === 0 && el) planDrag(e, el, Number(panes[1].contains(el)))
})
seam.onkeydown = (e) => {
  const inc = ['ArrowLeft', 'ArrowUp'].includes(e.key)
    ? -1
    : ['ArrowRight', 'ArrowDown'].includes(e.key)
    ? 1
    : 0
  if (inc) {
    e.preventDefault()
    ratio = Math.max(28, Math.min(72, ratio + inc * 4))
    layout()
  }
}
document.addEventListener('keydown', (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey) return
  const k = e.key.toLowerCase()
  if (e.target.matches('input,textarea,select')) {
    if (k === 'escape') {
      if (activePanel) panels('')
      else e.target.blur()
    }
    if (k === 'enter' && e.target.matches('input')) $('#matches button')?.click()
    return
  }
  if (e.target.matches('[data-move]') && k.startsWith('arrow')) {
    return planKey(e, e.target, Number(panes[1].contains(e.target)))
  }
  if (['enter', ' '].includes(k) && e.target.matches('g[role=button]')) {
    e.preventDefault()
    return act(e.target.dataset.do, Number(panes[1].contains(e.target)))
  }
  if (k === 'escape') {
    if (activePanel) return panels('')
    if (mode !== 'one') return dock('one')
    return
  }
  if (k === 'h') return toggleRail()
  if (document.body.classList.contains('quiet') && ['/', '?', 'l'].includes(k)) toggleRail()
  if (/^Digit[1-5]$/.test(e.code)) return go(+e.shiftKey, views[+e.code.slice(-1) - 1])
  if (k === '[' || k === ']') return pick(selection + (k === '[' ? -1 : 1))
  if ('+-='.includes(k) && page(focused).view === 'atlas') {
    return act('zoom:' + Math.min(2, Math.max(0, page(focused).zoom + (k === '-' ? -1 : 1))), focused)
  }
  const action = ({
    '?': 'help',
    '/': 'search',
    l: 'labels',
    s: 'split',
    r: 'listen',
    f: 'float',
    c: 'cite',
    t: 'theme',
  })[k]
  if (action) {
    e.preventDefault()
    act(action)
  }
})
function drag(e, move, stop) {
  if (e.button !== 0) return
  e.preventDefault()
  const target = e.currentTarget
  target.setPointerCapture(e.pointerId)
  desk.classList.add('dragging')
  target.onpointermove = move
  target.onlostpointercapture = () => {
    target.onpointermove = null
    desk.classList.remove('dragging')
    stop?.()
  }
}
seam.onpointerdown = (e) =>
  drag(e, (m) => {
    const d = desk.getBoundingClientRect()
    const share = compact.matches ? (m.clientY - d.top) / d.height : (m.clientX - d.left) / d.width
    ratio = Math.min(72, Math.max(28, share * 100))
    layout()
  })
panes[1].onpointerdown = (e) => {
  if (mode !== 'float' || !e.target.closest('.tools') || e.target.closest('button,select')) return
  const start = panes[1].getBoundingClientRect(), box = desk.getBoundingClientRect()
  let snap = false
  drag(e, (m) => {
    const left = Math.min(
      box.width - start.width,
      Math.max(0, start.left - box.left + m.clientX - e.clientX),
    )
    const top = Math.min(
      box.height - start.height,
      Math.max(0, start.top - box.top + m.clientY - e.clientY),
    )
    desk.style.setProperty('--left', left + 'px')
    desk.style.setProperty('--top', top + 'px')
    snap = compact.matches ? m.clientY >= box.bottom - 22 : m.clientX >= box.right - 22
    desk.classList.toggle('snap', snap)
  }, () => {
    desk.classList.remove('snap')
    if (snap) dock('split')
  })
}
compact.onchange = layout
window.onhashchange = hydrate
hydrate()
