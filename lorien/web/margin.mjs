// This component knows the caller's subjects by stable ID. A mark can outlive
// a change of pitch, focus or layout. The score owns what a subject means.
export function margin(
  {
    core,
    glyph,
    quiet,
    travel,
    request,
    resize,
    describe,
    locate,
    tip,
    hideTip,
    storageWarning,
  },
) {
  const $ = (s) => document.querySelector(s)
  const root = $('#margin'), work = $('#work'), stage = $('main'), branch = $('#branch')
  const sheet = $('#sheet'),
    launcher = $('#launcher'),
    expand = $('#expand'),
    write = $('#write'),
    pick = $('#pick')
  const push = $('#push'),
    tuck = $('#tuck'),
    peek = $('#peek'),
    draft = $('#draft'),
    target = $('#target')
  const kept = $('#kept'), keep = $('#keep'), receipt = $('#receipt')
  const buttons = [launcher, expand, pick, write]
  let open = false, writing = false, full = false, divide = true, choosing = false
  let dims, after, hover, lastPick, notice
  let lastWidth, lastHeight
  const motion = travel([0, 0, 0, 1, 0]), pose = motion.values
  const store = 'lorien.duet.annotations.1'
  const valid = (id) =>
    typeof id === 'string' && /^(?:duet|middle|start|end|tide|ember|note-[01]-[012])$/.test(id)
  const message = (text) => typeof text === 'string' && text.length <= 4096
  let notes = [], mark = 'duet', persistent = true
  function say(text, repair) {
    clearTimeout(notice)
    receipt.replaceChildren(text)
    if (repair) {
      const button = document.createElement('button')
      button.textContent = 'Undo'
      button.onclick = () => {
        if (!receipt.contains(button)) return
        receipt.replaceChildren()
        repair()
      }
      receipt.append(button)
    } else notice = setTimeout(() => receipt.replaceChildren(), 3200)
  }
  function badge() {
    launcher.dataset.mark = Boolean(notes.length || draft.value || mark !== 'duet')
    const count = notes.length
    launcher.setAttribute(
      'aria-label',
      open
        ? 'Close feedback tools'
        : count
        ? 'Feedback · ' + count + ' kept in this tab'
        : draft.value
        ? 'Resume draft'
        : 'Open feedback tools',
    )
  }
  function save() {
    badge()
    if (!persistent) return
    try {
      sessionStorage.setItem(store, JSON.stringify({ notes, mark, draft: draft.value }))
    } catch {
      persistent = false
      keep.setAttribute('aria-label', 'Keep until reload')
      storageWarning()
    }
  }
  try {
    const raw = sessionStorage.getItem(store)
    if (raw) {
      // An escaped control character can occupy six units of JSON.
      if (raw.length > 1_300_000) throw Error()
      const item = JSON.parse(raw)
      if (
        !valid(item.mark) || !message(item.draft) || !Array.isArray(item.notes) ||
        item.notes.length > 48 ||
        !item.notes.every((n) => valid(n.id) && message(n.text) && message(n.label))
      ) throw Error()
      notes = item.notes
      mark = item.mark
      draft.value = item.draft
    }
  } catch {
    persistent = false
    storageWarning()
  }
  function tool(el, icon, label) {
    if (el.dataset.icon !== icon) {
      el.innerHTML = glyph(icon)
      el.dataset.icon = icon
    }
    if (label) el.setAttribute('aria-label', label)
  }
  tool(launcher, 'write')
  tool(pick, 'select')
  tool(write, 'write')
  tool(tuck, 'hide', 'Tuck feedback away')
  tool(keep, 'check', persistent ? 'Keep in this tab' : 'Keep until reload')
  function list() {
    kept.replaceChildren()
    for (const note of notes) {
      const row = document.createElement('section'), link = document.createElement('button')
      const remove = document.createElement('button'), tag = document.createElement('small')
      tag.textContent = note.label
      link.className = 'entry'
      link.append(tag, document.createTextNode(note.text))
      link.onclick = () => {
        follow(note.id)
      }
      tool(remove, 'discard', 'Remove note about ' + note.label)
      remove.onclick = () => {
        const index = notes.indexOf(note)
        if (index < 0) return
        notes.splice(index, 1)
        list()
        save()
        ;(kept.children[index]?.firstChild || draft).focus()
        say('Removed', () => {
          if (notes.length >= 48) {
            say('This tab already has 48 notes')
            return
          }
          notes.splice(index, 0, note)
          list()
          save()
          if (!open || parked()) (parked() ? peek : launcher).focus()
          else if (full) kept.children[index].firstChild.focus()
          else (writing ? draft : write).focus()
        })
      }
      row.append(link, remove)
      kept.append(row)
    }
  }
  function updateTarget() {
    const label = describe(mark)
    if (target.dataset.subject !== label) {
      target.dataset.subject = label
      const span = document.createElement('span')
      span.textContent = label
      target.replaceChildren(span)
      target.setAttribute('aria-label', mark === 'duet' ? 'Choose a subject' : 'Return to ' + label)
    }
    const previous = stage.querySelector('[data-marked]')
    if (previous && previous.id !== mark) delete previous.dataset.marked
    if (mark !== 'duet' && previous?.id !== mark) {
      document.getElementById(mark).dataset.marked = true
    }
  }
  const parked = () => Boolean(core.lorien_parked())
  const directions = ['none', 'forward', 'backward']
  function state() {
    const park = parked()
    root.dataset.full = full
    root.dataset.park = park
    root.dataset.open = open
    launcher.setAttribute('aria-expanded', open)
    expand.setAttribute('aria-expanded', full)
    write.setAttribute('aria-expanded', writing)
    pick.setAttribute('aria-pressed', choosing)
    push.setAttribute('aria-pressed', divide)
    pick.setAttribute('aria-label', choosing ? 'Cancel marking' : 'Mark a note or control')
    tool(
      push,
      divide ? 'side' : 'float',
      divide ? 'Float over the music' : 'Make room beside the music',
    )
    tool(
      expand,
      full ? 'collapse' : 'expand',
      full ? 'Return to quick tools' : 'Open notes in this tab',
    )
    tool(launcher, open ? 'close' : 'write')
    for (const el of [expand, pick, write]) el.inert = !open
    sheet.inert = !writing || park
    branch.inert = park
    kept.inert = !full || park
    peek.inert = !park
    badge()
    updateTarget()
    hideTip()
  }
  function move(focus, ms = 410) {
    const b = [+open, +writing, +full, +divide, +parked()]
    if (focus) core.lorien_intervene()
    after = focus
    root.dataset.settled = 'false'
    motion.to(b, performance.now(), quiet.matches ? 0 : ms)
    state()
    request()
  }
  function sync(time, opening) {
    motion.advance(time, quiet.matches)
    const w = document.body.clientWidth, h = document.body.clientHeight
    const key = [w, h, opening, ...pose].join(',')
    if (dims !== key) {
      dims = key
      const ptr = core.lorien_margin(w, h, ...pose)
      if (!ptr) throw Error('Invalid feedback geometry')
      const view = new Float64Array(core.memory.buffer, ptr, 18)
      const [, show, wide, pushed, tucked] = pose
      const bottom = Boolean(view[16])
      root.dataset.bottom = bottom
      root.dataset.docked = wide === 1 && pushed === 1 && Boolean(view[17])
      // Serialised CSS rounds distinct subpixel poses to the same text.
      // Compare the actual coordinates so the final frame always lands.
      if (view[2] !== lastWidth || view[3] !== lastHeight) {
        lastWidth = view[2]
        lastHeight = view[3]
        work.style.width = lastWidth + 'px'
        work.style.height = lastHeight + 'px'
        resize()
      }
      for (const [i, el] of buttons.entries()) {
        const x = view[8 + 2 * i], y = view[9 + 2 * i]
        const u = w * .5 + (x - w * .5) * opening, v = h * .5 + (y - h * .5) * opening
        el.style.transform = 'translate3d(' + (u - 22) + 'px,' + (v - 22) + 'px,0) scale(' +
          (opening * (i ? pose[0] : 1)) + ')'
      }
      // A reversible removal remains available when the point opens again.
      receipt.style.scale = opening
      receipt.style.translate = '0 ' + h * .43 * (1 - opening) + 'px'
      root.inert = opening === 0
      sheet.style.transform = 'translate3d(' + view[4] + 'px,' + view[5] + 'px,0) scale(' + show +
        ')'
      if (show > 0) {
        sheet.style.width = view[6] / show + 'px'
        sheet.style.height = view[7] / show + 'px'
      }
      const roomy = !bottom && h >= 620
      draft.style.height = 50 + (roomy ? Math.min(76, h * .09) : 0) * wide + 'px'
      push.style.transform = 'scale(' + (view[17] ? wide : 0) + ')'
      push.inert = !view[17] || !full
      kept.style.transform = 'scaleY(' + wide + ')'
      peek.style.transform = (bottom ? 'translateX(-50%)' : 'translateY(-50%)') + ' scale(' +
        tucked + ')'
    }
    if (!motion.moving) {
      if (root.dataset.settled !== 'true') {
        root.dataset.settled = 'true'
        const place = core.lorien_landing()
        if (place) {
          const [start, end, dir, scroll] = new Float64Array(core.memory.buffer, place, 4)
          focusDraft({ start, end, direction: directions[dir], scroll })
        }
      }
      if (after) {
        const action = after
        after = null
        action()
      }
    }
    return motion.moving
  }
  function capture() {
    return {
      start: draft.selectionStart,
      end: draft.selectionEnd,
      direction: draft.selectionDirection,
      scroll: draft.scrollTop,
    }
  }
  function focusDraft(place) {
    draft.focus({ preventScroll: true })
    if (place) {
      draft.setSelectionRange(place.start, place.end, place.direction)
      draft.scrollTop = place.scroll
    }
  }
  const focus = (el) => () => el.focus({ preventScroll: true })
  function choose(on) {
    choosing = on
    stage.dataset.picking = on
    if (on) {
      lastPick = document.activeElement
      const elements = available()
      ;(elements.find((el) => el.id === mark) || elements[0])?.focus({ preventScroll: true })
    }
    state()
  }
  const available = () => Array.from(stage.querySelectorAll('button:not([inert])'))
  function close(restoreFocus = true) {
    if (!open) return
    if (choosing) choose(false)
    open = writing = full = false
    core.lorien_close_margin()
    move(restoreFocus ? focus(launcher) : null)
  }
  function parkSheet() {
    const { start, end, direction, scroll } = capture()
    if (!core.lorien_tuck(start, end, directions.indexOf(direction), scroll)) return
    if (choosing) choose(false)
    move(focus(peek))
  }
  function bringBack() {
    if (core.lorien_reveal()) move()
  }
  function follow(id) {
    if (choosing) choose(false)
    if (!divide || !full || push.inert) {
      parkSheet()
      after = null
    }
    locate(id)
  }
  function setMark(id) {
    mark = mark === id ? 'duet' : id
    choose(false)
    save()
    writing = true
    open = true
    move(() => focusDraft())
  }
  function toggleFull() {
    if (choosing) choose(false)
    const place = capture()
    full = !full
    writing = true
    move(() => focusDraft(place))
  }
  function toggleNote() {
    if (choosing) choose(false)
    if (full) {
      focusDraft()
      return
    }
    writing = !writing
    move(writing ? () => focusDraft() : focus(write))
  }
  launcher.onclick = () => {
    if (open) {
      close()
      return
    }
    open = true
    move(focus(expand))
  }
  expand.onclick = toggleFull
  write.onclick = toggleNote
  pick.onclick = () => {
    if (choosing) {
      choose(false)
      pick.focus()
      return
    }
    choose(true)
  }
  target.onclick = () => mark === 'duet' ? choose(true) : follow(mark)
  push.onclick = () => {
    const place = capture()
    divide = !divide
    move(() => focusDraft(place))
  }
  tuck.onclick = parkSheet
  peek.onclick = bringBack
  peek.addEventListener('pointerenter', (e) => {
    if (e.pointerType === 'mouse' && !e.buttons && parked() && !motion.moving) {
      hover = setTimeout(bringBack, 300)
    }
  })
  for (const type of ['pointerleave', 'pointerdown', 'pointercancel']) {
    peek.addEventListener(type, () => clearTimeout(hover))
  }
  function interruptFocus() {
    after = null
    core.lorien_intervene()
  }
  // Focus can arrive through assistive or programmatic input without a
  // key, pointer or text edit. Our own return consumes its bookmark first.
  document.addEventListener('focusin', interruptFocus)
  for (const type of ['pointerdown', 'keydown']) {
    document.addEventListener(type, (e) => {
      if (e.type === 'pointerdown' || e.key === 'Tab' || e.target === draft) interruptFocus()
      if (e.type === 'keydown' && e.key === 'Escape' && choosing) {
        e.preventDefault()
        e.stopPropagation()
        choose(false)
        lastPick?.focus()
      } else if (choosing && stage.contains(e.target)) {
        if (e.type === 'keydown' && e.key === 'Tab') return
        e.stopPropagation()
        e.preventDefault()
        const el = e.target.closest('button')
        if (!el) return
        if (e.type === 'pointerdown') return
        if (e.key === 'Enter' || e.key === ' ') {
          if (!e.repeat) setMark(el.id)
          return
        }
        if (e.key.startsWith('Arrow')) {
          const options = available(), index = options.indexOf(el)
          const delta = ['ArrowDown', 'ArrowRight'].includes(e.key) ? 1 : -1
          options[(index + delta + options.length) % options.length].focus()
        }
      }
    }, true)
  }
  stage.addEventListener('click', (e) => {
    if (choosing) {
      e.preventDefault()
      e.stopPropagation()
      const el = e.target.closest('button')
      if (el) setMark(el.id)
    }
  }, true)
  root.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      e.preventDefault()
      if (parked()) bringBack()
      else if (full) toggleFull()
      else if (writing) toggleNote()
      else if (open) close()
      else return
    } else if (
      (e.metaKey || e.ctrlKey) && e.key === 'Enter' && e.target === draft && !e.isComposing
    ) {
      e.preventDefault()
      $('#composer').requestSubmit()
    }
    e.stopPropagation()
  })
  draft.oninput = () => {
    interruptFocus()
    save()
  }
  $('#composer').onsubmit = (e) => {
    e.preventDefault()
    if (!draft.value.trim()) {
      draft.focus()
      return
    }
    if (notes.length === 48) {
      say('48 notes in this tab · remove one to keep another')
      return
    }
    notes.unshift({ id: mark, label: describe(mark), text: draft.value })
    draft.value = ''
    mark = 'duet'
    updateTarget()
    list()
    save()
    if (!full) say(persistent ? 'Kept in this tab' : 'Kept until reload')
    draft.focus()
  }
  for (const el of [...buttons, keep, tuck, push, target]) {
    el.addEventListener('pointerenter', (e) => {
      if (!motion.moving && e.pointerType === 'mouse') tip(el)
    })
    el.addEventListener('pointerleave', hideTip)
    el.addEventListener('focus', () => {
      if (el.matches(':focus-visible')) tip(el)
    })
    el.addEventListener('blur', hideTip)
  }
  list()
  state()
  return {
    sync,
    updateTarget,
    close,
    parkSheet,
    get isPicking() {
      return choosing
    },
    get visible() {
      return open && !parked()
    },
  }
}
