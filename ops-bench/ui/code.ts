// Read-only, bounded context around a known literal. The caller owns
// attribution. Token colours describe visible fragments, never bindings.
type Location = { offset: number; line: number; match: string }
type Line = { line: number; before: string; hit: string; after: string }
const margin = 160

function tail(s: string) {
  if (s.length <= margin) return s
  const first = s.length - margin
  return '…' + s.slice(first + Number(/[\uDC00-\uDFFF]/.test(s[first]!)))
}
function head(s: string) {
  if (s.length <= margin) return s
  return s.slice(0, margin - Number(/[\uD800-\uDBFF]/.test(s[margin - 1]!))) + '…'
}

export function codeLines(source: string, location: Location, radius: number): Line[] {
  const { offset, line, match } = location
  if (
    !Number.isInteger(radius) || radius < 0 || radius > 8 || source.length > 1048576 ||
    !Number.isInteger(offset) || offset < 0 || !Number.isInteger(line) || line < 1 ||
    !match || match.length > 1050 || /[\r\n]/.test(match) || !source.startsWith(match, offset)
  ) return []
  const rows: Line[] = []
  const start = source.lastIndexOf('\n', offset) + 1
  let left = start
  for (let n = 1; n <= radius && left > 0 && n < line; n++) {
    const end = left - 1
    left = end === 0 ? 0 : source.lastIndexOf('\n', end - 1) + 1
    rows.unshift({
      line: line - n,
      before: head(source.slice(left, end).replace(/\r$/, '')),
      hit: '',
      after: '',
    })
  }
  let right = start
  for (let n = 0; n <= radius && right <= source.length; n++) {
    const end = source.indexOf('\n', right)
    const row = source.slice(right, end < 0 ? source.length : end).replace(/\r$/, '')
    const split = offset - start
    rows.push(
      n === 0
        ? {
          line,
          before: tail(row.slice(0, split)),
          hit: match,
          after: head(row.slice(split + match.length)),
        }
        : { line: line + n, before: head(row), hit: '', after: '' },
    )
    if (end < 0) break
    right = end + 1
  }
  return rows
}

type Token = {
  kind: 'plain' | 'tag' | 'string' | 'number' | 'keyword' | 'comment' | 'name'
  text: string
}
export function tokens(line: string): Token[] {
  const parts: Token[] = []
  const syntax =
    /(\/\/.*|<!--.*?(?:-->|$)|\/\*.*?(?:\*\/|$))|("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*')|(<\/?[a-zA-Z][\w:-]*)|(\b(?:function|let|new|return|const|var|class|if|else|true|false|null|for|of|async|await|export|import)\b)|(\b\d+(?:\.\d+)?\b)|(\b[\w$-]+(?=\s*[(=]))/g
  let last = 0
  for (const m of line.matchAll(syntax)) {
    if (last < m.index) parts.push({ kind: 'plain', text: line.slice(last, m.index) })
    const kind = m[1]
      ? 'comment'
      : m[2]
      ? 'string'
      : m[3]
      ? 'tag'
      : m[4]
      ? 'keyword'
      : m[5]
      ? 'number'
      : 'name'
    parts.push({ kind, text: m[0] })
    last = m.index + m[0].length
  }
  if (last < line.length) parts.push({ kind: 'plain', text: line.slice(last) })
  return parts
}

function colour(parent: HTMLElement, text: string) {
  for (const token of tokens(text)) {
    if (token.kind === 'plain') parent.append(token.text)
    else {
      const span = document.createElement('span')
      span.dataset.syntax = token.kind
      span.textContent = token.text
      parent.append(span)
    }
  }
}

export function renderCode(view: HTMLElement, lines: Line[]) {
  view.replaceChildren(...lines.map((row) => {
    const line = document.createElement('pre')
    const number = document.createElement('span')
    number.className = 'ob-line'
    number.textContent = 'L' + row.line + '  '
    const code = document.createElement('code')
    colour(code, row.before)
    if (row.hit) {
      line.dataset.sourceHit = ''
      const mark = document.createElement('mark')
      mark.textContent = row.hit
      code.append(mark)
      colour(code, row.after)
    }
    line.append(number, code)
    return line
  }))
  const hit = view.querySelector('mark')
  if (hit) {
    const range = hit.getBoundingClientRect()
    view.scrollTop += range.top - view.getBoundingClientRect().top -
      (view.clientHeight - range.height) / 2
  }
}
