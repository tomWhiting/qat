// Each place starts independent. Allocate a shared value only on an explicit link.
function linesOf(values) {
  const single = i => typeof values[i] === 'string'
  const at = i => single(i) ? i : values[i]
  const read = i => single(i) ? values[i] : values[i].text
  const uses = i => single(i) ? 1 : values[i].uses
  function write(i, text) {
    if (single(i)) values[i] = text
    else values[i].text = text
  }
  function separate(i) {
    if (!single(i)) {
      values[i].uses--
      values[i] = read(i)
    }
  }
  // Joining changes future behaviour only. Never discard different words.
  function canLink(a, b) {
    return at(a) !== at(b) && (uses(a) === 1 || uses(b) === 1) && read(a) === read(b)
  }
  function link(from, to) {
    if (!canLink(from, to)) return false
    if (uses(to) > 1) return link(to, from)
    if (single(from)) values[from] = {text:read(from), uses:1}
    values[to] = values[from]
    values[from].uses++
    return true
  }
  return {count:values.length, at, read, uses, write, separate, canLink, link}
}

function tide() {
  const refrain = 'The light stays on.'
  const piece = linesOf([
    'A window opens at dusk.',
    'Across the bay, another.',
    refrain,
    'The boats come home.',
    'One by one, the rooms go dark.',
    refrain,
    'At dawn the bay is silver.',
    'The last boat rests against the pier.',
    refrain,
  ])
  piece.link(2,8)
  return piece
}

// A second perspective on the same nine places.
function across(i) { return i % 3 * 3 + Math.floor(i / 3) }

if (typeof module !== 'undefined') module.exports = { linesOf, tide, across }
