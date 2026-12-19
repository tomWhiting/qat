// A host policy shared by the camera, the two curves and the feedback tools.
// A reversal starts at the last displayed position with its last velocity.
// Clamp the inner control to the interval so a fast turn cannot leave it.
export function travel(initial, lower = []) {
  const values = initial.slice()
  const speed = initial.map(() => 0)
  let leg
  function to(target, now, ms) {
    const delta = Math.max(...target.map((v, i) => Math.abs(v - values[i])))
    if (!delta || !ms) {
      leg = null
      for (let i = 0; i < values.length; i++) {
        values[i] = target[i]
        speed[i] = 0
      }
      return
    }
    const duration = ms * Math.sqrt(Math.min(delta, 1))
    const controls = values.map((v, i) =>
      Math.min(1, Math.max(lower[i] ?? 0, v + duration * speed[i] / 3))
    )
    leg = { start: now, duration, from: values.slice(), controls, target: target.slice() }
  }
  function advance(time, instant = false) {
    if (!leg) return false
    const { start, duration, from, controls, target } = leg
    const t = instant ? 1 : Math.max(0, Math.min(1, (time - start) / duration)), r = 1 - t
    for (let i = 0; i < values.length; i++) {
      const a = from[i], b = controls[i], c = target[i]
      if (a === b && a === c) {
        values[i] = a
        speed[i] = 0
        continue
      }
      const v = r * r * r * a + 3 * r * r * t * b + t * t * (1 + 2 * r) * c
      values[i] = t === 1 ? c : Math.min(1, Math.max(lower[i] ?? 0, v))
      speed[i] = 3 * r * (r * (b - a) + 2 * t * (c - b)) / duration
    }
    if (t === 1) leg = null
    return true
  }
  return {
    values,
    to,
    advance,
    get moving() {
      return Boolean(leg)
    },
  }
}

// Wheel distance borrows one leg. Backtracking unwinds that leg first.
// Clamp the distance itself so even a long overscroll can reverse immediately.
export function scrollIntent() {
  let distance = 0
  return (delta) => {
    const next = Math.max(-200, Math.min(200, distance + delta))
    distance = next * distance < 0 ? 0 : next
    return distance / 200
  }
}

// Keep a flick on its own level. During the landing, observe the input
// but never save travel to replay. A decaying tail can be thousands of
// pixels long. Only a fresh push or sustained effort can leave the stop.
export function wheelLanding(direction, last, peak, cancelled = false) {
  let mean = peak, low = peak, count = 0, reverse = 0, resistance = 80
  let start = last, reference = peak
  return (delta, time, moving) => {
    const gap = Math.max(0, time - last)
    last = time
    const size = Math.abs(delta)
    if (Math.sign(delta) !== direction) {
      // A tiny recoil should not send a settling camera straight back.
      reverse += size
      return reverse >= 5 || gap >= 200 ? delta : 0
    }
    reverse = 0
    if (gap >= 200) {
      peak = mean = low = size
      count = 0
      start = time
      reference = size
      resistance = 0
      return moving ? 0 : delta
    }
    // Use the previous low for this comparison. A fresh impulse can
    // itself set a new peak. Escape also ends an unfinished approach.
    if (
      !moving && ((cancelled && size >= Math.max(40, 1.5 * peak)) ||
        (low < peak * .6 && size > Math.max(12, 3 * low)))
    ) return delta
    // Smooth event jitter over roughly 40 ms. Keep the high-water mark
    // across the landing so even a long, flat end of a coast stays quiet.
    mean += (size - mean) * (1 - Math.exp(-gap / 40))
    if (mean >= peak) peak = low = mean
    // The swipe may still be accelerating as it crosses the boundary.
    // Measure sustained motion from the last substantial rise.
    if (peak > reference * 1.08) {
      start = time
      reference = peak
    }
    low = Math.min(low, mean)
    count++
    if (moving) return 0
    const absorbed = Math.min(size, resistance)
    resistance -= absorbed
    if (time - start < 260 || count < 4 || mean < peak * .92) return 0
    return direction * (size - absorbed)
  }
}

// Hold the first part of the trip close to the pointer. Release the hold
// as the subject fills the space. Both ends are the unmodified layout.
// The same fraction always gives the same camera, even on the way back.
export function approach(t, aim, w, h, stacked, anchor) {
  if (!aim || t <= 0 || t >= 1) return null
  const arc = (27 / 4) * t * (1 - t) ** 2
  const settle = t * t * (3 - 2 * t)
  const gain = .24 * arc
  const x = aim.x * w, y = aim.y * h
  let dx = -gain * x, dy = -gain * y
  if (anchor) {
    // Follow the chosen beat through straightening and magnification.
    // Its destination is the onset in the detail lens.
    const ax = aim.ax * w, ay = aim.ay * h
    dx += ax + (.32 * w - ax) * settle - anchor[0] + gain * (ax - anchor[0])
    dy += ay + (.5 * h - ay) * settle - anchor[1] + gain * (ay - anchor[1])
  } else {
    const hold = (.9 * (1 - settle) + gain) * t * aim.shift
    if (stacked) dy -= hold * h
    else dx -= hold * w
  }
  return { scale: 1 + gain, dx, dy }
}

// Enter a row in two connected movements. Other rows join the subject in
// full, then its intervals stretch to their new places. Reverse by passing
// the same progress values in the other order. No clock or domain state.
export function division(progress) {
  const smooth = (x) => x * x * (3 - 2 * x)
  return [smooth(Math.min(1, progress * 2)), smooth(Math.max(0, progress * 2 - 1))]
}
