// Each pair is drawn on a 24-unit grid. The first stroke is a landmark
// and the second can move independently. Accessible names live on the host.
// At toolbar size the dial and its index stay still as the hands become
// a direction. The dictation family keeps the same insertion point.
const dial = 'M8 3.94a9 9 0 1 0 8 0M12 2.5v2'
const insertion = 'M14 5h7m-3.5 0v14M14 19h7'
const waveform = 'M2 10v4m3-11v18m3-15v12m3-9v6'
// The quick rail at the dock edge. Drawn for the right edge; the host's
// data-edge turns it onto the others. Expand adds the workspace sheet.
const rail = 'M15.5 3.5h3a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2h-3'
// The dock family's frame. Each edge adds one pane against its own side.
const frame = 'M5.5 3.5h13a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2v-13a2 2 0 0 1 2-2Z'
// Selection brackets. Select points into the open corner; clear crosses it out.
const brackets = 'M3 9V4h5m8 0h5v5M3 15v5h5'
// Add a step here or remove the mark. The pin never moves.
const pin = 'M12 21s-6.5-5.5-6.5-10.5a6.5 6.5 0 0 1 13 0c0 5-6.5 10.5-6.5 10.5Z'
const camera = 'M4 7h3l2-3h6l2 3h3a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2Z'
const drawings = {
  snapshot: [camera, 'M16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0Z'],
  snapshotStop: [camera, 'M9 10h6v6H9Z'],
  interact: ['M8 8l5 13 2-6 6-2Z', 'M3.5 3.5 5 5M9 2v2M2 9h2M14 4l-1.5 1.5M4 14l1.5-1.5'],
  resume: ['M6 4v16', 'M6 4l14 8-14 8'],
  discard: ['M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15', 'M10 10v7m4-7v7'],
  // A walker in profile. The arms and opposite legs follow the stride.
  walkthrough: [
    'M16 4a2 2 0 1 1-4 0 2 2 0 1 1 4 0ZM12.5 8l-2 6 5 3 1.5 4.5M10.5 14l-2 5-4 2',
    'M5 13l2-3.5L12.5 8l3 4 4 1',
  ],
  // The pen swings open about the rivet of a folding rule.
  review: [
    'M5 15h16v6H5a3 3 0 0 1 0-6Zm0 3h.1m6-3v2m5-2v2',
    'M3.5 12.5 6.5 8l10-5 2 4-10 5ZM13.5 4.5l2 4',
  ],
  // Open the workspace: the sheet grows away from the rail.
  expand: [rail + 'V3.5H5.5a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h10', 'M12.5 12H6.5m3-3-3 3 3 3'],
  // Return to quick tools: only the rail remains and the arrow goes home.
  collapse: [rail + 'Z', 'M3.5 12H12m-3-3 3 3-3 3'],
  hide: ['M21 4v16', 'M2 12h13l-5-5m5 5-5 5'],
  side: ['M3 4h18v16H3Z', 'M9 4v16'],
  // Push the content aside to make room for the pane.
  dock: [frame, 'M13.5 6.5h4v11h-4ZM9.5 9.5 7 12l2.5 2.5'],
  edgeRight: [frame, 'M13.5 6.5h4v11h-4Z'],
  edgeLeft: [frame, 'M6.5 6.5h4v11h-4Z'],
  edgeBottom: [frame, 'M6.5 13.5h11v4h-11Z'],
  edgeTop: [frame, 'M6.5 6.5h11v4h-11Z'],
  float: ['M20 7V4H4v15h4', 'M10 11h12v10H10Z'],
  split: ['M9 4H4v16h5M12 2v20', 'M15 4h5v16h-5'],
  // Stacked panes. The frame stays; split divides it with the rows moving
  // apart, join removes the division and brings the rows together.
  splitRows: [frame, 'M3.5 12h17M9.5 9 12 6.5l2.5 2.5M9.5 15 12 17.5l2.5-2.5'],
  joinRows: [frame, 'M9.5 6.5 12 9l2.5-2.5M9.5 17.5 12 15l2.5 2.5'],
  close: ['M5 5l14 14', 'M19 5 5 19'],
  // Secondary tools: three quiet dots on the centre line, no travel.
  more: [
    'M3.9 12a1.1 1.1 0 1 0 2.2 0a1.1 1.1 0 1 0-2.2 0M17.9 12a1.1 1.1 0 1 0 2.2 0a1.1 1.1 0 1 0-2.2 0',
    'M10.9 12a1.1 1.1 0 1 0 2.2 0a1.1 1.1 0 1 0-2.2 0',
  ],
  // A deck: the front card stays put and the one behind it fans out.
  designs: [
    'M5.5 8.5h9a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2Z',
    'M7.5 6.5v-1a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2',
  ],
  time: [dial, 'M12 7v5l4 2.5'],
  timeBack: [dial, 'M14.5 7l-5 5 5 5'],
  timeForward: [dial, 'M9.5 7l5 5-5 5'],
  back: ['M20 12H5', 'M11 5l-7 7 7 7'],
  forward: ['M4 12h15', 'M13 5l7 7-7 7'],
  select: [brackets, 'M11 10l11 5-5 1.5L15 22Z'],
  clearSelection: [brackets, 'M15 15l6 6m0-6-6 6'],
  unmark: [pin, 'M9.5 10.5h5'],
  walkNext: [pin, 'M9.5 10.5h5M12 8v5'],
  similar: ['M3 3h7v7H3Zm0 11h7v7H3Zm11 0h7v7h-7Z', 'M17.5 2l4.5 4.5-4.5 4.5L13 6.5Z'],
  write: ['M3 8v12h13', 'M8 15l1-4 9-9 3 3-9 9Z M16 4l3 3'],
  inbox: ['M4 4h13v10H9l-5 4Z', 'M10 18h6l4 3V9'],
  // Launch along the fold. The two slipstream lines stay behind.
  send: ['M2 16h4m-3 4h6', 'M3 9l17-5-5 17-3-9Z M12 12l8-8'],
  reply: ['M20 19c0-6-3-9-10-9H5', 'M10 4l-7 6 7 6'],
  stage: ['M3 14v6h18v-6M6 16h12', 'M6 10h12M6 5h12'],
  topic: ['M8 4H4v16h4m8-16h4v16h-4', 'M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0'],
  link: ['M8 16l8-8', 'M10 7l2-2a5 5 0 0 1 7 7l-2 2M7 10l-2 2a5 5 0 0 0 7 7l2-2'],
  search: ['M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0', 'M15 15l6 6'],
  // Speech enters at the cursor. A recording replaces the cursor with a stop.
  mic: [waveform, insertion],
  transcript: [waveform, 'M14 6h8M14 12h8M14 18h5'],
  caret: [insertion, 'M3 12h9m-4-4 4 4-4 4'],
  anchor: [insertion, 'M7 20v-6M3 14h8L9 9V5H5v4Z'],
  append: [insertion, 'M3 5h8M3 10h5m-5 7h8m-4-4v8'],
  listen: [
    'M2 11a7 7 0 0 1 14 0c0 4-3.5 5-4.5 8a4 4 0 0 1-7.5 0M5.5 11a3.5 3.5 0 0 1 7 0c0 3-3 3-3 5',
    'M19 6v12m3-9v6',
  ],
  pause: ['M5 4h4v16H5Z', 'M15 4h4v16h-4Z'],
  stop: ['M5 5h14v14H5Z', ''],
  keys: ['M3 6h18v12H3Z M6 10h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1', 'M8 14h8'],
  help: ['M3 9V4h5m8 0h5v5M3 15v5h5m8 0h5v-5', 'M9 10a3 3 0 1 1 4 3q-1 .4-1 1m0 3v.1'],
  settings: ['M3 6h3m5 0h10M3 12h10m5 0h3M3 18h3m5 0h10', 'M8.5 4v4m7 2v4m-7 2v4'],
  export: ['M4 14v6h16v-6', 'M12 3v12l-4-4m4 4 4-4'],
  source: ['M7 6 2 12l5 6m10-12 5 6-5 6', 'M14 3l-4 18'],
  // Step through source in reading order. The brackets stay; the slash
  // becomes up for the previous occurrence and down for the next.
  sourcePrevious: ['M7 6 2 12l5 6m10-12 5 6-5 6', 'M8.5 13.75 12 10.25l3.5 3.5'],
  sourceNext: ['M7 6 2 12l5 6m10-12 5 6-5 6', 'M8.5 10.25 12 13.75l3.5-3.5'],
  // Fold a note back onto its writing baseline. Not a workspace arrow.
  foldNote: ['M4 18.5h16', 'M7.5 5.5 12 10l4.5-4.5M7.5 10.5 12 15l4.5-4.5'],
  check: ['M3 12l6 6', 'M9 18 21 5'],
} as const

