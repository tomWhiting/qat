import { glyphVariant, iconButton, setIconAction, setIconState } from './glyph.ts'

// A trace is an ordered set of recorded exchanges, never a request queue.
type Passage = {
  path: string
  role: string
  first: number
  last: number
  byte: number
  text: string
}
type Step = {
  id: string
  request: { action: 'read'; case: string; role: string; revision?: string }
  reply:
    | { result: 'refused'; reason: string }
    | { result: 'ok'; case: string; revision: string; matches: Passage[]; more: boolean }
}
type Trace = { version: 1; subject: 'ops.bench.evidence'; steps: Step[] }
const encoder = new TextEncoder()
const size = (value: string) => encoder.encode(value).length

function fields(value: unknown, ...names: string[]): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value) &&
    Object.keys(value).length === names.length && names.every((name) => Object.hasOwn(value, name))
}
function bounded(value: unknown, min: number, max: number): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= min && value <= max
}
function words(value: unknown, max: number): value is string {
  return typeof value === 'string' && !!value.trim() && value.length <= max &&
    !/[\r\n\uD800-\uDFFF]/u.test(value) && size(value) <= max
}
function pin(value: unknown) {
  return typeof value === 'string' && /^[0-9a-f]{40}$/.test(value)
}

// Mirror the public station's role, line, UTF-8 and response bounds. These
// checks establish internal consistency only. There is no checkout to read.
function passage(value: unknown, role: string) {
  if (!fields(value, 'role', 'path', 'first', 'last', 'byte', 'text')) return false
  const { first, last, byte, text } = value
  if (
    value.role !== role || !words(value.path, 512) || !bounded(first, 1, 65536) ||
    !bounded(last, first, 65536) || !bounded(byte, 0, 65535) ||
    typeof text !== 'string' || !text || /[\uD800-\uDFFF]/u.test(text)
  ) return false
  const length = size(text)
  return length <= 16384 && byte + length <= 65536 &&
    text.slice(0, -1).split('\n').length === last - first + 1
}
function validStep(value: unknown): value is Step {
  if (!fields(value, 'id', 'request', 'reply') || !words(value.id, 128)) return false
  const { request, reply } = value
  if (
    !fields(request, 'action', 'case', 'role') &&
    !(fields(request, 'action', 'case', 'role', 'revision') && words(request.revision, 1024))
  ) return false
  const role = request.role
  if (
    request.action !== 'read' || !words(request.case, 128) || !words(role, 128) ||
    size(JSON.stringify(request)) > 1024
  ) return false
  // Keep a refused short pin as evidence of the request. A successful
  // response must always identify a complete matching revision below.
  if (fields(reply, 'result', 'reason')) {
    return reply.result === 'refused' && words(reply.reason, 256)
  }
  return fields(reply, 'result', 'case', 'revision', 'matches', 'more') &&
    reply.result === 'ok' && reply.case === request.case && pin(reply.revision) &&
    (request.revision === undefined || request.revision === reply.revision) &&
    typeof reply.more === 'boolean' && Array.isArray(reply.matches) &&
    reply.matches.length <= 64 && (!reply.more || reply.matches.length > 0) &&
    reply.matches.every((item) => passage(item, role)) &&
    size(JSON.stringify(reply)) <= 48 * 1024
}

export function readTrace(value: unknown): Trace | undefined {
  if (
    !fields(value, 'version', 'subject', 'steps') || value.version !== 1 ||
    value.subject !== 'ops.bench.evidence' || !Array.isArray(value.steps) ||
    value.steps.length > 64
  ) return
  const ids = new Set<string>()
  const steps: Step[] = []
  for (const step of value.steps) {
    if (!validStep(step) || ids.has(step.id)) return
    ids.add(step.id)
    steps.push(step)
  }
  return { version: 1, subject: value.subject, steps }
}

type Line = { line: number; byte: number; text: string }
export function sourceLines(match: Passage): Line[] {
  let byte = match.byte
  return match.text.split(/(?<=\n)/u).map((text, i) => {
    const line = { line: match.first + i, byte, text }
    byte += size(text)
    return line
  })
}

