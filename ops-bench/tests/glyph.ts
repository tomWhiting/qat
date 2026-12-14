// Quick toolbar glyphs, still and unlabelled (T01, T02, T05, T09).
// Complements keep their root's landmark stroke and change one part.
// Edge-turned glyphs point along their action. History keeps the reading
// of back and forward on every edge, so its index never turns over.
import {
  adoptIconButton,
  glyph,
  type GlyphName,
  glyphVariant,
  iconButton,
  setIconAction,
  setIconState,
  turnFor,
} from '../ui/glyph.ts'

function check(ok: boolean, message: string) {
  if (!ok) throw Error(message)
}

function paths(name: GlyphName) {
  const svg = glyph(name)
  const found = [...svg.matchAll(/<path d="([^"]*)"/g)].map((m) => m[1] ?? '')
  check(found.length === 2, name + ' draws one landmark and one detail')
  return { svg, base: found[0] ?? '', detail: found[1] ?? '' }
}

// Absolute points of a polyline made from M, L, H and V commands, relative
// or absolute. Arcs and curves are rejected so the comparison stays exact.
function points(d: string): [number, number][] {
  const tokens = d.match(/[a-zA-Z]|-?\d*\.?\d+/g) ?? []
  const out: [number, number][] = []
  let x = 0, y = 0, command = 'M', i = 0
  const next = () => Number(tokens[i++])
  while (i < tokens.length) {
    if (/[a-zA-Z]/.test(tokens[i] ?? '')) command = tokens[i++] ?? ''
    const rel = command === command.toLowerCase()
    switch (command.toUpperCase()) {
      case 'M':
      case 'L': {
        const a = next(), b = next()
        x = rel ? x + a : a
        y = rel ? y + b : b
        break
      }
      case 'H': {
        const a = next()
        x = rel ? x + a : a
        break
      }
      case 'V': {
        const b = next()
        y = rel ? y + b : b
        break
      }
      default:
        throw Error('Unsupported command ' + command)
    }
    out.push([x, y])
  }
  return out
}
const centre = (ps: [number, number][]) => {
  const xs = ps.map((p) => p[0]), ys = ps.map((p) => p[1])
  return [(Math.min(...xs) + Math.max(...xs)) / 2, (Math.min(...ys) + Math.max(...ys)) / 2]
}

// History: one clock root. Forward and Back keep the rim and index and
// replace only the hands. The two chevrons mirror about the dial centre.
const time = paths('time'), ahead = paths('timeForward'), behind = paths('timeBack')
check(
  ahead.base === time.base && behind.base === time.base,
  'Clock rim and index survive each direction',
)
check(
  ahead.detail !== time.detail && behind.detail !== time.detail,
  'Hands give way to a direction',
)
const f = points(ahead.detail), b = points(behind.detail)
check(
  f.length === b.length && f.every(([x, y], i) => b[i]?.[0] === 24 - x && b[i]?.[1] === y),
  'Back mirrors Forward',
)
check(
  centre(f).join() === '12,12' && centre(b).join() === '12,12',
  'Both directions sit on the dial centre',
)
for (const name of ['time', 'timeForward', 'timeBack'] as const) {
  check(
    glyphVariant(name)?.family === 'history' && glyphVariant(name)?.root === 'time',
    name + ' belongs to history',
  )
  for (const edge of ['right', 'left', 'top', 'bottom'] as const) {
    check(turnFor(name, edge) === 'none', name + ' keeps its reading on the ' + edge + ' edge')
  }
  check(!ahead.svg.includes('data-turn'), 'History is never turned by the edge')
}
check(
  glyphVariant('timeForward')?.direction === 'forward' &&
    glyphVariant('timeBack')?.direction === 'back',
  'Directions are declared',
)

// Workspace: expand and collapse share the rail at the dock edge. Expand
// carries the whole sheet and points away from the rail. Collapse is the
// rail alone with an arrow into it. Both turn with the dock edge.
const open = paths('expand'), fold = paths('collapse')
const rail = 'M15.5 3.5'
check(open.base.includes(rail) && fold.base.includes(rail), 'Expand and collapse share the rail')
check(open.base !== fold.base, 'The workspace sheet distinguishes expand at rest')
const out = points(open.detail), back = points(fold.detail)
check((out[1]?.[0] ?? 0) < (out[0]?.[0] ?? 0), 'Expand points away from the rail')
check((back[1]?.[0] ?? 0) > (back[0]?.[0] ?? 0), 'Collapse points into the rail')
check(Math.max(...back.map((p) => p[0])) < 15.5, 'Collapse arrow stops short of the rail')
for (const name of ['expand', 'collapse'] as const) {
  check(paths(name).svg.includes('data-turn="edge"'), name + ' turns with the dock edge')
  check(glyphVariant(name)?.family === 'workspace', name + ' belongs to the workspace family')
}
check(turnFor('expand', 'right') === 'none', 'Right edge is the drawing')
check(turnFor('expand', 'left') === 'mirror', 'Left edge mirrors')
check(
  turnFor('collapse', 'bottom') === 'clockwise' && turnFor('collapse', 'top') === 'anticlockwise',
  'Drawers turn the rail onto their edge',
)

