import { routes } from './motion.ts'
import { instruments, pick, project } from './instrument.ts'
import { duration, peaks, rate, render, score, wav } from './sounds.ts'
import { glyph } from '../../../ui/glyph.ts'
import { rankChoices } from '../../../ui/match.ts'

const kinds = Object.keys(instruments)
const names = [
  'Level',
  'Trim',
  'Stereo',
  'Order',
  'Repeat',
  'Captions',
  'Layers',
  'Find words',
  'History',
  'Pair',
]
const title = (k) => names[kinds.indexOf(k)]
const groups = ['Tone', 'Texture', 'Rhythm']
const sets = ['Glasshouse', 'Harbour']
const tones = [0x67e1ca, 0x8cbcff, 0xffb785, 0xc5a4ff]
const base = 0x15202f, ice = 0xc4def8
const color = (key) => tones[Number(key.at(-1))]
const css = (c) => '#' + c.toString(16).padStart(6, '0')
const mix = (a, b, t) => a + (b - a) * t
const clamp = (v) => Math.min(1, Math.max(0, v))
const ease = (v) => clamp(v) ** 2 * (3 - 2 * clamp(v))
const tint = (a, b, t) =>
  [16, 8, 0].reduce((v, s) => v + (Math.round(mix(a >> s & 255, b >> s & 255, t)) << s), 0)
const $ = (q) => document.querySelector(q)
const main = $('main'), quiet = matchMedia('(prefers-reduced-motion: reduce)')
const sheets = sets.map((_, i) => ({ clips: score(i), word: i ? 'water' : 'soft', path: [{}] }))
let sheet = 0, surface = $('canvas'), paint = paper(surface)
let adjustment
let W, H, dpr, current, travel, frame, hover, transition
const book = () => sheets[sheet], clips = () => book().clips, path = () => book().path
const locationNow = () => path().at(-1), clip = (key) => clips().find((c) => c.key === key)
const sec = (n) => n.toFixed(2) + ' s'
const total = () => clips().reduce((n, c) => n + duration(c) * c.repeats, 0)
const last = (c) => c.revisions.at(-1)
const edited = (c) => last(c) !== c.draft
function matches(c) {
  const word = book().word.trim()
  if (!word) return []
  const re = new RegExp(word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'giu')
  return Array.from(c.draft.matchAll(re), (m) => [m.index, m[0].length])
}
function rows() {
  return clips().map((c) => ({
    ...c,
    peaks: peaks(c),
    seconds: duration(c),
    length: [...c.draft].length,
    versions: c.revisions.length,
    hits: matches(c).map(([n]) => n / c.draft.length),
  }))
}
function value(kind, c) {
  switch (kind) {
    case 'wave':
      return Math.round(c.gain * 100) + '%'
    case 'duration':
      return sec(duration(c))
    case 'balance':
      return c.pan === 0
        ? 'Centre'
        : Math.round(Math.abs(c.pan) * 100) + (c.pan < 0 ? '% L' : '% R')
    case 'sequence':
      return '#' + (clips().indexOf(c) + 1)
    case 'loop':
      return c.repeats + '×'
    case 'captions':
      return edited(c) ? 'Draft' : [...c.draft].length + ' chars'
    case 'groups':
      return groups[c.group]
    case 'concordance': {
      const n = matches(c).length
      return n === 1 ? '1 hit' : n + ' hits'
    }
    case 'history':
      return 'v' + c.revisions.length
    case 'pairs':
      return '→ ' + clip(c.partner).name
  }
}
const $play = $('#play')
let audio, playing, turn = 0
function playState() {
  const text = playing ? 'Stop' : 'Play mix'
  const listenButton = main.querySelector('[data-audition]')
  if (listenButton) {
    const active = playing?.selection === listenButton.dataset.audition
    listenButton.textContent = active ? 'Stop' : listenButton.dataset.name
    listenButton.insertAdjacentHTML('afterbegin', glyph(active ? 'pause' : 'resume'))
  }
  $play.innerHTML = glyph(playing ? 'pause' : 'resume') + '<span>' + text + '</span>'
  $play.ariaLabel = $play.title = text
}
function stop() {
  ++turn
  if (playing) {
    playing.stop()
    playing = null
    playState()
  }
}
async function listen(items) {
  const same = playing && playing.selection === items.map((c) => c.key).join('/')
  stop()
  if (same) return
  const ticket = turn
  try {
    audio ??= new AudioContext()
    await audio.resume()
    if (ticket !== turn) return
    const { left, right } = render(items)
    const data = audio.createBuffer(2, left.length, rate)
    data.copyToChannel(left, 0)
    data.copyToChannel(right, 1)
    const src = audio.createBufferSource()
    src.selection = items.map((c) => c.key).join('/')
    src.buffer = data
    src.connect(audio.destination)
    src.onended = () => {
      src.disconnect()
      if (playing === src) {
        playing = null
        playState()
      }
    }
    src.start()
    playing = src
    playState()
  } catch {
    $('#status').textContent = 'Audio unavailable here. You can still export WAV.'
  }
}
document.addEventListener('visibilitychange', () => {
  if (document.hidden) stop()
})
$play.onclick = () => playing ? stop() : listen(clips())
playState()
$('#download').innerHTML = glyph('export')
$('#download').onclick = () => {
  const url = URL.createObjectURL(new Blob([wav(clips())], { type: 'audio/wav' }))
  const link = document.createElement('a')
  link.download = sets[sheet] + '.wav'
  link.href = url
  link.click()
  setTimeout(() => URL.revokeObjectURL(url), 30000)
}
$('#back').innerHTML = glyph('back')
function element(tag, cls = '', text = '') {
  const node = document.createElement(tag)
  node.className = cls
  node.textContent = text
  return node
}
function button(text, fn, icon) {
  const b = element('button', '', text)
  b.type = 'button'
  b.onclick = fn
  if (icon) b.insertAdjacentHTML('afterbegin', glyph(icon))
  return b
}

