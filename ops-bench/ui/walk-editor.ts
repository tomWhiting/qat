import type { Target } from './collection.ts'
import type { Cue } from './steps.ts'
import { iconButton } from './glyph.ts'
import { inline } from './inline.ts'
import { labelPhrases } from './readings.ts'

type Revision = 'up' | 'down' | 'group' | 'ungroup' | 'merge'

// Actions apply to an unpublished draft only. A position is also a citation
// address, so give the caller the permutation in the original order.
export function reviseSteps(
  targets: Target[],
  cues: Cue[],
  index: number,
  action: Revision,
): number[] | string {
  const next = index + (action === 'down' ? 1 : -1)
  const cue = cues[index], target = targets[index]
  if (
    targets.length !== cues.length || cues.length > 32 || !Number.isInteger(index) ||
    !target || !cue
  ) return 'Check the marks before editing the walk.'
  const order = cues.map((_, i) => i)
  if (action === 'ungroup') {
    delete cue.group
    return order
  }
  const previous = cues[next], other = targets[next]
  if (!previous || !other) return 'Choose a neighbouring step.'
  if (action === 'up' || action === 'down') {
    cues[index] = previous
    targets[index] = other
    cues[next] = cue
    targets[next] = target
    order[index] = next
    order[next] = index
    return order
  }
  if (previous.group && cue.group && previous.group !== cue.group) {
    return 'Ungroup one step before joining two different groups.'
  }
  if (action === 'merge') {
    // Only coalesce identical snapshots. Even repeated marks can carry
    // different gestures or questions which need their own address.
    const collapse = !(cue.question && previous.question) && target.key === other.key &&
      target.version === other.version && target.id === other.id && target.label === other.label &&
      JSON.stringify(target.state) === JSON.stringify(other.state)
    const words = !collapse && !cue.readings && cue.text === target.label ? '' : cue.text
    const combined = [previous.text, words].filter((s) => s.trim()).join('\n')
    if (combined.length > 4096) return 'Shorten the combined caption to 4,096 characters.'
    if (cue.readings) {
      const offset = combined.length - words.length
      const joined = [
        ...previous.readings ?? [],
        ...cue.readings.map((r) => ({ ...r, start: r.start + offset, end: r.end + offset })),
      ]
      if (joined.length > 32) return 'Keep at most 32 labelled phrases in a caption.'
      previous.readings = joined
      delete cue.readings
    }
    previous.text = combined || other.label
    if (collapse) {
      if (cue.question) previous.question = cue.question
      if (cue.group) previous.group = cue.group
      cues.splice(index, 1)
      targets.splice(index, 1)
      return order.map((i) => i < index ? i : i - 1)
    }
    cue.text = target.label
  }
  let group = previous.group || cue.group
  if (!group) {
    const used = new Set(cues.map((c) => c.group))
    let n = 1
    while (used.has('Group ' + n)) n++
    group = 'Group ' + n
  }
  previous.group = cue.group = group
  return order
}

type Change = (structural: boolean, oldToNew?: number[]) => void

// Keep the original field in the tab order, including its selection,
// undo stack and attached speech controls. Only its resting ink changes.
function caption(line: HTMLTextAreaElement) {
  const doc = line.ownerDocument
  const surface = doc.createElement('section')
  surface.className = 'walk-caption'
  surface.append(line)
  const ink = doc.createElement('span')
  ink.className = 'walk-formatted'
  ink.setAttribute('aria-hidden', 'true')
  const sync = () => {
    ink.scrollTop = line.scrollTop
  }
  function update() {
    inline(ink, line.value)
    if (ink.childElementCount) {
      if (!ink.parentNode) surface.append(ink)
      sync()
    } else ink.remove()
  }
  update()
  line.addEventListener('scroll', sync)
  surface.addEventListener('focusout', (event) => {
    if (!(event.relatedTarget instanceof Node && surface.contains(event.relatedTarget))) {
      update()
      // At focusout, the outgoing field can still match :focus-within.
      if (ink.parentNode) requestAnimationFrame(sync)
    }
  })
  line.addEventListener('input', () => {
    if (!surface.matches(':focus-within')) update()
  })
  return surface
}

