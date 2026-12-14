// Captions are bounded to 4096 UTF-16 units. Keep offsets in the original
// text so a reviewer can label just part of a formatted phrase. One level
// only: no HTML, links, embedded media or recursive parsing.
type Run = { start: number; end: number; tag?: 'strong' | 'em' | 'code' }

export function inlineSlices(text: string, labels: readonly { start: number; end: number }[] = []) {
  const runs: Run[] = []
  // Single-backtick code, then paired stars (group 1) and underscores
  // (group 2). A closer must match the opener's width. Ignore escaped
  // openers, runs longer than two, line breaks and underscores in names.
  const markup =
    /(?<![\\`])`[^`\r\n]+`(?!`)|(?<![\\*])(\*\*?)(?![\s*])[^*\r\n]+(?<!\s)\1(?!\*)|(?<![\\\p{L}\p{N}_])(_{1,2})(?![\s_])[^_\r\n]+(?<!\s)\2(?![\p{L}\p{N}_])/gu
  let at = 0
  for (const match of text.matchAll(markup)) {
    const token = match[0], from = match.index, until = from + token.length
    const size = (match[1] ?? match[2] ?? '`').length
    if (from > at) runs.push({ start: at, end: from })
    runs.push({
      start: from + size,
      end: until - size,
      tag: token.startsWith('`') ? 'code' : size === 2 ? 'strong' : 'em',
    })
    at = until
  }
  // Never hide a label attached solely to punctuation in the original.
  if (at < text.length) runs.push({ start: at, end: text.length })
  if (labels.some((l) => !runs.some((r) => l.start < r.end && l.end > r.start))) {
    runs.length = 0
    runs.push({ start: 0, end: text.length })
  }
  return (node: HTMLElement, start: number, end: number) => {
    if (start >= end) return
    for (const run of runs) {
      if (run.start >= end) break
      if (run.end <= start) continue
      const part = text.slice(Math.max(start, run.start), Math.min(end, run.end))
      if (!run.tag) node.append(part)
      else {
        const el = node.ownerDocument.createElement(run.tag)
        el.textContent = part
        node.append(el)
      }
    }
  }
}

export function inline(node: HTMLElement, text: string): void {
  node.replaceChildren()
  inlineSlices(text)(node, 0, text.length)
}
