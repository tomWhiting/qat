// Cut the shaped word vertically so the stem and dot of an i travel together.
// Inside each column keep every separate run, in order, and its share of
// the packed column. The intervening air opens as the letter stands up.
function pack(alpha, width, height) {
  const columns = []
  for (let x = 0; x < width; x++) {
    const runs = []
    let sum = 0
    for (let y = 0; y < height;) {
      const a = alpha[(y * width + x) * 4 + 3]
      if (a < 64) { y++; continue }
      const top = y + 1 - a/255
      y++
      while (y < height && alpha[(y * width + x) * 4 + 3] >= 64) y++
      const bottom = y - 1 + alpha[((y-1) * width + x) * 4 + 3]/255
      runs.push({top, bottom:Math.max(top + .25, bottom)})
      sum += Math.max(.25, bottom - top)
    }
    if (sum) columns.push({x, runs, sum})
  }
  return columns
}

const clamp = n => Math.max(0, Math.min(1, n))
const mix = (a, b, t) => a + (b - a) * t
function ease(t) {
  t = clamp(t)
  return t*t*(3 - 2*t)
}

// One small mask per visible row. The browser shapes the entire run first,
// including ligatures and combining marks. No alphabet or path font here.
function imprint(value, size, width, scale, offset, trace) {
  const mask = document.createElement('canvas')
  mask.width = Math.ceil(width * scale)
  mask.height = Math.ceil(size * 1.6 * scale)
  const pen = mask.getContext('2d', {willReadFrequently:true})
  pen.scale(scale,scale)
  pen.font = size + 'px Georgia,serif'
  const m = pen.measureText(value)
  const baseline = Math.round((mask.height/scale + m.fontBoundingBoxAscent - m.fontBoundingBoxDescent)/2)
  pen.fillText(value,-offset,baseline)
  const pixels = pen.getImageData(0,0,mask.width,mask.height)
  const length = Math.max(12, Math.min(width, m.width))
  const print = {value, size, scale, width, offset, length, middle:mask.height/2}
  if (trace) print.letters = trace(print,pixels,s => pen.measureText(s).width)
  else print.columns = pack(pixels.data,mask.width,mask.height)
  return print
}

// Lay the packed columns edge to edge. Release the spaces, shoulders,
// counters and ascenders in a small wave running along the thread.
function unfold(ctx, print, left, middle, progress) {
  const {columns, scale, size, length} = print
  const n = columns.length
  if (!n || !progress) return
  const spread = ease(progress * 1.5)
  const bottom = size * .78 * scale
  ctx.beginPath()
  for (let i = 0; i < n; i++) {
    const {x, runs, sum} = columns[i]
    const along = i / n
    const wave = clamp((progress - .62*along)/.38)
    const lift = ease(wave)
    // The shoulders lead the rest of the stroke, then settle back together.
    const reach = .68*wave*wave*(1-wave)*(1-wave)
    const rise = (packed, target) => {
      const distance = bottom - target
      return mix(packed, target, lift) - reach*distance*distance/bottom
    }
    const start = Math.round(mix(length*scale*along, x, spread))
    const end = Math.round(mix(length*scale*(i+1)/n, x+1, spread))
    if (end <= start) continue
    // Only the packed ends touch. Each gap has zero height at the seam.
    const thickness = scale * (0.45 + .8*Math.sin(Math.PI*along))
    const packed = thickness / sum
    let edge = bottom - thickness/2
    for (const run of runs) {
      const next = edge + packed * (run.bottom - run.top)
      const y = rise(edge,run.top - print.middle)
      const z = rise(next,run.bottom - print.middle)
      ctx.rect(left + start/scale, middle + y/scale, (end-start)/scale, (z-y)/scale)
      edge = next
    }
  }
  ctx.fill()
}

// One strand, from the tip of an arc to a straight baseline. Sample its
// centre and both edges together so the tip has a little less pressure.
function strand(ctx, arc, line, amount, weight) {
  const {cx, cy, radius, angle, half} = arc
  const direction = Math.cos(angle) < 0 && amount ? -1 : 1
  const back = []
  ctx.beginPath()
  for (let j = 0; j <= 40; j++) {
    const u = j/40
    const a = angle + (2*u-1)*half*direction
    let x = mix(cx + radius*Math.sin(a),line.left + u*line.length,amount)
    let y = mix(cy - radius*Math.cos(a),line.y,amount)
    let dx = mix(direction*Math.cos(a)*radius*2*half,line.length,amount)
    let dy = direction*Math.sin(a)*radius*2*half*(1-amount)
    const f = line.focus
    if (f && amount > 0 && amount < 1) {
      const side = Math.sign(line.y-f.endY)
      if (-side*Math.cos(angle) < Math.sin(half)+.13) {
        // Turn the entire stroke around one shoulder of the sentence.
        // Keep the two ends apart through the bend.
        const travel = angle < 0 ? -1 : 1
        const bend = ease(amount*2), end = ease(amount*2-1)
        const span = Math.min(52,line.length*.65,radius*.32)
        const shoulder = travel*(f.w+8+span/2) + (u-.5)*span
        const clearance = side*(f.h+6+span*.18)
        x = f.x + mix(mix(radius*Math.sin(a),shoulder,bend),line.left+u*line.length-f.endX,end)
        y = f.y + mix(mix(-radius*Math.cos(a),clearance,bend),line.y-f.endY,end)
        dx = mix(mix(direction*Math.cos(a)*radius*2*half,span,bend),line.length,end)
        dy = direction*Math.sin(a)*radius*2*half*(1-bend)
      }
    }
    const v = arc.slice ? mix((arc.slice.index+u)/arc.slice.count, u, arc.slice.t) : u
    const pressure = .23 + .77*Math.sin(Math.PI*v)**.65
    const w = weight * mix(pressure,1,line.even || 0) / (Math.hypot(dx,dy) || 1)
    ctx.lineTo(x+dy*w,y-dx*w)
    back.push([x-dy*w,y+dx*w])
  }
  for (let j = back.length-1; j >= 0; j--) ctx.lineTo(...back[j])
  ctx.fill()
}

if (typeof module !== 'undefined') module.exports = {pack, unfold, mix, clamp, ease}
