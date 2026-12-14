import type { Cue } from './steps.ts'
import { inlineSlices } from './inline.ts'
import { type Reading, type Step, validReadings } from './walkthrough.ts'

// Never move a label to another occurrence of the same words. Keep only
// ranges outside every possible single replacement, including ambiguous
// edits next to repeated text. The editor reports any dropped labels.
export function editCaption(cue: Cue, next: string): number {
  const old = cue.text
  cue.text = next
  if (!cue.readings || old === next) return 0
  let left = 0, right = 0
  const shorter = Math.min(old.length, next.length)
  while (left < shorter && old[left] === next[left]) left++
  while (right < shorter && old.at(-1 - right) === next.at(-1 - right)) right++
  const shift = next.length - old.length
  const saved: Reading[] = []
  for (const r of cue.readings) {
    if (r.end <= Math.min(left, shorter - right)) saved.push(r)
    else if (r.start >= Math.max(old.length - right, left + Math.max(0, -shift))) {
      saved.push({ ...r, start: r.start + shift, end: r.end + shift })
    }
  }
  const lost = cue.readings.length - saved.length
  if (saved.length) cue.readings = saved
  else delete cue.readings
  return lost
}

function description(item: Reading) {
  return [item.speaker, item.tone].filter(Boolean).join(' · ')
}

export function displayCaption(node: HTMLElement, step: Pick<Step, 'text' | 'readings'>) {
  node.replaceChildren()
  const render = inlineSlices(step.text, step.readings)
  let at = 0
  for (const item of step.readings ?? []) {
    const flag = node.ownerDocument.createElement('small')
    flag.className = 'walk-reading'
    flag.textContent = description(item)
    flag.title = 'Reviewer label'
    const phrase = node.ownerDocument.createElement('span')
    phrase.className = 'walk-phrase'
    render(phrase, item.start, item.end)
    render(node, at, item.start)
    node.append(flag, ' ', phrase)
    at = item.end
  }
  render(node, at, step.text.length)
}

export function labelPhrases(
  cue: Cue,
  line: HTMLTextAreaElement,
  actions: HTMLElement,
  notice: HTMLElement,
  save: () => void,
) {
  const doc = line.ownerDocument
  const box = doc.createElement('section')
  box.className = 'walk-readings'
  const list = doc.createElement('span')
  const editor = doc.createElement('section')
  editor.className = 'walk-labels'
  editor.hidden = true
  const quote = doc.createElement('q')
  function button(name: string, run: () => void) {
    const control = doc.createElement('button')
    control.type = 'button'
    control.textContent = name
    control.onclick = run
    return control
  }
  function field(name: string) {
    const input = doc.createElement('input')
    input.placeholder = name
    input.ariaLabel = name
    input.maxLength = 80
    input.autocomplete = 'off'
    return input
  }
  let active: Reading | undefined
  const speaker = field('Speaker'), tone = field('Tone or intent')
  function close() {
    editor.hidden = true
    active = undefined
    speaker.value = tone.value = ''
    quote.textContent = ''
    add.ariaExpanded = 'false'
  }
  function done() {
    close()
    line.focus()
  }
  function remove() {
    if (!active || line.readOnly) return
    const keep = cue.readings?.filter((r) => r !== active)
    if (keep?.length) cue.readings = keep
    else delete cue.readings
    done()
    draw()
    save()
  }
  const clear = button('Remove', remove)
  const finish = button('Done', done)
  function open(start: number, end: number, existing?: Reading) {
    if (line.readOnly) return
    notice.textContent = ''
    if (!line.value.slice(start, end).trim()) {
      notice.textContent = 'Select the words to label first.'
      line.focus()
      return
    }
    if (!existing && cue.readings?.some((r) => start < r.end && end > r.start)) {
      notice.textContent = 'This overlaps a labelled phrase. Choose its label to edit it.'
      return
    }
    if (!existing && (cue.readings?.length ?? 0) >= 32) {
      notice.textContent = 'Up to 32 labels per caption.'
      return
    }
    active = existing ?? { start, end }
    quote.textContent = line.value.slice(start, end)
    speaker.value = active.speaker ?? ''
    tone.value = active.tone ?? ''
    clear.hidden = !existing
    editor.hidden = false
    add.ariaExpanded = 'true'
    line.setSelectionRange(start, end)
    speaker.focus()
    speaker.select()
  }
  const add = button('Speaker · tone', () => {
    if (!editor.hidden) return done()
    const whole = line.selectionStart === line.selectionEnd
    const start = whole ? 0 : line.selectionStart,
      end = whole ? line.value.length : line.selectionEnd
    open(start, end, cue.readings?.find((r) => r.start === start && r.end === end))
  })
  add.className = 'walk-label'
  add.ariaExpanded = 'false'
  add.title = 'Label selected words or the whole caption'
  actions.append(add)
  function draw() {
    list.replaceChildren()
    for (const item of cue.readings ?? []) {
      const words = cue.text.slice(item.start, item.end)
      const chip = button(description(item), () => open(item.start, item.end, item))
      chip.className = 'walk-reading'
      chip.title = chip.ariaLabel = 'Edit reviewer label · ' + description(item) + ' · “' + words +
        '”'
      const excerpt = doc.createElement('span')
      excerpt.textContent = '“' + words + '”'
      chip.append(excerpt)
      list.append(chip)
    }
  }
  function update() {
    if (!active || line.readOnly) return
    const keep = (cue.readings ?? []).filter((r) => r !== active)
    const who = speaker.value.trim(), how = tone.value.trim()
    const label = {
      start: active.start,
      end: active.end,
      ...(who ? { speaker: who } : {}),
      ...(how ? { tone: how } : {}),
    }
    if (who || how) keep.push(label)
    keep.sort((a, b) => a.start - b.start)
    if (keep.length && !validReadings(cue.text, keep)) {
      notice.textContent = 'Select a complete phrase.'
      return
    }
    active = label
    clear.hidden = !who && !how
    if (keep.length) cue.readings = keep
    else delete cue.readings
    draw()
    save()
  }
  speaker.oninput = tone.oninput = update
  editor.onkeydown = (e) => {
    if (
      e.isComposing ||
      !(e.key === 'Escape' || e.key === 'Enter' && e.target instanceof HTMLInputElement)
    ) return
    e.preventDefault()
    e.stopPropagation()
    done()
  }
  editor.append(quote, speaker, tone, clear, finish)
  box.append(list, editor)
  line.oninput = () => {
    close()
    const dropped = editCaption(cue, line.value)
    if (dropped) {
      notice.textContent = 'Wording changed · removed ' + dropped + ' affected label' +
        (dropped === 1 ? '' : 's')
    }
    draw()
    save()
  }
  draw()
  return box
}
