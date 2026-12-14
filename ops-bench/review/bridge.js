// Injected before the proposal registers handlers. Only public marks, selection
// state and commands cross the frame boundary. The host keeps the notes.
globalThis.reviewer = function (live, preview) {
  'use strict'
  const post = (kind, payload) => parent.postMessage({ kind, payload }, '*')
  let picking = false, marks = [], layer, pointer, scheduled = false
  let fine = false, alt = false, emphasis = 0
  const outlines = new Map()
  let candidates, cursor, announcement = '', palette = false, watching = false, edge = ''
  let lastAnchor, previousGroup, still = false
  function anchor(el) {
    const child = live && el.querySelector('[data-review-anchor]')
    return child && child.closest('[data-review]') === el ? child : null
  }
  function bounds(el) {
    return (anchor(el) || el).getBoundingClientRect()
  }
  const label = (el) =>
    (el.dataset.label || el.getAttribute('aria-label') ||
      el.getAttribute('title') || el.innerText || el.textContent || el.localName)
      .trim().replace(/\s+/g, ' ').slice(0, 85)
  // Prefer explicit IDs. Only use a structural address when the proposal
  // doesn't identify the item, and guard it with the original label.
  function describe(el, exact = false) {
    if (!el || el === document.body || el === document.documentElement) return null
    const tagged = exact ? el.matches('[data-review]') && el : el.closest('[data-review]')
    if (tagged) return { id: tagged.dataset.review, label: label(tagged) }
    const path = []
    const item = exact ? el : el.closest('button,a,p,li,td,th,h1,h2,h3,svg,input,textarea,select') || el
    for (let node = item; node && node !== document.body; node = node.parentElement) {
      path.unshift(Array.prototype.indexOf.call(node.parentElement.children, node))
    }
    const owner = item.parentElement?.closest('[data-review]')
    const name = owner ? label(item) + ' · ' + label(owner) : label(item)
    return { id: '@' + path.join('.'), label: name.slice(0, 150) }
  }
  function resolve(mark) {
    if (!mark.id.startsWith('@')) {
      return document.querySelector('[data-review="' + CSS.escape(mark.id) + '"]')
    }
    const el = mark.id.slice(1).split('.').reduce((p, n) => p?.children[n], document.body)
    return el && describe(el, true)?.label === mark.label ? el : null
  }
  function visible(el) {
    if (!el || !el.getClientRects().length) return false
    const r = bounds(el)
    return (r.width || r.height) && getComputedStyle(el).visibility !== 'hidden'
  }
  // Only the view travels with a mark. Keep the proposal's private writing
  // in the originating frame even when restoring an older view.
  const privateKeys = ['notes', 'draft', 'query', 'caret']
  function snapshot() {
    const view = globalThis.reviewState?.() ?? {}
    for (const key of privateKeys) delete view[key]
    return view
  }
  function restore(view) {
    const local = globalThis.reviewState?.() ?? {}
    for (const key of privateKeys) if (key in local) view[key] = local[key]
    globalThis.reviewRestore?.(view)
  }
  if (live) addEventListener('review-draw', ({detail}) => {
    if (!picking) return
    const mark = describe(detail.element, fine)
    if (mark) capture(mark, detail.points)
  })
  function capture(mark, points) {
    let state = null
    try {
      const encoded = JSON.stringify({...snapshot(), reviewInk:points})
      if (encoded.length < 16384) state = JSON.parse(encoded)
    } catch { /* The element ID can still be used. */ }
    post('choose', { ...mark, state })
  }
  function update() {
    if (!scheduled && layer) {
      scheduled = true
      requestAnimationFrame(draw)
    }
  }
  // One subtle corner per named target. Keep the page's DOM and tab order
  // intact, including SVG marks and plain text that never take focus.
  function targets() {
    if (candidates) return candidates
    candidates = []
    for (const el of document.querySelectorAll('[data-review]')) {
      if (!visible(el)) continue
      const r = bounds(el)
      if (r.bottom <= 0 || r.top >= innerHeight || r.right <= 0 || r.left >= innerWidth) continue
      const x = (Math.max(0, r.left) + Math.min(innerWidth, r.right)) / 2
      const y = (Math.max(0, r.top) + Math.min(innerHeight, r.bottom)) / 2
      if (!el.contains(document.elementFromPoint(x, y)) && !el.closest('svg')) continue
      const hint = document.createElement('i')
      hint.style.left = Math.max(1, r.left - 3) + 'px'
      hint.style.top = Math.max(1, r.top - 3) + 'px'
      candidates.push({ mark: describe(el), hint, anchor: !!anchor(el) })
    }
    return candidates.sort((a, b) => Number(b.anchor) - Number(a.anchor))
  }
  function browse(code) {
    const items = targets()
    const hit = pointer && describe(document.elementFromPoint(...pointer), fine || alt)
    if (hit) cursor = hit.id
    if (hit && (code === 'Enter' || code === 'Space')) return capture(hit)
    if (!items.length) return
    pointer = null
    const index = items.findIndex((item) => item.mark.id === cursor)
    if (code === 'Enter' || code === 'Space') {
      if (index >= 0) capture(items[index].mark)
    } else {
      const delta = code === 'ArrowLeft' || code === 'ArrowUp' ? -1 : 1
      cursor = items[index < 0 ? 0 : (index + delta + items.length) % items.length].mark.id
    }
    update()
  }
  function draw() {
    scheduled = false
    const boxes = []
    let placement = null
    const threads = new Set()
    function outline(mark, number, focused = false) {
      const el = resolve(mark)
      if (!visible(el) || (live && number && describe(el, true)?.label !== mark.label)) return
      // A large hit area may contain one small visual mark. Keep the
      // hit area accessible but outline only the visible subject.
      const r = bounds(el)
      if (r.bottom <= 0 || r.top >= innerHeight || r.right <= 0 || r.left >= innerWidth) return
      if (mark.thread) {
        if (threads.has(mark.id)) return
        threads.add(mark.id)
        const pin = document.createElement('button')
        pin.tabIndex = -1
        pin.type = 'button'
        pin.textContent = number
        pin.title = 'Open conversation · ' + mark.label
        pin.style.left = Math.min(innerWidth - 24, Math.max(1, r.right - 9)) + 'px'
        pin.style.top = Math.min(innerHeight - 24, Math.max(1, r.top - 10)) + 'px'
        pin.onclick = () => post('thread', mark.thread)
        boxes.push(pin)
        return
      }
      // Only settled, visible selections count. The host also needs the
      // last requested number when that mark has scrolled out of sight.
      const selected = live && picking && number
      if (selected) {
        placement ??= {
          left: innerWidth, top: innerHeight, right: 0, bottom: 0,
          members: 0, last: marks.at(-1).number,
        }
        placement.members++
        placement.number = number
        placement.left = Math.min(placement.left, r.left)
        placement.top = Math.min(placement.top, r.top)
        placement.right = Math.max(placement.right, r.right)
        placement.bottom = Math.max(placement.bottom, r.bottom)
      }
      const key = number ? number + '-' + mark.id : 'hover'
      const rect = outlines.get(key) || document.createElement('div')
      outlines.set(key, rect)
      rect.className = number ? 'mark' : 'hover'
      rect.classList.toggle('focused', focused)
      rect.classList.toggle('lit', !!emphasis && emphasis === number)
      rect.classList.toggle('dim', !!emphasis && emphasis !== number)
      Object.assign(rect.style, {
        top: r.top - 2 + 'px',
        left: r.left - 2 + 'px',
        width: r.width + 4 + 'px',
        height: r.height + 4 + 'px',
      })
      const chip = rect.firstChild || document.createElement('span')
      chip.textContent = number || mark.label
      if (selected) {
        chip.style.top = Math.max(3 - r.top, Math.min(-6, innerHeight - r.top - 14)) + 'px'
        chip.style.left = Math.max(3 - r.left, Math.min(-6, innerWidth - r.left - 14)) + 'px'
      } else {
        chip.style.top = (r.top > 24 ? -19 : 3) + 'px'
        chip.style.left =
          Math.max(-r.left + 4, Math.min(0, innerWidth - r.left - (number ? 25 : 190))) + 'px'
      }
      if (!chip.parentNode) rect.append(chip)
      boxes.push(rect)
    }
    for (const mark of marks) {
      outline(mark, mark.number, live && picking && !pointer && mark.id === cursor)
    }
    if (placement) {
      const pad = placement.members > 1 ? 10 : 0
      placement.left = Math.max(0, placement.left - pad)
      placement.top = Math.max(0, placement.top - pad)
      placement.right = Math.min(innerWidth, placement.right + pad)
      placement.bottom = Math.min(innerHeight, placement.bottom + pad)
      if (pad) {
        const group = outlines.get('group') || document.createElement('div')
        outlines.set('group', group)
        group.className = 'group'
        const box = ({ left, top, right, bottom }) => ({
          left: left + 'px', top: top + 'px',
          width: right - left + 'px', height: bottom - top + 'px',
        })
        // Animate a membership change, never chase a scrolling page.
        const moved = !previousGroup || ['left', 'top', 'right', 'bottom'].some(
          key => previousGroup[key] !== placement[key],
        )
        if (moved || still) {
          const from = group.isConnected ? group.getBoundingClientRect() : previousGroup
          for (const a of group.getAnimations()) a.cancel()
          Object.assign(group.style, box(placement))
          if (!still && from && previousGroup?.members !== placement.members &&
            matchMedia('(prefers-reduced-motion: no-preference)').matches) {
            group.animate([box(from), box(placement)], { duration: 170, easing: 'cubic-bezier(.2,.8,.2,1)' })
          }
        }
        boxes.push(group)
      }
    }
    previousGroup = placement
    if (live && (placement || lastAnchor)) {
      const current = placement && JSON.stringify(placement)
      if (current !== lastAnchor) post('placement', placement)
      lastAnchor = current
    }
    if (picking) {
      const items = live ? targets() : []
      const selected = new Set(marks.map((mark) => mark.id))
      for (const item of items) if (!selected.has(item.mark.id)) boxes.push(item.hint)
      const index = items.findIndex((item) => item.mark.id === cursor)
      const hit = pointer
        ? describe(document.elementFromPoint(...pointer), fine || alt)
        : items[index]?.mark
      const chosen = hit && marks.some((m) => m.id === hit.id)
      if (hit && !chosen) outline(hit)
      if (live && !pointer) {
        const message = hit
          ? (index + 1) + ' of ' + items.length + ' · ' + hit.label +
            (chosen ? ' · selected' : ' · not selected')
          : 'Use the arrow keys to browse visible elements.'
        if (announcement !== message) post('cursor', announcement = message)
      }
    }
    const active = new Set(boxes)
    for (const [key, rect] of outlines) if (!active.has(rect)) outlines.delete(key)
    for (const child of Array.from(layer.children)) if (!active.has(child)) child.remove()
    for (const box of boxes) if (!box.parentNode) layer.append(box)
  }
  function revisit(mark) {
    try {
      if (mark.state != null) restore(mark.state)
    } catch {
      post('fault', 'This view could not be restored.')
    }
    requestAnimationFrame(() => {
      const el = resolve(mark)
      if (!visible(el)) post('fault', 'This element is hidden in the current view.')
      else {
        el.scrollIntoView({
          block: 'nearest',
          inline: 'nearest',
          behavior: live && !matchMedia('(prefers-reduced-motion: reduce)').matches
            ? 'smooth'
            : 'instant',
        })
      }
      update()
    })
  }
  addEventListener('message', (e) => {
    if (e.source !== parent || !layer) return
    const { kind, payload } = e.data
    if (live && kind === 'preview') {
      const el = payload.mark && resolve(payload.mark)
      const metrics = preview(visible(el) ? el : null, payload.change)
      if (payload.request) post('metrics',{request:payload.request,metrics})
      update()
    }
    if (kind === 'mode') {
      lastAnchor = live && payload.pick && payload.marks.length ? 'refresh' : null
      if (live && picking !== payload.pick) {
        pointer = null
        candidates = null
        announcement = ''
        cursor = payload.pick ? targets()[0]?.mark.id : null
      }
      still = !!payload.still
      layer.classList.toggle('still', still)
      marks = payload.marks
      emphasis = 0
      picking = payload.pick
      if (live) dispatchEvent(new CustomEvent('review-ink',{detail:{pick:picking,paths:marks.map(m=>m.state?.reviewInk).filter(Boolean)}}))
      if (live) layer.classList.toggle('picking', picking)
      fine = !!payload.fine
      document.documentElement.toggleAttribute('data-picking', picking)
      update()
    }
    if (live && picking && kind === 'browse') browse(payload)
    if (live && kind === 'palette') watching = palette = payload
    if (live && kind === 'watchTools') watching = true
    if (live && kind === 'watchEdge') edge = payload
    if (kind === 'jump') revisit(payload)
    if (kind === 'emphasis') {
      emphasis = payload
      update()
    }
    if (kind === 'restore') restore(payload)
    if (kind === 'snapshot') post('snapshot', snapshot())
    if (kind === 'compare') {
      const view = snapshot()
      if (payload.main && view.dock === payload.main) view.dock = view.main
      restore({
        ...view,
        ...payload,
        help: false,
        dialog: '',
        focus: typeof view.focus === 'boolean' ? view.focus : '',
      })
      update()
    }
    if (kind === 'list') {
      const items = Array.from(document.querySelectorAll('[data-review]')).filter(visible)
        .map((el) => ({ id: el.dataset.review, label: label(el) }))
      post('list', live ? { items, state: snapshot() } : items)
    }
    if (kind === 'select') capture(payload)
  })
  addEventListener('keydown', (e) => {
    if (e.isComposing) return
    if (live && palette && e.key === '?' && !e.target.closest?.('input, textarea, [contenteditable]')) {
      e.preventDefault()
      e.stopImmediatePropagation()
      post('key','Guide')
      return
    }
    if (live && picking && marks.length && e.code === 'KeyC' && !e.metaKey && !e.ctrlKey && !e.altKey) {
      e.preventDefault()
      e.stopImmediatePropagation()
      if (!e.repeat) post('key', 'KeyC')
      return
    }
    const shortcut = e.ctrlKey && e.shiftKey &&
      (live && e.code === 'KeyM' ||
        ['Space', 'Enter', 'Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5'].includes(e.code))
    if (
      live && picking && !e.ctrlKey && !e.metaKey && !e.altKey &&
      /^(Arrow(Left|Right|Up|Down)|Space|Enter)$/.test(e.code)
    ) {
      e.preventDefault()
      e.stopImmediatePropagation()
      if (!e.repeat || e.code.startsWith('Arrow')) browse(e.code)
    } else if (
      shortcut || palette && e.key === 'Escape' || picking && ['Escape', 'Enter', ' '].includes(e.key)
    ) {
      e.preventDefault()
      e.stopImmediatePropagation()
      if (shortcut || e.key === 'Escape') post('key', e.code)
      else {
        const mark = describe(e.target, fine || e.altKey)
        if (mark) capture(mark)
      }
    }
  }, true)
  for (
    const name of [
      'pointerdown',
      'mousedown',
      'mouseup',
      'pointerup',
      'click',
      'dblclick',
      'auxclick',
      'contextmenu',
      'dragstart',
    ]
  ) {
    addEventListener(name, (e) => {
      if (!picking) return
      e.stopImmediatePropagation()
      if (!name.startsWith('pointer')) e.preventDefault()
      if (name === 'click') {
        const mark = describe(e.target, fine || e.altKey)
        if (live && mark) cursor = mark.id
        if (mark) capture(mark)
      }
    }, true)
  }
  // Crossing into a sandbox can skip the parent document's pointerleave.
  // Report only the first move after each visit to the toolbar.
  addEventListener('pointermove', (e) => {
    if (edge && e.pointerType === 'mouse') {
      const distance = edge === 'left' ? e.clientX : edge === 'right' ? innerWidth - e.clientX
        : edge === 'top' ? e.clientY : innerHeight - e.clientY
      if (distance > 24) {
        edge = ''
        post('leftEdge', performance.timeOrigin + e.timeStamp)
      }
    }
    if (watching && e.pointerType === 'mouse') {
      watching = false
      post('leaveTools')
    }
    if (picking) {
      pointer = [e.clientX, e.clientY]
      alt = e.altKey
      update()
      e.stopImmediatePropagation()
    }
  }, true)
  addEventListener('pointerout', (e) => {
    if (!e.relatedTarget && picking) {
      pointer = null
      update()
    }
  }, true)
  addEventListener('DOMContentLoaded', () => {
    const style = document.createElement('style')
    style.textContent = '[data-picking] * {cursor:crosshair!important;user-select:none!important}'
    if (live) {
      style.textContent +=
        '[data-picking] svg :is(path,rect,circle,line,ellipse,polyline,polygon){pointer-events:visiblePainted!important}'
      addEventListener('input', () => post('editing', true), true)
    }
    document.head.append(style)
    const cover = document.createElement('div')
    cover.style.cssText =
      'position:fixed!important;inset:0!important;pointer-events:none!important;z-index:2147483647!important;overflow:hidden!important;display:block!important'
    cover.ariaHidden = 'true'
    const root = cover.attachShadow({ mode: 'closed' })
    root.innerHTML =
      '<style>div div{position:absolute;border-radius:5px;box-shadow:0 0 0 2px #116bfa,0 0 0 3px #fffe;background:#1470ff15}span{position:absolute;display:block;background:#1257cf;color:white;padding:3px 6px;min-width:9px;text-align:center;border-radius:5px;font:600 12px/15px system-ui;white-space:nowrap;max-width:180px;text-overflow:ellipsis;overflow:hidden;box-shadow:0 0 0 1px white}.hover{box-shadow:0 0 0 1px #0754cd;background:#368aff20}</style><div></div>'
    layer = root.querySelector('div')
    if (live) {
      root.querySelector('style').textContent += `
      div div{background:#6454d911;box-shadow:0 0 0 1.5px #5d4bd6,0 0 0 3px #ffffffe0;border-radius:4px}
      .hover{background:#6454d909;box-shadow:0 0 0 1px #604fde}
      .focused{z-index:1;box-shadow:0 0 0 2px #5143ce,0 0 0 4px white}
      i{position:absolute;width:6px;height:6px;border:solid #6855dc;border-width:1.5px 0 0 1.5px;
        filter:drop-shadow(0 0 1px white);border-top-left-radius:2px}
      span,button{background:#5644cf;font:550 12px/16px system-ui;color:white}
      button{position:absolute;border-radius:50% 50% 50% 3px;border:1px solid white;box-shadow:0 1px 5px #13172729;
        cursor:pointer;width:23px;height:23px;pointer-events:auto;padding:0}
      .lit{background:#6552ed21;box-shadow:0 0 0 2px #5945da,0 0 0 6px #6853e51c}
      .dim{opacity:.28}
      .group{background:none;box-shadow:inset 0 0 0 1px #49418399,inset 0 0 0 2px #ffffff59;
        border-radius:3px}
      .picking .mark,.picking .hover{background:none;box-shadow:0 0 0 1px #5644cf,0 0 0 2px #ffffff8c;
        border-radius:2px}
      .picking .focused{box-shadow:0 0 0 2px #5143ce,0 0 0 3px #ffffffe0}
      .picking .mark span{padding:0;width:15px;height:15px;font:600 10px/15px system-ui;
        border-radius:50%;box-shadow:0 0 0 1px #ffffffe0}
      .still *{animation:none!important;transition:none!important}
      @media(prefers-reduced-motion:no-preference){
        button:hover{transform:translateY(-2px)}button{transition:transform .18s}
        .hover{transition:top .115s ease-out,left .115s ease-out,width .115s ease-out,height .115s ease-out}
        .mark{transition:box-shadow .2s,opacity .2s,background .2s}
        .mark span{animation:pin .28s cubic-bezier(.18,.7,.28,1)}
        @keyframes pin{from{opacity:0;transform:translateY(6px)}}
      }`
    }
    document.body.append(cover)
    const refresh = () => {
      candidates = null
      if (marks.length || picking) update()
    }
    for (const ev of ['resize', 'scroll', 'transitionend', 'animationend']) {
      addEventListener(ev, refresh, true)
    }
    new MutationObserver(refresh).observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['hidden', 'class', 'style', 'transform'],
    })
    if (live || typeof globalThis.reviewState === 'function') post('ready', document.title)
    else post('fault', 'Proposal failed to start.')
  })
}
