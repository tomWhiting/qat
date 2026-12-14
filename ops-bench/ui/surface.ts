// Geometry is independent of panel contents and of the actions in its rail.
import { iconButton, setIconAction, setIconState } from './glyph.ts'

const icons = {
  left: 'edgeLeft',
  top: 'edgeTop',
  bottom: 'edgeBottom',
  right: 'edgeRight',
} as const
type Edge = keyof typeof icons
type Size = { width: number; height: number }
type Preference = { sheet: Partial<Size>; drawer: Partial<Size> }
type Point = { x: number; y: number }
type Layout = { edge: Edge; push: boolean; sizes: Preference; inset: Point }
const arrows = {
  ArrowUp: 'top',
  ArrowDown: 'bottom',
  ArrowLeft: 'left',
  ArrowRight: 'right',
} as const

function clamp(value: number, min: number, max: number) {
  return Math.max(min, Math.min(value, max))
}
function required<T>(element: T | null, description: string) {
  if (!element) throw Error('Surface needs ' + description)
  return element
}

function loadLayout(key: string): Layout {
  const layout: Layout = {
    edge: 'right',
    push: false,
    sizes: { sheet: {}, drawer: {} },
    inset: { x: 0, y: 0 },
  }
  try {
    const saved = JSON.parse(localStorage.getItem(key) ?? 'null')
    if (!saved || typeof saved.edge !== 'string' || !Object.hasOwn(icons, saved.edge)) return layout
    layout.edge = saved.edge
    layout.push = saved.push === true
    for (const axis of ['x', 'y'] as const) {
      const offset = saved.inset?.[axis]
      if (Number.isSafeInteger(offset) && offset >= 0) layout.inset[axis] = offset
    }
    for (const kind of ['sheet', 'drawer'] as const) {
      for (const axis of ['width', 'height'] as const) {
        const length = saved.sizes?.[kind]?.[axis]
        if (Number.isSafeInteger(length) && length > 0) layout.sizes[kind][axis] = length
      }
    }
  } catch {
    // Storage can be unavailable even on a local page.
  }
  return layout
}

// Insets are distances from the launcher's corner. Constrain the visible
// position without overwriting a larger screen's saved layout.
function place(area: Size, layout: Layout) {
  const rect = fitSurface(area, layout.edge, layout.push, layout.sizes)
  const { edge, pushed, drawer, width, height } = rect
  const roomX = area.width - width
  const roomY = area.height - height
  const x = edge !== layout.edge || (pushed && !drawer) ? 0 : Math.min(layout.inset.x, roomX)
  const y = edge !== layout.edge || (pushed && drawer) ? 0 : Math.min(layout.inset.y, roomY)
  rect.max.width = Math.min(rect.max.width, area.width - x)
  rect.max.height = Math.min(rect.max.height, area.height - y)
  return {
    ...rect,
    x,
    y,
    left: edge === 'left' ? x : roomX - x,
    top: edge === 'top' ? y : roomY - y,
  }
}

// Snap only in the direction of travel. A full-height sheet sliding
// sideways must not become a top drawer just because its top gap is zero.
function move(
  area: Size,
  start: ReturnType<typeof place>,
  dx: number,
  dy: number,
  snap: number,
  force: boolean,
) {
  const roomX = area.width - start.width
  const roomY = area.height - start.height
  let left = clamp(Math.round(start.left + dx), 0, roomX)
  let top = clamp(Math.round(start.top + dy), 0, roomY)
  const horizontal = dx < 0 ? left : roomX - left
  const vertical = dy < 0 ? top : roomY - top
  const nearX = dx !== 0 && (roomX > 0 || force) && horizontal <= snap
  const nearY = dy !== 0 && (roomY > 0 || force) && vertical <= snap
  let edge = start.edge
  if (nearX && (!nearY || Math.abs(dx) >= Math.abs(dy))) {
    edge = dx < 0 ? 'left' : 'right'
    left = dx < 0 ? 0 : roomX
  } else if (nearY) {
    edge = dy < 0 ? 'top' : 'bottom'
    top = dy < 0 ? 0 : roomY
  }
  return {
    edge,
    inset: { x: edge === 'left' ? left : roomX - left, y: edge === 'top' ? top : roomY - top },
  }
}