// Stay in the selected occurrence. Never match across two adjacent
// fragments. Convert UTF-16 to byte offsets incrementally on long lines.
export function findPassage(lines: readonly Line[], query: string) {
  const hits: { row: number; line: number; byte: number; start: number }[] = []
  if (!query || query.length > 120 || /[\r\n\uD800-\uDFFF]/u.test(query)) return hits
  const width = size(query)
  for (const [row, { text, byte, line }] of lines.entries()) {
    let offset = byte, from = 0
    for (;;) {
      const start = text.indexOf(query, from)
      if (start < 0) break
      if (start > from) offset += size(text.slice(from, start))
      hits.push({ row, line, byte: offset, start })
      from = start + query.length
      offset += width
    }
  }
  return hits
}

type Direction = 'back' | 'forward'
type Cursor = Readonly<{ index: number; total: number; visit: number; allowed: boolean }>
export function stepAction(direction: Direction, visit: number) {
  const icon = direction === 'back' ? 'timeBack' : 'timeForward'
  return { id: 'trace.' + direction, icon, direction, visit } as const
}

// Only the host owns permission, bounds and the current visit. Even a
// delayed event for the same occurrence on a second visit is stale.
export function destination(state: Cursor, event: unknown): number | undefined {
  if (
    state.allowed !== true || !bounded(state.total, 1, 64) ||
    !bounded(state.index, 0, state.total - 1) || !Number.isSafeInteger(state.visit) ||
    !fields(event, 'direction', 'icon', 'id', 'visit') || event.visit !== state.visit ||
    (event.direction !== 'back' && event.direction !== 'forward')
  ) return
  const action = stepAction(event.direction, state.visit)
  if (
    action.icon !== event.icon || action.id !== event.id ||
    glyphVariant(action.icon)?.direction !== action.direction
  ) return
  const index = state.index + (action.direction === 'back' ? -1 : 1)
  return index >= 0 && index < state.total ? index : undefined
}

const element = (id: string) => document.getElementById(id)!
function text<K extends keyof HTMLElementTagNameMap>(tag: K, content: string) {
  const node = document.createElement(tag)
  node.textContent = content
  return node
}

