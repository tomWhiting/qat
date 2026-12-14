type Point = [number, number, number]

// The room injects this function alone into the proposal's sandbox after the
// bridge. While picking, Shift+drag records one timed freehand gesture for
// the element under its start. The host stores it and sends back the paths
// for the current selection, which draw on a noninteractive overlay.
export function ink(): void {
  const LIMIT = 96, THRESHOLD = 4
  const ns = 'http://www.w3.org/2000/svg'
  let picking = false
  let gesture: {
    id: number
    element: Element
    x: number
    y: number
    start: number
    points: Point[]
    spacing: number
    drawing: boolean
  } | null = null
  let frame = 0
  let cancelled: number | null = null
  let layer: SVGSVGElement | null = null

  function overlay(): SVGSVGElement {
    if (layer?.isConnected) return layer
    layer = document.createElementNS(ns, 'svg')
    layer.setAttribute('viewBox', '0 0 1 1')
    layer.setAttribute('preserveAspectRatio', 'none')
    layer.setAttribute('aria-hidden', 'true')
    layer.style.cssText =
      'position:fixed;inset:0;width:100vw;height:100vh;pointer-events:none;z-index:2147483647;overflow:visible'
    document.documentElement.append(layer)
    return layer
  }

  // A dark halo keeps the stroke legible over light and dark content.
  function stroke(points: Point[]): SVGGElement {
    const group = document.createElementNS(ns, 'g')
    for (const [colour, width] of [['rgba(0,0,0,.45)', 4], ['rgb(255,196,64)', 2]] as const) {
      const line = document.createElementNS(ns, 'polyline')
      line.setAttribute('points', points.map(([x, y]) => x + ',' + y).join(' '))
      line.setAttribute('fill', 'none')
      line.setAttribute('stroke', colour)
      line.setAttribute('stroke-width', String(width))
      line.setAttribute('stroke-linecap', 'round')
      line.setAttribute('stroke-linejoin', 'round')
      line.setAttribute('vector-effect', 'non-scaling-stroke')
      group.append(line)
    }
    return group
  }

  function valid(path: unknown): path is Point[] {
    return Array.isArray(path) && path.length <= LIMIT &&
      path.every((p) =>
        Array.isArray(p) && p.length === 3 && p[0] >= 0 && p[0] <= 1 && p[1] >= 0 && p[1] <= 1 &&
        p[2] >= 0 && p[2] <= 60000 &&
        p.every((n) => typeof n === 'number' && Number.isFinite(n))
      )
  }

  // Replay each path at its recorded pace, one after another.
  function draw(paths: Point[][]) {
    if (!paths.length && !layer) return
    cancelAnimationFrame(frame)
    const svg = overlay()
    svg.replaceChildren()
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
      for (const path of paths) svg.append(stroke(path))
      return
    }
    const begin = performance.now()
    const tick = (now: number) => {
      let elapsed = now - begin, pending = false
      svg.replaceChildren()
      for (const path of paths) {
        const length = path[path.length - 1]?.[2] ?? 0
        const shown = path.filter((p) => p[2] <= elapsed)
        if (shown.length > 1) svg.append(stroke(shown))
        if (elapsed < length) {
          pending = true
          break
        }
        elapsed -= length
      }
      if (pending) frame = requestAnimationFrame(tick)
    }
    frame = requestAnimationFrame(tick)
  }

  function point(event: PointerEvent, start: number): Point {
    const clamp = (n: number) => Math.round(Math.min(1, Math.max(0, n)) * 1e4) / 1e4
    return [
      clamp(event.clientX / innerWidth),
      clamp(event.clientY / innerHeight),
      Math.round(event.timeStamp - start),
    ]
  }

  // Swallow the click that follows a drawn gesture, and only that one.
  function swallowClick() {
    const swallow = (event: Event) => {
      event.preventDefault()
      event.stopImmediatePropagation()
    }
    addEventListener('click', swallow, { capture: true, once: true })
    setTimeout(() => removeEventListener('click', swallow, { capture: true }), 0)
  }

  function end(commit: boolean) {
    const done = gesture
    gesture = null
    if (!done?.drawing) return
    if (commit && done.points.length > 1) {
      swallowClick()
      dispatchEvent(
        new CustomEvent('review-draw', { detail: { element: done.element, points: done.points } }),
      )
    } else {
      overlay().replaceChildren()
    }
  }

  addEventListener('review-ink', (event: Event) => {
    const detail: unknown = (event as CustomEvent<unknown>).detail
    if (!detail || typeof detail !== 'object' || !('pick' in detail) || !('paths' in detail)) return
    picking = detail.pick === true
    if (!picking) end(false)
    const paths = Array.isArray(detail.paths) ? detail.paths.filter(valid) : []
    draw(paths.slice(0, 32))
  })

  addEventListener('pointerdown', (event) => {
    if (
      !picking || !event.shiftKey || event.button !== 0 || gesture ||
      !(event.target instanceof Element)
    ) return
    gesture = {
      id: event.pointerId,
      element: event.target,
      x: event.clientX,
      y: event.clientY,
      start: event.timeStamp,
      points: [],
      spacing: 0,
      drawing: false,
    }
  }, true)

  addEventListener('pointermove', (event) => {
    const g = gesture
    if (!g || event.pointerId !== g.id) return
    if (!g.drawing) {
      if (Math.hypot(event.clientX - g.x, event.clientY - g.y) < THRESHOLD) return
      g.drawing = true
      cancelAnimationFrame(frame)
      overlay().replaceChildren()
    }
    event.preventDefault()
    event.stopImmediatePropagation()
    const next = point(event, g.start)
    const last = g.points[g.points.length - 1]
    if (last && Math.hypot(next[0] - last[0], next[1] - last[1]) < g.spacing) return
    g.points.push(next)
    // Stay within the bound by halving the samples and widening the spacing.
    if (g.points.length >= LIMIT) {
      g.points = g.points.filter((_, i) => i % 2 === 0 || i === g.points.length - 1)
      g.spacing = Math.max(g.spacing * 2, 0.004)
    }
    overlay().replaceChildren(stroke(g.points))
  }, true)

  addEventListener('pointerup', (event) => {
    if (cancelled === event.pointerId) {
      // A gesture cancelled with Escape still must not become a pick.
      cancelled = null
      event.stopImmediatePropagation()
      swallowClick()
      return
    }
    if (gesture && event.pointerId === gesture.id) {
      if (gesture.drawing) event.stopImmediatePropagation()
      end(true)
    }
  }, true)
  addEventListener('pointercancel', () => {
    cancelled = null
    end(false)
  }, true)
  addEventListener('selectstart', (event) => {
    if (gesture) event.preventDefault()
  }, true)
  addEventListener('keydown', (event) => {
    if (event.key !== 'Escape' || !gesture?.drawing) return
    event.preventDefault()
    event.stopImmediatePropagation()
    cancelled = gesture.id
    end(false)
  }, true)
}