export type GlyphName = keyof typeof drawings
export type Edge = 'right' | 'left' | 'top' | 'bottom'
/** How a drawing follows its dock edge. Drawn for the right edge. */
export type Turn = 'none' | 'mirror' | 'clockwise' | 'anticlockwise'

/**
 * A complement keeps its root's landmark stroke and changes one part.
 * `follows: 'edge'` turns the drawing so it points along its action from
 * any dock edge. History never turns: back and forward keep their reading
 * and the dial index stays at the top. The host names the current action.
 */
export interface GlyphVariant {
  readonly family:
    | 'history'
    | 'workspace'
    | 'designs'
    | 'dock'
    | 'selection'
    | 'source'
    | 'note'
    | 'panes'
    | 'capture'
  readonly root: GlyphName
  readonly direction?: 'forward' | 'back' | 'out' | 'in'
  readonly follows: 'reading' | 'edge'
}

const variants: { readonly [K in GlyphName]?: GlyphVariant } = {
  mic: { family: 'capture', root: 'mic', follows: 'reading' },
  transcript: { family: 'capture', root: 'mic', follows: 'reading' },
  snapshot: { family: 'capture', root: 'snapshot', follows: 'reading' },
  snapshotStop: { family: 'capture', root: 'snapshot', follows: 'reading' },
  resume: { family: 'capture', root: 'pause', follows: 'reading' },
  pause: { family: 'capture', root: 'pause', follows: 'reading' },
  time: { family: 'history', root: 'time', follows: 'reading' },
  timeForward: { family: 'history', root: 'time', direction: 'forward', follows: 'reading' },
  timeBack: { family: 'history', root: 'time', direction: 'back', follows: 'reading' },
  expand: { family: 'workspace', root: 'expand', direction: 'out', follows: 'edge' },
  collapse: { family: 'workspace', root: 'expand', direction: 'in', follows: 'edge' },
  designs: { family: 'designs', root: 'designs', follows: 'reading' },
  dock: { family: 'dock', root: 'dock', follows: 'reading' },
  edgeRight: { family: 'dock', root: 'dock', follows: 'reading' },
  edgeLeft: { family: 'dock', root: 'dock', follows: 'reading' },
  edgeTop: { family: 'dock', root: 'dock', follows: 'reading' },
  edgeBottom: { family: 'dock', root: 'dock', follows: 'reading' },
  select: { family: 'selection', root: 'select', follows: 'reading' },
  clearSelection: { family: 'selection', root: 'select', follows: 'reading' },
  unmark: { family: 'selection', root: 'unmark', follows: 'reading' },
  walkNext: { family: 'selection', root: 'unmark', direction: 'forward', follows: 'reading' },
  source: { family: 'source', root: 'source', follows: 'reading' },
  sourcePrevious: { family: 'source', root: 'source', direction: 'back', follows: 'reading' },
  sourceNext: { family: 'source', root: 'source', direction: 'forward', follows: 'reading' },
  foldNote: { family: 'note', root: 'foldNote', direction: 'in', follows: 'reading' },
  splitRows: { family: 'panes', root: 'splitRows', direction: 'out', follows: 'reading' },
  joinRows: { family: 'panes', root: 'splitRows', direction: 'in', follows: 'reading' },
}