function fields(parent, entry) {
  const { kind, key } = entry, c = clip(key)
  const put = (tag, text, cls = '') => parent.appendChild(element(tag, cls, text))
  const actions = () => put('div', '', 'actions')
  function apply(fn) {
    stop()
    fn()
    rebuild(true)
  }
  function choice(items, active, fn) {
    const box = actions()
    items.forEach((text, i) => {
      const b = button(text, () => apply(() => fn(i)))
      b.ariaPressed = String(i === active)
      box.append(b)
    })
  }
  function slider(text, min, max, step, v, update, display) {
    const box = put('label', '')
    const input = element('input'), out = element('output')
    input.type = 'range'
    input.min = min
    input.max = max
    input.step = step
    input.value = v
    input.ariaLabel = text
    input.oninput = () => {
      stop()
      update(Number(input.value))
      out.value = display()
      input.ariaValueText = out.value
      repaint()
    }
    input.ariaValueText = out.value = display()
    box.append(element('span', '', text), input, out)
    return input
  }
  if (kind === 'wave') {
    slider('Gain', 0, 1.6, .05, c.gain, (v) => c.gain = v, () => value(kind, c))
  } else if (kind === 'duration') {
    const a = slider(
      'Start',
      0,
      Number((c.end / rate - .1).toFixed(2)),
      .05,
      c.start / rate,
      (v) => {
        c.start = Math.round(v * rate)
        b.min = (v + .1).toFixed(2)
      },
      () => sec(c.start / rate),
    )
    const b = slider(
      'End',
      Number((c.start / rate + .1).toFixed(2)),
      c.raw.length / rate,
      .05,
      c.end / rate,
      (v) => {
        c.end = Math.round(v * rate)
        a.max = (v - .1).toFixed(2)
      },
      () => sec(c.end / rate),
    )
  } else if (kind === 'balance') {
    slider('Pan', -1, 1, .01, c.pan, (v) => c.pan = v, () => value(kind, c))
  } else if (kind === 'loop') {
    choice(['Once', 'Twice', '3 times', '4 times'], c.repeats - 1, (i) => c.repeats = i + 1)
  } else if (kind === 'sequence') {
    const row = actions()
    const idx = clips().indexOf(c)
    for (const d of [-1, 1]) {
      const b = button(d < 0 ? 'Earlier' : 'Later', () =>
        apply(() => {
          clips().splice(idx, 1)
          clips().splice(idx + d, 0, c)
        }), d < 0 ? 'back' : 'forward')
      b.disabled = !clips()[idx + d]
      row.append(b)
    }
  } else if (kind === 'groups') {
    choice(groups, c.group, (i) => c.group = i)
  } else if (kind === 'pairs') {
    const choices = clips().filter((v) => v !== c)
    put('small', 'Play ' + c.name + ' followed by')
    choice(
      choices.map((v) => v.name),
      choices.indexOf(clip(c.partner)),
      (i) => c.partner = choices[i].key,
    )
  } else if (kind === 'captions') {
    const input = put('textarea', '')
    input.value = c.draft
    input.maxLength = 200
    input.rows = 2
    input.ariaLabel = 'Caption for ' + c.name
    const row = actions()
    const save = button('Save version', () => apply(() => c.revisions.push(c.draft)))
    const undo = button('Discard draft', () =>
      apply(() => {
        entry.undo = { text: c.draft, version: c.revisions.length }
        c.draft = last(c)
      }))
    const update = () => {
      save.disabled = undo.disabled = !edited(c)
    }
    input.oninput = () => {
      c.draft = input.value
      delete entry.undo
      row.querySelector('[data-undo]')?.remove()
      update()
      repaint(true)
    }
    update()
    row.append(save, undo)
    if (entry.undo?.version === c.revisions.length && !edited(c)) {
      const restore = button('Undo', () =>
        apply(() => {
          c.draft = entry.undo.text
          delete entry.undo
        }))
      restore.dataset.undo = 'true'
      row.append(restore)
    }
  } else if (kind === 'history') {
    const n = c.revisions.length
    const at = entry.version ?? n - 1
    const row = actions()
    for (const d of [-1, 1]) {
      const b = button(
        d < 0 ? 'Earlier' : 'Later',
        () => apply(() => entry.version = at + d),
        d < 0 ? 'back' : 'forward',
      )
      b.disabled = at + d < 0 || at + d >= n
      if (d === 1) row.append(element('small', '', 'v' + (at + 1) + ' / ' + n))
      row.append(b)
    }
    put('p', c.revisions[at] || 'Empty caption')
    if (edited(c)) put('small', 'Save or discard the open draft before restoring.')
    else if (at !== n - 1) {
      const restore = button('Restore as v' + (n + 1), () =>
        apply(() => {
          c.draft = c.revisions[at]
          c.revisions.push(c.draft)
          entry.version = n
        }))
      actions().append(restore)
    }
  } else if (kind === 'concordance') {
    const hits = matches(c), text = put('p', '')
    let index = 0
    for (const [start, len] of hits) {
      text.append(
        c.draft.slice(index, start),
        element('mark', '', c.draft.slice(start, start + len)),
      )
      index = start + len
    }
    text.append(c.draft.slice(index))
    const row = actions()
    if (hits.length) {
      row.append(
        button('Edit first match', () =>
          visit({
            kind: 'captions',
            key,
            selection: [hits[0][0], hits[0][0] + hits[0][1], 'forward'],
          })),
      )
    } else put('small', 'No match in this caption')
  }
  if (!['captions', 'history', 'concordance'].includes(kind)) {
    const first = kind === 'pairs' ? [c, clip(c.partner)] : [c]
    const row = actions()
    const text = kind === 'pairs' ? 'Play pair' : 'Play ' + c.name
    const listenButton = button(text, () => listen(first), 'resume')
    listenButton.dataset.name = text
    listenButton.dataset.audition = first.map((c) => c.key).join('/')
    row.append(listenButton)
  }
}

