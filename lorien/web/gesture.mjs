// Choose a single axis in the frame at pickup. The nearest tangent can
// reverse on the far side of a loop, even for a one-pixel move near its centre.
export function noteDrag(dx, dy, vertical) {
  let axis = vertical ? 'pitch' : null
  return (x, y) => {
    const along = x * dx + y * dy
    const across = vertical ? -y : x * dy - y * dx
    axis ??= Math.abs(across) > Math.abs(along) ? 'pitch' : 'time'
    return { axis, across }
  }
}

// Keep the old step for an extra three pixels in either direction. Always
// measure from pickup, so a dropped pointer event cannot skip the destination.
export function pitchStep(initial, current, across) {
  const position = initial + across / 18
  if (position > current + 2 / 3) return Math.floor(position + 1 / 3)
  if (position < current - 2 / 3) return Math.ceil(position - 1 / 3)
  return current
}

// Place the grips separately from the time addresses. Each close pair
// shares the clearance along its normal. Order by identity, never by time.
export function separate(pins, spread) {
  for (const p of pins) p.shift = 0
  for (let j = 0; j < pins.length; j++) {
    const a = pins[j]
    for (let k = j + 1; k < pins.length; k++) {
      const b = pins[k]
      const d2 = (b.x - a.x) ** 2 + (b.y - a.y) ** 2
      if (d2 >= 38 ** 2) continue
      const shift = .5 * Math.sqrt(38 ** 2 - d2) * spread
      a.shift -= shift
      b.shift += shift
    }
  }
  for (const p of pins) {
    p.u = p.x + p.dy * p.shift
    p.v = p.y - p.dx * p.shift
  }
}

// At a tight bend, normals can converge. Resolve remaining collisions in
// display coordinates, leaving the anchors and sound exactly where they are.
// Each pass is bounded by six grips and five fixed controls.
export function fit(grips, width, height, fixed) {
  const gap = 32
  for (let pass = 0; pass < 16; pass++) {
    let moved = false
    for (let i = 0; i < grips.length; i++) {
      const p = grips[i]
      for (let j = i + 1; j < grips.length; j++) {
        const q = grips[j]
        const dx = p.u - q.u, dy = p.v - q.v
        if (dx * dx + dy * dy >= gap * gap) continue
        const d = Math.hypot(dx, dy)
        const stretch = .5 * (gap - d)
        const x = d ? dx * stretch / d : stretch, y = d ? dy * stretch / d : 0
        p.u += x
        p.v += y
        q.u -= x
        q.v -= y
        // A stack can be exactly collinear with both the title and
        // divider. Share any persistent pressure sideways as well.
        if (pass >= 3) {
          const slip = .6 * stretch
          p.u += dx >= 0 ? slip : -slip
          q.u -= dx >= 0 ? slip : -slip
        }
        moved = true
      }
      for (const [x, y, half, r] of fixed) {
        const dx = p.u - Math.max(x - half, Math.min(x + half, p.u)), dy = p.v - y
        if (dx * dx + dy * dy >= r * r) continue
        const d = Math.hypot(dx, dy)
        p.u += d ? dx * (r - d) / d : 0
        p.v += d ? dy * (r - d) / d : r
        if (pass >= 3) p.u += (p.u < x ? -1 : 1) * (r - d) * .65
        moved = true
      }
      const u = Math.max(14, Math.min(p.u, width - 14)),
        v = Math.max(14, Math.min(p.v, height - 14))
      if (u !== p.u || v !== p.v) moved = true
      p.u = u
      p.v = v
    }
    if (!moved) break
  }
}
