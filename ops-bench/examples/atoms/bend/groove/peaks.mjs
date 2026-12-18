// Keep the first ten splits. A closer look costs a scan of only the
// selected leaves, without making a second full copy of the recording.
const leaves = 1024
function peak(v, a, b) {
  let p = 0
  for (let i = a; i < b; i++) p = Math.max(p, Math.abs(v[i]))
  return p
}
export function peaks(left, right, start, end) {
  if (
    !Number.isInteger(start) || !Number.isInteger(end) || start < 0 || start >= end ||
    end > left.length || end > right.length
  ) throw new RangeError('peak range')
  const l = new Float32Array(leaves * 2), r = new Float32Array(leaves * 2)
  function build(k, a, b) {
    if (k >= leaves || b - a === 1) {
      l[k] = peak(left, a, b)
      r[k] = peak(right, a, b)
    } else {
      const mid = Math.floor((a + b) / 2)
      build(2 * k, a, mid)
      build(2 * k + 1, mid, b)
      l[k] = Math.max(l[2 * k], l[2 * k + 1])
      r[k] = Math.max(r[2 * k], r[2 * k + 1])
    }
  }
  build(1, start, end)
  // The caller maps sample indices monotonically to screen fractions.
  // Each child starts with its parent's position and both its peaks.
  return (room, project, emit) => {
    if (!Number.isFinite(room) || room < 1 || room > leaves) throw new RangeError('peak detail')
    function split(k, a, b, lo, hi, x, y, z, travel) {
      const u = k < l.length ? l[k] : peak(left, a, b)
      const v = k < r.length ? r[k] : peak(right, a, b)
      const centre = project((a + b - 1) / 2)
      const t = travel * travel * (3 - 2 * travel)
      x += (centre - x) * t
      y += (u - y) * t
      z += (v - z) * t
      const detail = room * (hi - lo)
      if (detail <= 1 || b - a === 1) {
        emit(x, y, z, a, b)
        return
      }
      const mid = Math.floor((a + b) / 2)
      const where = project(mid)
      const child = Math.min(travel, detail - 1)
      split(2 * k, a, mid, lo, where, x, y, z, child)
      split(2 * k + 1, mid, b, where, hi, x, y, z, child)
    }
    split(1, start, end, project(start), project(end), 0, 0, 0, 1)
  }
}

// Reserve a third of each interval for its original context. Zero
// magnification is the identity. The chosen instant never moves.
export function lens(t, anchor, power) {
  if (power === 0 || t === anchor) return t
  const side = t < anchor ? anchor : 1 - anchor
  const delta = t - anchor
  return t + 2 / 3 * (delta * (power + 1) / (1 + power * Math.abs(delta) / side) - delta)
}
