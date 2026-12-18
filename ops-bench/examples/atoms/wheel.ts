import type { Point } from './scene.ts'

// The camera turns, never the stored schedule or the hand-placed ring.
export type Arc = { x: number; y: number; rx: number; ry: number; mid: number; sweep: number }
export function position(a: Arc, fraction: number, margin = 0): Point {
  const angle = a.mid + (fraction - .5) * a.sweep
  return [a.x + (a.rx + margin) * Math.sin(angle), a.y - (a.ry + margin) * Math.cos(angle)]
}
export function turn(a: Arc, b: Arc, t: number): Arc {
  if (!t) return a
  if (t === 1) return b
  const mix = (x: number, y: number) => x + (y - x) * t
  const angle = b.mid - a.mid
  return {
    x: mix(a.x, b.x),
    y: mix(a.y, b.y),
    rx: mix(a.rx, b.rx),
    ry: mix(a.ry, b.ry),
    sweep: mix(a.sweep, b.sweep),
    mid: a.mid + Math.atan2(Math.sin(angle), Math.cos(angle)) * t,
  }
}

export function room(w: number, h: number) {
  const ry = Math.min((h - 100) / 2, Math.max(220, w * .41), 337)
  const rx = Math.min(ry, w / 2 - (w < 760 ? 38 : 76))
  return {
    rx,
    ry,
    width: Math.min(500, Math.floor((rx - 19) * 1.78)),
    row: Math.max(44, Math.min(74, Math.floor((ry - 77) / 1.65))),
  }
}

// An incoming name and its words share one displacement. Keep the live
// inputs mounted. An immediate return starts where the previous words are.
export function glide(lanes: HTMLElement[]) {
  type Layer = { id: string; offset: number; elements: HTMLElement[] }
  const exiting = new Map<string, Layer>()
  let offset = 0
  const put = (elements: HTMLElement[], x: number) => {
    for (const e of elements) e.style.translate = (x * 100) + '% 0'
  }
  const drop = (layer: Layer) => {
    for (const e of layer.elements) e.remove()
    exiting.delete(layer.id)
  }
  function shift(from: string, to: string, direction: number) {
    const old = lanes.map((el) => {
      const copy = el.cloneNode(true) as HTMLElement
      copy.inert = true
      copy.ariaHidden = 'true'
      copy.classList.add('leaving')
      el.after(copy)
      return copy
    })
    exiting.set(from, { id: from, elements: old, offset })
    const prior = exiting.get(to)
    offset = prior?.offset ?? (offset + direction)
    if (prior) drop(prior)
    put(lanes, offset)
  }
  function begin() {
    const start = offset
    const old = Array.from(exiting.values(), (layer) => ({ layer, start: layer.offset }))
    return (t: number) => {
      offset = start * (1 - t)
      if (!old.length) return
      put(lanes, offset)
      for (const record of old) {
        const { layer } = record
        layer.offset = record.start - start * t
        if (t === 1 || Math.abs(layer.offset) >= 1) drop(layer)
        else put(layer.elements, layer.offset)
      }
    }
  }
  function clear() {
    for (const layer of exiting.values()) drop(layer)
    put(lanes, 0)
    offset = 0
  }
  return { shift, begin, clear }
}

// Allow for the width of a name on the sides and its height at the poles.
export function outside(a: Arc, width: number): Point {
  const [x, y] = position(a, .5, 18)
  const side = width < 760 ? 3 : 31
  return [x + Math.sin(a.mid) * side, y]
}
