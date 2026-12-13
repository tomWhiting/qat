// The room injects this function alone into the proposal's sandbox.
export function peers(): void {
  const named = (id: unknown): id is string =>
    typeof id === 'string' && id.length <= 1024 && !!id.trim() && !id.startsWith('@')

  // Match the bridge's public spelling so a choice can go straight to select.
  function label(el: Element) {
    return (el.getAttribute('data-label') || el.getAttribute('aria-label') ||
      el.getAttribute('title') || (el instanceof HTMLElement && el.innerText) ||
      el.textContent || el.localName).trim().replace(/\s+/g, ' ').slice(0, 85)
  }

  function visible(el: Element) {
    if (el.checkVisibility) {
      if (!el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) return false
    } else if (getComputedStyle(el).visibility !== 'visible' || getComputedStyle(el).opacity === '0') {
      return false
    }
    const r = el.getBoundingClientRect()
    const left = Math.max(0, r.left), top = Math.max(0, r.top)
    const right = Math.min(innerWidth, r.right), bottom = Math.min(innerHeight, r.bottom)
    if (left >= right || top >= bottom) return false
    return el.contains(document.elementFromPoint((left + right) / 2, (top + bottom) / 2))
  }

  addEventListener('message', (e) => {
    if (parent === window || e.source !== parent || e.data?.kind !== 'similar') return
    const id: unknown = e.data.payload?.id
    if (!named(id)) return

    // Stop the DOM walk itself at the budget. A selector list would allocate
    // a result for every mark in the document before the first check.
    const walk = document.createTreeWalker(
      document.body ?? document.documentElement,
      NodeFilter.SHOW_ELEMENT,
    )
    const marks = new Map<string, Element | null>()
    let remaining = 4096, limit = ''
    for (let node = walk.nextNode(); node; node = walk.nextNode()) {
      if (!remaining-- || marks.size === 512) {
        limit = ' · Partial scan (4,096 elements or 512 marks)'
        break
      }
      if (!(node instanceof Element)) continue
      const key = node.getAttribute('data-review')
      if (named(key)) marks.set(key, marks.has(key) ? null : node)
    }

    const source = marks.get(id)
    const items: { id: string; label: string }[] = []
    let reason = 'Mark unavailable'
    if (source === null) reason = 'Duplicate mark ID'
    else if (source) {
      const style = getComputedStyle(source)
      const keys = ['display', 'fontSize', 'padding', 'borderStyle', 'borderRadius'] as const
      reason = 'In view · Same tag, declared role, display, font size, padding, border style and radius'
      for (const [key, el] of marks) {
        if (
          !el || el === source || el.tagName !== source.tagName ||
          el.getAttribute('role') !== source.getAttribute('role') || !visible(el)
        ) continue
        const other = getComputedStyle(el)
        if (!keys.every((k) => style[k] === other[k])) continue
        if (items.length === 32) {
          limit += ' · First 32 matches'
          break
        }
        items.push({ id: key, label: label(el) })
      }
    }
    parent.postMessage({ kind: 'similar', payload: { id, reason: reason + limit, items } }, '*')
  })
}
