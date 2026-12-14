// A compact tray listing the current selection across designs and saves.
//
// One quiet row of text labels: visit a mark, remove one, deselect all, and
// write about the whole set when it spans more than one page. Rows keep
// their nodes across updates so focus, hover and scroll survive a refresh or
// a change of page. The host owns the selection, the draft and citations.
// This only renders the list it is given and reports intent.

import { iconButton, setIconAction, setIconState } from './glyph.ts'

export type TrayItem = {
  key: string
  version: string
  revision: number
  label: string
  /** Stable mark identity. Distinguishes two marks that share a label. */
  id?: string | null
}
export type TrayActions = {
  visit(index: number): void
  remove(index: number): void
  clear(): void
  write(): void
  emphasis(index: number | null): void
}
export type Tray = { update(items: TrayItem[], visible: boolean, busy: boolean): void }

function button(cls: string, label: string): HTMLButtonElement {
  const b = document.createElement('button')
  b.type = 'button'
  b.className = cls
  b.ariaLabel = b.title = label
  return b
}

const where = (t: TrayItem) => t.key + (t.revision > 0 ? '·' + t.revision : '')
const page = (t: TrayItem) => `design ${t.key}` + (t.revision > 0 ? `, save ${t.revision}` : '')

export function selectionTray(root: HTMLElement, actions: TrayActions): Tray {
  root.classList.add('ob-tray', 'ob-mist')
  root.setAttribute('role', 'group')
  root.ariaLabel = 'Selection'
  root.dataset['dock'] ??= 'bottom'
  root.hidden = true

  const list = document.createElement('ul')
  list.className = 'ob-tray-items'
  list.setAttribute('role', 'list')
  // A quiet grip says the tray can move. The tray's bare surface also drags,
  // but the list itself keeps touch for horizontal scrolling.
  const grip = document.createElement('span')
  grip.className = 'ob-tray-grip'
  grip.ariaHidden = 'true'
  grip.title = 'Drag to move · Alt ↑ ↓'
  const pen = iconButton({
    id: 'selection.write',
    icon: 'write',
    label: 'Comment on the selection',
  })
  pen.classList.add('ob-tray-pen')
  const clear = iconButton({ id: 'selection.clear', icon: 'clearSelection', label: 'Deselect all' })
  clear.classList.add('ob-tray-clear')
  clear.title = 'Deselect all'
  const words = document.createElement('span')
  words.className = 'ob-tray-words'
  words.textContent = 'Deselect all'
  clear.append(words)
  // One caption for the item under the hand. It repeats the accessible name,
  // so it stays out of the tree and never takes a pointer.
  const cap = document.createElement('div')
  cap.className = 'ob-tray-caption ob-mist'
  cap.ariaHidden = 'true'
  cap.hidden = true
  const capLabel = document.createElement('span')
  const capWhere = document.createElement('small')
  cap.append(capLabel, capWhere)
  root.replaceChildren(grip, list, pen, clear, cap)

  // Stable rows by mark ID. Without one, fall back to label and occurrence,
  // so a duplicate label on the same save keeps its own row.
  const rows = new Map<string, HTMLLIElement>()
  let items: TrayItem[] = []
  let busy = false
  // A removal in flight. Focus moves only once its row has actually gone.
  let refocus: { index: number; id: string } | null = null
  const pending = (i: number) => {
    const id = (list.children[i] as HTMLElement | undefined)?.dataset['id']
    refocus = id === undefined ? null : { index: i, id }
  }

  const indexOf = (el: Element | null): number => {
    const li = el?.closest('li')
    return li && li.parentElement === list ? [...list.children].indexOf(li) : -1
  }

  function row(): HTMLLIElement {
    const li = document.createElement('li')
    const visit = button('ob-tray-item', '')
    visit.removeAttribute('title')
    const at = document.createElement('span')
    at.className = 'ob-tray-where'
    at.ariaHidden = 'true'
    const name = document.createElement('span')
    name.className = 'ob-tray-label'
    visit.append(at, name)
    const remove = iconButton({ id: 'selection.remove', icon: 'unmark', label: 'Remove' })
    remove.classList.add('ob-tray-remove')
    li.append(visit, remove)
    return li
  }

  function fill(li: HTMLLIElement, t: TrayItem) {
    const [visit, remove] = li.children as unknown as [HTMLButtonElement, HTMLButtonElement]
    const [at, name] = visit.children as unknown as [HTMLElement, HTMLElement]
    at.textContent = where(t)
    name.textContent = t.label
    visit.ariaLabel = `${t.label}, ${page(t)}`
    setIconAction(remove, { id: 'selection.remove', icon: 'unmark', label: `Remove ${t.label}` })
    remove.title = `Remove ${t.label}`
    setIconState(remove, { disabled: busy })
  }

  list.addEventListener('click', (e) => {
    const target = e.target instanceof Element ? e.target : null
    const i = indexOf(target)
    if (i < 0) return
    if (target?.closest('.ob-tray-remove')) {
      if (busy) return
      pending(i)
      actions.remove(i)
    } else if (target?.closest('.ob-tray-item')) actions.visit(i)
  })
  pen.onclick = () => busy || actions.write()
  clear.onclick = () => busy || actions.clear()

  // Emphasis follows the pointer or keyboard focus, whichever arrived last.
  let shown: number | null = null
  const caption = (i: number | null) => {
    const li = i === null ? undefined : list.children[i]
    const t = i === null ? undefined : items[i]
    const name = li?.querySelector<HTMLElement>('.ob-tray-label')
    if (!li || !t || !name || root.hidden) return void (cap.hidden = true)
    const r = li.getBoundingClientRect(), view = list.getBoundingClientRect()
    const clipped = name.scrollWidth > name.clientWidth + 1 ||
      r.left < view.left - 0.5 || r.right > view.right + 0.5
    if (!clipped) return void (cap.hidden = true)
    capLabel.textContent = t.label
    capWhere.textContent = page(t).replace(/^d/, 'D')
    cap.hidden = false
    const vw = document.documentElement.clientWidth || innerWidth
    const x = Math.max(8, Math.min(Math.max(r.left, view.left), vw - 8 - cap.offsetWidth))
    cap.style.left = `${Math.round(x - root.getBoundingClientRect().left)}px`
  }
  list.addEventListener('scroll', () => caption(shown), { passive: true })
  const emphasise = (i: number | null) => {
    caption(i)
    if (i === shown) return
    shown = i
    actions.emphasis(i)
  }
  list.addEventListener('pointerover', (e) => {
    const i = indexOf(e.target instanceof Element ? e.target : null)
    emphasise(i < 0 ? null : i)
  })
  list.addEventListener('pointerleave', () => {
    const i = indexOf(document.activeElement)
    emphasise(root.contains(document.activeElement) && i >= 0 ? i : null)
  })
  list.addEventListener('focusin', (e) => {
    const i = indexOf(e.target instanceof Element ? e.target : null)
    if (i >= 0) emphasise(i)
  })
  root.addEventListener('focusout', (e) => {
    if (!(e.relatedTarget instanceof Node && root.contains(e.relatedTarget))) emphasise(null)
  })

  // Arrows move along the row, Delete removes, Alt with Up or Down docks.
  root.addEventListener('keydown', (e) => {
    if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      root.dataset['dock'] = e.key === 'ArrowUp' ? 'top' : 'bottom'
      e.preventDefault()
      return
    }
    if (e.altKey || e.ctrlKey || e.metaKey) return
    // aria-disabled controls stay reachable so their state can be read.
    const stops = [...root.querySelectorAll<HTMLButtonElement>('button')]
      .filter((b) => b.offsetParent !== null)
    const at = stops.indexOf(document.activeElement as HTMLButtonElement)
    if (at < 0) return
    const go = (n: number) => {
      stops[Math.max(0, Math.min(n, stops.length - 1))]?.focus()
      e.preventDefault()
    }
    if (e.key === 'ArrowRight') go(at + 1)
    else if (e.key === 'ArrowLeft') go(at - 1)
    else if (e.key === 'Home') go(0)
    else if (e.key === 'End') go(stops.length - 1)
    else if ((e.key === 'Delete' || e.key === 'Backspace') && !busy) {
      const i = indexOf(document.activeElement)
      if (i < 0) return
      pending(i)
      actions.remove(i)
      e.preventDefault()
    }
  })

  // Drag the grip or the tray's bare surface to the nearer edge.
  let drag: { id: number; y: number } | null = null
  root.addEventListener('pointerdown', (e) => {
    // Buttons keep their clicks and the list keeps its horizontal scroll.
    if (
      e.button !== 0 || (e.target instanceof Element && e.target.closest('button,.ob-tray-items'))
    ) return
    drag = { id: e.pointerId, y: e.clientY }
    root.setPointerCapture(e.pointerId)
    root.dataset['dragging'] = ''
  })
  root.addEventListener('pointermove', (e) => {
    if (drag?.id !== e.pointerId) return
    root.style.setProperty('--ob-tray-drag', `${Math.round(e.clientY - drag.y)}px`)
  })
  const settle = (e: PointerEvent, commit: boolean) => {
    if (drag?.id !== e.pointerId) return
    const moved = Math.abs(e.clientY - drag.y) > 8
    drag = null
    root.style.removeProperty('--ob-tray-drag')
    delete root.dataset['dragging']
    if (root.hasPointerCapture(e.pointerId)) root.releasePointerCapture(e.pointerId)
    const vh = document.documentElement.clientHeight || innerHeight
    if (commit && moved) root.dataset['dock'] = e.clientY < vh / 2 ? 'top' : 'bottom'
  }
  root.addEventListener('pointerup', (e) => settle(e, true))
  root.addEventListener('pointercancel', (e) => settle(e, false))
  root.addEventListener('lostpointercapture', (e) => settle(e, false))

  function update(next: TrayItem[], visible: boolean, isBusy: boolean) {
    items = next
    busy = isBusy
    const seen = new Map<string, number>()
    const keep: HTMLLIElement[] = []
    const live = new Set<HTMLLIElement>()
    for (const t of items) {
      // A repeated ID still gets its own row rather than sharing one node.
      const base = t.id
        ? `${t.key}\u0000${t.version}\u0001${t.id}`
        : `${t.key}\u0000${t.version}\u0000${t.label}`
      const n = (seen.get(base) ?? 0) + 1
      seen.set(base, n)
      const id = t.id && n === 1 ? base : `${base}\u0000${n}`
      let li = rows.get(id)
      if (!li) {
        li = row()
        rows.set(id, li)
        li.dataset['new'] = ''
      } else delete li.dataset['new']
      li.dataset['id'] = id
      fill(li, t)
      keep.push(li)
      live.add(li)
    }
    for (const [id, li] of rows) {
      if (live.has(li)) continue
      rows.delete(id)
      li.remove()
    }
    // Reorder in place. Moving the focused node would drop focus, so only
    // insert where the order actually differs.
    keep.forEach((li, i) => {
      if (list.children[i] !== li) list.insertBefore(li, list.children[i] ?? null)
    })

    const pages = new Set(items.map((t) => t.key + '\u0000' + t.version)).size
    pen.hidden = pages < 2
    const span = `Comment on ${items.length} marks across ${pages} pages`
    setIconAction(pen, { id: 'selection.write', icon: 'write', label: span })
    pen.title = span
    setIconState(pen, { disabled: busy })
    setIconState(clear, { disabled: busy })
    root.hidden = !visible || items.length === 0
    root.ariaBusy = String(busy)

    // A refused removal keeps its row, so focus stays on its control. A
    // completed one hands focus to the neighbour, unless the reader has
    // already moved on.
    if (refocus !== null) {
      const { index, id } = refocus
      refocus = null
      const active = document.activeElement
      const lost = !active || active === document.body || root.contains(active)
      if (!rows.has(id) && lost && !root.hidden) {
        const target = list.children[Math.min(index, list.children.length - 1)]
        const next = target?.querySelector<HTMLButtonElement>('.ob-tray-item') ?? clear
        next.focus({ preventScroll: true })
        next.scrollIntoView({ block: 'nearest', inline: 'nearest' })
      }
    }
    // Indices shift after a removal. Re-derive emphasis from focus.
    const focused = indexOf(document.activeElement)
    if (shown !== null) {
      shown = focused >= 0 ? focused : null
      actions.emphasis(shown)
    }
    caption(shown)
  }

  return { update }
}
