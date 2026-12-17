// This particular reading fits nine marks in a circle. All drawing,
// typography, key choices and the meaning of distance stay here.
'use strict'
const el = id => document.getElementById(id)
const field = el('field'), words = el('words'), ink = el('ink')
const near = el('near'), slider = el('distance')
const reduced = matchMedia('(prefers-reduced-motion: reduce)')
let piece = tide(), example = true, edited = false
let held = 2, transposed = false, zoom = 0, target = 0
let width = field.clientWidth, height = field.clientHeight, pending, tween, turning, order = 0, caret
const budget = 9
const clamp = n => Math.max(0, Math.min(1, n))
const mix = (a, b, t) => a + (b - a) * t
const place = i => transposed ? across(i) : i

let pin = null, resume = false
let path = route(piece.count, held, budget)
const depth = () => path.length + 1
const atWords = () => zoom === depth()
const level = () => Math.min(path.length, Math.max(1, Math.round(zoom)))
const spans = () => path[level() - 1]

function select(i) {
  if (held === i) return
  if (!example) path = route(piece.count, i, budget)
  caret = null
  held = i
  invalidate()
}

function choose(i) {
  if (!spans()[i]) return
  const {first, end} = spans()[i]
  if (example || held < first || held >= end) select(place(first))
}

function advance() { go(Math.floor(target) + 1) }
function retreat() { go(Math.ceil(target) - 1) }
function go(value, immediate = false) {
  resume = value >= depth() && value !== zoom && !immediate
  target = Math.max(0, Math.min(depth(), value))
  if (target !== depth() && words.contains(document.activeElement)) document.activeElement.blur()
  tween = immediate || reduced.matches ? null : { from: zoom, start: performance.now() }
  if (!tween) zoom = target
  invalidate()
}

function invalidate() { pending ??= requestAnimationFrame(draw) }
function progress(now, t) {
  const x = clamp((now - t.start) / 390)
  if (x < 1) invalidate()
  return x * x * (3 - 2 * x)
}

const marks = Array.from({length: budget}, (_, i) => {
  const curve = document.createElementNS(ink.namespaceURI, 'path')
  curve.setAttribute('fill', 'none')
  curve.setAttribute('stroke-linecap', 'round')
  const touch = curve.cloneNode()
  touch.setAttribute('stroke','transparent')
  touch.setAttribute('stroke-width','28')
  ink.append(curve, touch)
  const hit = document.createElement('button')
  touch.onclick = () => hit.click()
  for (const node of [hit, touch]) {
    node.onpointermove = e => {
      if (!turning && !tween && e.pointerType === 'mouse') choose(i)
    }
  }
  hit.addEventListener('click', () => { choose(i); advance() })
  el('marks').append(hit)
  return {curve, hit, touch}
})

// At reading distance use the platform's own caret, selection and IME.
// An input belongs to a place. Two inputs can write the same value.
const inputs = new Map()
function inputFor(i) {
  if (inputs.has(i)) return inputs.get(i)
  const input = document.createElement('input')
  input.setAttribute('aria-label', 'Line ' + (i + 1))
  input.autocomplete = 'off'
  input.spellcheck = false
  input.maxLength = 8192
  input.addEventListener('focus', () => select(i))
  input.addEventListener('blur', () => {
    if (i === held) caret = [input.selectionStart, input.selectionEnd, input.selectionDirection]
  })
  input.addEventListener('input', () => {
    piece.write(i, input.value)
    edited = true
    invalidate()
  })
  input.addEventListener('keydown', event => {
    if (event.isComposing) return
    const step = {ArrowUp:-1, ArrowDown:1, Enter:1}[event.key]
    if (step) {
      event.preventDefault()
      move(step)
      inputs.get(held).focus({preventScroll:true})
    }
  })
  words.append(input)
  inputs.set(i, input)
  return input
}

function move(step) {
  const list = spans()
  const index = list.findIndex(s => s.first <= place(held) && place(held) < s.end)
  choose((index + step + list.length) % list.length)
}

