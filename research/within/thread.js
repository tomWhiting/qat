// Every non-space grapheme receives one interval. A space is a seam between
// neighbours, with zero length until the words pull apart.
const inkMath = typeof module === 'undefined' ? {mix,clamp,ease} : require('./ink.js')
let clusters

function cuts(value, measure, length, offset) {
  const {mix} = inkMath
  clusters ??= new Intl.Segmenter(undefined, {granularity:'grapheme'})
  const letters = []
  let word = -1, space = true, x = -offset
  for (const {segment, index} of clusters.segment(value)) {
    if (x >= length) break
    const end = index + segment.length
    const right = value.length <= 256 ? measure(value.slice(0,end))-offset : x+measure(segment)
    if (/^\s+$/u.test(segment)) space = true
    else if (right > 0 && right > x) {
      if (space) word++
      letters.push({segment, word, left:Math.max(0,x), right:Math.min(right,length), strokes:[]})
      space = false
    }
    x = right
  }
  // Redistribute the space evenly within each word, then close word gaps.
  let start = 0
  while (start < letters.length) {
    let end = start+1
    while (end < letters.length && letters[end].word === letters[start].word) end++
    const a = letters[start].left, b = letters[end-1].right
    const before = start ? (a+letters[start-1].right)/2 : 0
    const after = end < letters.length ? (b+letters[end].left)/2 : length
    for (let i=start; i<end; i++) {
      const g = letters[i]
      // Open the word spaces a little wider while the letters are apart.
      const margin = Math.min((b-a)*.09,(after-before-b+a)*.38)
      g.start = mix(a+margin,b-margin,(g.left-a)/(b-a))
      g.end = mix(a+margin,b-margin,(g.right-a)/(b-a))
      g.from = mix(before,after,(g.left-a)/(b-a))
      g.to = mix(before,after,(g.right-a)/(b-a))
    }
    start = end
  }
  return letters
}

// Read the shaped ink one scanline at a time. Continue a ribbon only
// through a one-to-one join. At a fork in the ink give each arm a turn.
function trace(print, pixels, measure) {
  const {value, offset, length, scale, middle} = print
  const letters = cuts(value,measure,length,offset)
  for (const g of letters) {
    const left = Math.round(g.left*scale), right = Math.min(pixels.width,Math.round(g.right*scale))
    let previous = []
    for (let y=0; y<pixels.height; y++) {
      const row = []
      const coverage = x => pixels.data[4*(pixels.width*y+x)+3]/255
      for (let x=left; x<right;) {
        if (coverage(x) < .25) { x++; continue }
        const a = x + 1-coverage(x++)
        while (x<right && coverage(x) >= .25) x++
        const b = Math.max(a+.35, x-1+coverage(x-1))
        row.push({a,b,y:y-middle})
      }
      for (const run of row) {
        const overlaps = r => r.b >= run.a-.5 && r.a <= run.b+.5
        const p = previous.find(overlaps)
        if (p && previous.findLast(overlaps) === p &&
            row.every(r => r === run || r.b < p.a-.5 || r.a > p.b+.5)) {
          run.stroke = p.stroke
        } else {
          run.stroke = []
          g.strokes.push(run.stroke)
        }
        run.stroke.push([run.a/scale,run.b/scale,run.y/scale])
      }
      previous = row
    }
    g.total = g.strokes.reduce((sum,s) => sum+s.length,0)
  }
  return letters
}

function interval(g,size,t) {
  const {mix,ease} = inkMath
  const words = ease(t/.14), letters = ease((t-.23)/.14)
  const inset = Math.min(size*.072,(g.right-g.left)*.2)*letters
  return [mix(g.from,g.start,words)+inset, mix(g.to,g.end,words)-inset]
}

