// This particular reading fits nine marks in a circle. All drawing,
// typography, key choices and the meaning of distance stay here.
'use strict'
const el = id => document.getElementById(id)
const field = el('field'), words = el('words'), ink = el('ink')
const versions = ['IV','III','II']
const names = ['Still','Thread','Ink']
let version = 0, still = true, thread = true
el('title').onclick = () => {
  version = (version+1)%versions.length
  still = version === 0
  thread = version !== 2
  document.title = 'Within · ' + names[version]
  el('title').textContent = 'Within · ' + versions[version]
  const next = (version+1)%versions.length
  el('title').title = 'Compare with ' + names[next] + ' (' + versions[next] + ')'
  clearPrints()
  invalidate()
}
const near = el('near'), slider = el('distance')
const reduced = matchMedia('(prefers-reduced-motion: reduce)')
let piece = tide(), example = true, edited = false
let held = 2, transposed = false, zoom = 0, target = 0
let width = field.clientWidth, height = field.clientHeight, pending, tween, turning, order = 0, caret
const budget = 9
const place = i => transposed ? across(i) : i

let pin = null, resume = false, scrollOffset = 0
let path = route(piece.count, held, budget)
const depth = () => path.length + 1
const atWords = () => zoom === depth()
const level = () => Math.min(path.length, Math.max(1, Math.round(zoom)))
const spans = () => path[level() - 1]

function select(i) {
  if (held === i) return
  if (!example) path = route(piece.count, i, budget)
  caret = null
  scrollOffset = 0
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
  const reading = Math.max(zoom,target) > path.length
  const distance = Math.abs(target-zoom)
  const duration = still ? Math.min(1,distance)*360
    : distance * (thread ? (reading ? 2950 : 3250) : (reading ? 1320 : 880))
  tween = immediate || reduced.matches || !duration ? null : {from:zoom,start:performance.now(),duration}
  if (!tween) zoom = target
  invalidate()
}

function invalidate() { pending ??= requestAnimationFrame(draw) }
function progress(now, t) {
  const x = clamp((now - t.start) / (t.duration || 480))
  if (x < 1) invalidate()
  return ease(x)
}