function text(node, value) { if (node.textContent !== value) node.textContent = value }
function draw(now) {
  pending = null
  if (tween) {
    const t = progress(now, tween)
    zoom = t === 1 ? target : mix(tween.from, target, t)
    if (t === 1) tween = null
  }
  if (turning) {
    const t = progress(now, turning)
    order = mix(turning.from, Number(transposed), t)
    if (t === 1) turning = null
  }
  const open = clamp(zoom), read = clamp(zoom - path.length)
  const list = spans(), n = list.length, individual = level() === path.length
  const cx = width/2, cy = height/2, radius = Math.min(width, height, 620) * .369
  const pitch = Math.min(48, height / (n + 1))
  const size = Math.min(26, pitch * .65, width / 18)
  const lineWidth = Math.min(width - 50, size * 19)
  const left = cx - lineWidth/2
  slider.max = depth()
  slider.value = zoom
  slider.setAttribute('aria-valuetext', zoom === 0 ? 'One point' : atWords() ? 'Words' : 'Marks')
  el('in').disabled = zoom === depth()
  el('out').disabled = zoom === 0
  el('order').hidden = !example || zoom < .95
  el('save').hidden = !edited
  el('links').hidden = !atWords()
  near.hidden = read > .1
  el('dot').style.opacity = clamp(1 - open * 3)
  const glimpse = el('glimpse')
  glimpse.style.opacity = clamp(open * 3 - 2) * (1 - read)
  glimpse.style.width = radius * 1.42 + 'px'
  words.hidden = read === 0
  words.style.opacity = clamp((read - .61) / .39)
  words.style.setProperty('--size', size + 'px')
  words.inert = !atWords()
  if (!read && inputs.size) {
    inputs.clear()
    words.replaceChildren()
  }
  if (!zoom) {
    ink.style.visibility = 'hidden'
    el('marks').hidden = true
    text(glimpse, '')
    text(el('hint'), edited ? 'Come closer again' : 'Open the point · or paste your own lines')
    return
  }
  ink.style.visibility = ''
  el('marks').hidden = open < .9 || read > .1
  const resolved = individual ? frame(piece.at, list.map(s => s.first), held) : null
  let caption
  for (let i = 0; i < marks.length; i++) {
    const {curve, hit, touch} = marks[i]
    hit.hidden = i >= n
    touch.style.pointerEvents = i < n && !el('marks').hidden ? 'stroke' : 'none'
    curve.style.display = i < n ? '' : 'none'
    if (i >= n) continue
    const {first,end} = list[i]
    const row = resolved?.[i]
    const chosen = row ? row.held : held >= first && held < end
    const content = row ? piece.read(first) : 'Lines ' + (first + 1) + '–' + end
    const preview = content.length > 44 ? content.slice(0,43) + '…' : content || 'Empty line'
    if (chosen) caption = preview
    const rank = example ? mix(i, across(i), order) : i
    const gap = example ? mix(Math.floor(i/3), i%3, order) - 1 : 0
    const y = cy + (rank - (n-1)/2 + gap*.22) * pitch
    if (read) {
      const input = inputFor(first)
      if (input.value !== content) input.value = content
      input.classList.toggle('linked', row.linked)
      input.classList.toggle('current', row.held)
      input.style.cssText = 'left:50%;top:' + y + 'px;width:' + lineWidth + 'px;height:' + pitch + 'px'
      input.tabIndex = row.held ? 0 : -1
    }
    // One stroke travels from the point via an arc to a line under the words.
    const angle = rank * 2 * Math.PI/n - Math.PI/2
    const half = Math.min(1.3, Math.PI / n * (example && i%3 === 2 ? .70 : .82))
    const r = radius * open
    const arc = (a, d) => [cx + r*(Math.cos(a)-d*Math.sin(a)),cy + r*(Math.sin(a)+d*Math.cos(a))]
    const k = 4/3 * Math.tan(half/2)
    const points = [arc(angle-half,0),arc(angle-half,k),arc(angle+half,-k),arc(angle+half,0)]
    const line = Math.min(lineWidth, Math.max(12, content.length * size * .46))
    const [a,b,c,d] = points.map(([x,v],j) =>
      [mix(x, left+line*j/3,read),mix(v, y+pitch*.42, read)].join(','))
    const shape = 'M'+a+' C'+b+' '+c+' '+d
    curve.setAttribute('d', shape)
    touch.setAttribute('d', shape)
    curve.setAttribute('stroke', chosen ? '#cceaff' : row?.linked ? '#72bff4' : '#668092')
    curve.setAttribute('stroke-width', mix(chosen ? 5 : 2.5,chosen ? 1.5 : 1,read))
    curve.style.opacity = open * (row?.linked || chosen ? 1 : mix(.8,.23,read))
    hit.style.left = cx + radius*Math.cos(angle) + 'px'
    hit.style.top = cy + radius*Math.sin(angle) + 'px'
    hit.setAttribute('aria-label','Open ' + (first+1) + ' · ' + preview)
    hit.setAttribute('aria-pressed',chosen)
  }
  text(glimpse,caption)
  if (!atWords()) {
    text(el('hint'), individual ? 'Choose a mark · open the words' : 'Choose a span · come closer')
    return
  }
  if (resume) {
    resume = false
    focusHeld()
  }
  const shared = piece.uses(held)
  const matching = pin !== null && piece.canLink(pin, held)
  el('cancel').hidden = pin === null
  el('separate').hidden = pin !== null || shared === 1
  el('link').disabled = pin !== null && !matching
  text(el('link'), pin === null ? 'Link…' : 'Link here')
  text(el('hint'), pin !== null
    ? matching ? 'Share future edits with line ' + (pin + 1) + '?' : 'Choose another line with the same words'
    : shared > 1 ? 'One source in ' + shared + ' places · edits reach them all' : 'Edit a line · Esc to move out')
}