// Turn the cut towards the start of its stroke, then run the tip down
// the two banks. The tail follows it. Sample both sides at the same
// height so the edges cannot exchange places when the stroke bends.
function pull(ctx,stroke,left,right,pressure,t,scale) {
  const {mix,ease} = inkMath
  const turn = ease(t/.48)
  const draw = ease((t-.25)/.75)
  const head = draw*stroke.length
  const angle = turn*Math.PI/2
  const dx = Math.cos(angle), dy = Math.sin(angle)
  const residual = (right-left)*(1-draw)
  const top = stroke[0][2]
  function edge(q,side) {
    const i = head ? Math.min(stroke.length-1,Math.floor(q)) : 0
    const p = stroke[i], next = head ? stroke[i+1] ?? p : p
    const x = mix(p[side],next[side],q-i)
    const centre = mix(p[0]+p[1],next[0]+next[1],q-i)/2
    const u = head ? q/head : q
    const w = mix((side ? -1 : 1)*pressure,centre-x,turn)
    ctx.lineTo(mix(left,centre,turn)+dx*residual*u-dy*w,
      top*turn+dy*residual*u+dx*w+(head ? q/scale : 0))
  }
  ctx.beginPath()
  edge(0,0)
  for (let i=1;i<head;i++) edge(i,0)
  edge(head || 1,0)
  edge(head || 1,1)
  for (let i=Math.ceil(head)-1;i>0;i--) edge(i,1)
  edge(0,1)
  ctx.fill()
}

function writeThread(ctx,print,left,middle,t,weight) {
  const {mix,ease,clamp} = inkMath
  ctx.save()
  ctx.translate(left,middle)
  const {size,scale,letters} = print
  if (!letters.length) ctx.fillRect(0,-weight,print.length,2*weight)
  for (let i=0; i<letters.length; i++) {
    const g = letters[i]
    const [a,b] = interval(g,size,t)
    const before = letters[i-1]
    const offset = letters.length === 1 ? 0 : i/(letters.length-1)
    const draw = clamp((t-.43-.415*offset)/.155)
    if (!draw || !g.total) {
      let end = b
      // Before the next cut, draw each unbroken piece just once.
      while (i+1 < letters.length && (t <= 0 || (t <= .23 && letters[i+1].word === g.word)))
        end = interval(letters[++i],size,t)[1]
      ctx.beginPath()
      const after = letters[i+1]
      const curve = weight*(1-.72*ease((t-.23)/.14))
      const corner = other => !other ? curve : other.word === g.word
        ? curve*ease((t-.23)/.14) : curve*ease(t/.14)
      const l = corner(before), r = corner(after)
      ctx.roundRect(a,-weight,end-a,weight*2,[l,r,r,l])
      ctx.fill()
      continue
    }
    let used = 0
    for (const stroke of g.strokes) {
      const first = used/g.total
      used += stroke.length
      const last = used/g.total
      pull(ctx,stroke,mix(a,b,first),mix(a,b,last),weight,
        clamp((draw-.27*first)/.73),scale)
    }
  }
  ctx.restore()
}

if (typeof module !== 'undefined') module.exports = {cuts,trace}

// IV. Each column keeps its place inside the letter. A single distance
// sets the gaps and the shape of every stroke, regardless of reading order.
function fold(print,pixels,measure) {
  const letters = cuts(print.value,measure,print.length,print.offset)
  const columns = pack(pixels.data,pixels.width,pixels.height)
  let i = 0
  for (const g of letters) {
    const first = i
    while (i < columns.length && columns[i].x < g.right*print.scale) i++
    g.columns = columns.slice(first,i)
  }
  return letters
}

function spread(ctx,print,left,middle,t,weight) {
  const {size,scale,letters} = print
  const open = ease((t-.4)/.6)
  ctx.save()
  ctx.translate(left,middle)
  ctx.beginPath()
  for (const g of letters) {
    const [a,b] = interval(g,size,t)
    const n = g.columns.length
    if (!n || !open) {
      ctx.rect(a,-weight,b-a,weight*2)
      continue
    }
    for (let i=0; i<n; i++) {
      const {x,runs,sum} = g.columns[i]
      const lo = mix(mix(a,b,i/n),x/scale,open)
      const hi = mix(mix(a,b,(i+1)/n),(x+1)/scale,open)
      let edge = -weight
      for (const run of runs) {
        const next = edge + 2*weight*(run.bottom-run.top)/sum
        const y = mix(edge,(run.top-print.middle)/scale,open)
        const z = mix(next,(run.bottom-print.middle)/scale,open)
        ctx.rect(lo,y,hi-lo,z-y)
        edge = next
      }
    }
  }
  ctx.fill()
  ctx.restore()
}
