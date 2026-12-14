import { glyph } from './glyph.ts'
import { type Mode, modes } from './dictation.ts'
import type { LiveCue } from './capture.ts'
import type { Target } from './collection.ts'
import { inline } from './inline.ts'

type Box = { left: number; top: number; right: number; bottom: number }
type Rect = Box & { index: number }

// Every free vertical interval starts at the viewport or below another
// note. Test both sides so wrapping at the foot cannot cover a newer step.
export function freeTop(
  wanted: number,
  x: number,
  width: number,
  height: number,
  bottom: number,
  occupied: readonly Box[],
) {
  const across = occupied.filter((b) => x < b.right && x + width > b.left)
  const starts = [wanted, 8, ...across.flatMap((b) => [b.bottom + 4, b.top - height - 4])]
  return starts.filter((y) =>
    y >= 8 && y + height <= bottom &&
    across.every((b) => y >= b.bottom + 4 || y + height <= b.top - 4)
  ).sort((a, b) => Math.abs(a - wanted) - Math.abs(b - wanted))[0]
}

function rect(value: unknown): value is Rect {
  if (!value || typeof value !== 'object') return false
  const r = value as Rect
  return Number.isInteger(r.index) && r.index >= 0 && r.index < 32 &&
    [r.left, r.top, r.right, r.bottom].every(Number.isFinite) &&
    r.left < r.right && r.top < r.bottom
}

