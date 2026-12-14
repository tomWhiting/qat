// Quoted declarations are evidence for a reader to check. A template or
// comment may contain the same text. Never turn this into an edit location.
import { codeLines, renderCode } from './code.ts'
import { iconButton } from './glyph.ts'

type Excerpt = { line: number; offset: number; match: string }
export function declarations(html: string, id: string): Excerpt[] {
  if (!id || /[\r\n]/.test(id) || id.startsWith('@') || id.length > 1024 || html.length > 1048576) {
    return []
  }
  const rows: Excerpt[] = []
  const candidates = ['"', "'", '`'].flatMap(
    (q) => ['data-review=' + q + id + q, 'tag(' + q + id + q + ','],
  )
  let start = 0, line = 1
  for (const hit of html.matchAll(/data-review=|\btag\(/g)) {
    const i = hit.index
    const match = candidates.find((t) => html.startsWith(t, i))
    if (!match) continue
    for (; start < i; start++) if (html[start] === '\n') line++
    rows.push({ line, offset: i, match })
    if (rows.length === 6) break
  }
  return rows
}

type Pin = { key: string; version: string; id?: string | null; label: string }
export function inspectSource(box: HTMLElement, design: (key: string, version: string) => string) {
  let active: AbortController | undefined
  let origin: HTMLButtonElement | undefined
  function close(restore = false) {
    active?.abort()
    active = undefined
    box.hidden = true
    box.replaceChildren()
    if (restore && origin?.isConnected) origin.focus()
    origin = undefined
  }

  async function inspect(mark: Pin, trigger: HTMLButtonElement) {
    close()
    if (!mark.id || !(/^[A-E]$/.test(mark.key) && /^[a-f0-9]{64}$/.test(mark.version))) return
    const token = new AbortController()
    active = token
    origin = trigger
    const bar = document.createElement('div')
    bar.className = 'ob-source-bar'
    const path = document.createElement('strong')
    path.textContent = mark.key.toLowerCase() + '.html'
    const revision = document.createElement('span')
    revision.textContent = mark.version.slice(0, 10)
    revision.title = mark.version
    const dismiss = document.createElement('button')
    dismiss.type = 'button'
    dismiss.textContent = 'Done'
    dismiss.ariaLabel = 'Close source'
    dismiss.onclick = () => close(true)
    const status = document.createElement('small')
    status.role = 'status'
    status.textContent = 'Reading archived source…'
    bar.append(path, revision, dismiss)
    box.append(bar, status)
    box.hidden = false
    dismiss.focus()
    try {
      const response = await fetch(design(mark.key, mark.version), {
        signal: token.signal,
        redirect: 'error',
      })
      if (!response.ok) throw Error()
      const html = await response.text()
      if (active !== token) return
      if (html.length > 1048576) {
        status.textContent = 'This file exceeds the source viewer limit.'
        return
      }
      const rows = declarations(html, mark.id)
      if (!rows.length) {
        status.textContent = 'No literal declaration for ' + mark.id +
          '. The design may generate this mark.'
        return
      }
      const view = document.createElement('div')
      view.className = 'ob-code'
      view.tabIndex = 0
      view.role = 'region'
      view.ariaLabel = 'Archived source for ' + mark.id
      const nav = document.createElement('div')
      nav.className = 'ob-source-bar'
      const context = document.createElement('button')
      context.type = 'button'
      const previous = iconButton({
        id: 'source.previous',
        icon: 'sourcePrevious',
        label: 'Previous possible declaration',
      })
      const next = iconButton({
        id: 'source.next',
        icon: 'sourceNext',
        label: 'Next possible declaration',
      })
      previous.title = 'Previous match'
      next.title = 'Next match'
      const count = document.createElement('span')
      count.setAttribute('aria-live', 'polite')
      nav.append(context)
      if (rows.length > 1) nav.append(previous, count, next)
      view.classList.toggle('ob-code-multiple', rows.length > 1)
      box.append(view, nav)
      let index = 0, expanded = false
      const draw = () => {
        const row = rows[index]!
        const label = 'Possible declaration · Line ' + row.line
        count.textContent = (index + 1) + ' / ' + rows.length
        status.textContent = label + (rows.length === 6 ? ' · First six matches' : '')
        const lines = codeLines(html, row, expanded ? 8 : 2)
        context.textContent = expanded ? 'Less context' : 'More context'
        context.hidden = !expanded && lines.length === html.split('\n', 6).length
        nav.hidden = context.hidden && rows.length === 1
        renderCode(view, lines)
      }
      const move = (delta: number) => {
        index = (index + delta + rows.length) % rows.length
        draw()
      }
      previous.onclick = () => move(-1)
      next.onclick = () => move(1)
      context.onclick = () => {
        expanded = !expanded
        draw()
      }
      draw()
      if (document.activeElement === dismiss) box.scrollIntoView({ block: 'nearest' })
    } catch {
      if (active === token) status.textContent = 'Could not read this version.'
    }
  }
  return { close, inspect }
}
