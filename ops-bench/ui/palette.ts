// The host owns command meanings. One handle and a stable set of buttons
// pass between a palette, a panel and their tucked states without cloning.
type Mode = 'closed' | 'quick' | 'panel'
type Actions = {
  activate: (keyboard: boolean) => void
  close: () => void
  changed: (mode: Mode) => void
  choices?: (id: string, open: boolean) => void
}
export function quickActions(root: HTMLElement, actions: Actions) {
  function need<T extends HTMLElement>(selector: string) {
    const node = root.querySelector<T>(selector)
    if (!node) throw Error('Missing palette element ' + selector)
    return node
  }
  const handle = need<HTMLButtonElement>(':scope > button')
  const tools = need<HTMLElement>('nav')
  const buttons = Array.from(tools.querySelectorAll('button'))
  const passage = need<HTMLElement>('.passage')
  const active = () => root.dataset.mode
  const tucked = () => root.hasAttribute('data-tucked')
  let held = false, trigger: HTMLButtonElement | null = null, menu: HTMLElement | null = null
  let timer: number | undefined
  root.style.setProperty('--actions', String(buttons.length))
  function clearPath() {
    clearTimeout(timer)
    passage.hidden = true
  }
  function dismiss() {
    if (!menu) return false
    clearPath()
    menu.inert = true
    trigger?.setAttribute('aria-expanded', 'false')
    if (trigger) actions.choices?.(trigger.id, false)
    menu = trigger = null
    return true
  }
  function set(mode: Mode, pin = false) {
    dismiss()
    held = pin
    root.dataset.mode = mode
    tools.inert = tucked() || mode === 'closed'
    handle.ariaExpanded = String(!tools.inert)
    actions.changed(mode)
  }
  function fly(button: HTMLButtonElement, keyboard: boolean) {
    if (active() !== 'quick' || tucked()) return
    if (trigger !== button) {
      dismiss()
      const id = button.getAttribute('aria-controls')
      if (!id) return
      menu = need('#' + id)
      trigger = button
      trigger.setAttribute('aria-expanded', 'true')
      menu.inert = false
      actions.choices?.(button.id, true)
    }
    if (keyboard) menu?.querySelector<HTMLButtonElement>('button:enabled')?.focus()
  }
  function aim(e: PointerEvent) {
    if (!menu || e.currentTarget !== trigger || e.pointerType !== 'mouse') return
    clearTimeout(timer)
    passage.hidden = false
    const edge = passage.getBoundingClientRect()
    const target = menu.getBoundingClientRect()
    const x = e.clientX - edge.left, y = e.clientY - edge.top
    // The menu is still sliding. Use its settled edge. Do not catch
    // clicks on the button itself, or penalise a vertical move.
    const left = root.dataset.edge === 'left'
    const side = menu.offsetLeft - passage.offsetLeft + (left ? 1 : menu.offsetWidth - 1)
    passage.style.clipPath = 'polygon(' + (x + (left ? 1 : -1)) + 'px ' + y + 'px,' + side + 'px ' +
      (target.top - edge.top - 3) + 'px,' + side + 'px ' + (target.bottom - edge.top + 3) + 'px)'
  }
  function leave() {
    if (!held && active() === 'quick' && !tucked()) set('closed')
  }
  passage.onpointerenter = () => {
    clearTimeout(timer)
    timer = setTimeout(() => {
      dismiss()
      if (!root.matches(':hover')) leave()
    }, 400)
  }
  buttons.forEach((button, i) => {
    button.style.setProperty('--index', String(i))
    button.onpointerenter = (e) => {
      if (e.pointerType !== 'mouse') return
      fly(button, false)
      aim(e)
    }
    const id = button.getAttribute('aria-controls')
    if (id) {
      need('#' + id).style.setProperty('--index', String(i))
      button.setAttribute('aria-expanded', 'false')
      button.onpointermove = aim
    }
  })
  const forward = () => root.dataset.edge === 'left' ? 'ArrowRight' : 'ArrowLeft'
  for (const item of root.querySelectorAll<HTMLElement>('.flyout')) {
    item.onpointerenter = clearPath
    item.onkeydown = (e) => {
      if (
        e.key === 'Escape' || (e.key === (forward() === 'ArrowLeft' ? 'ArrowRight' : 'ArrowLeft') &&
          (!item.hasAttribute('data-horizontal') ||
            (forward() === 'ArrowLeft' ? item.lastElementChild : item.firstElementChild) ===
              e.target))
      ) {
        const from = trigger
        from?.focus()
        if (e.key === 'Escape' || !from?.hasAttribute('data-pair')) dismiss()
      } else if (
        !navigate(e, Array.from(item.querySelectorAll<HTMLButtonElement>('button:enabled')))
      ) {
        return
      }
      e.stopPropagation()
      e.preventDefault()
    }
  }
  function navigate(e: KeyboardEvent, items: HTMLButtonElement[]) {
    const index = items.findIndex((item) => item === e.target)
    if (index < 0) return false
    const step = new Map([['ArrowDown', 1], ['ArrowRight', 1], ['ArrowUp', -1], ['ArrowLeft', -1]])
      .get(
        e.key,
      )
    if (!step) return false
    items[(items.length + index + step) % items.length]?.focus()
    return true
  }
  tools.onkeydown = (e) => {
    if (
      active() === 'quick' && e.key === forward() && e.target instanceof HTMLButtonElement &&
      e.target.hasAttribute('aria-controls')
    ) {
      fly(e.target, true)
    } else if (
      navigate(
        e,
        buttons.filter((b) => b.getClientRects().length > 0).sort((a, b) => {
          const r = a.getBoundingClientRect(), s = b.getBoundingClientRect()
          return active() === 'quick' ? r.top - s.top : r.left - s.left
        }),
      )
    ) {
      if (document.activeElement !== trigger) dismiss()
    } else return
    e.preventDefault()
  }
  handle.onclick = (e) => {
    if (tucked()) actions.activate(e.detail === 0)
    else if (active() === 'panel') actions.close()
    else if (held) set('closed')
    else actions.activate(e.detail === 0)
  }
  // Sliding the rail past a stationary pointer generates boundary
  // crossings. Only an actual pointer move over the edge reveals it.
  // A click remains over the moving edge. Rearm hover only after a
  // departure, including crossing into a design's independent document.
  let suppressEdge = false
  root.addEventListener('click', (e) => {
    if (e.detail && !tucked() && (e.target as Element).closest('#hide')) suppressEdge = true
  }, true)
  function rearm(e: PointerEvent) {
    if (!suppressEdge) return
    const edge = root.dataset.edge
    const distance = edge === 'left'
      ? e.clientX
      : edge === 'top'
      ? e.clientY
      : edge === 'bottom'
      ? innerHeight - e.clientY
      : innerWidth - e.clientX
    if (distance > 24) suppressEdge = false
  }
  document.addEventListener('pointerover', rearm, true)
  document.addEventListener('pointermove', rearm, true)
  root.onpointermove = (e) => {
    if (e.pointerType !== 'mouse' || e.buttons) return
    if (tucked()) {
      const vertical = root.dataset.edge === 'top' || root.dataset.edge === 'bottom'
      // An iframe can own every intermediate pointer event.
      if (suppressEdge && Math.abs(vertical ? e.movementY : e.movementX) < 24) return
      suppressEdge = false
      actions.activate(false)
    } else if (active() === 'closed' && handle.contains(e.target as Node)) set('quick')
  }
  handle.onpointerenter = dismiss
  root.onpointerleave = () => {
    const focused = document.activeElement
    if (!focused?.matches(':focus-visible') || !(menu?.contains(focused) || focused === trigger)) {
      dismiss()
    }
    leave()
  }
  root.addEventListener('focusin', (e) => {
    if (!(e.target instanceof HTMLElement)) return
    if (active() === 'quick' && e.target !== handle && e.target.matches(':focus-visible')) {
      held = true
    }
    if (menu && !menu.contains(e.target) && e.target !== trigger) dismiss()
    if (
      e.target instanceof HTMLButtonElement && e.target.hasAttribute('data-pair') &&
      e.target.matches(':focus-visible')
    ) fly(e.target, false)
  })
  function outside() {
    if (active() === 'quick' && !tucked()) set('closed')
  }
  addEventListener('blur', outside)
  document.addEventListener('focusin', (e) => {
    if (e.target instanceof Node && !root.contains(e.target)) outside()
  })
  addEventListener('resize', dismiss)
  return { set, dismiss, fly }
}