// The frame only supplies geometry. All draft words and edits stay in the room.
export function margin(edit: (index: number, text: string) => void) {
  const layer = document.createElement('aside')
  layer.id = 'annotations'
  layer.ariaLabel = 'Walkthrough captions'
  document.body.append(layer)
  const strip = document.getElementById('walkCapture')!
  const switcher = document.getElementById('walkTranscript')!
  switcher.setAttribute('aria-controls', layer.id)
  let transcript = false
  function toggle(on: boolean) {
    transcript = on
    switcher.ariaPressed = String(on)
    switcher.title = switcher.ariaLabel = on ? 'Show captions beside marks' : 'Show transcript'
    layer.classList.toggle('flow', on)
    layer.classList.toggle('ob-mist', on)
    layout()
    if (on) layer.scrollTop = layer.scrollHeight
  }
  switcher.onclick = () => toggle(!transcript)
  layer.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && transcript) {
      e.preventDefault()
      e.stopPropagation()
      toggle(false)
      switcher.focus()
    }
  })
  new ResizeObserver(() => {
    if (sequence.length || transcript) layout()
  }).observe(strip)
  const boxes = new Map<Target, Box>()
  const notes = new Map<Target, ReturnType<typeof create>>()
  let sequence: readonly LiveCue[] = []
  let frame: HTMLIFrameElement | undefined
  const index = (target: Target) => sequence.findIndex((row) => row.target === target)
  function create(target: Target) {
    const root = document.createElement('div')
    root.className = 'annotation ob-mist'
    const open = document.createElement('button')
    const number = document.createElement('span')
    number.className = 'ordinal'
    const words = document.createElement('span')
    const interim = document.createElement('span')
    interim.className = 'unsettled'
    const field = document.createElement('textarea')
    field.rows = 1
    field.hidden = true
    field.maxLength = 4096
    field.dataset.liveCaption = ''
    field.placeholder = 'Add caption'
    const label = document.createElement('small')
    label.textContent = target.key + ' · ' + target.label
    label.className = 'caption-source'
    open.append(number, words)
    const sheet = document.createElement('div')
    sheet.className = 'caption-sheet'
    const where = document.createElement('button')
    where.className = 'caption-position'
    let mode: Mode = 'append'
    let previous = '', anchor = 0, last = '', selection: [number, number] | undefined
    function indicator() {
      where.innerHTML = glyph(mode)
      where.title = where.ariaLabel = modes[mode] + ' · Switch dictation position'
      where.dataset.mode = mode
    }
    indicator()
    where.onmousedown = (e) => e.preventDefault()
    where.onclick = () => {
      mode = mode === 'append' ? 'caret' : mode === 'caret' ? 'anchor' : 'append'
      anchor = field.selectionStart
      indicator()
      field.focus({ preventScroll: true })
    }
    function insert(original: string, phrase: string) {
      if (field.hidden || field.value !== original || mode === 'append') return
      const a = field.selectionStart, b = field.selectionEnd
      const from = mode === 'caret' ? a : anchor, to = mode === 'caret' ? b : anchor
      const left = original.slice(0, from), right = original.slice(to)
      const added = (/\S$/.test(left) && /^[^\s.,?!:;]/.test(phrase) ? ' ' : '') + phrase +
        (/^[\p{L}\p{N}]/u.test(right) && /\S$/.test(phrase) ? ' ' : '')
      const next = left + added + right
      if (next.length <= 4096) {
        const end = from + added.length
        selection = mode === 'caret'
          ? [end, end]
          : [a > from ? a + added.length : a, b > from ? b + added.length : b]
        anchor = end
      }
      return next
    }
    sheet.append(open, field, interim)
    root.append(label, sheet, where)
    layer.append(root)
    function resize() {
      if (field.hidden) return
      field.style.height = 'auto'
      field.style.height = field.scrollHeight + 'px'
    }
    open.onclick = () => {
      field.hidden = false
      open.hidden = true
      layout()
      field.focus({ preventScroll: true })
      field.setSelectionRange(field.value.length, field.value.length)
    }
    sheet.onclick = (event) => {
      if (field.hidden && event.target === sheet) open.click()
    }
    field.oninput = () => {
      const end = field.selectionStart, delta = field.value.length - last.length
      const to = end - delta
      if (to <= anchor) anchor += delta
      else if (last.slice(0, anchor) !== field.value.slice(0, anchor)) anchor = end
      anchor = Math.max(0, Math.min(field.value.length, anchor))
      edit(index(target), field.value)
    }
    field.onkeydown = (e) => {
      e.stopPropagation()
      if (
        !e.isComposing && (e.key === 'Escape' || (e.key === 'Enter' && (e.ctrlKey || e.metaKey)))
      ) {
        e.preventDefault()
        field.blur()
        open.focus({ preventScroll: true })
      }
    }
    root.addEventListener('focusout', (e) => {
      if (e.target === open) return
      if (e.relatedTarget instanceof Node && root.contains(e.relatedTarget)) return
      field.hidden = true
      open.hidden = false
      layout()
    })
    function update(row: LiveCue, i: number) {
      const changed = previous !== row.text || interim.textContent.trim() !== row.partial
      const follow = sheet.scrollTop + sheet.clientHeight >= sheet.scrollHeight - 8
      number.textContent = String(i + 1)
      open.title = target.label
      field.ariaLabel = 'Caption ' + (i + 1) + ' · ' + target.label
      open.ariaLabel = 'Edit ' + field.ariaLabel + ' · ' + row.text
      if (field.value !== row.text) {
        const { selectionStart: start, selectionEnd: end, selectionDirection: dir } = field
        field.value = row.text
        if (!field.hidden) {
          field.setSelectionRange(selection?.[0] ?? start, selection?.[1] ?? end, dir)
        }
      }
      selection = undefined
      last = row.text
      if (previous !== row.text) {
        inline(words, row.text)
        previous = row.text
      }
      interim.textContent = row.partial ? (row.text ? ' ' : '') + row.partial : ''
      if (changed && field.hidden && follow) sheet.scrollTop = sheet.scrollHeight
      root.classList.toggle('awaiting', !row.text && !row.partial)
      root.classList.toggle('current', i === sequence.length - 1 || !!row.partial)
      root.classList.toggle('editing', !field.hidden)
    }
    return { root, field, resize, update, insert }
  }
  function layout() {
    const bottom = Math.max(
      36,
      Math.min(
        innerHeight - 76,
        document.getElementById('walkCapture')!.getBoundingClientRect().top - 12,
      ),
    )
    if (transcript) {
      layer.style.bottom = innerHeight - bottom + 'px'
      layer.style.maxHeight = Math.max(32, bottom - 15) + 'px'
      for (const row of sequence) {
        const note = notes.get(row.target)!
        note.root.hidden = false
        note.root.classList.toggle('editing', !note.field.hidden)
        note.root.style.removeProperty('max-width')
        note.resize()
      }
      return
    }
    layer.style.removeProperty('bottom')
    layer.style.removeProperty('max-height')
    const offset = frame?.getBoundingClientRect()
    const occupied: Box[] = []
    // Keep the newest annotation accessible even for repeated marks.
    for (const row of [...sequence].reverse()) {
      const note = notes.get(row.target)
      if (!note) continue
      const { root, field } = note
      const box = boxes.get(row.target)
      const live = root.classList.contains('current') || !field.hidden
      root.classList.toggle('compact', !live && innerWidth < 600)
      const ordinal = root.querySelector('.ordinal')!
      const identity = String(index(row.target) + 1)
      const label = !box && row.target.id
        ? identity + ' · ' + row.target.label.slice(0, 36)
        : identity
      if (ordinal.textContent !== label) ordinal.textContent = label
      root.hidden = !live && !box
      if (root.hidden) continue
      root.classList.toggle('editing', !field.hidden)
      const left = box ? box.left + (offset?.left ?? 0) : innerWidth / 2
      const right = box ? box.right + (offset?.left ?? 0) : left
      const top = box ? box.top + (offset?.top ?? 0) : bottom
      const end = box ? box.bottom + (offset?.top ?? 0) : bottom
      const available = Math.max(innerWidth - right, left) - 30
      const width = Math.min(available >= 185 ? available : 280, 280, innerWidth - 28)
      const side = box && innerWidth - right >= width + 26
        ? 'right'
        : box && left >= width + 26
        ? 'left'
        : 'below'
      root.style.left = '0px'
      root.style.maxWidth = width + 'px'
      note.resize()
      const w = root.offsetWidth, h = root.offsetHeight
      let x = side === 'right' ? right + 14 : side === 'left' ? left - w - 14 : right - w
      if (!box) x = (innerWidth - w) / 2
      root.classList.toggle('detached', !box)
      root.dataset.side = side
      x = Math.max(12, Math.min(innerWidth - w - 12, x))
      const edge = side === 'below' ? (end + h + 12 <= bottom ? end + 10 : top - h - 10) : top
      const wanted = Math.max(8, Math.min(bottom - h, edge))
      const place = freeTop(wanted, x, w, h, bottom, occupied)
      if (place === undefined && !live && !root.contains(document.activeElement)) {
        // The full transcript remains available even when the margin fills.
        root.hidden = true
        continue
      }
      const y = place ?? wanted
      occupied.push({ left: x, top: y, right: x + w, bottom: y + h })
      root.style.left = x + 'px'
      root.style.top = y + 'px'
    }
  }
  function preview(rows: readonly LiveCue[]) {
    const follow = transcript && !layer.contains(document.activeElement) &&
      layer.scrollHeight - layer.clientHeight - layer.scrollTop < 10
    sequence = rows
    for (const [target, note] of notes) {
      if (index(target) < 0) {
        notes.delete(target)
        boxes.delete(target)
        note.root.remove()
      }
    }
    rows.forEach((row, i) => {
      const note = notes.get(row.target) ?? create(row.target)
      if (!notes.has(row.target) && layer.children[i] !== note.root) {
        layer.insertBefore(note.root, layer.children[i] ?? null)
      }
      notes.set(row.target, note)
      note.update(row, i)
    })
    if (!rows.length) {
      boxes.clear()
      frame = undefined
      if (strip.hidden && transcript) toggle(false)
    }
    layout()
    if (follow) layer.scrollTop = layer.scrollHeight
  }
  function bounds(payload: unknown, source: HTMLIFrameElement, targets: readonly Target[]) {
    if (!Array.isArray(payload) || payload.length > 32) return
    frame = source
    boxes.clear()
    for (const item of payload) {
      if (!rect(item)) continue
      const target = targets[item.index]
      if (target) boxes.set(target, item)
    }
    layout()
  }
  globalThis.addEventListener('resize', () => {
    if (sequence.length) layout()
  })
  return {
    preview,
    bounds,
    insert: (t: Target, s: string, w: string) => notes.get(t)?.insert(s, w),
  }
}
