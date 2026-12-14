import { glyph } from './glyph.ts'

const controls = 'button, [role="separator"], select, textarea, input'
const explanations: Record<string, string> = {
  pages: 'Switch designs. Marks stay linked to their original revisions.',
  versions: 'Open the complete history of this design.',
  write: 'Write about the marked elements or the whole design.',
  inbox: 'Search comments and return to the version discussed.',
  guide: 'Change your display name, key bindings, colours and motion preferences.',
  motion: 'Follow the system setting or turn off interface animations.',
  appearance: 'Cycle between system, light and dark themes.',
  allSettings: 'Edit your name, keys, accent colour and animation preferences.',
  allThreads: 'Search all conversations or filter them to this design.',
  quickHelp: 'Show or hide explanations at each control.',
  expand: 'Switch between quick actions and the workspace.',
  pick: 'Mark more than one element, even across designs.',
  recordWalk:
    'Start a private walkthrough. Click to mark a step or use Next step to stay here. The mic starts only when you choose it.',
  inspect: 'Mark elements on the design.',
  more: 'Add another element to this comment.',
  precise: 'Reach a shape or words inside a larger element.',
  commentHere: 'Write beside the marks without opening the full workspace.',
  expandNote: 'Continue in the workspace with the same words and marks.',
  returnToMarks: 'Fold the note and keep your draft.',
  insertMark: 'Find a selected element to cite, or tag a topic. Select words first to link them.',
  topic: 'Connect conversations about the same idea.',
  speechMode: 'Dictate at the caret, a fixed point or the end.',
  link: 'Copy a link to this revision.',
  divide: 'Compare designs and revisions in one workspace.',
  basis: 'Inspect the saves of this design.',
  walk: 'Use the marks in order, with a caption for each step.',
  search: 'Type part of a name. Use arrows to browse and Enter to toggle the element.',
  modifier: 'Choose the modifier for review shortcuts.',
  author: 'The name shown with your live posts.',
  help: 'Return to the same controls without leaving the page.',
  hide: 'Keep this arrangement at the edge of the screen.',
  side: 'Pick an edge for the panel directly, or drag it to float anywhere.',
  follow:
    'Following shows each new save as it arrives. A pinned revision stays still. Neither posts anything.',
  theme: 'Cycle between system, light and dark themes.',
  accent: 'Choose the colour used for marks, focus and the active tool.',
  resetAccent: 'Return to the colour that belongs to the current theme.',
  tour: 'Show or hide explanations at each control.',
}
// Workspace tabs. Any one can be shown alone or kept beside the current view.
const tabs = ['pages', 'versions', 'write', 'inbox', 'guide']
// A reply set aside keeps the Comment tab under another action.
const resumes = (el: HTMLElement) => el.dataset.action === 'resumeReply'
const tray: [string, string][] = [
  ['ob-tray-pen', 'Write one comment about every mark listed here.'],
  [
    'ob-tray-clear',
    'Keep the words on this design. Confirm before turning links and steps into plain text.',
  ],
  ['ob-tray-remove', 'Remove only this mark. Clear its links and step text first.'],
  ['ob-tray-item', 'Visit the saved view. Delete removes a mark. Alt ↑ or ↓ docks the tray.'],
]
// A group is introduced once, before any single control is explained.
function family(key: string, mode: string | undefined): [string, string] {
  if (key === 'tools') {
    return mode === 'panel'
      ? [
        'Workspace',
        'Click a tab to swap views. Shift Enter, Shift-click or a drag keeps one beside another. The arrow beside the launcher returns to quick tools.',
      ]
      : [
        'Quick tools',
        'Hover to peek, click to hold. The arrow nearest the launcher opens the workspace.',
      ]
  }
  if (key === 'settings') {
    return [
      'Quick settings',
      'Theme and motion change at once. All settings holds your name, keys and accent colour.',
    ]
  }
  if (key === 'write') {
    return [
      'Writing',
      'Link words to marks, tag a topic or dictate. Live posts only when you send.',
    ]
  }
  if (key === 'selection') {
    return [
      'Selection',
      'Every mark across designs and saves. Visit one, remove one or deselect all.',
    ]
  }
  return ['Panel', 'History, a link to this revision, this guide and where the panel sits.']
}
function familyOf(el: HTMLElement) {
  if (el.id === 'restore' || el.closest('#tools,#steps')) return 'tools'
  if (el.closest('#preferences')) return 'settings'
  if (el.closest('#composeTools,#citations') || el.id === 'text') return 'write'
  if (el.closest('#selectionTray')) return 'selection'
  return el.closest('footer, #surfaceEdges') ? 'panel' : ''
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
  } else if (id === 'hide' && root.dataset.mode === 'panel') {
    detail = 'Click to tuck the panel. Drag to resize, or focus the separator and use arrows.'
  } else if (id === 'pages') {
    const modifier = root.querySelector<HTMLElement>('#write')?.dataset.keys?.trim()
    if (modifier) keys = modifier.replace(/M$/, '1–5')
    if (quick) {
      detail = 'Click to hold Designs. Pick a design for its saves. Escape goes back one level.'
    }
  } else if (id === 'inbox' && quick) {
    detail = 'Preview recent threads. Choose one to return to its original revision.'
  } else if (id === 'guide' && quick) {
    detail = 'Change theme or motion here. All settings includes names, keys and accent colour.'
  } else if (id === 'versions' && quick) {
    detail = el.ariaExpanded === 'true'
      ? 'Step through saves of this design.'
      : 'Focus the clock to reveal the two directions.'
  } else if (id === 'older') {
    detail = 'Step through saves of this design.'
  } else if (id === 'write') {
    name = el.dataset.label || 'Comment'
    if (quick) detail = 'Write here. Escape keeps your draft. The shortcut opens the full editor.'
    // The shortcut still opens the separate comment draft.
    if (resumes(el) && !quick) {
      name = 'Resume reply'
      keys = ''
      detail = 'The Comment shortcut opens your separate comment draft.'
    }
  } else if (id === 'tabSplit') {
    detail = 'Keep both views in the panel, or go back to one. ' +
      (root.dataset.edge === 'top' ? '↑' : '↓') + ' or Escape returns to the tab.'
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
  } else if (id === 'expand') {
    detail = root.dataset.mode === 'panel'
      ? 'Return to the quick column. Your draft and selection stay.'
      : 'Open the workspace. The same tools become its destinations.'
  } else if (id === 'pick' && el.ariaPressed === 'true') {
    detail = 'Use arrows to browse and Space to toggle a mark. Choose the pen to write.'
  } else if (id === 'side') {
    name = 'Choose panel edge'
    keys = 'Ctrl + arrow'
  } else if (id === 'speechMode') {
    name = el.ariaLabel || name
  } else if (el.role === 'separator') {
    detail = 'Drag to resize. Double-click to reset.'
    keys = el.getAttribute('aria-orientation') === 'horizontal' ? '↑ ↓' : '← →'
  } else if (el.dataset.icon === 'help') {
    name = 'Hide control guide'
    keys = '?'
  }
  // An inactive workspace tab has two outcomes. Say both, then the keys.
  if (
    root.dataset.mode === 'panel' && tabs.includes(id) && el.closest('#tools') &&
    el.ariaPressed !== 'true'
  ) {
    const open = root.querySelector<HTMLElement>('#tools [aria-pressed=true]:not(#pick)')
    const current = open?.dataset.label || open?.ariaLabel?.split(' · ')[0] || 'the current view'
    const view = root.querySelector<HTMLElement>('#' + id + 'View')
    const beside = !!view && !view.hidden
    const swap = resumes(el)
      ? `Click to resume. Shift Enter keeps ${current} open too.`
      : `Click to switch. Shift Enter pairs with ${current}.`
    detail += (detail ? ' ' : '') +
      (beside ? `Click shows this view alone. Shift Enter keeps ${current} only.` : swap) +
      ` Outside Help, ${root.dataset.edge === 'top' ? '↓' : '↑'} opens the action. Esc returns.`
  }
  for (const [cls, text] of tray) {
    if (!detail && el.classList.contains(cls)) detail = text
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

// Every explained control keeps its own description and its own branch.
// The words a sighted reader sees live on one note per group.
function makeEntry(el: HTMLElement, store: HTMLElement, drawing: SVGSVGElement) {
  const detail = document.createElement('span')
  const keys = document.createElement('span')
  detail.id = 'ob-guide-tip-' + ++sequence
  keys.id = detail.id + '-key'
  store.append(detail, keys)
  const branch = document.createElementNS(svg, 'path')
  const dot = document.createElementNS(svg, 'circle')
  dot.setAttribute('r', '1.7')
  drawing.append(branch, dot)
  function remove() {
    describe(el, detail.id, false)
    describe(el, keys.id, false)
    detail.remove()
    keys.remove()
    branch.remove()
    dot.remove()
  }
  return { el, detail, keys, branch, dot, remove, fresh: true }
}
function makeCard(layer: HTMLElement) {
  const note = document.createElement('div')
  note.className = 'ob-guide-note'
  const name = document.createElement('span')
  const keys = document.createElement('kbd')
  const text = document.createElement('small')
  // The control already carries these words as its description. Only a
  // settings reference inside the note is offered to assistive technology.
  name.ariaHidden = keys.ariaHidden = text.ariaHidden = 'true'
  note.append(name, keys, text)
  layer.append(note)
  const card: {
    note: HTMLDivElement
    name: HTMLElement
    keys: HTMLElement
    text: HTMLElement
    fresh: boolean
    last?: { x: number; y: number; side: Side; w: number; h: number }
  } = { note, name, keys, text, fresh: true }
  return card
}

export type GuideTopic = 'author' | 'modifier' | 'theme' | 'animation' | 'help'
// The complete settings reference. Each row names a real place in Settings.
const settings: [GuideTopic, string, string][] = [
  [
    'author',
    'Display name',
    'Shown on posts. Add it here or when you first send.',
  ],
  ['modifier', 'Review keys', 'Rebind each action. Ctrl stays available with Shift.'],
  ['theme', 'Theme', 'Choose light, dark or system colours and set an accent.'],
  ['animation', 'Animation', 'Follow the system setting or turn interface motion off.'],
  ['help', 'Help and shortcuts', 'Open the full list of keys and review instructions.'],
]
const opensSettings = (el: HTMLElement | undefined) =>
  el?.id === 'guide' || el?.id === 'allSettings'
// Rows become buttons only when the host can take the reader there.
function makeTopics(open: ((topic: GuideTopic) => void) | undefined) {
  const list = document.createElement('ul')
  list.className = 'ob-guide-topics'
  list.ariaLabel = 'Settings reference'
  for (const [topic, title, about] of settings) {
    const row = document.createElement('li')
    const detail = document.createElement('small')
    detail.id = 'ob-guide-topic-' + ++sequence
    detail.textContent = about
    const name = document.createElement(open ? 'button' : 'b')
    name.textContent = title
    if (name instanceof HTMLButtonElement) {
      name.type = 'button'
      name.dataset.topic = topic
      name.setAttribute('aria-describedby', detail.id)
      name.onclick = () => open?.(topic)
    }
    row.append(name, detail)
    list.append(row)
  }
  return list
}

type Entry = ReturnType<typeof makeEntry>
type Seen = Entry & { rect: DOMRect; reach: DOMRect; name: string; text: string; shortcut: string }
type Side = 'left' | 'right' | 'above' | 'below'
const midX = (r: DOMRect) => r.left + r.width / 2
const midY = (r: DOMRect) => r.top + r.height / 2
const clamp = (n: number, lo: number, hi: number) => Math.max(lo, Math.min(n, hi))
function union(rects: DOMRect[]) {
  const left = Math.min(...rects.map((r) => r.left)), top = Math.min(...rects.map((r) => r.top))
  return new DOMRect(
    left,
    top,
    Math.max(...rects.map((r) => r.right)) - left,
    Math.max(...rects.map((r) => r.bottom)) - top,
  )
}
const meets = (a: DOMRect, b: DOMRect, pad: number) =>
  a.left < b.right + pad && b.left < a.right + pad && a.top < b.bottom + pad &&
  b.top < a.bottom + pad

// Prefer the side facing the middle of the window. Slide along the group
// before giving up a side, so a note never covers a control or another note.
function place(
  box: DOMRect,
  anchor: { x: number; y: number },
  w: number,
  h: number,
  area: DOMRect,
  taken: DOMRect[],
) {
  const gap = 30, pad = 8
  const west = midX(box) > area.width / 2, north = midY(box) > area.height / 2
  const flat: Side[] = [west ? 'left' : 'right', west ? 'right' : 'left']
  const tall: Side[] = [north ? 'above' : 'below', north ? 'below' : 'above']
  const sides = box.height >= box.width
    ? [flat[0]!, tall[0]!, flat[1]!, tall[1]!]
    : [tall[0]!, flat[0]!, tall[1]!, flat[1]!]
  let fallback: { x: number; y: number; side: Side } | undefined
  for (const side of sides) {
    const beside = side === 'left' || side === 'right'
    const step = (beside ? h : w) + 8
    for (const shift of [0, 1, -1, 2, -2]) {
      const rawX = side === 'left'
        ? box.left - gap - w
        : side === 'right'
        ? box.right + gap
        : anchor.x - w / 2 + shift * step
      const rawY = side === 'above'
        ? box.top - gap - h
        : side === 'below'
        ? box.bottom + gap
        : anchor.y - h / 2 + shift * step
      const x = clamp(rawX, pad, area.width - w - pad), y = clamp(rawY, pad, area.height - h - pad)
      fallback ??= { x, y, side }
      const inside = beside ? x === rawX : y === rawY
      if (inside && !taken.some((t) => meets(t, new DOMRect(x, y, w, h), 6))) return { x, y, side }
    }
  }
  // Stacked rows may leave no immediate opening. Try the nearest
  // free interval above or below an occupied row before overlapping it.
  const x = clamp(anchor.x - w / 2, pad, area.width - w - pad)
  const slots = taken.flatMap((r) => [r.top - h - pad, r.bottom + pad])
  slots.sort((a, b) => Math.abs(a + h / 2 - anchor.y) - Math.abs(b + h / 2 - anchor.y))
  for (const y of slots) {
    if (y < pad || y + h > area.height - pad) continue
    if (!taken.some((r) => meets(r, new DOMRect(x, y, w, h), 6))) {
      const side: Side = y < anchor.y ? 'above' : 'below'
      return { x, y, side }
    }
  }
  return fallback!
}

/**
 * The host routes ? and Escape, including events from the design frame.
 * With `openSettings`, the Settings detail offers a link to each topic and
 * the host shows and focuses it.
 */
export function guide(
  root: HTMLElement,
  openSettings?: (topic: GuideTopic) => void,
): { toggle(): void; close(): boolean } {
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
    opener?.setAttribute('aria-pressed', 'true')
    root.setAttribute('data-ob-guide', '')
    const quick = document.getElementById('quick')
    const tray = document.getElementById('selectionTray')
    const hosts = [root, quick, tray].filter((host) => host !== null)
    const layer = document.createElement('div')
    layer.className = 'ob-guide'
    const drawing = document.createElementNS(svg, 'svg')
    drawing.setAttribute('aria-hidden', 'true')
    const store = document.createElement('div')
    store.hidden = true
    const bar = document.createElement('div')
    bar.className = 'ob-guide-actions'
    bar.role = 'group'
    bar.ariaLabel = 'Control guide'
    const whole = document.createElement('button')
    const keys = document.createElement('button')
    const done = document.createElement('button')
    whole.type = keys.type = done.type = 'button'
    whole.textContent = 'Overview'
    whole.title = 'Show every group again'
    keys.innerHTML = glyph('keys') + 'Shortcuts'
    keys.ariaPressed = String(hints)
    done.innerHTML = 'Done <kbd>Esc</kbd>'
    done.ariaLabel = 'Done with control guide'
    done.setAttribute('aria-keyshortcuts', 'Escape')
    done.onclick = close
    // Toggling hints must not blur the draft or trigger the palette's
    // outside-focus handler. Tab still reaches the native buttons.
    bar.addEventListener('mousedown', (event) => event.preventDefault())
    bar.addEventListener('focusin', (event) => event.stopPropagation())
    bar.append(whole, keys, done)
    const status = document.createElement('span')
    status.className = 'sr'
    status.role = 'status'
    layer.append(drawing, store, bar, status)
    document.body.append(layer)

    const entries = new Map<HTMLElement, Entry>()
    const cards = new Map<string | HTMLElement, ReturnType<typeof makeCard>>()
    const events = new AbortController()
    const { signal } = events
    let frame = 0
    // Start with the whole page. Pointing at or focusing a control asks for
    // its detail, which then stays while the pointer travels away to read.
    let overview = true
    let pointed: HTMLElement | null = null
    const within = (el: Element) => hosts.some((host) => host.contains(el))
    // The settings reference belongs to one note at a time. It holds its
    // place while the pointer or focus is inside, and for a short transit
    // after its control is left, even if the tools fold away meanwhile.
    const topics = makeTopics(openSettings)
    let topicsKey: string | HTMLElement | undefined
    let topicsFor: HTMLElement | null = null
    let inside = false, lostAt = 0, passed = false
    let transit: ReturnType<typeof setTimeout> | undefined
    function release() {
      lostAt = performance.now()
      clearTimeout(transit)
      transit = setTimeout(schedule, 420)
      schedule()
    }

    function schedule() {
      if (!frame && !signal.aborted) frame = requestAnimationFrame(render)
    }

    function render() {
      frame = 0
      const area = layer.getBoundingClientRect()
      const rail = root.getBoundingClientRect()
      const mode = root.dataset.mode
      const active = document.activeElement
      const targets = new Set(root.querySelectorAll<HTMLElement>(
        '#restore, #hide, #tools button, #steps button, #preferences button, #allThreads, footer button, #surfaceEdges button, #composeTools button, button[data-icon="help"]',
      ))
      quick?.querySelectorAll<HTMLElement>('#commentHere,#composeTools button').forEach((el) =>
        targets.add(el)
      )
      tray?.querySelectorAll<HTMLElement>('button').forEach((el) => targets.add(el))
      for (const candidate of overview ? [] : [pointed, active]) {
        if (candidate instanceof HTMLElement && candidate.matches(controls) && within(candidate)) {
          targets.add(candidate)
        }
      }
      const visible: Seen[] = []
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
        let item = entries.get(el)
        if (!item) {
          item = makeEntry(el, store, drawing)
          entries.set(el, item)
        }
        if (item.detail.textContent !== detail) item.detail.textContent = detail
        if (item.keys.textContent !== shortcut) item.keys.textContent = shortcut
        describe(el, item.detail.id, !!detail)
        describe(
          el,
          item.keys.id,
          hints && !!shortcut && !el.hasAttribute('aria-keyshortcuts'),
        )
        // Open choices belong to their control. Leave them readable.
        const menuId = el.ariaExpanded === 'true' ? el.getAttribute('aria-controls') : null
        // The navigation container spans the entire surface. Its visible
        // buttons are already measured individually.
        const menu = menuId && menuId !== 'tools'
          ? root.querySelector('#' + CSS.escape(menuId) + ':not([inert])')?.getBoundingClientRect()
          : undefined
        const reach = menu ? union([rect, menu]) : rect
        visible.push(Object.assign(item, { rect, reach, name, text: detail, shortcut }))
      }
      for (const [el, item] of entries) {
        if (!visible.some((n) => n.el === el)) {
          item.remove()
          entries.delete(el)
        }
      }
      const get = (el: Element | null) => visible.find((item) => item.el === el)
      const current = overview ? undefined : get(pointed) || get(active)
      const wants = opensSettings(current?.el)
      const engaged = inside || topics.contains(active)
      if (wants) lostAt = 0
      else if (topicsKey !== undefined && !lostAt && !engaged) release()
      const frozen = topicsKey !== undefined && !wants &&
        (engaged || performance.now() - lostAt < 400)
      if (topicsKey !== undefined && !wants && !frozen) {
        cards.get(topicsKey)?.note.classList.remove('ob-guide-open')
        topics.remove()
        topicsKey = undefined
        topicsFor = null
        lostAt = 0
      }
      const held = frozen ? topicsKey : undefined
      const groups = new Map<string | HTMLElement, Seen[]>()
      for (const item of visible) {
        const key = familyOf(item.el) || item.el
        const list = groups.get(key)
        if (list) list.push(item)
        else groups.set(key, [item])
      }
      for (const [key, card] of cards) {
        if (!groups.has(key) && key !== held) {
          card.note.remove()
          cards.delete(key)
        }
      }
      const order = [...groups].sort(([, a], [, b]) =>
        Number(b.includes(current!)) - Number(a.includes(current!)) ||
        union(a.map((n) => n.reach)).top - union(b.map((n) => n.reach)).top
      )
      const titles: string[] = []
      for (const [key, members] of order) {
        let card = cards.get(key)
        if (!card) {
          card = makeCard(layer)
          cards.set(key, card)
        }
        if (key === held) {
          titles.push(card.name.textContent ?? '')
          continue
        }
        const chosen = members.find((item) => item === current)
        const only = members.length === 1 ? members[0] : undefined
        const one = chosen ?? only
        const [title, about] = one
          ? [one.name, one.text]
          : family(typeof key === 'string' ? key : '', mode)
        titles.push(title)
        if (card.name.textContent !== title) card.name.textContent = title
        if (card.text.textContent !== about) card.text.textContent = about
        const shortcut = one?.shortcut ?? ''
        if (card.keys.textContent !== shortcut) card.keys.textContent = shortcut
        const compact = area.width < 560 || area.height < 440
        card.keys.hidden = !hints || !shortcut || (compact && !chosen)
        card.text.hidden = !about || ((compact || !!current) && !chosen)
        card.note.classList.toggle('ob-guide-current', !!chosen)
        card.note.classList.toggle('ob-guide-away', !!current && !chosen)
        if (chosen && wants) {
          if (topicsKey !== key) cards.get(topicsKey!)?.note.classList.remove('ob-guide-open')
          if (topics.parentElement !== card.note) {
            card.note.append(topics)
            if (openSettings) {
              status.textContent = 'Settings reference shown. Press Tab for its topics.'
            }
          }
          card.note.classList.add('ob-guide-open')
          topics.classList.toggle('ob-guide-brief', compact)
          topicsKey = key
          topicsFor = chosen.el
        }
      }
      bar.classList.toggle('ob-guide-right', midX(rail) < midX(area))
      bar.classList.toggle('ob-guide-bottom', root.dataset.edge === 'top')
      whole.ariaPressed = String(!current)
      const taken = [bar.getBoundingClientRect()]
      const draft = document.getElementById('text')
      let clip = ''
      if (draft?.offsetHeight && !draft.closest('[inert],[hidden]')) {
        const rect = draft.getBoundingClientRect()
        taken.push(rect)
        // Keep cables out of the words, even when a narrow editor
        // leaves room for the group labels only above the draft.
        const { left: l, right: r, top: t, bottom: b } = rect
        clip =
          `polygon(evenodd, 0 0,100% 0,100% 100%,0 100%,0 0,${l}px ${t}px,${r}px ${t}px,${r}px ${b}px,${l}px ${b}px,${l}px ${t}px)`
      }
      drawing.style.clipPath = clip
      for (const [, members] of order) taken.push(union(members.map((n) => n.reach)))
      // A held reference keeps its place. Everything else flows around it.
      const still = held === undefined ? undefined : cards.get(held)?.last
      if (still) taken.push(new DOMRect(still.x, still.y, still.w, still.h))
      const fresh: (HTMLElement | SVGElement)[] = []
      for (const [key, members] of order) {
        const card = cards.get(key)!
        const box = union(members.map((n) => n.reach))
        const lead = members.find((item) => item === current)
        const anchor = lead
          ? { x: midX(lead.rect), y: midY(lead.rect) }
          : { x: midX(box), y: midY(box) }
        if (!lead && area.width < 560 && box.width > box.height) {
          if (key === 'tools') anchor.x = area.width * .22
          if (key === 'panel') anchor.x = area.width * .78
        }
        const pinned = key === held ? card.last : undefined
        const w = pinned?.w ?? card.note.offsetWidth, h = pinned?.h ?? card.note.offsetHeight
        const { x, y, side } = pinned ?? place(box, anchor, w, h, area, taken)
        if (!pinned) taken.push(new DOMRect(x, y, w, h))
        card.last = { x, y, side, w, h }
        card.note.style.translate = x + 'px ' + y + 'px'
        if (card.fresh) fresh.push(card.note)
        card.fresh = false
        // Collapse inactive groups onto one shared route. Retain each
        // branch so it can split from here, including during reversal.
        const beside = side === 'left' || side === 'right'
        const sx = side === 'left' ? x + w : side === 'right' ? x : x + w / 2
        const sy = side === 'above' ? y + h : side === 'below' ? y : y + h / 2
        const ends = members.map(({ rect, reach }) =>
          beside
            ? { x: side === 'left' ? reach.left - 3 : reach.right + 3, y: midY(rect) }
            : { x: midX(rect), y: side === 'above' ? reach.top - 3 : reach.bottom + 3 }
        )
        const nearest = beside
          ? (side === 'left' ? Math.max : Math.min)(...ends.map((p) => p.x))
          : (side === 'above' ? Math.max : Math.min)(...ends.map((p) => p.y))
        const fork = ((beside ? sx : sy) + nearest) / 2
        const middle = ends[Math.floor(ends.length / 2)]!
        for (const [index, item] of members.entries()) {
          const { x: tx, y: ty } = lead ? ends[index]! : middle
          item.branch.classList.toggle('ob-guide-merged', !lead && index !== 0)
          item.dot.classList.toggle('ob-guide-merged', !lead && index !== 0)
          const d = beside
            ? `M${sx} ${sy} C${fork} ${sy} ${fork} ${ty} ${tx} ${ty}`
            : `M${sx} ${sy} C${sx} ${fork} ${tx} ${fork} ${tx} ${ty}`
          item.branch.setAttribute('d', d)
          item.branch.style.setProperty('d', 'path("' + d + '")')
          item.dot.style.transform = 'translate(' + tx + 'px,' + ty + 'px)'
          item.branch.classList.toggle('ob-guide-current', item === current)
          item.dot.classList.toggle('ob-guide-current', item === current)
          item.branch.classList.toggle('ob-guide-away', !!current && item !== current)
          item.dot.classList.toggle('ob-guide-away', !!current && item !== current)
          if (item.fresh) fresh.push(item.branch, item.dot)
          item.fresh = false
        }
      }
      // A new note or branch appears in place. Only later moves travel.
      if (fresh.length) {
        for (const el of fresh) el.style.transition = 'none'
        void layer.offsetWidth
        for (const el of fresh) el.style.transition = ''
      }
      const message = current ? '' : 'Control guide open. ' + titles.join(', ') +
        '. Focus a control for detail. Escape closes the guide.'
      if (message && status.textContent !== message) status.textContent = message
      // Only follow finite movement. No animation loop while reading.
      const moving = hosts.some((host) =>
        host.getAnimations({ subtree: true }).some((a) =>
          a.playState === 'running' && a.effect?.getComputedTiming().endTime !== Infinity
        )
      )
      layer.classList.toggle('ob-guide-follow', moving)
      if (moving) schedule()
    }

    whole.onclick = () => {
      overview = true
      pointed = null
      schedule()
    }
    // As with the actions, using a topic must not blur a draft or make the
    // palette treat the guide as somewhere else.
    topics.addEventListener('mousedown', (event) => event.preventDefault())
    topics.addEventListener('focusin', (event) => event.stopPropagation())
    topics.onpointerenter = () => {
      inside = true
      schedule()
    }
    topics.onpointerleave = () => {
      inside = false
      release()
    }
    topics.addEventListener('focusout', (event) => {
      if (!(event.relatedTarget instanceof Node && topics.contains(event.relatedTarget))) release()
    })
    // The topics sit directly after their control in the Tab order. Leaving
    // from either end returns to it, and the next Tab continues as usual.
    const back = () => topicsFor?.isConnected && !topicsFor.closest('[inert],[hidden]')
    topics.onkeydown = (event) => {
      if (event.key !== 'Tab' || event.altKey || event.ctrlKey || event.metaKey) return
      const links = Array.from(topics.querySelectorAll('button'))
      const edge = event.shiftKey ? links[0] : links.at(-1)
      if (event.target !== edge || !back()) return
      event.preventDefault()
      passed = !event.shiftKey
      topicsFor?.focus({ preventScroll: true })
    }
    function enterTopics(event: KeyboardEvent) {
      if (event.key !== 'Tab' || event.shiftKey || event.altKey || event.ctrlKey || event.metaKey) {
        return
      }
      const first = topics.querySelector('button')
      if (!first || !topics.isConnected || event.target !== topicsFor || passed) return
      event.preventDefault()
      event.stopPropagation()
      first.focus({ preventScroll: true })
    }
    keys.onclick = () => {
      hints = !hints
      keys.ariaPressed = String(hints)
      schedule()
    }
    const observer = new MutationObserver(schedule)
    const sizing = new ResizeObserver(schedule)
    for (const host of hosts) {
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
        const control = event.target instanceof Element
          ? event.target.closest<HTMLElement>(controls)
          : null
        // Empty space between controls keeps the last detail in view.
        if (!control || control === pointed) return
        pointed = control
        overview = false
        schedule()
      }, { signal })
      host.addEventListener('focusin', (event) => {
        if (event.target !== topicsFor) passed = false
        if (event.target instanceof HTMLElement && event.target.matches(':focus-visible')) {
          pointed = null
          overview = false
        }
        schedule()
      }, { signal })
      host.addEventListener('keydown', enterTopics, { signal, capture: true })
      for (const type of ['focusout', 'transitionrun', 'animationstart', 'scroll']) {
        host.addEventListener(type, schedule, { signal, capture: true })
      }
    }
    sizing.observe(layer)
    sizing.observe(bar)
    addEventListener('resize', schedule, { signal })
    render()
    dispose = () => {
      events.abort()
      observer.disconnect()
      sizing.disconnect()
      cancelAnimationFrame(frame)
      clearTimeout(transit)
      const origin = topics.contains(document.activeElement) && back() ? topicsFor : null
      for (const item of entries.values()) item.remove()
      root.removeAttribute('data-ob-guide')
      if (opener) {
        opener.setAttribute('aria-pressed', 'false')
        if (initial == null) opener.removeAttribute('aria-label')
        else opener.setAttribute('aria-label', initial)
      }
      const returnFocus = layer.contains(document.activeElement)
      layer.remove()
      if (returnFocus) {
        const target = origin ??
          (from instanceof HTMLElement && from.isConnected && !from.closest('[inert],[hidden]')
            ? from
            : root.querySelector<HTMLElement>('#restore:not([inert]),#hide'))
        target?.focus({ preventScroll: true })
      }
    }
  }
  return { toggle, close }
}