function known(name: string): name is GlyphName {
  return typeof name === 'string' && Object.hasOwn(drawings, name)
}

/** The family contract for a glyph, if it belongs to one. */
export function glyphVariant(name: string): GlyphVariant | undefined {
  return known(name) ? variants[name] : undefined
}

/** The turn glyph.css applies under an ancestor's `data-edge`. */
export function turnFor(name: string, edge: Edge): Turn {
  if (glyphVariant(name)?.follows !== 'edge' || edge === 'right') return 'none'
  return edge === 'left' ? 'mirror' : edge === 'bottom' ? 'clockwise' : 'anticlockwise'
}

/** Unknown or inherited names emit no markup. Only registered paths can be drawn. */
export function glyph(name: string): string {
  if (!known(name)) return ''
  const [base, detail] = drawings[name]
  const cue = name === 'mic' ? '<rect x="14.5" y="9" width="6" height="6" rx=".5"/>' : ''
  const turn = variants[name]?.follows === 'edge' ? '" data-turn="edge' : ''
  return '<svg class="ob-glyph" data-glyph="' + name + turn +
    '" aria-hidden="true" focusable="false" viewBox="0 0 24 24"><path d="' + base +
    '"/><g><path d="' + detail + '"/></g>' + cue + '</svg>'
}

/** Refresh the host's own symbol only. Keep the button, label, badge and focus intact. */
export function installGlyphs(scope: ParentNode = document): void {
  function install(el: Element) {
    const name = el.getAttribute('data-icon') ?? ''
    const current = el.querySelector(':scope > svg.ob-glyph')
    if (current?.getAttribute('data-glyph') === name) return
    current?.remove()
    if (name) el.insertAdjacentHTML('afterbegin', glyph(name))
  }
  if (scope instanceof Element && scope.hasAttribute('data-icon')) install(scope)
  scope.querySelectorAll('[data-icon]').forEach(install)
}