// The reader only hides delimiters. Each visible run points back into one
// original line, so a search hit never needs a second text search.
type Run = { start: number; end: number; tag: 'span' | 'em' | 'strong' | 'code'; target?: string }
export function fragments(value: string, base = 0): Run[] {
  const runs: Run[] = []
  // One-level inline markup. References are labels, never anchors or URLs
  // to fetch. Unsupported markup and HTML remain literal text.
  const syntax =
    /\[[^\[\]]+\]\((?:[^()\r\n]|\([^()\r\n]*\))*\)|`[^`\n]+`|(?<![\w*_])(\*\*?|__?)(?![\s*_])[^*_\n]+(?<!\s)\1(?![\w*_])/gu
  let at = 0
  for (const m of value.matchAll(syntax)) {
    const from = m.index, token = m[0]
    if (from > at) runs.push({ start: base + at, end: base + from, tag: 'span' })
    at = from + token.length
    if (token.startsWith('[')) {
      const boundary = token.indexOf('](')
      runs.push({
        start: base + from + 1,
        end: base + from + boundary,
        tag: 'span',
        target: token.slice(boundary + 2, -1),
      })
    } else {
      const width = m[1]?.length ?? 1
      runs.push({
        start: base + from + width,
        end: base + at - width,
        tag: !m[1] ? 'code' : width === 2 ? 'strong' : 'em',
      })
    }
  }
  if (at < value.length) runs.push({ start: base + at, end: base + value.length, tag: 'span' })
  return runs
}

export function inlineHit<T extends Run>(runs: readonly T[], start: number, length: number) {
  return runs.find((r) => r.start <= start && r.end >= start + length)
}

export function tableCells(line: string) {
  const cells: { text: string; start: number }[] = []
  if (!line.startsWith('|') || !line.trimEnd().endsWith('|') || line.includes('\\|')) return cells
  let at = 1
  for (const part of line.trimEnd().split('|').slice(1, -1)) {
    const value = part.trim()
    cells.push({ text: value, start: at + part.indexOf(value) })
    at += part.length + 1
  }
  return cells
}

type Printed = Run & { node: HTMLElement }

function tag(node: HTMLElement, id: string, label: string) {
  node.dataset.review = 'trace-' + id
  node.dataset.label = label.trim().replace(/\s+/g, ' ').slice(0, 85).replace(
    /[\uD800-\uDBFF]$/,
    '',
  )
  return node
}

function reading(lines: Line[], mapped: Printed[][], pin: string) {
  const view = document.createElement('div')
  view.className = 'trace-reading'
  const rows = lines.map((l) => l.text.replace(/\r?\n$/, ''))
  const offset = mapped.length
  for (const _ of rows) mapped.push([])
  function write(parent: HTMLElement, i: number, value: string, start = 0) {
    for (const run of fragments(value, start)) {
      const node = text(run.tag, rows[i]!.slice(run.start, run.end))
      if (run.target !== undefined) {
        node.className = 'trace-reference'
        node.title = run.target
        const line = lines[i]!
        const byte = line.byte + size(line.text.slice(0, run.start))
        tag(
          node,
          pin + '-reading-' + line.line + '-' + byte,
          'Line ' + line.line + ' · ' + node.textContent,
        )
      }
      mapped[offset + i]!.push({ ...run, node })
      parent.append(node)
    }
    if (!parent.dataset.review && parent.localName !== 'td' && parent.localName !== 'th') {
      tag(
        parent,
        pin + '-block-' + lines[i]!.line,
        'Line ' + lines[i]!.line + ' · ' + parent.textContent,
      )
    }
  }
  let paragraph: HTMLElement | undefined
  let fence: HTMLElement | undefined
  for (let i = 0; i < rows.length; i++) {
    const row = rows[i]!
    if (row.startsWith('```')) {
      paragraph = undefined
      if (fence) fence = undefined
      else {
        fence = document.createElement('code')
        fence.className = 'trace-code'
        view.append(fence)
      }
      continue
    }
    if (fence) {
      const node = text('span', row)
      tag(node, pin + '-code-' + lines[i]!.line, 'Code line ' + lines[i]!.line)
      fence.append(node, '\n')
      mapped[offset + i]!.push({ node, start: 0, end: row.length, tag: 'code' })
      continue
    }
    if (!row.trim()) {
      paragraph = undefined
      continue
    }
    const bullet = /^(?:(\d{1,9})\.|[-+*])\s+/
    const first = bullet.exec(row)
    if (first) {
      paragraph = undefined
      const list = document.createElement(first[1] ? 'ol' : 'ul')
      for (;;) {
        const item = rows[i]!
        const prefix = bullet.exec(item)
        if (!prefix || !!prefix[1] !== !!first[1]) break
        const point = document.createElement('li')
        if (prefix[1]) point.value = Number(prefix[1])
        write(point, i, item.slice(prefix[0].length), prefix[0].length)
        list.append(point)
        i++
        if (i >= rows.length) break
      }
      i--
      view.append(list)
      continue
    }
    if (row.startsWith('> ')) {
      if (paragraph?.localName !== 'blockquote') {
        paragraph = document.createElement('blockquote')
        view.append(paragraph)
      } else paragraph.append(' ')
      write(paragraph, i, row.slice(2), 2)
      continue
    }
    const heading = /^#{1,6}\s+/.exec(row)
    if (heading) {
      paragraph = undefined
      const title = document.createElement(heading[0].trim().length < 3 ? 'h2' : 'h3')
      write(title, i, row.slice(heading[0].length), heading[0].length)
      view.append(title)
      continue
    }
    const cells = tableCells(row)
    const rule = cells.length ? tableCells(rows[i + 1] ?? '') : []
    if (
      cells.length > 1 && cells.length === rule.length &&
      rule.every((c) => /^:?-{3,}:?$/.test(c.text))
    ) {
      paragraph = undefined
      const port = document.createElement('div')
      port.className = 'trace-table'
      port.tabIndex = 0
      port.setAttribute('role', 'region')
      port.ariaLabel = 'Recorded table'
      const table = document.createElement('table')
      const add = (row: HTMLTableRowElement, values: typeof cells, header: boolean) => {
        for (const [column, cell] of values.entries()) {
          const item = document.createElement(header ? 'th' : 'td')
          if (header) item.scope = 'col'
          write(item, i, cell.text, cell.start)
          const heading = table.tHead?.rows[0]?.cells[column]?.textContent
          tag(
            item,
            pin + '-cell-' + lines[i]!.line + '-c' + (column + 1),
            'Line ' + lines[i]!.line + ' · ' + (heading ? heading + ' · ' : '') +
              item.textContent,
          )
          row.append(item)
        }
      }
      add(table.createTHead().insertRow(), cells, true)
      i++
      const body = table.createTBody()
      while (i + 1 < rows.length) {
        const next = tableCells(rows[i + 1]!)
        if (next.length !== cells.length) break
        i++
        add(body.insertRow(), next, false)
      }
      port.append(table)
      view.append(port)
      continue
    }
    if (paragraph?.localName !== 'p') {
      paragraph = document.createElement('p')
      view.append(paragraph)
    } else paragraph.append(' ')
    write(paragraph, i, row)
  }
  return view
}

