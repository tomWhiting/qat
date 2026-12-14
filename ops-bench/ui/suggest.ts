import { glyph } from './glyph.ts'

/** A visual suggestion. `border: false` proposes removing the border. */
export type Change = { width?: number; height?: number; border?: boolean }
/** Rounded CSS pixels as rendered before any preview. */
export type Metrics = { width: number; height: number; border: boolean }
export type Target = { id: string; label: string } & Metrics

export interface SuggestHost {
  /** The current marked element as measured in the frame, if any. */
  target(): Target | null
  /** Forward to `preview` in the frame. `null` restores the original. */
  preview(change: Change | null): void
  /** Insert cited text into the current draft. */
  add(note: string): void
}

// The room injects this function alone into the proposal's sandbox. It keeps
// one reversible inline preview and never edits the proposal's source.
export function preview(element: Element | null, change: Change | null): Metrics | null {
  const slot = Symbol.for('ops-bench.suggest.preview')
  const store = globalThis as unknown as Record<
    symbol,
    { el: Element; style: string | null } | undefined
  >
  const prior = store[slot]
  if (prior) {
    if (prior.style === null) prior.el.removeAttribute('style')
    else prior.el.setAttribute('style', prior.style)
    store[slot] = undefined
  }
  if (!(element instanceof HTMLElement || element instanceof SVGElement)) return null
  const box = element.getBoundingClientRect()
  const computed = getComputedStyle(element)
  const border = ['top', 'right', 'bottom', 'left'].some((side) =>
    computed.getPropertyValue('border-' + side + '-style') !== 'none' &&
    parseFloat(computed.getPropertyValue('border-' + side + '-width')) > 0
  )
  const metrics = { width: Math.round(box.width), height: Math.round(box.height), border }
  if (!change) return metrics
  store[slot] = { el: element, style: element.getAttribute('style') }
  const style = element.style
  const size = (axis: 'width' | 'height', value: number) => {
    style.setProperty('box-sizing', 'border-box', 'important')
    style.setProperty(axis, Math.max(1, Math.round(value)) + 'px', 'important')
    style.setProperty('min-' + axis, '0', 'important')
    style.setProperty('max-' + axis, 'none', 'important')
  }
  if (change.width !== undefined) size('width', change.width)
  if (change.height !== undefined) size('height', change.height)
  if (change.border === false) style.setProperty('border', 'none', 'important')
  return metrics
}

const STEP = 1, LARGE = 10, LIMIT = 4096

function same(a: Change, b: Change) {
  return a.width === b.width && a.height === b.height && a.border === b.border
}

function empty(change: Change) {
  return change.width === undefined && change.height === undefined && change.border === undefined
}

/** Describe only what differs from the measured original. */
export function describe(target: Target, change: Change): string {
  const parts: string[] = []
  if (change.width !== undefined && change.width !== target.width) {
    parts.push('width ' + target.width + ' → ' + change.width + ' px')
  }
  if (change.height !== undefined && change.height !== target.height) {
    parts.push('height ' + target.height + ' → ' + change.height + ' px')
  }
  if (change.border === false && target.border) parts.push('remove border')
  // The host appends the citation, so the raw mark ID stays out of the words.
  return parts.length ? 'Suggest ' + parts.join(', ') : ''
}

/**
 * Mount reversible suggestion controls for the marked element. Nothing is
 * sent until Cite. Returns a disposer that restores the frame preview.
 */