export function editWalk(
  view: HTMLElement,
  targets: Target[],
  cues: Cue[],
  jump: (index: number) => void,
  change: Change,
): void {
  const doc = view.ownerDocument
  view.removeAttribute('aria-live')
  const groupLabels: (() => void)[] = []
  const rows = cues.map((cue, i) => {
    const row = doc.createElement('div')
    const target = targets[i]
    if (!target) return row
    const step = 'Step ' + (i + 1)
    row.className = 'walk-step'
    row.setAttribute('role', 'group')
    row.ariaLabel = step + (cue.group ? ' · ' + cue.group : '')
    const line = doc.createElement('textarea'), question = doc.createElement('input')
    const notice = doc.createElement('small')
    notice.setAttribute('role', 'status')
    function button(label: string, run: () => void) {
      const el = doc.createElement('button')
      el.type = 'button'
      el.textContent = label
      el.onclick = run
      return el
    }
    const title = button(target.key + ' · ' + target.label, () => jump(i))
    title.className = 'walk-target'
    title.title = title.ariaLabel = step + ' · ' + title.textContent
    const number = doc.createElement('span')
    number.textContent = String(i + 1).padStart(2, '0')
    number.setAttribute('aria-hidden', 'true')
    title.prepend(number)
    const head = doc.createElement('header')
    head.append(title)
    function revise(action: Revision) {
      if (line.readOnly || line.disabled || !view.contains(row)) return
      const result = reviseSteps(targets, cues, i, action)
      if (typeof result === 'string') {
        notice.textContent = result
        return
      }
      const destination = action === 'merge' ? i - 1 : result[i] ?? i
      // Drop old index closures before the host refreshes its target list.
      view.replaceChildren()
      change(true, result)
      if (!view.childElementCount && !view.hidden) editWalk(view, targets, cues, jump, change)
      const moved = view.children[destination]
      const repeat = moved?.querySelector<HTMLButtonElement>('[data-move="' + action + '"]:enabled')
      const focus = repeat ??
        moved?.querySelector<HTMLElement>(action === 'merge' ? 'textarea' : '.walk-target')
      focus?.focus()
    }
    if (cues.length > 1) {
      for (const direction of ['up', 'down'] as const) {
        const arrow = iconButton(
          {
            id: 'walk.' + direction,
            icon: direction === 'up' ? 'back' : 'forward',
            label: 'Move step ' + (i + 1) + ' ' + direction,
          },
          {},
          doc,
        )
        arrow.title = arrow.ariaLabel ?? ''
        arrow.dataset.move = direction
        arrow.disabled = direction === 'up' ? i === 0 : i === cues.length - 1
        arrow.onclick = () => revise(direction)
        head.append(arrow)
      }
    }
    line.placeholder = 'Add caption'
    line.ariaLabel = step + ' · Caption'
    line.maxLength = 4096
    line.rows = 1
    line.value = cue.text
    question.className = 'walk-question'
    question.placeholder = 'Ask a question'
    question.ariaLabel = step + ' · Question'
    question.maxLength = 1024
    question.value = cue.question ?? ''
    question.oninput = () => {
      if (question.value.trim()) cue.question = question.value
      else delete cue.question
      change(false)
    }
    const actions = doc.createElement('span')
    actions.className = 'walk-edits'
    const ask = button('Add question', () => question.focus())
    // Keep an empty question focusable via its action and a return link.
    // Moving to the field microphone must leave its insertion point visible.
    function showQuestion(open: boolean) {
      ask.hidden = open
      question.tabIndex = open ? 0 : -1
      if (open) question.removeAttribute('aria-hidden')
      else question.setAttribute('aria-hidden', 'true')
      question.classList.toggle('is-folded', !open)
    }
    showQuestion(!!cue.question)
    question.onfocus = () => showQuestion(true)
    row.addEventListener('focusout', (e) => {
      const next = e.relatedTarget
      if (next instanceof Element && next.closest('.field-tools')) return
      if (next !== question && !cue.question) showQuestion(false)
    })
    actions.append(ask)
    if (cue.group) {
      row.dataset.grouped = ''
      const name = doc.createElement('input')
      name.className = 'walk-group-name'
      name.maxLength = 80
      name.hidden = true
      const rename = button(cue.group, () => {
        if (line.readOnly) return
        notice.textContent = ''
        name.hidden = false
        name.focus()
        name.select()
      })
      rename.className = 'walk-group'
      const label = () => {
        const group = cue.group ?? ''
        row.ariaLabel = step + ' · ' + group
        name.value = rename.textContent = group
        name.ariaLabel = rename.title = rename.ariaLabel = 'Rename group ' + group
      }
      label()
      groupLabels.push(label)
      name.onkeydown = (e) => {
        if (e.key !== 'Enter' && e.key !== 'Escape' || e.isComposing) return
        e.preventDefault()
        e.stopPropagation()
        if (e.key === 'Escape') label()
        rename.focus()
      }
      name.onblur = () => {
        name.hidden = true
        const value = name.value.trim(), group = cue.group
        if (!group || !value || value === group || line.readOnly) return label()
        if (cues.some((item) => item.group === value)) {
          notice.textContent = 'That group name is already in use.'
          return label()
        }
        // Keep the next click, the open private evidence and the caret.
        // A rename changes no addresses, so avoid rebuilding all steps.
        for (const item of cues) if (item.group === group) item.group = value
        for (const update of groupLabels) update()
        change(false)
      }
      actions.append(rename, button('Ungroup', () => revise('ungroup')), name)
    } else if (i > 0) {
      actions.append(button('Group above', () => revise('group')))
    }
    if (i > 0) {
      const merge = button('Merge captions', () => revise('merge'))
      merge.title = 'Move this caption into the step above and group the marks'
      actions.append(merge)
    }
    const readings = labelPhrases(cue, line, actions, notice, () => change(false))
    row.append(head, caption(line), question, actions, readings, notice)
    return row
  })
  view.replaceChildren(...rows)
}