function show(step: Step, hasNext: boolean) {
  const body = document.createDocumentFragment()
  const pin = encodeURIComponent(step.id)
  const { request, reply } = step
  const refused = reply.result === 'refused'
  const revision = refused ? request.revision : reply.revision
  const label = (value: string) =>
    value.charAt(0).toUpperCase() + value.slice(1).replaceAll('-', ' ')
  const heading = label(request.case) + ' · ' + label(request.role)
  const passages: number[] = []
  const lines: Line[] = [], nodes: HTMLElement[] = []
  const variants: { source: HTMLElement; prose: HTMLElement }[] = []
  const mapped: Printed[][] = []
  let result: string
  if (refused) {
    result = 'Read refused'
    body.append(
      tag(text('h2', result), pin + '-status', result),
      tag(text('p', reply.reason), pin + '-reason', reply.reason),
    )
  } else if (!reply.matches.length) {
    const plan = request.case === 'comment-plan' && request.role === 'decision'
    result = plan ? 'At this point the plan existed.' : 'No matching passage'
    body.append(tag(text('h2', result), pin + '-status', result))
    if (plan) {
      body.append(
        tag(
          text('p', 'There was no decision passage in this record.'),
          pin + '-absence',
          'No decision in this record',
        ),
      )
    }
    if (hasNext) {
      const hint = text('p', 'Next recorded read · →')
      hint.className = 'trace-hint'
      body.append(hint)
    }
  } else {
    result = reply.matches.length === 1 ? 'One passage' : reply.matches.length + ' passages'
    if (request.role === 'reported-failure') {
      body.append(
        text('p', 'A report of a failure. No execution receipt is attached to this read.'),
      )
    }
    if (reply.more) {
      result += ' · Additional passages omitted'
      body.append(text('p', 'Additional passages omitted from the recorded reply.'))
    }
    for (const [index, match] of reply.matches.entries()) {
      const key = pin + '-p' + (index + 1)
      const part = document.createElement('section')
      const location = document.createElement('div')
      location.className = 'trace-location'
      const range = match.first === match.last
        ? 'Line ' + match.first
        : 'Lines ' + match.first + '–' + match.last
      location.append(
        text('code', match.path),
        text('span', range),
        text('span', 'Bytes [' + match.byte + ', ' + (match.byte + size(match.text)) + ')'),
      )
      tag(location, key + '-location', match.path + ' · ' + range)
      const source = document.createElement('pre')
      source.className = 'trace-source'
      const rows = sourceLines(match)
      for (const line of rows) {
        const row = document.createElement('span')
        row.className = 'trace-line'
        tag(
          row,
          key + '-source-' + line.line + '-' + line.byte,
          'Source line ' + line.line + ' · ' + line.text,
        )
        row.dataset.byte = String(line.byte)
        row.dataset.line = String(line.line)
        const copy = text('span', line.text)
        copy.className = 'trace-text'
        row.append(copy)
        source.append(row)
        lines.push(line)
        passages.push(index)
        nodes.push(copy)
      }
      part.append(location, source)
      if (/\.(?:md|markdown)$/i.test(match.path)) {
        const prose = reading(rows, mapped, key)
        variants.push({ source, prose })
        part.append(prose)
      } else mapped.length += rows.length
      body.append(part)
    }
  }
  // A stale mark can be rejected against this detached view before
  // the current title, selection or visible passage changes.
  function publish() {
    const main = element('traceStep')
    main.dataset.id = step.id
    main.dataset.state = refused ? 'refused' : lines.length ? 'ok' : 'empty'
    tag(element('traceTitle'), pin + '-heading', heading).textContent = heading
    element('tracePin').hidden = !revision
    element('traceBasis').textContent = refused ? 'Requested revision' : 'Revision'
    tag(element('traceRevision'), pin + '-revision', 'Revision · ' + (revision ?? '')).textContent =
      revision ?? ''
    tag(element('traceRaw'), pin + '-raw', 'Request and reply · ' + heading).textContent = JSON
      .stringify(step, null, 2)
    element('exchange').hidden = false
    element('traceBody').replaceChildren(body)
  }
  return { publish, passages, lines, nodes, variants, mapped, summary: heading + ' · ' + result }
}

