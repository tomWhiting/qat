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
  const row = buttons.filter((b) => b.hasAttribute('data-tool'))
  const destinations = buttons.filter((b) => !b.hasAttribute('data-tool'))
  const passage = need<HTMLElement>('.passage')
  const active = () => root.dataset.mode
  const tucked = () => root.hasAttribute('data-tucked')
  const composing = () => document.querySelector('#quick[data-toolbar]') !== null
  let held = false, pinned = false
  let suppressedAt = 0, returnAt = 0
  let trigger: HTMLButtonElement | null = null, menu: HTMLElement | null = null
  let transit: number | undefined, departure: number | undefined
  root.style.setProperty('--actions', String(destinations.length))
  function clearPath() {
    clearTimeout(transit)
    passage.hidden = true
  }
  function keyboardChoice() {
    const focus = document.activeElement
    return focus?.matches(':focus-visible') && (menu?.contains(focus) || focus === trigger)
  }
  function dismiss() {
    if (!menu) return false
    clearPath()
    pinned = false
    menu.inert = true
    trigger?.setAttribute('aria-expanded', 'false')
    if (trigger) actions.choices?.(trigger.id, false)
    menu = trigger = null
    return true
  }
  function set(mode: Mode, pin = false) {
    clearTimeout(departure)
    if (!tucked()) suppressedAt = 0
    // Tucking suspends the same choices, including the host's current
    // level and parked focus. Do not reset the stack on restoration.
    if (pinned && menu && mode === 'quick') {
      clearPath()
      menu.inert = tucked()
      trigger?.setAttribute('aria-expanded', String(!tucked()))
    } else dismiss()
    held = mode === 'quick' && (pin || pinned)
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
    if (keyboard) {
      clearPath()
      menu?.querySelector<HTMLButtonElement>('button:enabled')?.focus()
    }
  }
  function holdOpen() {
    if (active() !== 'quick' || tucked()) return
    clearTimeout(departure)
    held = true
  }
  function hold(button: HTMLButtonElement, keyboard: boolean) {
    if (active() !== 'quick' || tucked()) return
    holdOpen()
    if (pinned && trigger === button) {
      dismiss()
      if (keyboard) button.focus()
      return
    }
    fly(button, keyboard)
    pinned = trigger === button
    clearPath()
  }
  function aim(e: PointerEvent) {
    if (pinned || !menu || e.currentTarget !== trigger || e.pointerType !== 'mouse') return
    if (keyboardChoice()) return
    clearTimeout(transit)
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
    clearTimeout(transit)
    transit = setTimeout(() => {
      dismiss()
      if (!root.matches(':hover')) leave()
    }, 400)
  }
  buttons.forEach((button) => {
    const i = destinations.indexOf(button)
    button.style.setProperty('--index', String(i))
    button.onpointerenter = (e) => {
      // Hover is only a preview. A held menu, keyboard choice or inline
      // composer yields to an explicit command, never a crossing pointer.
      if (e.pointerType !== 'mouse' || pinned || keyboardChoice() || composing()) return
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
      const available = Array.from(item.querySelectorAll<HTMLButtonElement>('button:enabled'))
      const nearest = forward() === 'ArrowLeft' ? available.at(-1) : available[0]
      if (
        e.key === 'Escape' || (e.key === (forward() === 'ArrowLeft' ? 'ArrowRight' : 'ArrowLeft') &&
          (!item.hasAttribute('data-horizontal') || nearest === e.target))
      ) {
        const from = trigger
        from?.focus()
        if (e.key === 'Escape' || !from?.hasAttribute('data-pair')) dismiss()
      } else if (!navigate(e, available)) {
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
  // Inward from the launcher or its nearest destination visits the tools.
  // The reverse journey returns to the same control, even on a left dock.
  let fromRow = handle
  function across(e: KeyboardEvent) {
    if (active() !== 'quick' || tools.inert || !(e.target instanceof HTMLButtonElement)) {
      return false
    }
    const first = row[0], nearest = destinations.at(-1)
    if (!first || !nearest) return false
    const index = row.indexOf(e.target)
    if (index < 0) {
      if (e.key !== forward() || (e.target !== nearest && e.target !== handle)) return false
      fromRow = e.target
      dismiss()
      first.focus()
    } else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      const next = index + (e.key === forward() ? 1 : -1)
      if (next < 0) fromRow.focus()
      else row[next]?.focus()
    } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      const vertical = root.dataset.edge === 'top' ? 'ArrowDown' : 'ArrowUp'
      ;(e.key === vertical ? nearest : handle).focus()
    } else return false
    e.preventDefault()
    return true
  }
  handle.onkeydown = (e) => {
    across(e)
  }
  tools.onkeydown = (e) => {
    if (across(e)) return
    if (
      active() === 'quick' && e.key === forward() && e.target instanceof HTMLButtonElement &&
      e.target.hasAttribute('aria-controls')
    ) {
      fly(e.target, true)
    } else if (
      navigate(
        e,
        destinations.filter((b) => b.getClientRects().length > 0).sort((a, b) => {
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
  root.addEventListener('click', (e) => {
    if (e.detail && !tucked() && (e.target as Element).closest('#hide')) {
      suppressedAt = performance.timeOrigin + e.timeStamp
      returnAt = 0
    }
    // A tap need not focus its button. Release before the next command
    // runs, without stealing a repeat activation from hold().
    if (e.target instanceof Node && tools.contains(e.target) && !trigger?.contains(e.target)) {
      dismiss()
    }
  }, true)
  function leftEdge(departedAt: number) {
    // The frame and host have different time origins. Order their actual
    // moves, not the arrival of the frame's asynchronous notification.
    if (!suppressedAt || !Number.isFinite(departedAt) || departedAt < suppressedAt) return
    suppressedAt = 0
    if (returnAt > departedAt && tucked() && root.matches(':hover')) actions.activate(false)
  }
  function rearm(e: PointerEvent) {
    if (!suppressedAt) return
    const edge = root.dataset.edge
    const distance = edge === 'left'
      ? e.clientX
      : edge === 'top'
      ? e.clientY
      : edge === 'bottom'
      ? innerHeight - e.clientY
      : innerWidth - e.clientX
    if (distance > 24) suppressedAt = 0
  }
  document.addEventListener('pointerover', rearm, true)
  document.addEventListener('pointermove', rearm, true)
  root.onpointermove = (e) => {
    if (e.pointerType !== 'mouse' || e.buttons) return
    if (tucked()) {
      const vertical = root.dataset.edge === 'top' || root.dataset.edge === 'bottom'
      // An iframe can own every intermediate pointer event.
      if (suppressedAt && Math.abs(vertical ? e.movementY : e.movementX) < 24) {
        returnAt = performance.timeOrigin + e.timeStamp
        return
      }
      suppressedAt = 0
      actions.activate(false)
    } else if (active() === 'closed' && handle.contains(e.target as Node)) set('quick')
  }
  handle.onpointerenter = (e) => {
    if (e.pointerType !== 'mouse' || tucked()) return
    if (active() === 'closed') set('quick')
    else if (!pinned && !keyboardChoice()) dismiss()
  }
  function resume() {
    clearTimeout(departure)
  }
  root.onpointerenter = resume
  function depart() {
    if (pinned || tucked() || active() !== 'quick') return
    // Allow a brief overshoot beyond a menu or the edge of the rail.
    // A direct move to another button still switches immediately.
    clearTimeout(departure)
    departure = setTimeout(() => {
      if (pinned || keyboardChoice()) return
      dismiss()
      leave()
    }, 200)
  }
  root.onpointerleave = (e) => {
    // A lifted finger ends every tap. Only mouse previews need leave grace.
    if (e.pointerType === 'mouse') depart()
  }
  root.addEventListener('focusin', (e) => {
    if (!(e.target instanceof HTMLElement)) return
    if (active() === 'quick' && e.target !== handle && e.target.matches(':focus-visible')) {
      clearPath()
      held = true
    }
    if (menu && !menu.contains(e.target) && e.target !== trigger && e.target.id !== 'hide') {
      dismiss()
    }
    if (
      e.target instanceof HTMLButtonElement && e.target.hasAttribute('data-pair') &&
      e.target.matches(':focus-visible') && !composing()
    ) fly(e.target, false)
  })
  function outside() {
    if (active() === 'quick' && !tucked()) set('closed')
  }
  addEventListener('blur', outside)
  document.addEventListener('focusin', (e) => {
    if (!(e.target instanceof Element) || root.contains(e.target)) return
    if (e.target.closest('#quick')) {
      holdOpen()
      dismiss()
    } else outside()
  })
  const focusedPair = () =>
    trigger?.hasAttribute('data-pair') &&
    (trigger === document.activeElement || menu?.contains(document.activeElement))
  addEventListener('resize', () => {
    if (!pinned && !focusedPair()) dismiss()
  })
  // A pushed sheet can become a drawer after the window's resize event.
  // Re-evaluate the two directions on the new edge before the next key.
  new MutationObserver(() => {
    if (trigger && focusedPair()) actions.choices?.(trigger.id, true)
  }).observe(root, { attributeFilter: ['data-edge'] })
  return { set, dismiss, fly, hold, holdOpen, depart, resume, leftEdge }
}