const links = {
  wave: ['duration', 'balance', 'captions'],
  duration: ['wave', 'loop', 'sequence'],
  balance: ['wave', 'pairs', 'groups'],
  sequence: ['duration', 'loop', 'pairs'],
  loop: ['duration', 'wave', 'sequence'],
  captions: ['concordance', 'history', 'wave'],
  groups: ['captions', 'pairs', 'sequence'],
  concordance: ['captions', 'groups', 'history'],
  history: ['captions', 'concordance', 'pairs'],
  pairs: ['sequence', 'balance', 'captions'],
}
const descriptions = [
  'Peak level by clip',
  'Time kept from each clip',
  'Left · centre · right',
  'In playback order',
  'One arc per play',
  'Line length follows the words',
  'Tone · Texture · Rhythm',
  'Match positions in each caption',
  'Newest version on top',
  'Follow the arc to the next sound',
]
function scene(entry) {
  const { kind, key } = entry
  const elements = [], plots = [], targets = []
  const mobile = W < 660
  const X = W / 2, width = Math.min(W - 42, 760)
  const top = Math.max(80, H * .16), bottom = H - 88
  function add(el, x, y, id, w, h) {
    main.append(el)
    elements.push({ el, x, y, id })
    if (w) el.style.width = w + 'px'
    if (h) el.style.height = h + 'px'
    return el
  }
  function plot(which, x, y, w, h, compact) {
    plots.push({ which, x, y, width: w, height: h, compact })
  }
  function target(to, label, x, y, w, h, padding, small = false) {
    const b = button('', () => visit(to))
    b.dataset.target = to.key && to.kind === kind ? to.key : to.kind
    b.className = 'place' + (small ? ' mini' : '')
    b.style.paddingTop = padding + 'px'
    b.style.setProperty('--tint', css(to.key ? color(to.key) : ice))
    b.append(element('span', '', label))
    const row = to.key && to.kind === kind
    if (row) b.append(element('small'))
    targets.push({ el: b, to, row, x, y })
    b.onpointerenter = b.onfocus = () => light(to)
    add(b, x, y, b.dataset.target, w, h)
  }
  if (!kind) {
    add(element('h1', '', sets[sheet]), X, top, 'heading')
    add(
      element('div', 'muted', clips().length + ' sounds   ·   ' + sec(total())),
      X,
      top + 39,
      'about',
    )
    const gap = Math.min(194, (W - 16) / (mobile ? 2 : 5))
    const size = mobile ? Math.min(38, H * .053) : Math.min(58, gap * .42)
    if (mobile) {
      const h = (bottom - top - 104) / 4
      for (const j of [0, 1]) {
        add(
          element('span', 'rowname', j ? 'Notebook' : 'Sound'),
          X + (j - .5) * gap,
          top + 76,
          'rail' + j,
        )
      }
      kinds.forEach((k, i) => {
        const x = X + (Math.floor(i / 5) - .5) * gap, y = top + 121 + (i % 5) * (h - 7)
        plot(k, x - 48, y, size, size, true)
        target({ kind: k }, title(k), x + 1, y, gap - 5, Math.min(62, h), 0)
        const b = targets.at(-1).el
        b.style.justifyContent = 'center'
        b.style.paddingLeft = '40px'
      })
    } else {
      const sep = Math.min(225, (bottom - top - 113) * .51)
      const first = H * .54 - sep / 2
      for (let j = 0; j < 2; j++) {
        const y = first + j * sep
        add(element('span', 'rowname', j ? 'Notebook' : 'Sound'), X, y - size / 2 - 33, 'rail' + j)
        kinds.slice(5 * j, 5 * j + 5).forEach((k, i) => {
          const x = X + (i - 2) * gap
          plot(k, x, y, size, size, true)
          target({ kind: k }, title(k), x, y + 16, gap - 8, size + 61, size + 13)
        })
      }
    }
  } else {
    const compact = !!key, c = clip(key)
    const chartY = compact ? top + (bottom - top) * .19 : top + (bottom - top) * .43
    const h = compact ? Math.min(118, (bottom - top) * .23) : Math.min(212, (bottom - top) * .39)
    const w = Math.min(['balance', 'loop'].includes(kind) ? h * 2.1 : width, compact ? 520 : 725)
    plot(kind, X, chartY, w, h, false)
    add(element('h1', '', compact ? c.name : title(kind)), X, top, 'heading', width)
    if (!compact) {
      if (kind === 'concordance') {
        const input = element('input')
        input.type = 'text'
        input.value = book().word
        input.maxLength = 40
        input.placeholder = 'Find words in captions'
        input.ariaLabel = input.placeholder
        input.style.setProperty('--tint', css(ice))
        input.oninput = () => {
          book().word = input.value
          repaint(true)
        }
        input.onkeydown = (e) => {
          if (e.isComposing || e.key !== 'Enter') return
          const ranked = rankChoices(clips().map((v) => v.draft), book().word, clips().length)
          const n = ranked.find((i) => matches(clips()[i]).length)
          if (n !== undefined) visit({ kind, key: clips()[n].key })
          else $('#status').textContent = 'No exact match'
        }
        add(input, X, top + 47, 'query', Math.min(330, width))
      } else {add(
          element('span', 'muted', descriptions[kinds.indexOf(kind)]),
          X,
          top + 40,
          'about',
          width,
        )}
      const pitch = Math.min((W - 12) / 4, 166)
      clips().forEach((v, i) => {
        const x = X + (i - 1.5) * pitch, y = chartY + h / 2 + 64
        target({ kind, key: v.key }, v.name, x, y, pitch - 5, 66, 10)
      })
    } else {
      const edge = chartY + h / 2 + 13
      const panel = add(
        element('section'),
        X,
        (edge + bottom - 64) / 2,
        'panel',
        Math.min(width, 470),
      )
      panel.style.maxHeight = (bottom - edge - 64) + 'px'
      panel.style.setProperty('--tint', css(color(key)))
      fields(panel, entry)
      const pitch = Math.min(width / 3, 144)
      links[kind].forEach((k, i) => {
        const x = X + (i - 1) * pitch
        plot(k, x, bottom - 15, 28, 28, true)
        target({ kind: k, key }, title(k), x, bottom, pitch - 5, 72, 32, true)
      })
    }
  }
  for (const el of elements) {
    el.height = el.el.offsetHeight
    el.width = el.el.offsetWidth
  }
  return {
    sheet,
    entry,
    plots,
    elements,
    targets,
    remove: () => elements.forEach((t) => t.el.remove()),
  }
}
function plan(s, series) {
  const marks = new Map()
  for (const g of s.plots) {
    const drawing = project(g.which, series, g)
    if (g.which === s.entry.kind) s.drawing = drawing
    for (const stroke of drawing) {
      const c = color(stroke.key)
      marks.set(stroke.id, { ...stroke, c: stroke.muted ? tint(base, c, .42) : c })
    }
  }
  for (const b of s.targets) {
    if (b.row) {
      const c = clip(b.to.key)
      b.el.lastChild.textContent = value(s.entry.kind, c)
      b.el.firstChild.style.color = css(color(c.key))
    }
  }
  // Each coloured rule belongs to one clip. It is the seam between
  // drawing and type. Even the shortest one keeps two distinct ends.
  for (const t of s.elements) {
    const key = t.id === 'panel'
      ? s.entry.key
      : s.targets.find((b) => b.el === t.el && b.row)?.to.key
    if (!key) continue
    const r = t.id === 'panel' ? Math.min(100, t.el.offsetWidth * .32) : 14
    const y = t.y - t.height / 2 - (t.id === 'panel' ? 5 : 0)
    const id = 'rule/' + key
    t.rule = id
    marks.set(id, {
      id,
      kind: 'rule',
      key,
      pts: [[t.x - r, y], [t.x + r, y]],
      width: 1.5,
      c: tint(base, color(key), .57),
    })
  }
  return marks
}
// Typing a second letter or changing the repeat count again starts on
// the actual moving ink, even when an earlier join is still unfinished.
function visibleInk() {
  if (!adjustment) return current?.ink
  const { paths, k } = adjustment
  const result = new Map()
  for (const { from, to } of paths) {
    const line = current.ink.has(from.id) ? to : from
    const pts = from.pts.map(([x, y], i) => [mix(x, to.pts[i][0], k), mix(y, to.pts[i][1], k)])
    result.set(line.id, {
      ...line,
      pts,
      width: mix(from.width, to.width, k),
      c: tint(from.c, to.c, k),
    })
  }
  return result
}
function adjustInk(initial, next) {
  cancelAnimationFrame(transition)
  adjustment = null
  if (quiet.matches || !initial) return
  const start = performance.now()
  adjustment = { paths: routes(initial, next, current.entry.kind, current.entry.kind), k: 0 }
  const tick = (now) => {
    if (!adjustment) return
    adjustment.k = quiet.matches ? 1 : ease((now - start) / 320)
    if (adjustment.k === 1) adjustment = null
    else transition = requestAnimationFrame(tick)
    draw()
  }
  transition = requestAnimationFrame(tick)
}
function repaint(animate = false) {
  const next = plan(current, rows())
  adjustInk(animate ? visibleInk() : null, next)
  current.ink = next
  $('#status').textContent = statusFor(locationNow())
  draw()
}
function statusFor(entry) {
  return entry.key
    ? value(entry.kind, clip(entry.key))
    : entry.kind
    ? 'Choose a sound'
    : 'Synthetic sounds · local edits'
}
function light(to) {
  if (travel || hover === to) return
  hover = to
  draw()
}
function position(t, dx = 0, dy = 0, top = 0, bottom = 0) {
  t.el.style.transform = 'translate(' + (t.x + dx) + 'px,' + (t.y + dy) + 'px) translate(-50%,-50%)'
  t.el.style.clipPath = top || bottom ? 'inset(' + top + '% 0 ' + bottom + '% 0)' : ''
}