// Available dimensions already exclude safe areas and the outer gutter.
// A small screen can borrow the other orientation without rewriting either
// the user's requested edge or the independent sizes of sheet and drawer.
export function fitSurface(area: Size, requested: Edge, push: boolean, sizes: Preference) {
  const leave = 180
  const sheetFits = area.width >= 308 + leave
  const drawerFits = area.height >= 260 + leave
  const canPush = sheetFits || drawerFits
  const pushed = push && canPush
  let edge = requested
  if (pushed) {
    if (!sheetFits && (edge === 'left' || edge === 'right')) edge = 'bottom'
    if (!drawerFits && (edge === 'top' || edge === 'bottom')) edge = 'right'
  }
  const drawer = edge === 'top' || edge === 'bottom'
  const max = {
    width: area.width - (pushed && !drawer ? leave : 0),
    height: area.height - (pushed && drawer ? leave : 0),
  }
  const min = { width: Math.min(308, max.width), height: Math.min(260, max.height) }
  const size = drawer ? sizes.drawer : sizes.sheet
  const width = clamp(size.width ?? (drawer ? area.width : 368), min.width, max.width)
  const height = clamp(size.height ?? (drawer ? 360 : area.height), min.height, max.height)
  return { edge, pushed, canPush, drawer, min, max, width, height }
}

// A deliberate choice differs from automatic reflow. When the requested
// edge can't reserve space, offer to float there rather than move elsewhere.
export function chooseEdge(area: Size, layout: Layout, edge: Edge): Layout {
  const fit = fitSurface(area, edge, layout.push, layout.sizes)
  return { ...layout, edge, push: fit.pushed && fit.edge === edge, inset: { x: 0, y: 0 } }
}

