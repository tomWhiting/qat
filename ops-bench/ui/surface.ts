// Geometry is independent of panel contents and of the actions in its rail.
type Edge = 'right' | 'left' | 'bottom' | 'top'
type Size = { width: number; height: number }
type Preference = { sheet: Partial<Size>; drawer: Partial<Size> }
const after: Record<Edge, Edge> = { right: 'left', left: 'bottom', bottom: 'top', top: 'right' }

function clamp(value: number, min: number, max: number) {
  return Math.max(min, Math.min(value, max))
}
function required<T>(element: T | null, description: string) {
  if (!element) throw Error('Surface needs ' + description)
  return element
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

export function surface(root: HTMLElement, viewport: HTMLElement) {
  const side = required(root.querySelector<HTMLButtonElement>('#side'), 'an edge control')
  const dock = required(root.querySelector<HTMLButtonElement>('#dock'), 'a dock control')
  const host = required(root.offsetParent, 'a positioned container')
  const priorInset = viewport.style.inset
  root.classList.add('surface')
  viewport.classList.add('surface-viewport')

  let requested: Edge = 'right'
  let push = false
  const sizes: Preference = { sheet: {}, drawer: {} }
  const area = { width: 0, height: 0 }
  const gutter = { width: 0, height: 0 }
  let rect = fitSurface(area, requested, push, sizes)
  type Axis = keyof Size
  type Drag = { pointer: number; axis: Axis; from: number; start: number }
  let drag: Drag | null = null

  function draw() {
    rect = fitSurface(area, requested, push, sizes)
    const { edge, width, height, pushed, drawer } = rect
    root.dataset.edge = edge
    root.dataset.layout = pushed ? 'push' : 'float'
    root.style.setProperty('--wide', width + 'px')
    root.style.setProperty('--tall', height + 'px')
    const amount = drawer ? height + gutter.height : width + gutter.width
    viewport.style.inset = pushed && root.dataset.mode === 'panel' && !root.hasAttribute('data-tucked')
      ? ['top', 'right', 'bottom', 'left'].map((e) => e === edge ? amount + 'px' : '0px').join(' ')
      : priorInset
    for (const axis of ['width', 'height'] as const) {
      const grip = handles[axis]
      grip.setAttribute('aria-valuemin', String(rect.min[axis]))
      grip.setAttribute('aria-valuemax', String(rect.max[axis]))
      grip.setAttribute('aria-valuenow', String(rect[axis]))
      grip.setAttribute('aria-valuetext', rect[axis] + ' pixels')
    }
  }
  function refresh() {
    const margins = getComputedStyle(root)
    gutter.width = Math.ceil(parseFloat(margins.marginLeft) + parseFloat(margins.marginRight))
    gutter.height = Math.ceil(parseFloat(margins.marginTop) + parseFloat(margins.marginBottom))
    area.width = Math.max(0, host.clientWidth - gutter.width)
    area.height = Math.max(0, host.clientHeight - gutter.height)
    draw()
    side.title = side.ariaLabel = 'Panel at ' + rect.edge + ' · Move to ' + next()
    dock.disabled = !rect.canPush
    dock.ariaPressed = String(rect.pushed)
    dock.title = dock.ariaLabel = !rect.canPush
      ? 'Dock unavailable at this size'
      : rect.pushed
      ? 'Float over the design'
      : 'Dock beside the design'
  }
  function next(): Edge {
    return fitSurface(area, after[rect.edge], push, sizes).edge
  }
  side.onclick = () => {
    requested = next()
    refresh()
  }
  dock.onclick = () => {
    push = !push
    refresh()
  }

  function resize(axis: Axis, value?: number) {
    const size = rect.drawer ? sizes.drawer : sizes.sheet
    if (value === undefined) delete size[axis]
    else size[axis] = clamp(Math.round(value), rect.min[axis], rect.max[axis])
    draw()
  }
  function finish() {
    drag = null
    delete root.dataset.resizing
    delete viewport.dataset.resizing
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
    const at = (e: PointerEvent) => x ? e.clientX : e.clientY
    grip.onpointerdown = (e) => {
      if (drag || e.button !== 0) return
      grip.setPointerCapture(e.pointerId)
      drag = { pointer: e.pointerId, axis, from: at(e), start: rect[axis] }
      root.dataset.resizing = viewport.dataset.resizing = axis
    }
    grip.onpointermove = (e) => {
      if (drag?.pointer === e.pointerId && drag.axis === axis) {
        resize(axis, drag.start + sign() * (at(e) - drag.from))
      }
    }
    grip.onlostpointercapture = (e) => {
      if (drag?.pointer === e.pointerId) finish()
    }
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
  const handles = { width: separator('width'), height: separator('height') }
  const observer = new ResizeObserver(refresh)
  observer.observe(host)
  const mode = new MutationObserver(refresh)
  mode.observe(root, { attributes: true, attributeFilter: ['data-mode', 'data-tucked'] })
  refresh()
  return {
    refresh,
    dispose() {
      observer.disconnect()
      mode.disconnect()
      finish()
      side.onclick = dock.onclick = null
      handles.width.remove()
      handles.height.remove()
      root.classList.remove('surface')
      delete root.dataset.layout
      delete root.dataset.edge
      root.style.removeProperty('--wide')
      root.style.removeProperty('--tall')
      viewport.style.inset = priorInset
      viewport.classList.remove('surface-viewport')
    },
  }
}
