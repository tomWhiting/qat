import { glyph } from './glyph.ts'

const controls = 'button, [role="separator"], select, textarea, input'
const explanations: Record<string, string> = {
  pages: 'Switch designs. Marks stay linked to their original revisions.',
  versions: 'Open the complete history of this design.',
  write: 'Write about the marked elements or the whole design.',
  inbox: 'Search comments and return to the version discussed.',
  guide: 'Set your name, appearance and shortcut modifier.',
  expand: 'Switch between quick actions and the workspace.',
  pick: 'Mark more than one element, even across designs.',
  inspect: 'Mark elements on the design.',
  more: 'Add another element to this comment.',
  precise: 'Reach a shape or words inside a larger element.',
  commentHere: 'Write beside the marks without opening the full workspace.',
  expandNote: 'Continue in the workspace with the same words and marks.',
  returnToMarks: 'Fold the note and keep your draft.',
  insertMark: 'Link selected words to an exact mark, or insert at the caret.',
  topic: 'Connect conversations about the same idea.',
  speechMode: 'Dictate at the caret, a fixed point or the end.',
  link: 'Copy a link to this revision.',
  divide: 'Compare designs and revisions in one workspace.',
  basis: 'Inspect the saves of this design.',
  walk: 'Use the marks in order, with a caption for each step.',
  search: 'Find an element by name.',
  modifier: 'Choose the modifier for review shortcuts.',
  author: 'The name shown with your live posts.',
  help: 'Return to the same controls without leaving the page.',
  hide: 'Keep this arrangement at the edge of the screen.',
}

function cue(el: HTMLElement, root: HTMLElement) {
  const quick = root.dataset.mode === 'quick'
  const id = el.id
  let name = el.ariaLabel?.split(' · ')[0] || el.title || ''
  let detail = Object.hasOwn(explanations, id) ? explanations[id] ?? '' : ''
  let keys = el.dataset.keys?.trim() || el.getAttribute('aria-keyshortcuts')?.split(' ')[0] || ''
  if (id === 'restore') {
    name = root.dataset.mode === 'closed' ? 'Open review tools' : 'Review tools'
    detail = root.dataset.mode === 'panel'
      ? 'Close the workspace. The adjacent arrow returns to quick actions.'
      : 'Open quick actions here. Use the adjacent arrow for the full workspace.'
  } else if (id === 'hide' && root.hasAttribute('data-tucked')) {
    detail = 'Bring back the tools in their previous arrangement.'
  } else if (id === 'pages') {
    const modifier = root.querySelector<HTMLElement>('#write')?.dataset.keys?.trim()
    if (modifier) keys = modifier.replace(/M$/, '1–5')
    if (quick) detail = 'Choose a design, then explore its saves.'
  } else if (id === 'versions' && quick) {
    detail = el.ariaExpanded === 'true'
      ? 'Step through saves of this design.'
      : 'Focus the clock to reveal the two directions.'
  } else if (id === 'older') {
    detail = 'Step through saves of this design.'
  } else if (id === 'write') {
    name = el.dataset.label || 'Comment'
  } else if (id === 'send') {
    keys = 'Ctrl / ⌘ Enter'
    detail = el.dataset.icon === 'stage'
      ? 'Keep this note in this browser for later.'
      : 'Submit to everyone in this room.'
  } else if (id === 'delivery') {
    name = el.ariaPressed === 'true' ? 'Staged' : 'Live'
    detail = el.ariaPressed === 'true'
      ? 'Staged keeps submitted notes local. Switching mode sends nothing.'
      : 'Live submits to the room only when you send.'
  } else if (id === 'pick' && el.ariaPressed === 'true') {
    detail = 'Use arrows to browse and Space to toggle a mark. Choose the pen to write.'
  } else if (id === 'speechMode' || id === 'side') {
    name = el.ariaLabel || name
  } else if (el.role === 'separator') {
    detail = 'Drag to resize. Double-click to reset.'
    keys = el.getAttribute('aria-orientation') === 'horizontal' ? '↑ ↓' : '← →'
  } else if (el.dataset.icon === 'help') {
    name = 'Hide control guide'
    keys = '?'
  }
  if (!name) {
    name = el.dataset.label || (detail && el.localName === 'button' ? el.innerText.trim() : '')
  }
  if (!name && id === 'modifier') name = 'Review keys'
  if (!name && el instanceof HTMLInputElement) name = el.labels?.[0]?.textContent?.trim() || ''
  if (el.matches(':disabled,[aria-disabled=true]')) {
    name += ' · unavailable'
    keys = ''
  }
  return { name, detail, keys }
}