export function surface(root: HTMLElement, viewport: HTMLElement) {
  const side = required(root.querySelector<HTMLButtonElement>('#side'), 'an edge control')
  const dock = required(root.querySelector<HTMLButtonElement>('#dock'), 'a dock control')
  const tuck = root.querySelector<HTMLButtonElement>('#hide')
  const host = required(root.offsetParent, 'a positioned container')
  const priorInset = viewport.style.inset
  root.classList.add('surface')
  viewport.classList.add('surface-viewport')

  const key = 'bench.surface.v1.' + root.id
  let layout = loadLayout(key)
  const area = { width: 0, height: 0 }
  const gutter = { width: 0, height: 0 }
  let rect = place(area, layout)
  type Axis = keyof Size
  type Drag = {
    pointer: number
    target: HTMLElement
    origin: Point
    start: typeof rect
    before: Layout
  }
  let drag: Drag | null = null
  let moved = false
  let suppressed: HTMLElement | null = null

  function save() {
    if (drag) return
    try {
      localStorage.setItem(key, JSON.stringify(layout))
    } catch {
      // The preference stays usable for the lifetime of this surface.
    }
  }

  function draw() {
    rect = place(area, layout)
    const { edge, width, height, pushed, drawer } = rect
    if (root.dataset.edge !== edge) root.dataset.edge = edge
    root.dataset.layout = pushed ? 'push' : 'float'
    root.style.setProperty('--wide', width + 'px')
    root.style.setProperty('--tall', height + 'px')
    root.style.setProperty('--surface-x', rect.x + 'px')
    root.style.setProperty('--surface-y', rect.y + 'px')
    root.style.setProperty('--surface-room', area.height - rect.y + 'px')
    const amount = drawer ? height + gutter.height : width + gutter.width
    viewport.style.inset =
      pushed && root.dataset.mode === 'panel' && !root.hasAttribute('data-tucked')
        ? ['top', 'right', 'bottom', 'left'].map((e) => e === edge ? amount + 'px' : '0px').join(
          ' ',
        )
        : priorInset
    for (const axis of ['width', 'height'] as const) {
      const grip = handles[axis]
      grip.setAttribute('aria-valuemin', String(rect.min[axis]))
      grip.setAttribute('aria-valuemax', String(rect.max[axis]))
      grip.setAttribute('aria-valuenow', String(rect[axis]))
      grip.setAttribute('aria-valuetext', rect[axis] + ' pixels')
    }
    const location = (drawer ? rect.y : rect.x) > 0 ? 'Floating' : 'At ' + edge
    side.ariaLabel = 'Choose panel edge · Drag or use arrows · Ctrl + arrow to snap · ' +
      location + ', ' + rect.left + ' across, ' + rect.top + ' down'
    if (!picker.hidden) updatePicker()
    dock.disabled = !rect.canPush
    dock.ariaPressed = String(pushed)
    dock.title = dock.ariaLabel = !rect.canPush
      ? 'Dock unavailable at this size'
      : pushed
      ? 'Float over the design'
      : 'Dock beside the design'
  }
  function refresh() {
    const margins = getComputedStyle(root)
    gutter.width = Math.ceil(parseFloat(margins.marginLeft) + parseFloat(margins.marginRight))
    gutter.height = Math.ceil(parseFloat(margins.marginTop) + parseFloat(margins.marginBottom))
    const width = Math.max(0, host.clientWidth - gutter.width)
    const height = Math.max(0, host.clientHeight - gutter.height)
    // Pointer deltas belong to the original coordinate space.
    if (area.width !== width || area.height !== height) finish('cancel')
    area.width = width
    area.height = height
    draw()
  }
  const picker = document.createElement('div')
  picker.id = 'surfaceEdges'
  picker.className = 'ob-mist'
  picker.role = 'group'
  picker.ariaLabel = 'Panel edge'
  picker.hidden = true
  root.append(picker)
  side.setAttribute('aria-controls', picker.id)
  side.ariaExpanded = 'false'
  const choices = new Map<Edge, HTMLButtonElement>()
  function destination(edge: Edge) {
    const floats = layout.push && !chooseEdge(area, layout, edge).push
    return {
      id: 'dock.' + edge,
      icon: icons[edge],
      label: (floats ? 'Float at ' : 'Move to ') + edge + ' edge',
    }
  }
  for (const edge of Object.keys(icons) as Edge[]) {
    const button = iconButton(destination(edge))
    button.dataset.dockEdge = edge
    button.onclick = () => {
      if (drag) return
      layout = chooseEdge(area, layout, edge)
      closePicker(true)
      draw()
      save()
    }
    picker.append(button)
    choices.set(edge, button)
  }
  let held = false
  let departure: number | undefined
  const footer = side.closest('footer') ?? side
  const reserved = root.querySelectorAll<HTMLElement>('[data-keep-visible]')
  const anchorChanges = new ResizeObserver(positionPicker)
  function positionPicker() {
    if (picker.hidden) return
    const bounds = root.getBoundingClientRect(), anchor = side.getBoundingClientRect()
    const row = footer.getBoundingClientRect()
    const gap = parseFloat(getComputedStyle(root).getPropertyValue('--ob-gap')) || 5
    const x = anchor.left - bounds.left + (anchor.width - picker.offsetWidth) / 2
    // Clear the entire footer when it wraps. On short screens it may be
    // scrolled to the top, leaving the reachable space below the button.
    let ceiling = row.top
    for (const el of reserved) {
      if (!root.contains(el) || !el.offsetHeight) continue
      ceiling = Math.min(ceiling, el.getBoundingClientRect().top)
    }
    const above = ceiling - bounds.top - gap - picker.offsetHeight
    const below = row.bottom - bounds.top + gap
    const limit = bounds.height - picker.offsetHeight - gap
    const near = anchor.top - bounds.top - gap - picker.offsetHeight
    const top = above >= gap ? above : below <= limit ? below : near
    const left = clamp(x, gap, bounds.width - picker.offsetWidth - gap)
    picker.style.left = left + 'px'
    picker.style.top = clamp(top, gap, limit) + 'px'
  }
  function updatePicker() {
    positionPicker()
    for (const [edge, button] of choices) {
      const action = destination(edge)
      setIconAction(button, action)
      setIconState(button, { pressed: rect.edge === edge && (rect.drawer ? rect.y : rect.x) === 0 })
      button.title = action.label
    }
  }
  function closePicker(restore = false) {
    if (picker.hidden) return
    clearTimeout(departure)
    anchorChanges.disconnect()
    document.removeEventListener('pointerdown', outside, true)
    document.removeEventListener('focusin', outside, true)
    document.removeEventListener('keydown', interrupt, true)
    globalThis.removeEventListener('blur', blur)
    root.removeEventListener('scroll', positionPicker, true)
    held = false
    picker.hidden = true
    side.ariaExpanded = 'false'
    if (restore) side.focus({ preventScroll: true })
  }
  function openPicker(pin: boolean, keyboard: boolean) {
    if (drag || root.dataset.mode !== 'panel' || root.hasAttribute('data-tucked')) return
    clearTimeout(departure)
    held ||= pin
    if (picker.hidden) {
      picker.hidden = false
      side.ariaExpanded = 'true'
      updatePicker()
      anchorChanges.observe(root)
      anchorChanges.observe(footer)
      for (const el of reserved) anchorChanges.observe(el)
      document.addEventListener('pointerdown', outside, true)
      document.addEventListener('focusin', outside, true)
      // Hover can open the picker without moving focus into the surface.
      document.addEventListener('keydown', interrupt, true)
      globalThis.addEventListener('blur', blur)
      root.addEventListener('scroll', positionPicker, true)
    }
    if (keyboard) choices.get(rect.edge)?.focus({ preventScroll: true })
  }
  function leavePicker() {
    if (held || picker.hidden || picker.contains(document.activeElement)) return
    clearTimeout(departure)
    departure = setTimeout(() => closePicker(), 400)
  }
  side.onpointerenter = (e) => {
    if (e.pointerType === 'mouse' && !e.buttons) openPicker(false, false)
  }
  picker.onpointerenter = () => clearTimeout(departure)
  side.onpointerleave = picker.onpointerleave = leavePicker
  picker.addEventListener('focusin', () => {
    clearTimeout(departure)
    held = true
  })
  picker.onkeydown = (e) => {
    if (!Object.hasOwn(arrows, e.key)) return
    choices.get(arrows[e.key as keyof typeof arrows])?.focus({ preventScroll: true })
    e.preventDefault()
    e.stopPropagation()
  }
  function outside(e: Event) {
    if (
      !picker.hidden && e.target instanceof Node && !side.contains(e.target) &&
      !picker.contains(e.target)
    ) closePicker()
  }
  function blur() {
    closePicker()
  }
  side.onclick = (e) => {
    if (drag) return
    if (held) closePicker(true)
    else openPicker(true, e.detail === 0)
  }
  dock.onclick = () => {
    if (drag) return
    layout.push = !layout.push
    draw()
    save()
  }

  function resize(axis: Axis, value?: number) {
    const size = rect.drawer ? layout.sizes.drawer : layout.sizes.sheet
    if (value === undefined) delete size[axis]
    else size[axis] = clamp(Math.round(value), rect.min[axis], rect.max[axis])
    draw()
    save()
  }
  function reposition(start: typeof rect, dx: number, dy: number, snap: number, force = false) {
    const { edge, inset } = move(area, start, dx, dy, snap, force)
    const drawer = edge === 'top' || edge === 'bottom'
    // Preserve the visible rectangle even when leaving a constrained dock.
    const natural = fitSurface(area, edge, false, layout.sizes)
    if (natural.width !== start.width || natural.height !== start.height) {
      layout.sizes[drawer ? 'drawer' : 'sheet'] = { width: start.width, height: start.height }
    }
    layout.edge = edge
    layout.inset = inset
    layout.push = false
    draw()
  }
  function finish(outcome: 'cancel' | 'drag' | 'tap') {
    if (!drag) return
    const { before, target, pointer } = drag
    drag = null
    if (target.hasPointerCapture(pointer)) target.releasePointerCapture(pointer)
    delete root.dataset.resizing
    delete viewport.dataset.resizing
    if (outcome !== 'tap' && (target === side || target === tuck)) suppressed = target
    if (outcome === 'drag') save()
    else {
      layout = before
      draw()
    }
  }
  function gesture(target: HTMLElement, kind: Axis | 'move' | 'inward') {
    target.onpointerdown = (e) => {
      if (drag || e.button !== 0 || !e.isPrimary) return
      moved = false
      suppressed = null
      if (
        kind === 'inward' && (root.dataset.mode !== 'panel' || root.hasAttribute('data-tucked'))
      ) return
      target.setPointerCapture(e.pointerId)
      // The first move can already be inside the sandbox. Route that
      // move here even before it crosses the drag threshold.
      viewport.dataset.resizing = 'pending'
      drag = {
        pointer: e.pointerId,
        target,
        origin: { x: e.clientX, y: e.clientY },
        before: structuredClone(layout),
        start: rect,
      }
    }
    function apply(e: PointerEvent, release: boolean) {
      if (!drag || drag.pointer !== e.pointerId || drag.target !== target) return
      const { start, origin } = drag
      const dx = e.clientX - origin.x
      const dy = e.clientY - origin.y
      const axis = kind === 'inward' ? start.drawer ? 'height' : 'width' : kind
      if (!moved && Math.hypot(dx, dy) < (kind === 'move' || kind === 'inward' ? 4 : 1)) return
      if (!moved) closePicker()
      moved = true
      root.dataset.resizing = viewport.dataset.resizing = axis
      if (axis === 'move') reposition(start, dx, dy, release ? 16 : -1)
      else {
        const sign = start.edge === (axis === 'width' ? 'left' : 'top') ? 1 : -1
        resize(axis, start[axis] + sign * (axis === 'width' ? dx : dy))
      }
    }
    target.onpointermove = (e) => apply(e, false)
    target.onpointerup = (e) => {
      if (drag?.pointer !== e.pointerId) return
      apply(e, true)
      finish(moved ? 'drag' : 'tap')
    }
    target.onpointercancel = target.onlostpointercapture = (e) => {
      if (drag?.pointer === e.pointerId) finish('cancel')
    }
  }
  // Keep the native button for tuck and the two keyboard separators.
  // Pointer capture routes a drag on the button to the inward separator.
  function suppressDragClick(e: MouseEvent) {
    if (suppressed && e.target === suppressed && e.detail) {
      e.stopImmediatePropagation()
      suppressed = null
    }
  }
  // After cancellation the browser may still synthesise a click.
  // Consume it before the palette arms its edge return.
  root.addEventListener('click', suppressDragClick, true)
  if (tuck) gesture(tuck, 'inward')
  gesture(side, 'move')
  side.onkeydown = (e) => {
    if (drag || !Object.hasOwn(arrows, e.key)) return
    closePicker()
    const edge = arrows[e.key as keyof typeof arrows]
    const step = e.ctrlKey ? Math.max(area.width, area.height) : e.shiftKey ? 1 : 12
    const dx = edge === 'left' ? -step : edge === 'right' ? step : 0
    const dy = edge === 'top' ? -step : edge === 'bottom' ? step : 0
    reposition(rect, dx, dy, 0, e.ctrlKey)
    save()
    e.preventDefault()
    e.stopPropagation()
  }
  function separator(axis: Axis) {
    const x = axis === 'width'
    const grip = document.createElement('div')
    grip.className = 'surface-' + axis
    grip.role = 'separator'
    grip.setAttribute('aria-orientation', x ? 'vertical' : 'horizontal')
    grip.ariaLabel = 'Panel ' + axis
    grip.title = 'Drag or use arrows to resize · Double-click to reset'
    grip.tabIndex = 0
    root.append(grip)
    const sign = () => rect.edge === (x ? 'left' : 'top') ? 1 : -1
    gesture(grip, axis)
    grip.ondblclick = () => resize(axis)
    grip.onkeydown = (e) => {
      const step = (e.shiftKey ? 1 : 12) * sign()
      if (e.key === (x ? 'ArrowLeft' : 'ArrowUp')) resize(axis, rect[axis] - step)
      else if (e.key === (x ? 'ArrowRight' : 'ArrowDown')) resize(axis, rect[axis] + step)
      else if (e.key === 'Home') resize(axis, rect.min[axis])
      else if (e.key === 'End') resize(axis, rect.max[axis])
      else if (e.key === 'Enter') resize(axis)
      else return
      e.preventDefault()
      e.stopPropagation()
    }
    return grip
  }
  function interrupt(e: KeyboardEvent) {
    if (e.key !== 'Escape') return
    if (drag) {
      closePicker()
      finish('cancel')
    } else if (!picker.hidden) closePicker(picker.contains(document.activeElement))
    else return
    e.preventDefault()
    e.stopPropagation()
  }
  root.addEventListener('keydown', interrupt, true)
  const handles = { width: separator('width'), height: separator('height') }
  const observer = new ResizeObserver(refresh)
  observer.observe(host)
  const mode = new MutationObserver(() => {
    if (root.dataset.mode !== 'panel' || root.hasAttribute('data-tucked')) {
      closePicker()
      finish('cancel')
    }
    refresh()
  })
  mode.observe(root, { attributes: true, attributeFilter: ['data-mode', 'data-tucked'] })
  refresh()
  return {
    refresh,
    depart: leavePicker,
    dispose() {
      observer.disconnect()
      mode.disconnect()
      closePicker()
      picker.remove()
      side.removeAttribute('aria-controls')
      side.removeAttribute('aria-expanded')
      side.onpointerenter = side.onpointerleave = null
      root.removeEventListener('keydown', interrupt, true)
      finish('cancel')
      side.onclick = dock.onclick = null
      side.onkeydown =
        side.onpointerdown =
        side.onpointermove =
        side.onpointerup =
          null
      side.onpointercancel = side.onlostpointercapture = null
      root.removeEventListener('click', suppressDragClick, true)
      if (tuck) {
        tuck.onpointerdown = tuck.onpointermove = tuck.onpointerup = null
        tuck.onpointercancel = tuck.onlostpointercapture = null
      }
      handles.width.remove()
      handles.height.remove()
      root.classList.remove('surface')
      delete root.dataset.layout
      delete root.dataset.edge
      root.style.removeProperty('--wide')
      root.style.removeProperty('--tall')
      for (const axis of ['x', 'y', 'room']) root.style.removeProperty('--surface-' + axis)
      viewport.style.inset = priorInset
      viewport.classList.remove('surface-viewport')
    },
  }
}