function focusHeld() {
  const input = inputs.get(held)
  input.focus({preventScroll:true})
  if (caret) input.setSelectionRange(...caret)
}
el('link').onclick = () => {
  if (pin === null) pin = held
  else if (piece.link(pin, held)) pin = null
  invalidate()
}
el('cancel').onclick = () => { pin = null; invalidate() }
el('separate').onclick = () => { piece.separate(held); invalidate() }

near.onclick = el('in').onclick = advance
el('out').onclick = retreat
slider.oninput = () => go(Number(slider.value), true)
slider.onchange = () => go(Math.round(Number(slider.value)))
el('order').onclick = () => {
  transposed = !transposed
  el('order').setAttribute('aria-pressed',transposed)
  text(el('order').querySelector('span'), transposed ? 'By line' : 'By verse')
  turning = reduced.matches ? null : {from:order,start:performance.now()}
  if (!turning) order = Number(transposed)
  invalidate()
}
document.addEventListener('keydown', e => {
  if (e.isComposing || e.metaKey || e.altKey || e.ctrlKey) return
  if (e.key === 'Escape') { e.preventDefault(); retreat(); return }
  if (e.target.tagName === 'INPUT') return
  if (e.key === 'Enter' && e.target.tagName === 'BUTTON') return
  if (e.key === 'Enter' && atWords()) {
    focusHeld()
  } else if (['Enter','+','='].includes(e.key)) advance()
  else if (e.key === '-') retreat()
  else if (zoom && ['ArrowDown','ArrowUp'].includes(e.key)) move(e.key === 'ArrowDown' ? 1 : -1)
  else return
  e.preventDefault()
})
let wheel = 0, lastWheel = -Infinity
field.addEventListener('wheel', e => {
  if (e.ctrlKey || Math.abs(e.deltaY) < 1) return
  e.preventDefault()
  if (e.timeStamp - lastWheel > 160 || wheel * e.deltaY < 0) wheel = 0
  lastWheel = e.timeStamp
  if (tween) return
  wheel += e.deltaY * (e.deltaMode ? 32 : 1)
  if (Math.abs(wheel) >= 75) {
    if (wheel < 0) advance()
    else retreat()
    wheel = 0
  }
},{passive:false})
new ResizeObserver(() => {
  width = field.clientWidth
  height = field.clientHeight
  invalidate()
}).observe(field)

// Paste at the point to bring another piece. Retain drafts in this tab
// until explicitly downloaded. No storage, analytics or network.
document.addEventListener('paste', e => {
  if (zoom !== 0 || words.contains(e.target)) return
  e.preventDefault()
  const raw = e.clipboardData.getData('text/plain')
  if (!raw || raw.length > 1_048_576) return text(el('hint'), 'Paste 1 to 1,048,576 characters')
  const lines = raw.split(/\r\n?|\n/)
  if (lines.length > 100_000 || lines.some(s => s.length > 8192))
    return text(el('hint'), 'Up to 100,000 lines · 8,192 characters each')
  if (edited && !confirm('Replace the current lines? Unsaved changes will be lost.')) return
  // The caller supplies independent sources, including for identical lines.
  piece = linesOf(lines)
  held = 0
  example = edited = transposed = false
  pin = caret = turning = null
  order = 0
  path = route(piece.count, held, budget)
  advance()
})
el('save').onclick = () => {
  const output = Array.from({length:piece.count}, (_,i) => piece.read(i)).join('\n')
  const link = document.createElement('a')
  link.href = URL.createObjectURL(new Blob([output],{type:'text/plain'}))
  link.download = 'within.txt'
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 5000)
}
