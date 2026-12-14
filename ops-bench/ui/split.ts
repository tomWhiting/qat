// A ratio describes flexible space. Padding, borders, the grip and fixed
// siblings stay outside that budget, even when the container changes size.
function contentHeight(el: HTMLElement) {
  const style = getComputedStyle(el)
  return el.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom)
}

/** Two adjacent panes in a flex column. The host controls visibility. */
export function split(first: HTMLElement, second: HTMLElement) {
  const min = 20, max = 80
  let share = 50
  let drag: { id: number; y: number; start: number; span: number } | null = null
  const doc = first.ownerDocument
  const grip = doc.createElement('div')
  grip.className = 'split-divider'
  grip.tabIndex = 0
  grip.role = 'separator'
  grip.ariaLabel = first.ariaLabel || 'Upper pane'
  if (first.id) grip.setAttribute('aria-controls', first.id)
  grip.setAttribute('aria-orientation', 'horizontal')
  grip.setAttribute('aria-valuemin', String(min))
  grip.setAttribute('aria-valuemax', String(max))
  grip.title = 'Drag or use arrows to resize · Escape to cancel drag · Double-click to reset'

  function resize(value: number) {
    share = Math.min(max, Math.max(min, Math.round(value)))
    first.style.setProperty('--ob-split-share', String(share))
    second.style.setProperty('--ob-split-share', String(100 - share))
    grip.setAttribute('aria-valuenow', String(share))
    grip.setAttribute('aria-valuetext', share + '% of available space')
  }
  function preview(e: PointerEvent) {
    if (drag?.id === e.pointerId) resize(drag.start + (e.clientY - drag.y) * 100 / drag.span)
  }
  function finish(commit: boolean) {
    if (!drag) return
    const { id, start } = drag
    // Release may itself report lost capture. A completed gesture must
    // never be rolled back by that notification.
    drag = null
    doc.removeEventListener('keydown', interrupt, true)
    doc.defaultView?.removeEventListener('blur', cancel)
    delete grip.dataset.dragging
    if (grip.hasPointerCapture(id)) grip.releasePointerCapture(id)
    if (!commit) resize(start)
  }
  function cancel() {
    finish(false)
  }
  function interrupt(e: KeyboardEvent) {
    if (!drag || e.key !== 'Escape') return
    e.preventDefault()
    e.stopPropagation()
    cancel()
  }
  grip.onpointerdown = (e) => {
    if (drag || e.button !== 0 || !e.isPrimary) return
    const span = contentHeight(first) + contentHeight(second)
    if (span <= 0) return
    grip.setPointerCapture(e.pointerId)
    drag = { id: e.pointerId, y: e.clientY, start: share, span }
    grip.dataset.dragging = ''
    // Touch can leave focus on the previous control until release. Keys
    // in a child frame won't reach this document's capture listener.
    doc.addEventListener('keydown', interrupt, true)
    doc.defaultView?.addEventListener('blur', cancel)
    if (doc.activeElement?.localName === 'iframe') grip.focus({ preventScroll: true })
  }
  grip.onpointermove = preview
  grip.onpointerup = (e) => {
    if (drag?.id !== e.pointerId) return
    preview(e)
    finish(true)
  }
  grip.onpointercancel = (e) => {
    if (drag?.id !== e.pointerId) return
    e.stopPropagation()
    cancel()
  }
  grip.onlostpointercapture = (e) => {
    if (drag?.id === e.pointerId) cancel()
  }
  grip.ondblclick = () => resize(50)
  grip.onkeydown = (e) => {
    const step = e.shiftKey ? 1 : 5
    if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') resize(share - step)
    else if (e.key === 'ArrowDown' || e.key === 'ArrowRight') resize(share + step)
    else if (e.key === 'Home') resize(min)
    else if (e.key === 'End') resize(max)
    else if (e.key === 'Enter') resize(50)
    else return
    e.preventDefault()
    e.stopPropagation()
  }

  function show(enabled: boolean) {
    if (!enabled) cancel()
    if (enabled === !!grip.parentNode) return
    if (enabled && first.nextElementSibling !== second) throw Error('Split panes must be adjacent')
    for (const pane of [first, second]) {
      pane.classList.toggle('split-pane', enabled)
      if (!enabled) pane.style.removeProperty('--ob-split-share')
    }
    if (enabled) {
      first.after(grip)
      resize(share)
    } else grip.remove()
  }
  return { show, cancel }
}