const svg = 'http://www.w3.org/2000/svg'
let sequence = 0

// Keep the description on the actual control, even when its visual label
// folds away. Other descriptions may change independently while we are open.
function describe(el: HTMLElement, id: string, on: boolean) {
  const ids = (el.getAttribute('aria-describedby') || '').split(/\s+/).filter(Boolean)
  if (ids.includes(id) === on) return
  const next = on ? [...ids, id] : ids.filter((other) => other !== id)
  if (next.length) el.setAttribute('aria-describedby', next.join(' '))
  else el.removeAttribute('aria-describedby')
}

function makeNote(el: HTMLElement, layer: HTMLElement, drawing: SVGSVGElement) {
  const note = document.createElement('div')
  note.className = 'ob-guide-note'
  const name = document.createElement('span')
  const keys = document.createElement('kbd')
  const detail = document.createElement('small')
  detail.id = 'ob-guide-tip-' + ++sequence
  keys.id = detail.id + '-key'
  note.append(name, keys, detail)
  const line = document.createElementNS(svg, 'path')
  const point = document.createElementNS(svg, 'circle')
  point.setAttribute('r', '2.4')
  drawing.append(line, point)
  layer.append(note)
  function remove() {
    describe(el, detail.id, false)
    describe(el, keys.id, false)
    note.remove()
    point.remove()
    line.remove()
  }
  return { el, note, name, keys, detail, line, point, remove }
}

type Note = ReturnType<typeof makeNote> & { rect: DOMRect }
const inset = (n: number, hi: number) => Math.max(10, Math.min(n, hi - 10))
const midX = (r: DOMRect) => r.left + r.width / 2
const midY = (r: DOMRect) => r.top + r.height / 2