export function propose(root: HTMLElement, host: SuggestHost): () => void {
  const box = document.createElement('div')
  box.className = 'ob-suggest'
  box.setAttribute('role', 'group')
  box.setAttribute('aria-label', 'Suggest a visual change')
  box.innerHTML =
    '<div class="ob-suggest-pad" tabindex="0" role="group" aria-roledescription="size pad">' +
    '<span class="ob-suggest-grip" aria-hidden="true"></span></div>' +
    '<output class="ob-suggest-size" aria-live="polite"></output>' +
    '<button type="button" class="ob-suggest-border" data-icon="side"></button>' +
    '<button type="button" class="ob-suggest-undo" data-icon="back" aria-label="Undo"></button>' +
    '<button type="button" class="ob-suggest-cite" data-icon="write"></button>'
  const pad = box.querySelector<HTMLElement>('.ob-suggest-pad')!
  const size = box.querySelector<HTMLOutputElement>('.ob-suggest-size')!
  const borderButton = box.querySelector<HTMLButtonElement>('.ob-suggest-border')!
  const undoButton = box.querySelector<HTMLButtonElement>('.ob-suggest-undo')!
  const citeButton = box.querySelector<HTMLButtonElement>('.ob-suggest-cite')!
  for (const button of [borderButton, undoButton, citeButton]) {
    button.insertAdjacentHTML('afterbegin', glyph(button.dataset.icon ?? ''))
  }
  root.append(box)

  let current: Change = {}
  let past: Change[] = []
  let marked: string | null = null
  let drag: { id: number; x: number; y: number; width: number; height: number } | null = null

  function target(): Target | null {
    const found = host.target()
    if ((found?.id ?? null) !== marked) {
      // A different mark starts a fresh suggestion and restores the old one.
      if (marked !== null) host.preview(null)
      marked = found?.id ?? null
      current = {}
      past = []
    }
    return found
  }

  function show() {
    const found = target()
    box.toggleAttribute('data-empty', !found)
    for (const control of [pad, borderButton, citeButton]) {
      control.toggleAttribute('aria-disabled', !found)
    }
    if (!found) {
      size.value = 'Mark an element to suggest a change'
      pad.setAttribute('aria-label', 'Size pad unavailable without a mark')
      undoButton.disabled = true
      citeButton.setAttribute('aria-label', 'Cite suggestion')
      return
    }
    const width = current.width ?? found.width, height = current.height ?? found.height
    const removed = current.border === false
    size.value = width + ' × ' + height
    size.toggleAttribute(
      'data-changed',
      current.width !== undefined || current.height !== undefined,
    )
    pad.setAttribute(
      'aria-label',
      'Size of ' + found.label + ': ' + width + ' by ' + height +
        ' pixels. Arrows adjust by 1, Shift by 10. Drag to resize.',
    )
    borderButton.disabled = !found.border
    borderButton.setAttribute('aria-pressed', String(removed))
    borderButton.setAttribute('aria-label', removed ? 'Keep border' : 'Remove border')
    undoButton.disabled = past.length === 0
    const note = describe(found, current)
    citeButton.disabled = !note
    citeButton.setAttribute('aria-label', note ? 'Cite in draft: ' + note : 'Nothing to cite yet')
  }

  function apply(next: Change, remember: boolean) {
    if (same(next, current)) return
    if (remember) past.push(current)
    current = next
    host.preview(empty(current) ? null : current)
    show()
  }

  function resize(found: Target, width: number, height: number, remember: boolean) {
    const clamp = (value: number) => Math.min(LIMIT, Math.max(1, Math.round(value)))
    const next: Change = { ...current }
    const w = clamp(width), h = clamp(height)
    if (w === found.width) delete next.width
    else next.width = w
    if (h === found.height) delete next.height
    else next.height = h
    apply(next, remember)
  }

  function undo() {
    const previous = past.pop()
    if (!previous) return
    current = previous
    host.preview(empty(current) ? null : current)
    show()
  }

  function onKey(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && !event.altKey && event.key.toLowerCase() === 'z') {
      event.preventDefault()
      undo()
      return
    }
    if (event.target !== pad || event.altKey || event.metaKey || event.ctrlKey) return
    const found = target()
    if (!found) return
    const step = event.shiftKey ? LARGE : STEP
    const delta =
      { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[
        event.key
      ]
    if (!delta) return
    event.preventDefault()
    const [dx = 0, dy = 0] = delta
    resize(
      found,
      (current.width ?? found.width) + dx,
      (current.height ?? found.height) + dy,
      !event.repeat,
    )
  }

  function onDown(event: PointerEvent) {
    const found = target()
    if (!found || event.button !== 0 || drag) return
    event.preventDefault()
    pad.setPointerCapture(event.pointerId)
    pad.focus({ preventScroll: true })
    past.push(current)
    drag = {
      id: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      width: current.width ?? found.width,
      height: current.height ?? found.height,
    }
    box.setAttribute('data-dragging', '')
  }

  function onMove(event: PointerEvent) {
    const found = drag && event.pointerId === drag.id ? target() : null
    if (!drag || !found) return
    resize(found, drag.width + event.clientX - drag.x, drag.height + event.clientY - drag.y, false)
  }

  function onUp(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.id) return
    drag = null
    box.removeAttribute('data-dragging')
    if (pad.hasPointerCapture(event.pointerId)) pad.releasePointerCapture(event.pointerId)
    // A click without movement leaves nothing to undo.
    const last = past[past.length - 1]
    if (last && same(last, current)) past.pop()
    show()
  }

  function onClick(event: MouseEvent) {
    const button = (event.target as Element | null)?.closest('button')
    if (!button || button.disabled) return
    const found = target()
    if (!found) return
    if (button === borderButton) {
      const next: Change = { ...current }
      if (current.border === false) delete next.border
      else next.border = false
      apply(next, true)
    } else if (button === undoButton) {
      undo()
    } else if (button === citeButton) {
      const note = describe(found, current)
      if (!note) return
      host.add(note)
      current = {}
      past = []
      host.preview(null)
      show()
      pad.focus({ preventScroll: true })
    }
  }

  box.addEventListener('keydown', onKey)
  box.addEventListener('click', onClick)
  pad.addEventListener('pointerdown', onDown)
  pad.addEventListener('pointermove', onMove)
  pad.addEventListener('pointerup', onUp)
  pad.addEventListener('pointercancel', onUp)
  pad.addEventListener('focus', show)
  show()

  return () => {
    box.removeEventListener('keydown', onKey)
    box.removeEventListener('click', onClick)
    pad.removeEventListener('pointerdown', onDown)
    pad.removeEventListener('pointermove', onMove)
    pad.removeEventListener('pointerup', onUp)
    pad.removeEventListener('pointercancel', onUp)
    pad.removeEventListener('focus', show)
    if (marked !== null) host.preview(null)
    box.remove()
  }
}
