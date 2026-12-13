// Quoted declarations are evidence for a reader to check. A template or
// comment may contain the same text. Never turn this into an edit location.
type Excerpt = { line: number; before: string; match: string; after: string }
export function declarations(html: string, id: string): Excerpt[] {
  if (!id || id.startsWith('@') || id.length > 1024 || html.length > 1048576) return []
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
    const end = i + match.length
    const left = html.slice(Math.max(i - 84, 0), i)
    const right = html.slice(end, end + 112)
    const before = left.slice(left.lastIndexOf('\n') + 1)
    const after = right.split('\n')[0] ?? ''
    rows.push({ line, before, match, after })
    if (rows.length === 6) break
  }
  return rows
}

type Pin = { key: string; version: string; id?: string | null; label: string }
export function inspectSource(box: HTMLElement) {
  let active: AbortController | undefined
  function close() {
    active?.abort()
    active = undefined
    box.hidden = true
    box.replaceChildren()
  }
  async function inspect(mark: Pin, trigger: HTMLButtonElement) {
    close()
    if (!mark.id || !(/^[A-E]$/.test(mark.key) && /^[a-f0-9]{64}$/.test(mark.version))) return
    const token = new AbortController()
    active = token
    const dismiss = document.createElement('button')
    dismiss.type = 'button'
    dismiss.textContent = 'Close source'
    dismiss.onclick = () => {
      close()
      if (trigger.isConnected) trigger.focus()
    }
    const header = document.createElement('strong')
    header.textContent = mark.key.toLowerCase() + '.html · ' + mark.version.slice(0, 10)
    const status = document.createElement('small')
    status.textContent = 'Reading archived source…'
    box.append(header, dismiss, status)
    box.hidden = false
    dismiss.focus()
    try {
      const response = await fetch('/design/' + mark.key + '/' + mark.version, { signal: token.signal })
      if (!response.ok) throw Error()
      const html = await response.text()
      if (active !== token) return
      const rows = declarations(html, mark.id)
      status.textContent = rows.length
        ? 'Possible declarations for ' + mark.id + (rows.length === 6 ? ' · First six' : '')
        : 'No literal declaration for ' + mark.id + '. The design may generate this mark.'
      for (const row of rows) {
        const item = document.createElement('pre')
        const match = document.createElement('mark')
        match.textContent = row.match
        item.append('L' + row.line + '  ' + row.before, match, row.after)
        box.append(item)
      }
    } catch {
      if (active === token) status.textContent = 'Could not read this version.'
    }
  }
  return { close, inspect }
}
