// Injected before the proposal registers handlers. Only public marks, selection
// state and commands cross the frame boundary. The host keeps the notes.
globalThis.reviewer = function (live) {
  'use strict'
  const post = (kind, payload) => parent.postMessage({ kind, payload }, '*')
  let picking = false, marks = [], layer, pointer, scheduled = false
  let fine = false, alt = false, emphasis = 0
  const outlines = new Map()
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
    // A large hit area may contain one small visual mark. Keep the
    // hit area accessible but outline only the visible subject.
    const anchor = live && el.querySelector('[data-review-anchor]')
    const r = (anchor || el).getBoundingClientRect()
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
  function capture(mark) {
    let state = null
    try {
      const encoded = JSON.stringify(snapshot())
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
  function draw() {
    scheduled = false
    const boxes = []
    const threads = new Set()
    function outline(mark, number) {
      const el = resolve(mark)
      if (!visible(el) || (live && number && describe(el, true)?.label !== mark.label)) return
      // A large hit area may contain one small visual mark. Keep the
      // hit area accessible but outline only the visible subject.
      const anchor = live && el.querySelector('[data-review-anchor]')
      const r = (anchor || el).getBoundingClientRect()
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
      const key = number ? number + '-' + mark.id : 'hover'
      const rect = outlines.get(key) || document.createElement('div')
      outlines.set(key, rect)
      rect.className = number ? 'mark' : 'hover'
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
      chip.style.top = (r.top > 24 ? -19 : 3) + 'px'
      chip.style.left = Math.max(-r.left + 4, Math.min(0, innerWidth - r.left - (number ? 25 : 190))) +
        'px'
      if (!chip.parentNode) rect.append(chip)
      boxes.push(rect)
    }
    for (const mark of marks) outline(mark, mark.number)
    if (picking && pointer) {
      const hit = describe(document.elementFromPoint(...pointer), fine || alt)
      if (hit && !marks.some((m) => m.id === hit.id)) outline(hit)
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
    if (kind === 'mode') {
      marks = payload.marks
      emphasis = 0
      picking = payload.pick
      fine = !!payload.fine
      document.documentElement.toggleAttribute('data-picking', picking)
      pointer = null
      update()
    }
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
    const shortcut = e.ctrlKey && e.shiftKey &&
      (live && e.code === 'KeyM' ||
        ['Space', 'Enter', 'Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5'].includes(e.code))
    if (shortcut || picking && ['Escape', 'Enter', ' '].includes(e.key)) {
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
        if (mark) capture(mark)
      }
    }, true)
  }
  addEventListener('pointermove', (e) => {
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
      span,button{background:#5644cf;font:550 12px/16px system-ui;color:white}
      button{position:absolute;border-radius:50% 50% 50% 3px;border:1px solid white;box-shadow:0 1px 5px #13172729;
        cursor:pointer;width:23px;height:23px;pointer-events:auto;padding:0}
      .lit{background:#6552ed21;box-shadow:0 0 0 2px #5945da,0 0 0 6px #6853e51c}
      .dim{opacity:.28}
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