// The other signs are outside the field of view at full magnification.
// Carry each complete sign and its name together, including on the way back.
function beyond(home, detail) {
  const offsets = new Map()
  // Move each flank as a unit. No names travel through the header or the footer.
  const focus = home.plots.find((p) => p.which === detail.entry.kind)
  const left = Math.max(W / 2, focus.x) + 130
  const right = Math.max(W / 2, W - focus.x) + 130
  for (const p of home.plots) {
    if (detail.plots.some((d) => d.which === p.which)) continue
    offsets.set(p.which, [p.x < focus.x || p.x === focus.x && p.x < W / 2 ? -left : right, 0])
  }
  return offsets
}
function offset(line, [dx, dy]) {
  return { ...line, pts: line.pts.map(([x, y]) => [x + dx, y + dy]) }
}
function journey(a, b, change) {
  const first = new Map(a.ink), last = new Map(b.ink)
  const out = change ? (a.sheet === 0 ? -W : W) : 0
  const exits = new Map(), arrivals = new Map()
  if (change) {
    for (const [id, m] of first) last.set(id, offset(m, [out, 0]))
    for (const [id, m] of b.ink) first.set(id, offset(m, [-out, 0]))
  } else if (!a.entry.kind || !b.entry.kind) {
    const home = a.entry.kind ? b : a, detail = home === a ? b : a
    const table = home === a ? exits : arrivals
    for (const [kind, d] of beyond(home, detail)) table.set(kind, d)
    for (const [id, m] of home.ink) {
      const d = table.get(m.kind)
      if (d) (home === a ? last : first).set(id, offset(m, d))
    }
  }
  // A small sign can have its label below it in the editor and beside
  // it at home. Carry the words themselves across that layout change.
  for (const s of [a, b]) {
    for (const item of s.elements) {
      if (!item.el.matches('.place')) continue
      const rect = item.el.getBoundingClientRect(),
        text = item.el.firstChild.getBoundingClientRect()
      item.label = {
        x: text.left + text.width / 2 - rect.left - rect.width / 2,
        y: text.top + text.height / 2 - rect.top - rect.height / 2,
        w: text.width,
      }
    }
  }
  const paths = routes(first, last, a.entry.kind, b.entry.kind)
  // When two instruments trade the large plot, let them pass alongside
  // one another. Use the same bend on the return journey.
  if (!change && a.entry.key && b.entry.key && a.entry.kind !== b.entry.kind) {
    const coming = a.plots.find((p) => p.which === b.entry.kind)
    const going = b.plots.find((p) => p.which === a.entry.kind)
    const direction = Math.sign((coming?.x ?? W / 2) - (going?.x ?? W / 2)) ||
      (a.entry.kind < b.entry.kind ? -1 : 1)
    for (const path of paths) {
      const up = path.to.kind === b.entry.kind && path.from.kind !== 'rule'
      const down = path.from.kind === a.entry.kind && path.to.kind !== 'rule'
      if (up !== down) path.lane = up ? direction : -direction
    }
  }
  function foldTime(s, line) {
    if (line.kind !== 'rule') return 0
    return s.elements.find((t) => t.rule === line.id)?.id === 'panel' ? .45 : .29
  }
  for (const path of paths) {
    path.delay = change ? 0 : foldTime(a, path.from)
    path.early = change ? 0 : foldTime(b, path.to)
    // Separate the three branches sideways first. They stay in legible
    // groups as they travel down, and open back out on the return.
    if (
      !change && a.entry.kind === b.entry.kind && !a.entry.key && b.entry.key &&
      path.to.kind !== 'rule' && path.to.kind !== a.entry.kind
    ) {
      const plot = b.plots.find((p) => p.which === path.to.kind)
      path.branch = { x: plot.x, y: plot.y, origin: a.plots[0].y }
    }
  }
  return { exits, arrivals, out, paths }
}