type Page = ReturnType<typeof show>
type Address = { passage: number; line: number; byte: number }
type Citation = Address & { end: number }
type Quote = { anchor: Address; focus: Address }
type Position = {
  index: number
  step: string
  revision: string | null
  view: 'reading' | 'source'
  scroll: number
  raw: boolean
  find: boolean
}

function revisionOf(step: Step) {
  const revision = step.reply.result === 'ok' ? step.reply.revision : step.request.revision
  return revision && pin(revision) ? revision : null
}

// The room owns the version of the whole design. Pin the occurrence
// independently inside it. Never merge a supplied snapshot into local state.
export function readPosition(trace: Trace, value: unknown): Position | undefined {
  if (!value || typeof value !== 'object') return
  const { index, step, revision, view, scroll, raw, find } = value as Record<string, unknown>
  if (
    !bounded(index, 0, trace.steps.length - 1) || !bounded(scroll, 0, 67108864) ||
    typeof raw !== 'boolean' || typeof find !== 'boolean' ||
    (view !== 'reading' && view !== 'source')
  ) return
  const saved = trace.steps[index]!
  if (saved.id !== step || revision !== revisionOf(saved)) return
  const matches = saved.reply.result === 'ok' ? saved.reply.matches : []
  if (view === 'reading' && !matches.some((m) => /\.(md|markdown)$/i.test(m.path))) return
  if (find && !matches.length) return
  return { index, step: saved.id, revision: revisionOf(saved), view, scroll, raw, find }
}

// The DOM uses UTF-16 offsets. Refuse a byte inside a scalar rather than
// moving it onto a neighbouring character (including a leading BOM).
export function sourceOffset(line: Line, byte: unknown) {
  if (!bounded(byte, line.byte, 65536)) return
  const encoded = encoder.encode(line.text)
  if (byte > line.byte + encoded.length) return
  try {
    return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(
      encoded.subarray(0, byte - line.byte),
    ).length
  } catch {
    return
  }
}

function resolve(page: Page, source: boolean, point: unknown) {
  if (!point || typeof point !== 'object') return
  const { passage, line, byte } = point as Record<string, unknown>
  const row = page.lines.findIndex((item, i) => page.passages[i] === passage && item.line === line)
  if (row < 0) return
  const start = sourceOffset(page.lines[row]!, byte)
  if (start === undefined) return
  const runs = !source && page.mapped[row]
  const run = runs && inlineHit(runs, start, 0)
  if (runs && !run) return
  return {
    row,
    start,
    node: run ? run.node : page.nodes[row]!,
    offset: start - (run ? run.start : 0),
  }
}

function locateCitation(page: Page, source: boolean, point: unknown) {
  if (!fields(point, 'passage', 'line', 'byte', 'end') || !bounded(point.byte, 0, 65535)) return
  const at = resolve(page, source, point)
  if (!at) return
  const { row, start } = at, line = page.lines[row]!
  const end = sourceOffset(line, point.end)
  if (end === undefined || end <= start) return
  const runs = page.mapped[row]
  if (!source && runs && !inlineHit(runs, start, end - start)) return
  return { row, line: line.line, byte: point.byte, start, width: end - start }
}
type Restored = ReturnType<typeof locateCitation> | null

function selectedText(page: Page, source: boolean): Quote | undefined {
  const selection = document.getSelection()
  if (!selection || !selection.rangeCount || selection.isCollapsed) return
  const range = selection.getRangeAt(0)
  function endpoint(start: boolean) {
    const node = start ? range.startContainer : range.endContainer
    const offset = start ? range.startOffset : range.endOffset
    const owner = node instanceof Element ? node : node.parentElement
    if (!owner?.closest('.trace-source,.trace-reading') || owner.closest('[hidden]')) return
    // Native drag endpoints are usually in text. Select-all on a paragraph,
    // heading or table cell puts them on the containing element instead.
    for (let n = 0; n < page.lines.length; n++) {
      const i = start ? n : page.lines.length - 1 - n
      const line = page.lines[i]!
      const leaves = !source && page.mapped[i] || [{ node: page.nodes[i]!, start: 0 }]
      for (let j = 0; j < leaves.length; j++) {
        const leaf = leaves[start ? j : leaves.length - 1 - j]!
        let position = leaf.start
        if (leaf.node.contains(node)) {
          const prefix = document.createRange()
          prefix.selectNodeContents(leaf.node)
          prefix.setEnd(node, offset)
          position += prefix.toString().length
        } else if (node.contains(leaf.node) && range.intersectsNode(leaf.node)) {
          if (!start) position += leaf.node.textContent.length
        } else continue
        const before = line.text.slice(0, position)
        if (/[\uD800-\uDBFF]$/.test(before)) return
        return { passage: page.passages[i]!, line: line.line, byte: line.byte + size(before) }
      }
    }
    return
  }
  const first = endpoint(true), last = endpoint(false)
  if (!first || !last || first.passage !== last.passage) return
  const forward = selection.anchorNode === range.startContainer &&
    selection.anchorOffset === range.startOffset
  return forward ? { anchor: first, focus: last } : { anchor: last, focus: first }
}