// A column gets parallel leaders. Across a row, the furthest target gets
// the longest leader, so neighbours never swap places on a reflected rail.
function position(
  group: Note[],
  current: Note,
  area: DOMRect,
  bar: DOMRect,
) {
  const left = midX(current.rect) > midX(area)
  const editor = current.el.closest('#composer')?.getBoundingClientRect()
  const above = midY(editor ?? current.rect) > midY(area)
  const row = group.some((n) => Math.abs(midX(n.rect) - midX(current.rect)) > 20)
  const menu = current.el.id === 'pages' && current.el.ariaExpanded === 'true'
    ? current.el.closest('.palette')?.querySelector('#variants')?.getBoundingClientRect()
    : undefined
  const edge = left
    ? Math.min(menu?.left ?? area.width, ...group.map((n) => n.rect.left)) - 32
    : Math.max(menu?.right ?? 0, ...group.map((n) => n.rect.right)) + 32
  const width = Math.max(...group.map((n) => n.note.offsetWidth))
  const room = left ? edge : area.width - edge
  const gap = row ? 6 : 4
  const total = group.reduce((sum, n) => sum + n.note.offsetHeight + gap, -gap)
  let min = 10, max = area.height - 10
  if (
    left ? edge > bar.left && edge - width < bar.right : edge < bar.right && edge + width > bar.left
  ) {
    if (bar.top < area.height / 2) min = bar.bottom + 10
    else max = bar.top - 10
  }
  const first = above
    ? Math.min(...group.map((n) => n.rect.top)) - 10 - total
    : Math.max(...group.map((n) => n.rect.bottom)) + 10
  const compact = width + 10 > room || total > max - min ||
    (row && (first < min || first + total > max))
  if (compact) {
    for (const item of group) item.note.hidden = item !== current
    group = [current]
  }
  group.sort((a, b) =>
    row ? (midX(a.rect) - midX(b.rect)) * (left === above ? -1 : 1) : midY(a.rect) - midY(b.rect)
  )
  const sizes = group.map((n) => ({ w: n.note.offsetWidth, h: n.note.offsetHeight }))
  let cursor = min
  let remaining = total
  for (const [index, item] of group.entries()) {
    const { note, rect, line, point } = item
    const { w, h } = sizes[index]!
    const x = midX(rect), y = midY(rect)
    const vertical = compact && (room < w + 10 || row)
    const start = row ? first : y - h / 2
    const side = vertical ? inset(x - w / 2, area.width - w) : left ? edge - w : edge
    const meetsBar = side < bar.right && side + w > bar.left
    const lower = meetsBar && bar.top < area.height / 2 ? bar.bottom + 10 : 10
    const upper = meetsBar && bar.top > area.height / 2 ? bar.top - 10 : area.height - 10
    const avoid = editor ?? rect
    const top = vertical
      ? Math.max(lower, Math.min(above ? avoid.top - h - 30 : avoid.bottom + 30, upper - h))
      : compact
      ? Math.max(lower, Math.min(y - h / 2, upper - h))
      : Math.max(cursor, Math.min(start, max - remaining))
    cursor = top + h + gap
    remaining -= h + gap
    note.style.left = side + 'px'
    note.style.top = top + 'px'
    const sx = vertical ? Math.max(side + 8, Math.min(side + w - 8, x)) : left ? side + w : side
    const sy = vertical ? above ? top + h : top : top + h / 2
    const bend = vertical || row
    const target = menu ?? rect
    const tx = bend ? x : left ? target.left - 3 : target.right + 3
    const ty = bend ? sy < y ? rect.top - 3 : rect.bottom + 3 : y
    const mx = (sx + tx) / 2
    const r = Math.min(8, Math.abs(sx - tx), Math.abs(sy - ty))
    const path = bend
      ? `M${sx} ${sy} H${tx + (sx < tx ? -r : r)} Q${tx} ${sy} ${tx} ${
        sy + (sy < ty ? r : -r)
      } V${ty}`
      : `M${sx} ${sy} C${mx} ${sy} ${mx} ${ty} ${tx} ${ty}`
    line.setAttribute('d', path)
    point.setAttribute('cx', String(tx))
    point.setAttribute('cy', String(ty))
  }
}