// Designs: stacked cards drawn as paths. No letter, text or image mark.
const designs = paths('designs')
check(!/<text|<rect/.test(designs.svg), 'Designs is drawn, not lettered')
check((designs.base.match(/Z/g) ?? []).length === 1, 'One front card stays still')
check(
  designs.detail.length > 0 && !designs.detail.includes('l2-3'),
  'A card behind fans out, with no picture',
)

// Counts and state never enter the drawing (T09). Unknown names draw nothing.
for (const name of ['review', 'expand', 'designs', 'time', 'inbox', 'write'] as const) {
  const svg = glyph(name)
  check(
    svg.includes('aria-hidden="true"') && !/<b|<text|\d+<\//.test(svg),
    name + ' carries no count or label',
  )
}
check(glyph('constructor') === '' && glyph('nope') === '', 'Unknown names draw nothing')
// Dock family: one frame, a pane against each edge. The four panes are
// exact quarter turns of one another about the centre. Dock itself adds
// a push cue so it never shares a still shape with an edge.
const dock = paths('dock')
const turn = ([x, y]: [number, number]): [number, number] => [24 - y, x]
const box = (ps: [number, number][]) => {
  const xs = ps.map((p) => p[0]), ys = ps.map((p) => p[1])
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)].join()
}
const pane = (name: GlyphName) => points(paths(name).detail.replace(/Z$/, ''))
for (const name of ['edgeRight', 'edgeBottom', 'edgeLeft', 'edgeTop'] as const) {
  check(paths(name).base === dock.base, name + ' keeps the dock frame')
  check(
    glyphVariant(name)?.root === 'dock' && turnFor(name, 'left') === 'none',
    name + ' never turns with the host',
  )
}
check(
  box(pane('edgeRight').map(turn)) === box(pane('edgeBottom')),
  'Bottom is right turned a quarter',
)
check(
  box(pane('edgeBottom').map(turn)) === box(pane('edgeLeft')),
  'Left is bottom turned a quarter',
)
check(box(pane('edgeLeft').map(turn)) === box(pane('edgeTop')), 'Top is left turned a quarter')
check(
  box(pane('edgeRight')).split(',').map(Number)[2] === 17.5,
  'Right pane sits against the right side',
)
check(dock.detail !== paths('edgeRight').detail, 'Dock and right edge differ at rest')

// Selection: clear keeps select's brackets and crosses out the pointer.
check(paths('clearSelection').base === paths('select').base, 'Clear keeps the selection brackets')
check(
  paths('unmark').base !== paths('select').base && paths('more').svg !== '',
  'Unmark and more are drawn',
)

// Icon buttons over a minimal element: the drawing is stable, the name
// follows the action, the badge stays outside and other children survive.
class Node_ {
  children: Node_[] = []
  attributes = new Map<string, string>()
  parent: Node_ | null = null
  hidden = false
  textContent = ''
  className = ''
  ownerDocument = fakeDoc
  localName: string
  constructor(localName: string) {
    this.localName = localName
  }
  get classList() {
    return {
      contains: (c: string) =>
        (this.className || (this.attributes.get('class') ?? '')).split(' ').includes(c),
      add: (c: string) => {
        if (!this.classList.contains(c)) this.className = (this.className + ' ' + c).trim()
      },
    }
  }
  setAttribute(k: string, v: string) {
    this.attributes.set(k, v)
  }
  getAttribute(k: string) {
    return this.attributes.get(k) ?? null
  }
  hasAttribute(k: string) {
    return this.attributes.has(k)
  }
  removeAttribute(k: string) {
    this.attributes.delete(k)
  }
  append(child: Node_) {
    child.parent = this
    this.children.push(child)
  }
  remove() {
    if (this.parent) this.parent.children = this.parent.children.filter((c) => c !== this)
  }
  insertAdjacentHTML(_: string, html: string) {
    const svg = new Node_('svg')
    for (const [, k, v] of html.matchAll(/ ([a-z-]+)="([^"]*)"/g)) {
      svg.setAttribute(k ?? '', v ?? '')
    }
    svg.parent = this
    this.children.unshift(svg)
  }
}
const fakeDoc = { createElement: (tag: string) => new Node_(tag) }
const as = <T>(x: unknown) => x as T
const doc = as<Document>(fakeDoc)

