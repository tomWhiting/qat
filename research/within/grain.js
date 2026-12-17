// A view asks for a bounded number of marks over [first, end).
// What occupies a position, and whether two positions share a source,
// belongs to the caller. Subdivision never has to visit the contents.
function divide(first, end, limit) {
  if (![first, end, limit].every(Number.isSafeInteger) ||
      first < 0 || end <= first || limit < 2) throw RangeError('Invalid extent or budget')
  const n = Math.min(limit, end - first)
  const size = Math.floor((end - first) / n)
  const extra = (end - first) % n
  return Array.from({ length: n }, (_, i) => {
    const start = first + i * size + Math.min(i, extra)
    return { first: start, end: start + size + Number(i < extra) }
  })
}

// Keep only the route to the held occurrence. A group can be held anywhere
// inside it. Going back and then in keeps the exact occurrence.
function route(count, held, budget) {
  if (!Number.isSafeInteger(held) || held < 0 || held >= count) throw RangeError('Invalid place')
  const path = []
  let current = { first: 0, end: count }
  for (;;) {
    const spans = divide(current.first, current.end, budget)
    path.push(spans)
    if (current.end - current.first <= budget) return path
    current = spans.find(s => s.first <= held && held < s.end)
  }
}

// Project a single frame by asking only for the positions it resolves.
// Retain the *occurrence* across a change in order, even for a shared value.
function frame(at, order, held) {
  const current = at(held)
  return order.map(place => {
    const source = place === held ? current : at(place)
    return { place, source, held: place === held, linked: source === current }
  })
}

if (typeof module !== 'undefined') module.exports = { divide, route, frame }
