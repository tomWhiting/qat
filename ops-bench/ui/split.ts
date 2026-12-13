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
  const grip = first.ownerDocument.createElement('div')
  grip.className = 'split-divider'
  grip.tabIndex = 0
  grip.role = 'separator'
  grip.ariaLabel = first.ariaLabel || 'Upper pane'
  if (first.id) grip.setAttribute('aria-controls', first.id)
  grip.setAttribute('aria-orientation', 'horizontal')
  grip.setAttribute('aria-valuemin', String(min))
  grip.setAttribute('aria-valuemax', String(max))
  grip.title = 'Drag or use arrows to resize · Double-click to reset'

  function resize(value: number) {
    share = Math.min(max, Math.max(min, Math.round(value)))
    first.style.setProperty('--ob-split-share', String(share))
    second.style.setProperty('--ob-split-share', String(100 - share))
    grip.setAttribute('aria-valuenow', String(share))
    grip.setAttribute('aria-valuetext', share + '% of available space')
  }
  grip.onpointerdown = (e) => {
    if (drag || e.button !== 0) return
    const span = contentHeight(first) + contentHeight(second)
    if (span <= 0) return
    grip.setPointerCapture(e.pointerId)
    drag = { id: e.pointerId, y: e.clientY, start: share, span }
  }
  grip.onpointermove = (e) => {
    if (drag?.id === e.pointerId) resize(drag.start + (e.clientY - drag.y) * 100 / drag.span)
  }
  grip.onlostpointercapture = (e) => {
    if (drag?.id === e.pointerId) drag = null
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
    if (enabled === !!grip.parentNode) return
    if (enabled && first.nextElementSibling !== second) throw Error('Split panes must be adjacent')
    for (const pane of [first, second]) {
      pane.classList.toggle('split-pane', enabled)
      if (!enabled) pane.style.removeProperty('--ob-split-share')
    }
    if (enabled) {
      first.after(grip)
      resize(share)
    } else {
      if (drag && grip.hasPointerCapture(drag.id)) grip.releasePointerCapture(drag.id)
      drag = null
      grip.remove()
    }
  }
  return { show }
}