const conversations = { id: 'inbox', icon: 'inbox', label: 'Conversations' } as const
const button = iconButton(conversations, { badge: 3, badgeLabel: 'unread' }, doc)
const node = as<Node_>(button)
check(
  node.getAttribute('aria-label') === 'Conversations, 3 unread',
  'Count joins the accessible name',
)
check(
  node.getAttribute('type') === 'button' && node.getAttribute('data-action') === 'inbox',
  'Bound to its action',
)
const drawing = node.children[0]
const badge = node.children.find((c) => c.className === 'ob-badge')
check(
  drawing?.getAttribute('data-glyph') === 'inbox' && badge?.textContent === '3',
  'One drawing and one badge',
)
check(badge?.getAttribute('aria-hidden') === 'true', 'Badge stays out of the accessibility tree')
setIconState(button, { badge: 12, pressed: true })
check(
  node.children[0] === drawing &&
    node.children.filter((c) => c.className === 'ob-badge').length === 1,
  'State keeps the drawing',
)
check(
  badge?.textContent === '12' && node.getAttribute('aria-pressed') === 'true',
  'Two digits and pressed',
)
setIconState(button, { badge: 140, pressed: null, disabled: true })
check(
  badge?.textContent === '99+' && !node.hasAttribute('aria-pressed') &&
    node.getAttribute('aria-disabled') === 'true',
  'Clamp and clear',
)
setIconState(button, { badge: 0, disabled: false })
check(
  badge?.hidden === true && node.getAttribute('aria-label') === 'Conversations' &&
    !node.hasAttribute('aria-disabled'),
  'Zero hides',
)
setIconAction(button, { ...conversations, label: 'Conversations (2)' })
check(node.children[0] === drawing, 'Same icon keeps the same SVG node')

// Expand turns into collapse: icon, name and shortcut change together and
// a host child such as a hidden letter is left in place.
const host = as<HTMLButtonElement>(new Node_('button'))
const letter = new Node_('b')
as<Node_>(host).append(letter)
adoptIconButton(host, {
  id: 'workspace',
  icon: 'expand',
  label: 'Open workspace',
  shortcut: 'Control+Shift+O',
})
const first = as<Node_>(host).children[0]
setIconAction(host, { id: 'quick', icon: 'collapse', label: 'Quick actions' })
const h = as<Node_>(host)
check(
  h.children[0] !== first && h.children[0]?.getAttribute('data-glyph') === 'collapse',
  'New action, new drawing',
)
check(
  h.getAttribute('aria-label') === 'Quick actions' && !h.hasAttribute('aria-keyshortcuts'),
  'Name and shortcut follow',
)
check(h.children.includes(letter) && h.children.length === 2, 'Unrelated children survive')
let refused = false
try {
  setIconAction(host, { id: 'x', icon: as<GlyphName>('constructor'), label: 'x' })
} catch {
  refused = true
}
check(
  refused && h.getAttribute('aria-label') === 'Quick actions',
  'Unknown icon is refused without changing the name',
)
// Source steps keep the brackets and point in reading order. Up is
// previous and down is next on every edge. foldNote shares nothing with
// the workspace arrows or export, so a still reader cannot confuse them.
const source = paths('source'), earlier = paths('sourcePrevious'), later = paths('sourceNext')
check(earlier.base === source.base && later.base === source.base, 'Source steps keep the brackets')
const up = points(earlier.detail), down = points(later.detail)
check(
  (up[1]?.[1] ?? 0) < (up[0]?.[1] ?? 0) && (down[1]?.[1] ?? 0) > (down[0]?.[1] ?? 0),
  'Previous points up, next down',
)
check(
  up.every(([x, y], i) => down[i]?.[0] === x && down[i]?.[1] === 24 - y),
  'Next mirrors previous',
)
check(centre(up).join() === '12,12' && centre(down).join() === '12,12', 'Steps sit on the centre')
for (const name of ['sourcePrevious', 'sourceNext', 'foldNote'] as const) {
  for (const edge of ['right', 'left', 'top', 'bottom'] as const) {
    check(turnFor(name, edge) === 'none', name + ' never turns on the ' + edge + ' edge')
  }
  check(!glyph(name).includes('data-turn'), name + ' carries no edge turn')
}
const note = paths('foldNote')
for (const other of ['expand', 'collapse', 'export', 'more', 'timeBack'] as const) {
  const o = paths(other)
  check(note.base !== o.base && note.detail !== o.detail, 'foldNote differs from ' + other)
}
const folds = points(note.detail)
const baseline = points(note.base)
check(
  Math.max(...folds.map((p) => p[1])) < (baseline[0]?.[1] ?? 0),
  'The fold stops above the baseline',
)
check(centre([...folds, ...baseline]).join() === '12,12', 'foldNote is centred')