/** The host routes ? and Escape, including events from the design frame. */
export function guide(root: HTMLElement): { toggle(): void; close(): boolean } {
  let hints = true
  let dispose: (() => void) | undefined

  function close() {
    if (!dispose) return false
    const stop = dispose
    dispose = undefined
    stop()
    return true
  }

  function toggle() {
    if (close()) return
    const from = document.activeElement
    const opener = root.querySelector<HTMLElement>('button[data-icon="help"]')
    const initial = opener?.getAttribute('aria-label')
    opener?.setAttribute('aria-label', 'Hide control guide')
    root.setAttribute('data-ob-guide', '')
    const quick = document.getElementById('quick')
    const layer = document.createElement('div')
    layer.className = 'ob-guide'
    const drawing = document.createElementNS(svg, 'svg')
    drawing.setAttribute('aria-hidden', 'true')
    const bar = document.createElement('div')
    bar.className = 'ob-guide-actions'
    bar.role = 'group'
    bar.ariaLabel = 'Control guide'
    const keys = document.createElement('button')
    const done = document.createElement('button')
    keys.type = done.type = 'button'
    keys.innerHTML = glyph('keys') + 'Shortcuts'
    keys.ariaPressed = String(hints)
    done.innerHTML = 'Done <kbd>Esc</kbd>'
    done.ariaLabel = 'Done with control guide'
    done.setAttribute('aria-keyshortcuts', 'Escape')
    done.onclick = close
    // Toggling hints must not blur the draft or trigger the palette's
    // outside-focus handler. Tab still reaches both native buttons.
    bar.addEventListener('mousedown', (event) => event.preventDefault())
    bar.addEventListener('focusin', (event) => event.stopPropagation())
    bar.append(keys, done)
    const status = document.createElement('span')
    status.className = 'sr'
    status.role = 'status'
    layer.append(drawing, bar, status)
    document.body.append(layer)

    const notes = new Map<HTMLElement, ReturnType<typeof makeNote>>()
    const events = new AbortController()
    const { signal } = events
    let frame = 0
    let pointed: HTMLElement | null = null

    function schedule() {
      if (!frame && !signal.aborted) frame = requestAnimationFrame(render)
    }

    function render() {
      frame = 0
      const area = layer.getBoundingClientRect()
      const rail = root.getBoundingClientRect()
      const inline = quick && !quick.hidden ? quick : null
      const active = document.activeElement
      const targets = new Set(root.querySelectorAll<HTMLElement>(
        '#restore, #hide, #tools button, #steps button, footer button, #composeTools button, button[data-icon="help"]',
      ))
      inline?.querySelectorAll<HTMLElement>('#commentHere,#composeTools button').forEach((el) =>
        targets.add(el)
      )
      for (const candidate of [pointed, active]) {
        if (
          candidate instanceof HTMLElement && candidate.matches(controls) &&
          (root.contains(candidate) || inline?.contains(candidate))
        ) targets.add(candidate)
      }
      const visible: Note[] = []
      for (const el of targets) {
        if (el.closest('[hidden],[inert]')) continue
        let rect = el.getBoundingClientRect()
        if (
          !rect.width || !rect.height || rect.right <= 0 || rect.bottom <= 0 ||
          rect.left >= area.width || rect.top >= area.height ||
          getComputedStyle(el).visibility !== 'visible'
        ) continue
        // The exposed sliver is the only live part of a tucked surface.
        if (el.id === 'hide' && root.hasAttribute('data-tucked')) {
          const x = Math.max(0, rect.left), y = Math.max(0, rect.top)
          rect = new DOMRect(
            x,
            y,
            Math.min(area.width, rect.right) - x,
            Math.min(area.height, rect.bottom) - y,
          )
        }
        const clip = el.closest('#drawer,#quick')?.getBoundingClientRect()
        if (clip && (midY(rect) < clip.top || midY(rect) > clip.bottom)) continue
        const { name, detail, keys: shortcut } = cue(el, root)
        if (!name) continue
        let item = notes.get(el)
        if (!item) {
          item = makeNote(el, layer, drawing)
          notes.set(el, item)
        }
        if (item.name.textContent !== name) item.name.textContent = name
        if (item.keys.textContent !== shortcut) item.keys.textContent = shortcut
        if (item.detail.textContent !== detail) item.detail.textContent = detail
        describe(el, item.detail.id, !!detail)
        item.keys.hidden = !hints || !shortcut
        describe(el, item.keys.id, !item.keys.hidden && !el.hasAttribute('aria-keyshortcuts'))
        visible.push({ ...item, rect })
      }
      for (const [el, item] of notes) {
        if (!visible.some((n) => n.el === el)) {
          item.remove()
          notes.delete(el)
        }
      }
      const get = (el: Element | null) => visible.find((item) => item.el === el)
      const current = get(pointed) || get(active) ||
        visible.find((item) =>
          inline?.contains(item.el) && ['commentHere', 'delivery'].includes(item.el.id)
        ) ||
        visible.find((item) => item.el.matches('#tools [aria-pressed=true]')) ||
        visible.find((item) => item.el.id === 'restore') || visible[0]
      bar.classList.toggle('ob-guide-right', midX(rail) < midX(area))
      bar.classList.toggle('ob-guide-bottom', root.dataset.edge === 'top')
      const family = current?.el.closest('#tools,#composeTools,footer,#steps')
      const group = visible.filter(({ el }) => {
        if (el === current?.el) return true
        if (family?.matches('#composeTools,footer')) return family.contains(el)
        if (family?.matches('#steps') || root.querySelector('#steps:not([inert])')) {
          return el.matches('#older,#versions')
        }
        if (root.querySelector('#variants:not([inert])')) return el.id === 'pages'
        return (current?.el === root.querySelector('#restore') || family?.id === 'tools') &&
          el.matches('#tools button,#restore')
      })
      for (const item of visible) {
        const chosen = item === current
        item.note.hidden = !group.includes(item)
        item.note.classList.toggle('ob-guide-current', chosen)
        item.detail.hidden = !chosen || !item.detail.textContent
        item.line.style.display = item.point.style.display = 'none'
      }
      if (current) {
        position(group, current, area, bar.getBoundingClientRect())
        for (const item of group) {
          if (item.note.hidden) continue
          item.line.style.display = item.point.style.display = ''
          item.line.classList.toggle('ob-guide-current', item === current)
        }
      }
      // Only follow finite movement. No animation loop while reading.
      for (const host of [root, inline]) {
        if (
          host?.getAnimations({ subtree: true }).some((a) =>
            a.playState === 'running' && a.effect?.getComputedTiming().endTime !== Infinity
          )
        ) schedule()
      }
    }

    keys.onclick = () => {
      hints = !hints
      keys.ariaPressed = String(hints)
      schedule()
    }
    const observer = new MutationObserver(schedule)
    const sizing = new ResizeObserver(schedule)
    for (const host of [root, quick]) {
      if (!host) continue
      observer.observe(host, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: [
          'aria-label',
          'aria-pressed',
          'aria-expanded',
          'aria-disabled',
          'aria-keyshortcuts',
          'data-icon',
          'data-keys',
          'data-edge',
          'data-mode',
          'data-tucked',
          'style',
          'class',
          'inert',
          'hidden',
          'disabled',
        ],
      })
      sizing.observe(host)
      host.addEventListener('pointerover', (event) => {
        pointed = event.target instanceof Element
          ? event.target.closest<HTMLElement>(controls)
          : null
        schedule()
      }, { signal })
      host.addEventListener('pointerleave', () => {
        pointed = null
        schedule()
      }, { signal })
      host.addEventListener('focusin', () => {
        pointed = null
        schedule()
      }, { signal })
      for (const type of ['focusout', 'transitionrun', 'animationstart', 'scroll']) {
        host.addEventListener(type, schedule, { signal, capture: true })
      }
    }
    sizing.observe(layer)
    sizing.observe(bar)
    addEventListener('resize', schedule, { signal })
    render()
    status.textContent = 'Control guide open. Focus a tool for help. Escape closes the guide.'
    dispose = () => {
      events.abort()
      observer.disconnect()
      sizing.disconnect()
      cancelAnimationFrame(frame)
      for (const item of notes.values()) item.remove()
      root.removeAttribute('data-ob-guide')
      if (opener) {
        if (initial == null) opener.removeAttribute('aria-label')
        else opener.setAttribute('aria-label', initial)
      }
      const returnFocus = layer.contains(document.activeElement)
      layer.remove()
      if (returnFocus) {
        const target =
          from instanceof HTMLElement && from.isConnected && !from.closest('[inert],[hidden]')
            ? from
            : root.querySelector<HTMLElement>('#restore:not([inert]),#hide')
        target?.focus({ preventScroll: true })
      }
    }
  }
  return { toggle, close }
}