function unfold(s, other, offsets, k, leaving, slide) {
  const direction = leaving ? -1 : 1
  for (const t of s.elements) {
    if (slide) {
      position(t, slide * (1 - k))
      continue
    }
    const shift = offsets.get(t.id)
    if (shift) {
      position(t, shift[0] * (1 - k), shift[1] * (1 - k))
      continue
    }
    const same = other.elements.find((n) => n.id === t.id)
    if (same && same.el.textContent === t.el.textContent && t.id !== 'panel' && t.id !== 'query') {
      // A shared name needs only one copy in flight.
      const scale = t.label ? mix(1, same.label.w / t.label.w, 1 - k) : 1
      const dx = t.label ? same.label.x - t.label.x * scale : 0
      const dy = t.label ? same.label.y - t.label.y * scale : 0
      position(t, (same.x - t.x + dx) * (1 - k), (same.y - t.y + dy) * (1 - k), leaving ? 0 : 100)
      if (scale !== 1) t.el.style.transform += ' scale(' + scale + ')'
    } else if (t.id === 'heading' || t.id === 'about' || t.id === 'query') {
      // Roll the next line up through the same slit.
      const phase = leaving ? 1 - k : k
      const roll = t.id === 'heading' ? ease(phase / .46) : ease((phase - .20) / .48)
      const distance = leaving ? roll : 1 - roll
      position(
        t,
        0,
        direction * t.height * distance,
        leaving ? distance * 100 : 0,
        leaving ? 0 : distance * 100,
      )
    } else if (t.id.startsWith('rail')) {
      position(t, (t.x < W / 2 ? -1 : 1) * (W / 2 + 80) * (1 - k), 0)
    } else if (t.id === 'panel' && same && s.entry.key !== other.entry.key) {
      const distance = 100 * (1 - k)
      position(t, direction * t.width * (1 - k), 0, 0, 0)
      t.el.style.clipPath = 'inset(0 ' + (leaving ? 0 : distance) + '% 0 ' +
        (leaving ? distance : 0) + '%)'
    } else if (t.id === 'panel') {
      // Open the actual controls down from their travelling baseline.
      const open = ease((k - .55) / .45)
      position(t, 0, 0, 0, 100 * (1 - open))
    } else {
      const plot = s.plots.find((p) => p.which === t.id)
      if (plot) {
        const otherPlot = other.plots.find((p) => p.which === t.id) ?? other.plots[0]
        const open = ease((k - .64) / .36)
        position(
          t,
          (otherPlot.x - plot.x) * (1 - k),
          (otherPlot.y - plot.y) * (1 - k),
          0,
          100 * (1 - open),
        )
      } else {
        const open = ease((k - .71) / .29)
        position(t, 0, -12 * (1 - open), 0, 100 * (1 - open))
      }
    }
  }
}
function styleOf(m, entry, over) {
  const focus = over?.key ?? entry.key
  const lit = (focus === m.key && m.kind === entry.kind) || over?.kind === m.kind && !over?.key
  const dim = focus && focus !== m.key && m.kind === entry.kind
  return [m.width * (lit ? 1.15 : 1), dim ? tint(base, m.c, .40) : m.c]
}
function renderPaths(paths, k, a, b, over) {
  const bend = 4 * k * (1 - k)
  for (const { from, to, lane, delay = 0, early = 0, branch } of paths) {
    // The rule arrives before the type opens from it, and waits for
    // the last line of type to fold back before rejoining the drawing.
    const t = delay || early ? ease((k - delay) / (1 - delay - early)) : k
    const across = branch ? 1 - (1 - t) ** 4 : t
    const [w, c] = styleOf(from, a, over)
    const [v, d] = styleOf(to, b, null)
    const width = mix(w, v, t), col = tint(c, d, t)
    let x, y
    for (let i = 0; i < from.pts.length; i++) {
      let u = mix(from.pts[i][0], to.pts[i][0], across)
      if (lane) u = mix(u, W / 2 + lane * Math.min(168, W * .245) + (u - W / 2) * .46, bend)
      let z = mix(from.pts[i][1], to.pts[i][1], across)
      if (branch) {
        // Let each branch take its own shape before it reaches the
        // smaller resting size. The whole branch follows one centre.
        const spread = across * bend
        u += spread * (to.pts[i][0] - branch.x)
        z += spread * (to.pts[i][1] - branch.y) + (across - t) * (branch.origin - branch.y)
      }
      if (i) stroke(x, y, u, z, width, col)
      x = u
      y = z
    }
  }
}
function draw() {
  used = 0
  if (travel) {
    const { start: a, finish: b, t, exits, arrivals, out, paths, over, reverse } = travel,
      k = ease(reverse ? 1 - t : t)
    travel.chrome.roll(ease(t))
    unfold(a, b, exits, 1 - k, true, out)
    unfold(b, a, arrivals, k, false, -out)
    renderPaths(paths, k, a.entry, b.entry, over)
  } else {
    for (const el of current.elements) position(el)
    if (adjustment) renderPaths(adjustment.paths, adjustment.k, current.entry, current.entry, hover)
    else {for (const m of current.ink.values()) {
        const [w, c] = styleOf(m, current.entry, hover)
        for (let i = 1; i < m.pts.length; i++) stroke(...m.pts[i - 1], ...m.pts[i], w, c)
      }}
  }
  paint()
}
function aim(e) {
  const rect = main.getBoundingClientRect(), x = e.clientX - rect.left, y = e.clientY - rect.top
  const target = current.targets.find((n) => n.el.contains(e.target))
  if (target) return target.to
  if (e.target.closest('input,textarea,section')) return
  const chart = current.plots.find((p) =>
    p.compact && Math.abs(x - p.x) < p.width * .65 && Math.abs(y - p.y) < p.height * .7
  )
  if (chart) return current.targets.find((q) => q.to.kind === chart.which)?.to
  const key = pick(current.drawing ?? [], x, y, 16)
  if (key) return { kind: current.entry.kind, key }
}
main.onpointermove = (e) => {
  if (travel || e.pointerType !== 'mouse') return
  const to = aim(e)
  main.style.cursor = to ? 'pointer' : ''
  if (hover?.kind !== to?.kind || hover?.key !== to?.key) light(to)
}
main.onpointerleave = () => light(null)
main.onclick = (e) => {
  if (travel || e.target.closest('button,input,textarea,section')) return
  const to = aim(e)
  if (to) visit(to)
}