// Motion is optional: transitions and hover travel exist only when the
// reader has not asked for reduced motion and the host has not turned it off.
// The project compiles without Node types, so name only what is used.
const fsModule = 'node:fs'
const { readFileSync } = (await import(fsModule)) as {
  readFileSync(path: URL, encoding: 'utf8'): string
}
const css = readFileSync(new URL('../ui/glyph.css', import.meta.url), 'utf8')
const motion = css.indexOf('@media (prefers-reduced-motion: no-preference)')
check(motion > 0, 'Motion sits behind the reduced-motion query')
check(!css.slice(0, motion).includes('transition'), 'No transition outside the motion query')
for (
  const rule of css.slice(motion).split('\n').filter((l: string) =>
    l.includes('transition') || l.includes('var(--ob-glyph-travel')
  )
) {
  check(
    rule.includes(':root:not([data-motion=off])') || !rule.includes('{'),
    'Motion off wins: ' + rule.trim(),
  )
}
for (const name of ['sourcePrevious', 'sourceNext', 'foldNote']) {
  check(css.includes('[data-glyph=' + name + ']'), name + ' declares its travel')
}
// Stacked panes (T13). Both keep the outer frame. Split adds a full-width
// division and its rows point apart; join has no division and its rows
// point together. Each is symmetric about the centre line and never turns.
const splitRows = paths('splitRows'), joinRows = paths('joinRows')
check(
  splitRows.base === joinRows.base && splitRows.base === paths('dock').base,
  'Panes keep the shared frame',
)
const runs = (d: string) => d.split(/(?=M)/).map(points)
const flipY = (ps: [number, number][]) => ps.map(([x, y]) => [x, 24 - y] as [number, number])
const [division, splitUp, splitDown] = runs(splitRows.detail)
check(box(division ?? []) === '3.5,12,20.5,12', 'Split divides the frame across its full width')
check(
  !runs(joinRows.detail).some((r) => r.length === 2 && r[0]?.[1] === r[1]?.[1]),
  'Join has no division',
)
const [joinUp, joinDown] = runs(joinRows.detail)
const apex = (r: [number, number][] | undefined) => r?.[1]?.[1] ?? 0,
  arm = (r: [number, number][] | undefined) => r?.[0]?.[1] ?? 0
check(apex(splitUp) < arm(splitUp) && apex(splitDown) > arm(splitDown), 'Split rows point apart')
check(apex(joinUp) > arm(joinUp) && apex(joinDown) < arm(joinDown), 'Join rows point together')
check(
  box(flipY(splitUp ?? [])) === box(splitDown ?? []) &&
    box(flipY(joinUp ?? [])) === box(joinDown ?? []),
  'Rows mirror about the centre',
)
check(Math.min(...(splitUp ?? []).map((p) => p[1])) - 3.5 >= 3, 'Chevrons clear the frame')
check(
  glyphVariant('joinRows')?.root === 'splitRows' && glyphVariant('splitRows')?.direction === 'out',
  'Pane contract',
)
for (const name of ['splitRows', 'joinRows'] as const) {
  check(
    turnFor(name, 'top') === 'none' && !glyph(name).includes('data-turn'),
    name + ' never turns',
  )
  check(css.includes('[data-glyph=' + name + ']'), name + ' declares its travel')
}
check(splitRows.detail !== paths('split').detail, 'Rows differ from the side-by-side split')
const take = paths('snapshot'), finish = paths('snapshotStop')
check(
  take.base === finish.base && take.detail !== finish.detail,
  'Keep camera, change lens to stop',
)
check(glyphVariant('snapshotStop')?.root === 'snapshot', 'Snapshot root')
const nextStep = paths('walkNext'), removeMark = paths('unmark')
check(nextStep.base === removeMark.base, 'Adding a step stays on the pin')
check(
  nextStep.detail.startsWith(removeMark.detail) &&
    JSON.stringify(points(nextStep.detail).slice(2)) === '[[12,8],[12,13]]',
  'New step completes a plus inside the pin',
)
check(glyphVariant('walkNext')?.direction === 'forward', 'New step advances the walk')
check(
  paths('transcript').base === paths('mic').base && glyphVariant('transcript')?.root === 'mic',
  'The transcript keeps the speech waveform',
)
const captureActions = [
  'walkthrough',
  'walkNext',
  'transcript',
  'mic',
  'settings',
  'snapshot',
  'snapshotStop',
  'interact',
  'select',
  'resume',
  'pause',
  'discard',
  'check',
] as const
const silhouettes = captureActions.map((name) => {
  const { base, detail } = paths(name)
  return base + detail
})
check(new Set(silhouettes).size === captureActions.length, 'Capture actions differ at rest')
for (const name of captureActions) {
  check(
    !!glyph(name) && turnFor(name, 'left') === 'none',
    name + ' remains readable on either side',
  )
}
console.log('glyph: ok')