const ctx = ink.getContext('2d')
const marks = Array.from({length:budget}, (_,i) => {
  const hit = document.createElement('button')
  hit.onpointermove = e => {
    if (!still && !turning && !tween && e.pointerType === 'mouse') choose(i)
  }
  hit.onclick = () => { choose(i); advance() }
  el('marks').append(hit)
  return {hit}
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
    if (i === held) {
      caret = [input.selectionStart, input.selectionEnd, input.selectionDirection]
      scrollOffset = input.scrollLeft
    }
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
const bright = '#ceecff', normal = '#7495aa', blue = '#a7dcff'
function colour(a,b,t) {
  const channels = [1,3,5].map(i => mix(parseInt(a.slice(i,i+2),16),parseInt(b.slice(i,i+2),16),t))
  return 'rgb(' + channels.join(',') + ')'
}
const empty = {left:0, length:0, y:0}
const slot = i => i%2 ? -(i+1)/2 : i/2
function cached(print,value,size,width,scale,offset=0) {
  if (print?.value === value && print.size === size && print.width === width && print.scale === scale && print.offset === offset)
    return print
  return imprint(value,size,width,scale,offset,still ? fold : thread ? trace : null)
}
function bead(x,y,r) {
  ctx.beginPath()
  ctx.arc(x,y,r,0,2*Math.PI)
  ctx.fill()
}

let sample, swap
function clearPrints() {
  sample = swap = null
  for (const mark of marks) mark.print = null
}
function showPreview(value,cx,cy,radius,scale,anchor,now) {
  const read = zoom - path.length
  // A resolved sentence can change position and scale without being read twice.
  if (anchor?.carry) {
    if (atWords()) return
    const {print,x,y,ratio,u} = anchor.carry
    ctx.save()
    ctx.translate(x,y)
    ctx.scale(ratio,ratio)
    ctx.fillStyle = colour(blue,'#f2fbff',u)
    spread(ctx,print,-print.length/2,0,1,1)
    ctx.restore()
    sample = print
    return
  }
  const join = thread ? .32 : .46
  if (read >= join) return
  const retreat = join-.12
  const begin = thread ? .24 : .29
  let t = zoom < 1 ? clamp((zoom-begin)/(1-begin)) : read >= 0
    ? 1-clamp(read/retreat) : 1 - Math.abs(Math.round(zoom)-zoom)*2
  // Repack the last preview before opening the next on the same strand.
  if (!still && zoom === Math.round(zoom) && t && !reduced.matches && !tween) {
    if (sample && sample.value !== value && !swap) swap = {start:now, duration:420}
    if (swap) {
      const part = progress(now,swap)
      if (part < .5) value = sample.value
      t = Math.abs(2*part-1)
      if (part === 1) swap = null
    }
  } else swap = null
  const merge = ease((read-retreat)/.12)
  const x = merge ? mix(cx,anchor.x,merge) : cx
  const y = merge ? mix(cy,anchor.y,merge) : cy
  const size = thread ? Math.min(56,radius*.235) : Math.min(24, radius*.124)
  ctx.fillStyle = blue
  const splitAt = thread ? .27 : .44
  const stretch = ease(t/splitAt)
  ctx.shadowColor = '#75c3ff'
  ctx.shadowBlur = 10*scale*(1-stretch)*(1-merge)
  if (!t) {
    bead(x,y,mix(6.5,2,merge))
    ctx.shadowBlur = 0
    return
  }
  ctx.font = size + 'px Georgia,serif'
  const span = radius*(thread ? 1.62 : 1.52)
  const fit = Math.min(1,span / ctx.measureText(value).width)
  const source = anchor?.focus
  sample = source?.print.value === value ? source.print : cached(sample,value,size*fit,span,scale)
  const ratio = source?.print === sample ? source.ratio : 1
  const cut = thread ? .34 : splitAt
  const lift = clamp((t-cut)/(1-cut))
  const w = mix(6.5,thread ? Math.max(1.1,sample.size*ratio*.047) : .67,stretch)
  const length = sample.length*stretch*ratio
  if (thread && stretch === 1) {
    const paint = still ? spread : writeThread
    ctx.save()
    ctx.translate(cx,cy)
    ctx.scale(ratio,ratio)
    paint(ctx,sample,-sample.length/2,0,lift,w/ratio)
    ctx.restore()
    return
  }
  const base = cy + (thread ? 0 : stretch*sample.size*.78)
  ctx.beginPath()
  const tip = thread ? w*(1-stretch) : w
  ctx.roundRect(cx-length/2-tip,base-w,length+2*tip,w*2,w)
  ctx.fill()
  ctx.shadowBlur = 0
  if (!thread) unfold(ctx,sample,cx-sample.length/2,cy,lift)
}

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
  const cx = width/2, cy = height/2, radius = Math.min(width, height, 620) * (thread ? .43 : .369)
  const pitch = Math.min(48, height / (n + 1))
  const size = Math.min(26, pitch * .65, width / 18)
  const lineWidth = Math.max(12,Math.min(width - 50, size * 19))
  const left = cx - lineWidth/2 + 4
  const scale = Math.min(3, Math.max(2, Math.ceil(devicePixelRatio)))
  // A large desktop need not allocate a full-screen retina buffer for a dot.
  const w = Math.min(width,720), h = Math.min(height,680)
  if (ink.width !== w*scale || ink.height !== h*scale) {
    ink.width = w*scale
    ink.height = h*scale
  }
  ctx.setTransform(scale,0,0,scale,(w-width)*scale/2,(h-height)*scale/2)
  ctx.clearRect(0,0,width,height)
  slider.max = depth()
  slider.value = zoom
  slider.setAttribute('aria-valuetext', !zoom ? 'One point' : atWords() ? 'Words' : 'Marks')
  el('in').disabled = zoom === depth()
  el('out').disabled = zoom === 0
  el('order').hidden = !example || zoom < .95
  el('save').hidden = !edited
  el('links').hidden = !atWords()
  near.hidden = read > .1
  near.style.width = near.style.height = Math.max(90,radius*(thread ? 1.63 : 1.48)*open) + 'px'
  words.hidden = !atWords()
  words.style.setProperty('--size', size + 'px')
  if (!read && inputs.size) {
    inputs.clear()
    words.replaceChildren()
  }
  el('marks').hidden = !Number.isInteger(zoom) || !zoom || atWords()
  const resolved = individual ? frame(piece.at, list.map(s => s.first), held) : null
  const ring = (i, count) => {
    const rank = example ? mix(slot(i),slot(across(i)),order) : slot(i)
    const angle = rank * Math.PI*2/count
    return {cx,cy, angle, radius, half: Math.min(1.45, Math.PI/count * .88)}
  }
  const current = list.findIndex(s => held >= s.first && held < s.end)
  const cut = Math.floor(zoom)
  const split = cut >= 1 && cut < path.length && zoom !== cut
  if (split) {
    // Approach one parent. Its neighbours travel past the edge of the view.
    const parents = path[cut-1]
    const index = parents.findIndex(s => held >= s.first && held < s.end)
    const source = ring(index,parents.length)
    const children = path[cut]
    const drift = ease((zoom-cut)*1.5)*Math.hypot(w,h)
    for (let i = 0; i < parents.length; i++) {
      if (i === index) continue
      ctx.fillStyle = normal
      const arc = ring(i,parents.length)
      arc.radius += drift
      strand(ctx,arc,empty,0,1.65)
    }
    const t = ease(zoom-cut)
    const slice = source.half/children.length
    children.forEach((s,i) => {
      const chosen = held >= s.first && held < s.end
      const arc = ring(i,children.length)
      // Keep cyclic order, including across the cut at the back of the ring.
      const count = children.length
      const first = Math.round(source.angle*count/(Math.PI*2) - (count-1)/2)
      const index = (slot(i)-first+count*2)%count
      const start = source.angle-source.half + (index*2+1)*slice
      arc.angle = mix(start,(first+index)*Math.PI*2/count,t)
      arc.half = mix(slice,arc.half,t)
      arc.slice = {index,count,t}
      ctx.fillStyle = chosen ? bright : colour(bright,normal,t)
      strand(ctx,arc,empty,0,mix(3,chosen ? 3 : 1.65,t))
    })
  }
  const flat = still ? .4 : thread ? .32 : .46
  const align = ease(read/flat)
  function position(i) {
    const rank = example ? mix(i, across(i), order) : i
    const gap = example ? mix(Math.floor(i/3), i%3, order) - 1 : 0
    const y = cy + (rank - (n-1)/2 + gap*.22) * pitch
    const bow = example ? Math.sign(i-across(i))*order*(1-order)*Math.min(104,width*.17) : 0
    return {rank,y,bow}
  }
  let focus
  if (still && individual && !split && zoom > 0 && !scrollOffset) {
    const value = piece.read(held)
    if (value.trim() && value.length <= 44) {
      const mark = marks[current]
      ctx.font = size + 'px Georgia,serif'
      const print = atWords() ? {length:Math.max(12,ctx.measureText(value).width)}
        : (mark.print = cached(mark.print,value,size,lineWidth-8,scale))
      if (print.length < lineWidth-8) {
        const {y,bow} = position(current)
        const k = Math.min(56/size,radius*.235/size,radius*1.62/print.length)
        const ratio = mix(k,1,align)
        const endX = left+bow+print.length/2
        focus = {print,ratio,u:align,endX,endY:y,x:mix(cx,endX,align),
          y:mix(cy,y,align), w:print.length*ratio/2, h:size*ratio*.62}
      }
    }
  }
  let caption, anchor
  for (let i = 0; i < budget; i++) {
    const mark = marks[i], hit = mark.hit
    hit.hidden = i >= n
    if (i >= n) continue
    const {first,end} = list[i]
    const row = resolved?.[i]
    const chosen = i === current
    const content = row ? piece.read(first) : 'Lines ' + (first + 1) + '–' + end
    const preview = content.length > 44 ? content.slice(0,43) + '…' : content || 'Empty line'
    if (chosen) caption = preview
    const arc = ring(i,n)
    hit.style.left = cx + radius*Math.sin(arc.angle) + 'px'
    hit.style.top = cy - radius*Math.cos(arc.angle) + 'px'
    hit.style.width = Math.max(44, 1.91*radius*arc.half) + 'px'
    hit.style.transform = 'translate(-50%,-50%) rotate(' + arc.angle + 'rad)'
    hit.setAttribute('aria-label','Open ' + (first+1) + ' · ' + preview)
    hit.setAttribute('aria-pressed',chosen)
    if (split) continue
    const {rank,y,bow} = position(i)
    arc.radius += bow
    const line = {left:left+bow, y:thread ? y : y+size*.78, length:0, focus}
    if (read && !atWords()) {
      mark.print = cached(mark.print,content,size,lineWidth-8,scale,chosen ? scrollOffset : 0)
      line.length = mark.print.length
    }
    if (atWords()) {
      const input = inputFor(first)
      if (input.value !== content) input.value = content
      input.classList.toggle('linked', row.linked)
      input.classList.toggle('current', chosen)
      input.style.cssText = 'left:' + (cx+bow) + 'px;top:' + y + 'px;width:' + lineWidth + 'px;height:' + pitch + 'px'
      input.tabIndex = chosen ? 0 : -1
      ctx.font = size + 'px Georgia,serif'
      line.length = Math.max(12,Math.min(lineWidth-8,ctx.measureText(content).width))
    }
    const delay = still ? 0 : rank/n * (thread ? .042 : .115)
    const straighten = ease((read - delay)/flat)
    const lift = thread ? clamp((read-.403)/.597) : clamp((read - flat - delay)/(1-flat-delay))
    if (thread) line.even = straighten
    const r = ease((open - delay)/(thread ? .435 : .86))
    arc.radius *= r
    if (!still) arc.angle -= (1-r)*.54
    arc.half *= .12 + .88*r
    const weight = chosen ? 3 : 1.65
    if (r < 1) {
      ctx.fillStyle = colour(bright,chosen ? bright : row?.linked ? blue : normal,r)
      bead(cx + arc.radius*Math.sin(arc.angle),cy - arc.radius*Math.cos(arc.angle),mix(6.5,weight,r))
    }
    const tone = chosen ? bright : row?.linked ? blue : normal
    const pen = chosen ? '#f2fbff' : row?.linked ? blue : '#cdd6df'
    const nib = chosen ? 1.5 : 1.08
    const carry = chosen && zoom >= path.length && focus
    if (carry) {
      // Keep the guide on the side where its mark began.
      line.length = focus.print.length
      line.y += size*.78 * (Math.cos(arc.angle) > 0 ? -1 : 1)
      ctx.fillStyle = blue
      strand(ctx,arc,line,align,mix(weight,.55,align))
    } else if (thread && straighten === 1 && content.trim()) {
      if (!atWords()) {
        ctx.fillStyle = colour(tone,pen,ease((lift-.39)/.45))
        if (still) spread(ctx,mark.print,line.left,y,lift,nib)
        else {
          const lag = .105*Math.abs(rank-place(held))/n
          const phase = lift <= .42 ? lift : .42 + .58*clamp((lift-.42-lag)/(.58-lag))
          writeThread(ctx,mark.print,line.left,y,phase,nib)
        }
      }
    } else if (r) {
      ctx.fillStyle = r === 1 ? tone : colour(bright,tone,r)
      const tail = chosen ? .82 : .45
      const half = thread ? mix(weight,nib,straighten) : mix(weight,tail,ease(lift))
      strand(ctx,arc,line,straighten,mix(6.5,half,r))
      if (!thread && lift && !atWords()) {
        ctx.fillStyle = pen
        unfold(ctx,mark.print,line.left,y,lift)
      }
    }
    if (chosen) anchor = {carry,
      x:mix(cx+arc.radius*Math.sin(arc.angle),left+line.length/2,straighten),
      y:mix(cy-arc.radius*Math.cos(arc.angle),line.y,straighten)}
  }
  near.setAttribute('aria-label','Come closer · ' + caption)
  showPreview(caption, cx, cy, radius, scale, anchor, now)
  if (!atWords()) {
    text(el('hint'), !zoom ? edited ? 'Come closer again' : 'Open the point · or paste your own lines'
      : !Number.isInteger(zoom) ? 'Drag to follow the ink · + to move closer'
      : individual ? 'Choose a mark · open the words' : 'Choose a span · come closer')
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
  else input.setSelectionRange(0,0)
  input.scrollLeft = scrollOffset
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
// Releasing the slider leaves the strand exactly where the reader put it.
slider.onkeydown = e => {
  if (e.key === 'Enter') { e.preventDefault(); advance() }
}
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
  if (still && !e.deltaMode) {
    // Pixel scrolling follows the hand. Stop at a whole distance on crossing.
    const next = zoom - e.deltaY/420
    const stop = e.deltaY < 0 ? Math.floor(zoom)+1 : Math.ceil(zoom)-1
    go(e.deltaY < 0 ? Math.min(stop,next) : Math.max(stop,next),true)
    return
  }
  if (e.timeStamp - lastWheel > 160 || wheel * e.deltaY < 0) wheel = 0
  lastWheel = e.timeStamp
  if (tween && e.deltaY*(target-zoom) <= 0) return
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
  clearPrints()
  scrollOffset = 0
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
