// Injected before the proposal registers handlers. Only public marks, selection
// state and commands cross the frame boundary. The host keeps the notes.
function reviewer() {
  'use strict'
  const post = (kind, payload) => parent.postMessage({ kind, payload }, '*')
  let picking = false, marks = [], layer, pointer, scheduled = false
  const label = (el) =>
    (el.dataset.label || el.getAttribute('aria-label') ||
      el.getAttribute('title') || el.innerText || el.textContent || el.localName)
      .trim().replace(/\s+/g, ' ').slice(0, 85)
  // Prefer explicit IDs. Only use a structural address when the proposal
  // doesn't identify the item, and guard it with the original label.
  function describe(el) {
    if (!el || el === document.body || el === document.documentElement) return null
    const tagged = el.closest('[data-review]')
    if (tagged) return { id: tagged.dataset.review, label: label(tagged) }
    const path = []
    const item = el.closest('button,a,p,li,td,th,h1,h2,h3,svg,input,textarea,select') || el
    for (let node = item; node && node !== document.body; node = node.parentElement) {
      path.unshift(Array.prototype.indexOf.call(node.parentElement.children, node))
    }
    return { id: '@' + path.join('.'), label: label(item) }
  }
  function resolve(mark) {
    if (!mark.id.startsWith('@')) {
      return document.querySelector('[data-review="' + CSS.escape(mark.id) + '"]')
    }
    const el = mark.id.slice(1).split('.').reduce((p, n) => p?.children[n], document.body)
    return el && label(el) === mark.label ? el : null
  }
  function visible(el) {
    if (!el || !el.getClientRects().length) return false
    const r = el.getBoundingClientRect()
    return (r.width || r.height) && getComputedStyle(el).visibility !== 'hidden'
  }
  // Only the view travels with a mark. Keep the proposal's private writing
  // in the originating frame even when restoring an older view.
  const privateKeys = ['notes', 'draft', 'query', 'caret']
  function snapshot() {
    const view = window.reviewState()
    for (const key of privateKeys) delete view[key]
    return view
  }
  function restore(view) {
    const local = window.reviewState()
    for (const key of privateKeys) if (key in local) view[key] = local[key]
    window.reviewRestore(view)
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
    function outline(mark, number) {
      const el = resolve(mark)
      if (!visible(el)) return
      const r = el.getBoundingClientRect()
      if (r.bottom <= 0 || r.top >= innerHeight || r.right <= 0 || r.left >= innerWidth) return
      const rect = document.createElement('div')
      rect.className = number ? 'mark' : 'hover'
      Object.assign(rect.style, {
        top: r.top - 2 + 'px',
        left: r.left - 2 + 'px',
        width: r.width + 4 + 'px',
        height: r.height + 4 + 'px',
      })
      const chip = document.createElement('span')
      chip.textContent = number || mark.label
      chip.style.top = (r.top > 24 ? -19 : 3) + 'px'
      chip.style.left = Math.max(-r.left + 4, Math.min(0, innerWidth - r.left - (number ? 25 : 190))) +
        'px'
      rect.append(chip)
      boxes.push(rect)
    }
    for (const mark of marks) outline(mark, mark.number)
    if (picking && pointer) {
      const hit = describe(document.elementFromPoint(...pointer))
      if (hit && !marks.some((m) => m.id === hit.id)) outline(hit)
    }
    layer.replaceChildren(...boxes)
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
      else el.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' })
      update()
    })
  }
  window.addEventListener('message', (e) => {
    if (e.source !== parent || !layer) return
    const { kind, payload } = e.data
    if (kind === 'mode') {
      marks = payload.marks
      picking = payload.pick
      document.documentElement.toggleAttribute('data-picking', picking)
      pointer = null
      update()
    }
    if (kind === 'jump') revisit(payload)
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
      post(
        'list',
        Array.from(document.querySelectorAll('[data-review]')).filter(visible)
          .map((el) => ({ id: el.dataset.review, label: label(el) })),
      )
    }
    if (kind === 'select') capture(payload)
  })
  addEventListener('keydown', (e) => {
    const shortcut = e.ctrlKey && e.shiftKey &&
      ['Space', 'Enter', 'Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5'].includes(e.code)
    if (shortcut || picking && ['Escape', 'Enter', ' '].includes(e.key)) {
      e.preventDefault()
      e.stopImmediatePropagation()
      if (shortcut || e.key === 'Escape') post('key', e.code)
      else {
        const mark = describe(e.target)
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
        const mark = describe(e.target)
        if (mark) capture(mark)
      }
    }, true)
  }
  addEventListener('pointermove', (e) => {
    if (picking) {
      pointer = [e.clientX, e.clientY]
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
    document.head.append(style)
    const cover = document.createElement('div')
    cover.style.cssText =
      'position:fixed!important;inset:0!important;pointer-events:none!important;z-index:2147483647!important;overflow:hidden!important;display:block!important'
    cover.ariaHidden = 'true'
    const root = cover.attachShadow({ mode: 'closed' })
    root.innerHTML =
      '<style>div div{position:absolute;border-radius:5px;box-shadow:0 0 0 2px #116bfa,0 0 0 3px #fffe;background:#1470ff15}span{position:absolute;display:block;background:#1257cf;color:white;padding:3px 6px;min-width:9px;text-align:center;border-radius:5px;font:600 12px/15px system-ui;white-space:nowrap;max-width:180px;text-overflow:ellipsis;overflow:hidden;box-shadow:0 0 0 1px white}.hover{box-shadow:0 0 0 1px #0754cd;background:#368aff20}</style><div></div>'
    layer = root.querySelector('div')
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
    if (typeof window.reviewState === 'function') post('ready', document.title)
    else post('fault', 'Proposal failed to start.')
  })
}