// A find marker can split a leaf into text, mark and text. Resolve its
// endpoints after the marker has been painted, in original drag direction.
function edge(at: NonNullable<ReturnType<typeof resolve>>): [Node, number] {
  const walk = document.createTreeWalker(at.node, NodeFilter.SHOW_TEXT)
  let offset = at.offset
  for (let node = walk.nextNode(); node; node = walk.nextNode()) {
    const length = node.textContent?.length ?? 0
    if (length && offset <= length) return [node, offset]
    offset -= length
  }
  return [at.node, 0]
}

function replay(trace: Trace) {
  const main = element('traceStep'), nav = element('traceTools')
  const exchange = element('exchange') as HTMLDetailsElement
  const input = element('traceFind') as HTMLInputElement
  const hits = element('traceHits')
  const search = iconButton({
    id: 'trace.find',
    icon: 'search',
    label: 'Find in source',
    shortcut: '/',
  }, { expanded: false })
  search.id = 'traceSearch'
  search.title = 'Find in source · /'
  search.setAttribute('aria-controls', input.id)
  tag(search, 'search', 'Find in source')
  tag(input, 'find', 'Find exact text')
  tag(element('traceRecord'), 'record', 'Request and reply')
  element('traceLookup').prepend(search)

  // Identical inputs and replies at two positions have independent views.
  const places = trace.steps.map(() => ({
    top: 0,
    raw: false,
    query: '',
    hit: 0,
    source: false,
    restored: undefined as Restored,
    tables: [] as number[],
  }))
  const tables = () => main.querySelectorAll<HTMLElement>('.trace-table')
  let state: Cursor = { index: 0, total: places.length, visit: 0, allowed: true }
  let page: ReturnType<typeof show>
  let found: ReturnType<typeof findPassage> = []
  const toggle = iconButton({ id: 'trace.source', icon: 'source', label: 'Source', shortcut: 'S' })
  toggle.id = 'traceMode'
  const label = document.createTextNode('')
  toggle.append(label)
  element('tracePin').append(toggle)
  function display(source: boolean) {
    toggle.hidden = !page.variants.length
    main.dataset.view = source || toggle.hidden ? 'source' : 'reading'
    if (toggle.hidden) return
    for (const variant of page.variants) {
      variant.source.hidden = !source
      variant.prose.hidden = source
    }
    const name = source ? 'Reading' : 'Source'
    tag(toggle, 'mode', name)
    label.data = name
    toggle.title = name + ' · S'
    setIconAction(toggle, {
      id: source ? 'trace.reading' : 'trace.source',
      icon: source ? 'transcript' : 'source',
      label: name,
      shortcut: 'S',
    })
  }
  let marked: { node: HTMLElement; original: string; citation: Citation } | undefined
  function mark(scroll: boolean, revealSyntax = false) {
    const place = places[state.index]!
    const local = place.restored === undefined
    const hit = local ? found[place.hit] : place.restored
    const length = place.restored?.width ?? place.query.length
    if (marked) marked.node.textContent = marked.original
    marked = undefined
    const runs = hit && page.mapped[hit.row]
    const run = hit && runs && inlineHit(runs, hit.start, length)
    if (revealSyntax && runs && !run) place.source = true
    display(place.source)
    if (!hit) {
      hits.textContent = local && place.query ? 'No matches' : ''
      return
    }
    const { row, line, start, byte } = hit
    const source = page.lines[row]!.text
    const location = 'Line ' + line + ' · Byte ' + byte
    if (!place.source && runs && !run) {
      hits.textContent = 'In source · ' + location
      return
    }
    const rendered = place.source ? undefined : run
    const node = rendered?.node ?? page.nodes[row]!
    const from = rendered?.start ?? 0
    const original = source.slice(from, rendered?.end)
    const phrase = source.slice(start, start + length)
    const mark = text('mark', phrase)
    mark.dataset.line = String(line)
    mark.dataset.byte = String(byte)
    mark.setAttribute('aria-current', 'true')
    marked = {
      node,
      original,
      citation: { passage: page.passages[row]!, line, byte, end: byte + size(phrase) },
    }
    node.replaceChildren(
      original.slice(0, start - from),
      mark,
      original.slice(start - from + length),
    )
    hits.textContent = local ? (place.hit + 1) + ' / ' + found.length + ' · ' + location : location
    if (scroll) mark.scrollIntoView({ block: 'center' })
  }
  toggle.onclick = () => {
    const place = places[state.index]!
    place.source = !place.source
    mark(true)
  }

  function reveal(open: boolean) {
    input.hidden = !open
    setIconState(search, { expanded: open })
    if (open) {
      input.focus()
      input.select()
    }
  }
  search.onclick = () => {
    if (page.lines.length) reveal(input.hidden === true)
  }
  input.oninput = () => {
    const place = places[state.index]!
    place.restored = undefined
    place.query = input.value
    place.hit = 0
    found = findPassage(page.lines, input.value)
    mark(true, true)
  }
  input.onkeydown = (event) => {
    if (event.isComposing || event.key !== 'Enter' || !found.length) return
    event.preventDefault()
    const place = places[state.index]!
    place.restored = undefined
    place.hit = (place.hit + (event.shiftKey ? -1 : 1) + found.length) % found.length
    mark(true, true)
  }

  function move(event: unknown) {
    const next = destination(state, event)
    if (next !== undefined) visit(next)
  }

  function clock(direction: Direction, id: string, label: string, shortcut: string) {
    const button = iconButton({ ...stepAction(direction, state.visit), label, shortcut })
    tag(button, direction, label)
    button.id = id
    button.title = label + (direction === 'back' ? ' · ←' : ' · →')
    // Ignore a click if another navigation happened during the press.
    let press: ReturnType<typeof stepAction> | undefined
    button.onpointerdown = () => {
      press = stepAction(direction, state.visit)
    }
    button.onpointercancel = () => {
      press = undefined
    }
    button.onclick = (event) => {
      move(event.detail && press ? press : stepAction(direction, state.visit))
      press = undefined
    }
    element('traceMovement').append(button)
    return button
  }

  const back = clock('back', 'traceBack', 'Previous recorded read', 'ArrowLeft')
  const forward = clock('forward', 'traceForward', 'Next recorded read', 'ArrowRight')
  function visit(
    index: number,
    restore?: { page: Page; position: Position; citation: Restored; tables: number[] },
  ) {
    if (state.visit) {
      const previous = places[state.index]!
      previous.top = main.scrollTop
      previous.raw = exchange.open
      previous.tables = Array.from(tables(), (table) => table.scrollLeft)
      main.dataset.motion = index < state.index ? 'back' : 'forward'
    }
    state = { ...state, index, visit: state.visit + 1 }
    const place = places[index]!
    if (restore) {
      place.source = restore.position.view === 'source'
      place.top = restore.position.scroll
      place.raw = restore.position.raw
      place.restored = restore.citation
      place.tables = restore.tables
    }
    marked = undefined
    page = restore?.page ?? show(trace.steps[index]!, index + 1 < state.total)
    page.publish()
    main.dataset.step = String(index + 1)
    element('traceCount').textContent = (index + 1) + ' / ' + state.total
    element('traceNotice').textContent = 'Step ' + (index + 1) + ' of ' + state.total + ' · ' +
      page.summary
    exchange.open = place.raw
    setIconState(back, { disabled: index === 0 })
    setIconState(forward, { disabled: index + 1 === state.total })
    setIconState(search, { disabled: !page.lines.length })
    input.hidden = !restore?.position.find
    setIconState(search, { expanded: !input.hidden })
    input.value = place.query
    found = findPassage(page.lines, place.query)
    mark(false)
    main.scrollTop = place.top
    tables().forEach((table, i) => {
      table.scrollLeft = place.tables[i] ?? 0
    })
  }
  function reviewState() {
    const step = trace.steps[state.index]!
    const source = main.dataset.view === 'source'
    const selection = selectedText(page, source)
    const table = Array.from(tables()).findIndex((el) =>
      el.scrollLeft > 0 && !el.closest('[hidden]')
    )
    // Only this occurrence and a public citation travel. Never send a
    // query, the text under a selection, the other reads or a permission.
    return {
      index: state.index,
      step: step.id,
      revision: revisionOf(step),
      view: source ? 'source' : 'reading',
      scroll: Math.max(0, Math.round(main.scrollTop)),
      raw: exchange.open,
      find: !input.hidden,
      ...(table < 0 ? {} : { side: { table, left: Math.round(tables()[table]!.scrollLeft) } }),
      ...(marked ? { citation: { ...marked.citation } } : {}),
      ...(selection ? { selection } : {}),
    }
  }
  function reviewRestore(value: unknown) {
    const position = readPosition(trace, value)
    if (!position) return false
    const saved = value as Record<string, unknown>
    const source = position.view === 'source'
    const next = show(trace.steps[position.index]!, position.index + 1 < state.total)
    const citation = saved.citation === undefined
      ? null
      : locateCitation(next, source, saved.citation)
    if (citation === undefined) return false
    const side: number[] = []
    if (saved.side !== undefined) {
      if (
        !fields(saved.side, 'table', 'left') || source || !bounded(saved.side.left, 0, 67108864) ||
        !bounded(
          saved.side.table,
          0,
          next.variants.reduce((n, v) => n + v.prose.querySelectorAll('.trace-table').length, 0) -
            1,
        )
      ) return false
      side[saved.side.table] = saved.side.left
    }
    const selection = saved.selection
    let anchor, focus
    if (selection !== undefined) {
      if (!fields(selection, 'anchor', 'focus')) return false
      anchor = resolve(next, source, selection.anchor)
      focus = resolve(next, source, selection.focus)
      if (!anchor || !focus || next.passages[anchor.row] !== next.passages[focus.row]) return false
    }
    visit(position.index, { page: next, position, citation, tables: side })
    const sel = document.getSelection()
    sel?.removeAllRanges()
    if (sel && anchor && focus) sel.setBaseAndExtent(...edge(anchor), ...edge(focus))
    main.scrollTop = position.scroll
    return true
  }
  document.addEventListener('keydown', (event) => {
    if (
      event.defaultPrevented || event.isComposing || event.metaKey || event.ctrlKey || event.altKey
    ) return
    if (event.key === 'Escape' && !input.hidden) {
      event.preventDefault()
      reveal(false)
      search.focus()
      return
    }
    if (event.target === input || event.shiftKey) return
    if (
      event.target instanceof HTMLElement && event.target.matches('.trace-table') &&
      event.target.scrollWidth > event.target.clientWidth &&
      (event.key === 'ArrowLeft' || event.key === 'ArrowRight')
    ) return
    switch (event.key) {
      case '/':
        if (page.lines.length) reveal(true)
        break
      case 's':
        if (!toggle.hidden && !event.repeat) toggle.click()
        break
      case 'ArrowLeft':
        move(stepAction('back', state.visit))
        break
      case 'ArrowRight':
        move(stepAction('forward', state.visit))
        break
      case 'Home':
        if (state.index) visit(0)
        break
      case 'End':
        if (state.index + 1 < state.total) visit(state.total - 1)
        break
      default:
        return
    }
    event.preventDefault()
  })
  nav.hidden = false
  visit(0)
  Object.assign(globalThis, { reviewState, reviewRestore })
}

// The exporter embeds a JSON data block with '<' escaped. This host has
// no transport, service endpoint or retry path, even on invalid input.
export function openRecording(source: string | undefined): Trace | undefined {
  const limit = 4 * 1024 * 1024
  if (!source || source.length > limit || size(source) > limit) return
  try {
    return readTrace(JSON.parse(source))
  } catch {
    return
  }
}

if (typeof document !== 'undefined') {
  const data = document.querySelector<HTMLScriptElement>(
    'script#traceData[type="application/json"]',
  )
  const trace = openRecording(data?.textContent)
  if (trace?.steps.length) replay(trace)
  else {
    element('traceStep').dataset.state = trace ? 'empty' : 'invalid'
    element('traceTitle').textContent = trace
      ? 'No recorded reads'
      : 'Recording unavailable or invalid'
  }
}
