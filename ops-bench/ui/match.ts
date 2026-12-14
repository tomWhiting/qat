const capacity = 4096

function fold(text: string) {
  // Locale independent. Using both cases also folds final sigma and capital sharp S.
  return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().toUpperCase()
}

// Look for successive word starts. Match the query pieces literally against
// the label so punctuation inside a piece (e.g. "C++") is significant.
function words(label: string, parts: readonly string[]) {
  let next = 0, end = 0
  for (const { index } of label.matchAll(/[\p{L}\p{N}]+|\S/gu)) {
    const part = parts[next]
    if (part && index >= end && label.startsWith(part, index)) {
      end = index + part.length
      if (++next === parts.length) return true
    }
  }
  return false
}

function subsequence(label: string, query: string) {
  let offset = 0
  for (const char of label) {
    if (query.startsWith(char, offset)) {
      offset += char.length
      if (offset === query.length) return true
    }
  }
  return false
}

/** Return original indices in exact, prefix, ordered word and subsequence
 * tiers. Ties keep input order. Bounds are on raw UTF-16 lengths, like
 * room fields. Skip oversized labels rather than inventing a truncated hit. */
export function rankChoices(labels: readonly string[], query: string, limit: number): number[] {
  if (!Number.isSafeInteger(limit) || limit <= 0 || query.length > 120) return []
  const trimmed = query.trim()
  const needle = fold(trimmed)
  if (trimmed && !needle) return []
  const parts = needle.split(/\s+/u)
  const exact: number[] = [], prefix: number[] = [], word: number[] = [], loose: number[] = []
  const count = Math.min(labels.length, capacity)
  for (let i = 0; i < count; i++) {
    const raw = labels[i]
    if (raw === undefined || raw.length > 256) continue
    const label = needle ? fold(raw) : ''
    if (label === needle) {
      exact.push(i)
      if (exact.length === limit) return exact
    } else if (label.startsWith(needle)) prefix.push(i)
    else if (words(label, parts)) word.push(i)
    else if (subsequence(label, needle)) loose.push(i)
  }
  return exact.concat(prefix, word, loose).slice(0, limit)
}