/** One action a button performs. Icon and name always change together. */
export interface IconAction {
  readonly id: string
  readonly icon: GlyphName
  /** Accessible name of the current action. */
  readonly label: string
  /** In aria-keyshortcuts form, such as 'Control+Shift+M'. */
  readonly shortcut?: string
}

export interface IconState {
  /** null removes the attribute. */
  pressed?: boolean | null
  expanded?: boolean | null
  /** Uses aria-disabled so the control stays focusable and explainable. */
  disabled?: boolean
  /** 0 or null hides the badge. Above 99 shows 99+. */
  badge?: number | null
  /** Joins the count to the accessible name: 'Conversations, 3 unread'. */
  badgeLabel?: string
}

const bound = new WeakMap<
  HTMLButtonElement,
  { action: IconAction; badge: number; badgeLabel: string }
>()

function ownGlyph(button: HTMLButtonElement): Element | undefined {
  for (const child of Array.from(button.children)) {
    if (child.localName === 'svg' && child.classList.contains('ob-glyph')) return child
  }
  return undefined
}
function ownBadge(button: HTMLButtonElement): HTMLElement | undefined {
  for (const child of Array.from(button.children)) {
    if (child.localName === 'b' && child.classList.contains('ob-badge')) return child as HTMLElement
  }
  return undefined
}
function name(button: HTMLButtonElement) {
  const own = bound.get(button)
  if (!own) return
  const count = own.badge > 0 && own.badgeLabel ? ', ' + own.badge + ' ' + own.badgeLabel : ''
  button.setAttribute('aria-label', own.action.label + count)
}
function flag(button: HTMLButtonElement, attribute: string, value: boolean | null | undefined) {
  if (value === undefined) return
  if (value === null) button.removeAttribute(attribute)
  else button.setAttribute(attribute, String(value))
}

/** Bind an action to the button. The drawing is replaced only when the icon changes. */
export function setIconAction(button: HTMLButtonElement, action: IconAction): void {
  if (!known(action.icon)) throw Error('Unknown glyph ' + String(action.icon))
  const own = bound.get(button)
  if (own) own.action = action
  else bound.set(button, { action, badge: 0, badgeLabel: '' })
  button.setAttribute('data-action', action.id)
  button.setAttribute('data-icon', action.icon)
  if (action.shortcut) button.setAttribute('aria-keyshortcuts', action.shortcut)
  else button.removeAttribute('aria-keyshortcuts')
  const current = ownGlyph(button)
  if (current?.getAttribute('data-glyph') !== action.icon) {
    current?.remove()
    button.insertAdjacentHTML('afterbegin', glyph(action.icon))
  }
  name(button)
}

/** Change state only. Leaves the drawing, focus and unrelated children alone. */
export function setIconState(button: HTMLButtonElement, state: IconState): void {
  flag(button, 'aria-pressed', state.pressed)
  flag(button, 'aria-expanded', state.expanded)
  if (state.disabled !== undefined) flag(button, 'aria-disabled', state.disabled || null)
  const own = bound.get(button)
  if (own && state.badgeLabel !== undefined) own.badgeLabel = state.badgeLabel
  if (state.badge !== undefined) {
    const count = Math.max(0, Math.floor(state.badge ?? 0)) || 0
    if (own) own.badge = count
    let badge = ownBadge(button)
    if (!badge && count > 0) {
      badge = button.ownerDocument.createElement('b')
      badge.className = 'ob-badge'
      badge.setAttribute('aria-hidden', 'true')
      button.append(badge)
    }
    if (badge) {
      badge.hidden = count === 0
      badge.textContent = count > 99 ? '99+' : count > 0 ? String(count) : ''
    }
  }
  name(button)
}

/** Upgrade an existing button in place. Its other children are kept. */
export function adoptIconButton(
  button: HTMLButtonElement,
  action: IconAction,
  state: IconState = {},
): HTMLButtonElement {
  button.classList.add('ob-icon-button')
  if (!button.hasAttribute('type')) button.setAttribute('type', 'button')
  setIconAction(button, action)
  setIconState(button, state)
  return button
}

/** Create a button bound to one action. No framework, no listeners. */
export function iconButton(
  action: IconAction,
  state: IconState = {},
  doc: Document = document,
): HTMLButtonElement {
  return adoptIconButton(doc.createElement('button'), action, state)
}