main.addEventListener('focusout', (e) => {
  const a = e.target
  if (a.matches('input[type=text],textarea') && a.isConnected && !travel) {
    locationNow().selection = [a.selectionStart, a.selectionEnd, a.selectionDirection, a.scrollTop]
  }
})
function remember() {
  const el = document.activeElement
  if (el?.matches('input[type=text],textarea')) {
    locationNow().selection = [
      el.selectionStart,
      el.selectionEnd,
      el.selectionDirection,
      el.scrollTop,
    ]
  }
  if (current) locationNow().scroll = current.elements.find((t) => t.id === 'panel')?.el.scrollTop
}
function trail(nav, entries) {
  nav.replaceChildren()
  entries.forEach(({ kind, key }, i) => {
    const text = kind ? title(kind) : sets[sheet]
    if (i !== entries.length - 1 && kind === entries[i + 1]?.kind) return
    if (entries.length > 3 && i > 0 && i < entries.length - 2) return
    const b = button(text, () => back(i))
    b.style.setProperty('--tint', key ? css(color(key)) : css(ice))
    nav.append(b)
  })
  nav.scrollLeft = nav.scrollWidth
}
// Roll changed text through the existing margins on the same clock as
// the score. The real path and its actions only change at settlement.
function margins(entries, entry) {
  const layers = []
  const pair = (old, preview) => {
    preview.inert = true
    preview.setAttribute('aria-hidden', 'true')
    preview.style.position = 'absolute'
    old.after(preview)
    layers.push([old, preview])
  }
  const nav = $('nav')
  const preview = element('nav')
  pair(nav, preview)
  const back = $('#back'), opening = entries.length > 1
  const backWidth = back.hidden ? 0 : back.offsetWidth
  const gap = parseFloat(getComputedStyle(nav.parentElement).columnGap) - 10
  const shift = opening ? 44 + gap : 0
  preview.style.left = shift + 'px'
  preview.style.maxWidth = ($('#play').offsetLeft - gap - 10 - shift) + 'px'
  trail(preview, entries)
  // A breadcrumb extends the line already there. Keep the shared prefix
  // anchored, including when a narrow trail has scrolled horizontally.
  const longer = preview.children.length >= nav.children.length ? preview : nav
  const shorter = longer === preview ? nav : preview
  const extension = longer.scrollLeft === shorter.scrollLeft &&
    [...shorter.children].every((button, i) =>
      button.textContent === longer.children[i].textContent
    )
  const left = shorter.getBoundingClientRect().left - longer.getBoundingClientRect().left
  const span = shorter.clientWidth - longer.clientWidth
  const status = $('#status')
  const line = statusFor(entry)
  if (status.textContent !== line) {
    const hint = element('span', '', line)
    hint.style.right = '0'
    hint.style.maxWidth = '55vw'
    hint.style.textAlign = 'right'
    pair(status, hint)
  }
  const toggle = $('#switch')
  const next = '↔  ' + sets[1 - sheet]
  if (toggle.textContent !== next) pair(toggle, button(next, null))
  if (!backWidth && opening) {
    back.hidden = false
    back.style.position = 'absolute'
    back.inert = true
  }
  return {
    roll(phase) {
      const t = ease(phase / .82)
      if (Boolean(backWidth) !== opening) {
        const n = opening ? 1 - t : t
        back.style.transform = 'translateX(' + (-n * 44) + 'px)'
        back.style.clipPath = 'inset(0 0 0 ' + n * 100 + '%)'
      }
      for (const [old, next] of layers) {
        if (old === nav && extension) {
          const u = longer === preview ? 1 - t : t
          shorter.style.clipPath = 'inset(0 0 100%)'
          longer.style.transform = 'translateX(' + (left * u) + 'px)'
          longer.style.clipPath = 'inset(0 ' + Math.max(0, -span * u) + 'px 0 0)'
          continue
        }
        const p = old === nav ? t : ease((phase - .52) / .48)
        old.style.transform = 'translateY(' + (-p * 100) + '%)'
        old.style.clipPath = 'inset(' + p * 100 + '% 0 0)'
        next.style.transform = 'translateY(' + ((1 - p) * 100) + '%)'
        next.style.clipPath = 'inset(0 0 ' + (1 - p) * 100 + '%)'
      }
    },
    clear() {
      back.inert = false
      back.hidden = !backWidth
      back.style.position = back.style.transform = back.style.clipPath = ''
      for (const [old, next] of layers) {
        old.style.transform = old.style.clipPath = ''
        next.remove()
      }
    },
  }
}
function settled(restore) {
  const entry = locationNow()
  main.inert = false
  main.dataset.view = [entry.kind ?? 'home', entry.key].filter(Boolean).join('/')
  main.dataset.settled = 'true'
  const nav = $('nav')
  $('#back').hidden = path().length === 1
  trail(nav, path())
  $('#switch').textContent = '↔  ' + sets[1 - sheet]
  $('#switch').ariaLabel = 'Switch to ' + sets[1 - sheet]
  repaint()
  main.focus({ preventScroll: true })
  const panel = main.querySelector('section')
  if (panel) panel.scrollTop = entry.scroll ?? 0
  const editor = main.querySelector('textarea,input[type=text]')
  if (entry.selection && editor) {
    editor.focus({ preventScroll: true })
    editor.setSelectionRange(...entry.selection.slice(0, 3))
    editor.scrollTop = entry.selection[3] ?? 0
  } else if (restore && entry.last) {
    current.targets.find((t) => t.el.dataset.target === entry.last)?.el.focus({
      preventScroll: true,
    })
  }
}
function rebuild(action = false) {
  if (travel) return
  remember()
  const before = current
  const control = action
    ? [...main.querySelectorAll('section button')].indexOf(document.activeElement)
    : -1
  const initial = visibleInk()
  before?.remove()
  current = scene(locationNow())
  hover = null
  settled(!action)
  if (control >= 0) {
    const buttons = main.querySelectorAll('section button')
    const b = buttons[control]
    if (b && !b.disabled) b.focus({ preventScroll: true })
    else {
      ;(main.querySelector('textarea') ?? [...buttons].find((el) => !el.disabled))?.focus({
        preventScroll: true,
      })
    }
  }
  if (action) {
    adjustInk(initial, current.ink)
    draw()
  }
}
function run(now) {
  frame = 0
  const f = travel
  const elapsed = Math.max(0, Math.min(60, now - f.last))
  f.last = now
  f.t = quiet.matches ? f.goal : clamp(f.t + elapsed * (f.goal ? 1 : -1) / 520)
  draw()
  if (f.t !== f.goal) {
    frame = requestAnimationFrame(run)
    return
  }
  f.chrome.clear()
  travel = null
  current = f.goal ? f.b : f.a
  ;(f.goal ? f.a : f.b).remove()
  if (f.goal) {
    if (f.replace) path()[f.back] = f.b.entry
    else if (f.back != null) path().splice(f.back + 1)
    else if (f.sheet != null) sheet = f.sheet
    else path().push(f.b.entry)
  }
  settled(!f.goal || f.back != null)
}
function move(entry, backTo, nextSheet) {
  if (travel) return
  remember()
  stop()
  const over = hover
  hover = null
  const a = current
  a.ink = visibleInk()
  adjustInk(null)
  const change = nextSheet != null
  if (change) sheet = nextSheet
  const b = scene(entry)
  b.ink = plan(b, rows())
  const entries = change ? path() : [...path().slice(0, backTo ?? path().length), entry]
  const chrome = margins(entries, entry)
  if (change) sheet = 1 - nextSheet
  const reverse = backTo != null && backTo < path().length - 1
  const start = reverse ? b : a, finish = reverse ? a : b
  travel = {
    a,
    b,
    start,
    finish,
    reverse,
    chrome,
    over: reverse ? null : over,
    t: 0,
    goal: 1,
    last: performance.now(),
    back: backTo,
    sheet: nextSheet,
    ...journey(start, finish, change),
  }
  main.dataset.settled = 'false'
  main.inert = true
  draw()
  frame = requestAnimationFrame(run)
}
function visit(to) {
  if (travel || !to) return
  const entry = locationNow()
  if (entry.kind === to.kind && entry.key === to.key) return
  entry.last = entry.kind === to.kind ? to.key : to.kind
  if (to.key && to.kind === entry.kind && entry.key) {
    const idx = path().length - 1
    move(to, idx)
    travel.replace = true
  } else move(to)
}
function back(dest = path().length - 2) {
  if (travel) {
    travel.goal = 0
    return
  }
  if (dest >= 0 && dest < path().length - 1) move(path()[dest], dest)
}
$('#back').onclick = () => back()
$('#switch').onclick = () => move(sheets[1 - sheet].path.at(-1), null, 1 - sheet)
let wheelEnd = -Infinity
main.addEventListener('wheel', (e) => {
  if (e.target.closest('textarea,section,input')) return
  e.preventDefault()
  const now = performance.now()
  const again = now - wheelEnd < 150
  wheelEnd = now
  if (travel) {
    if (Math.abs(e.deltaY) > 2 && travel.sheet == null) {
      travel.goal = Number((e.deltaY < 0) === (travel.back == null))
    }
    return
  }
  if (again) return
  if (e.deltaY > 0) back()
  else if (e.deltaY < 0) visit(aim(e) ?? hover)
}, { passive: false })
addEventListener('keydown', (e) => {
  if (e.ctrlKey || e.altKey || e.metaKey || e.isComposing) return
  if (e.key === 'Escape') {
    back()
    return
  }
  if (e.target.closest('input,textarea,section') || travel) return
  if (locationNow().key && ['ArrowRight', 'ArrowLeft'].includes(e.key)) {
    const i = clips().indexOf(clip(locationNow().key))
    visit({
      kind: locationNow().kind,
      key: clips()[(i + (e.key === 'ArrowLeft' ? -1 : 1) + clips().length) % clips().length].key,
    })
    e.preventDefault()
    return
  }
  if (e.key === 'Home') back(0)
  else if (e.key === '-') back()
  else if (e.key === '+' || e.key === '=' || e.key === 'Enter' && !e.target.closest('button')) {
    visit(hover ?? current.targets[0]?.to)
  } else if (e.key.startsWith('Arrow')) {
    const n = current.targets.length
    const idx = current.targets.findIndex((t) => t.el === document.activeElement)
    const dir = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : -1
    current.targets[idx < 0 ? 0 : (idx + dir + n) % n].el.focus({ preventScroll: true })
  } else return
  e.preventDefault()
})
function resize() {
  if (travel) {
    cancelAnimationFrame(frame)
    travel.chrome.clear()
    travel.b.remove()
    travel = null
  }
  W = $('#field').clientWidth
  H = $('#field').clientHeight
  dpr = Math.min(devicePixelRatio, 2)
  surface.width = Math.round(W * dpr)
  surface.height = Math.round(H * dpr)
  rebuild()
  if (playing) playState()
}
function install(canvas, painter, renderer) {
  surface.replaceWith(canvas)
  surface = canvas
  paint = painter
  document.body.dataset.renderer = renderer
  resize()
}
install(surface, paint, 'canvas')
addEventListener('resize', resize)
if (!location.search.includes('canvas')) accelerate(install).catch((error) => console.warn(error))
