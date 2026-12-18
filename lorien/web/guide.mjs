// Only measure when help is open. Each label grows from its subject and
// stays out of hit testing, so the reader can act on the thing it explains.
export function callouts(root) {
  const labels = new Map()
  function label(key) {
    if (!labels.has(key)) {
      const line = document.createElement('i'), text = document.createElement('span')
      line.setAttribute('aria-hidden', 'true')
      text.dataset.for = key
      root.append(line, text)
      labels.set(key, { line, text })
    }
    return labels.get(key)
  }
  return (items, obstacles) => {
    const { x: left, y: top, width: W, height: H } = root.getBoundingClientRect()
    const busy = obstacles.map((el) => {
      const r = el.getBoundingClientRect()
      return [r.x - left, r.y - top, r.width, r.height]
    })
    const leaders = []
    for (const [key, { text, line }] of labels) {
      text.hidden = line.hidden = !items.some((item) => item[0] === key)
    }
    for (const [key, heading, hint] of items) {
      const { text } = label(key)
      if (text.firstChild?.textContent !== heading || text.lastChild?.textContent !== hint) {
        const b = document.createElement('b')
        b.textContent = heading
        text.replaceChildren(b, document.createTextNode(hint))
      }
    }
    const sizes = items.map(([key]) => {
      const { text } = label(key)
      return [text.offsetWidth, text.offsetHeight]
    })
    for (const [n, [key, , , x, y]] of items.entries()) {
      const { line, text } = label(key)
      const [w, h] = sizes[n]
      let best = Infinity, bx = 0, by = 0
      for (const gap of [30, 54, 86, 126, 186]) {
        for (
          const [dx, dy] of [[0, -1], [0, 1], [1, 0], [-1, 0], [1, -1], [-1, 1], [-1, -1], [1, 1]]
        ) {
          const a = Math.max(6, Math.min(W - w - 6, x + dx * (gap + w / 2) - w / 2))
          const b = Math.max(6, Math.min(H - h - 6, y + dy * (gap + h / 2) - h / 2))
          let cost = Math.hypot(a + w / 2 - x, b + h / 2 - y)
          for (const [u, v, r, s] of busy) {
            const overlap = Math.max(0, Math.min(a + w, u + r + 5) - Math.max(a, u - 5)) *
              Math.max(0, Math.min(b + h, v + s + 5) - Math.max(b, v - 5))
            cost += overlap * 12
            // Don't run this guide through another control or a label.
            if (x >= u && x <= u + r && y >= v && y <= v + s) continue
            for (let t = .14; t < 1; t += .14) {
              const px = x + t * (a + w / 2 - x), py = y + t * (b + h / 2 - y)
              if (px > u && px < u + r && py > v && py < v + s) {
                cost += 195
                break
              }
            }
          }
          for (const [u, v] of leaders) {
            if (u > a && u < a + w && v > b && v < b + h) {
              cost += 195
              break
            }
          }
          if (cost < best) {
            best = cost
            bx = a
            by = b
          }
        }
      }
      busy.push([bx, by, w, h])
      text.style.left = bx + 'px'
      text.style.top = by + 'px'
      text.style.transformOrigin = (x - bx) + 'px ' + (y - by) + 'px'
      const dx = bx + w / 2 - x, dy = by + h / 2 - y
      for (let t = .1; t < 1; t += .1) leaders.push([x + dx * t, y + dy * t])
      line.style.left = x + 'px'
      line.style.top = y + 'px'
      line.style.width = Math.hypot(dx, dy) + 'px'
      line.style.rotate = Math.atan2(dy, dx) + 'rad'
    }
  }
}
