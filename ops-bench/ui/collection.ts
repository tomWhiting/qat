import { glyph } from './glyph.ts'
import { type Cue, validAnswer, validWalk } from './steps.ts'

export type Target = {
  key: string
  version: string
  label: string
  id?: string | null
  state?: Record<string, unknown> | null
}
export type Note = {
  text: string
  targets: Target[]
  parent?: string
  answer?: number
  walk?: Cue[]
  responds?: { thread: string; step: number }
}
type Lookup = (thread: string) => { targets: Target[]; walk?: Cue[] } | undefined

function ordinary(note: Note) {
  return note.parent === undefined && note.answer === undefined &&
    note.walk === undefined && note.responds === undefined
}

const limit = 32
const object = (value: unknown): value is Record<string, unknown> =>
  !!value && typeof value === 'object' && !Array.isArray(value)
const named = (s: unknown, max: number): s is string =>
  typeof s === 'string' && s.length <= max && !!s.trim()

// Check the same public fields as the room. The server still owns the
// decision about whether the exact revision exists.
function valid(t: unknown): t is Target {
  if (!object(t)) return false
  const state = t.state
  return Object.keys(t).every((k) => ['key', 'version', 'label', 'id', 'state'].includes(k)) &&
    named(t.key, 1) && /^[A-E]$/.test(t.key) &&
    named(t.version, 64) && /^[a-f0-9]{64}$/.test(t.version) &&
    named(t.label, 160) && (t.id == null || named(t.id, 1024)) &&
    (state == null || object(state) &&
        !['notes', 'draft', 'query', 'caret'].some((k) => Object.hasOwn(state, k)))
}

// Resolve each note in isolation before offsetting its references, even
// for repeated views of one mark. Refuse ambiguous numbers such as #01.
const links = /\[([^\[\]\n]+)\]\(#(\d+)\)|\[\[([^\[\]\n]+)\]\]/g
export function combine(notes: readonly Note[]): Note {
  if (!notes.length || notes.length > limit) throw new RangeError('Choose 1–32 notes')
  const targets: Target[] = []
  let text = ''
  for (const note of notes) {
    if (!note || !named(note.text, 12000)) throw new RangeError('Expected 1–12,000 characters')
    if (!ordinary(note)) throw new RangeError('Recall replies and walks individually')
    const offset = targets.length
    if (
      !Array.isArray(note.targets) || !note.targets.length || offset + note.targets.length > limit
    ) {
      throw new RangeError('Choose 1–32 marks')
    }
    for (const target of note.targets) {
      if (!valid(target)) throw new RangeError('Invalid mark in this note')
      targets.push(target)
    }
    if (offset) text += '\n\n'
    text += note.text.replace(links, (link, words: string, id: string | undefined) => {
      if (!id) return link
      if (id.startsWith('0') || +id > note.targets.length) {
        throw new RangeError('Invalid mark reference')
      }
      return '[' + words + '](#' + (offset + Number(id)) + ')'
    })
    if (text.length > 12000) throw new RangeError('Combined text exceeds 12,000 characters')
  }
  return { text, targets: structuredClone(targets) }
}

// The collection loads before the first room snapshot. Check stored shape
// here and resolve immutable thread references again on stage and recall.
function checked(value: unknown, lookup?: Lookup): Note {
  if (
    !object(value) || !named(value.text, 12000) || !Array.isArray(value.targets) ||
    Object.keys(value).some((k) =>
      !['text', 'targets', 'parent', 'answer', 'walk', 'responds'].includes(k)
    )
  ) {
    throw Error('Invalid staged note')
  }
  const { text, targets, parent, answer, walk, responds } = value
  function checkStep(thread: string, step: unknown): number {
    if (
      typeof step !== 'number' || !Number.isSafeInteger(step) || step < 0 || step >= limit ||
      (lookup && !validAnswer(step, lookup(thread)?.walk))
    ) throw Error('Original question unavailable')
    return step
  }
  if (parent !== undefined) {
    if (!named(parent, 36) || targets.length || walk !== undefined || responds !== undefined) {
      throw Error('Invalid staged reply')
    }
    const origin = lookup?.(parent)
    if (lookup && !origin) throw Error('Original conversation unavailable')
    for (const [, , id] of text.matchAll(links)) {
      if (id && (id.startsWith('0') || +id > (origin?.targets.length ?? limit))) {
        throw Error('Invalid mark reference in reply')
      }
    }
    const reply: Note = { text, targets: [], parent }
    if (answer !== undefined) reply.answer = checkStep(parent, answer)
    return reply
  }
  if (answer !== undefined) throw Error('Missing parent for answer')
  const note = combine([{ text, targets }])
  if (walk !== undefined) {
    if (!validWalk(walk, targets.length)) throw Error('Expected a caption for each mark')
    note.walk = structuredClone(walk)
  }
  if (responds !== undefined) {
    if (
      !note.walk || !object(responds) || Object.keys(responds).length !== 2 ||
      !named(responds.thread, 36)
    ) throw Error('Invalid return walkthrough')
    note.responds = { thread: responds.thread, step: checkStep(responds.thread, responds.step) }
  }
  return note
}

type Options = {
  root: HTMLElement
  storage: string
  lookup: Lookup
  take: () => Note
  accept: (note: Note) => void
  staged?: (note: Note) => void
  notify: (message: string) => void
}

export function collect({ root, storage, lookup, take, accept, notify, staged }: Options) {
  const selected = new Set<Note>()
  let raw: string | null
  let notes: Note[]
  try {
    raw = localStorage.getItem(storage)
    const items: unknown = JSON.parse(raw ?? '[]')
    if (!Array.isArray(items) || items.length > limit) throw Error()
    notes = items.map((item: unknown) => checked(item))
  } catch {
    return () => notify('Cannot read staged notes. Draft kept.')
  }

  // Serialize across tabs. Never overwrite a newer copy or clear the
  // editor when browser storage refuses the write.
  async function edit(change: () => void, checkDraft = true) {
    const before = raw
    if (!navigator.locks) return notify('Private staging requires browser storage locks')
    try {
      const draft = checkDraft && JSON.stringify(take())
      await navigator.locks.request(storage, { ifAvailable: true }, (lock) => {
        if (!lock) throw Error('Staged notes are busy. Try again.')
        if (before !== raw || raw !== localStorage.getItem(storage)) {
          throw Error('Staged notes changed in another tab. Reload before editing.')
        }
        if (checkDraft && draft !== JSON.stringify(take())) throw Error('Draft changed. Try again.')
        change()
      })
    } catch (error) {
      notify(
        error instanceof DOMException
          ? 'Cannot save staged notes. Draft kept.'
          : error instanceof Error
          ? error.message
          : 'Could not edit staged notes',
      )
    }
  }
  function save(next: Note[]) {
    const encoded = JSON.stringify(next)
    localStorage.setItem(storage, encoded)
    raw = encoded
    notes = next
    for (const note of selected) if (!notes.includes(note)) selected.delete(note)
    render()
  }
  const stage = () =>
    edit(() => {
      if (notes.length >= limit) throw Error('32 notes staged. Remove one to make space.')
      const note = checked(take(), lookup)
      save([...notes, note])
      accept({ text: '', targets: [], ...(note.parent ? { parent: note.parent } : {}) })
      notify('Staged privately · not posted')
      staged?.(note)
    })

  function requireEmpty() {
    const draft = take()
    if (
      draft.text || draft.targets.length || draft.walk || draft.responds ||
      draft.answer !== undefined
    ) {
      throw Error('Stage or clear the current draft first')
    }
  }

  function render() {
    root.replaceChildren()
    if (!notes.length) return
    const heading = document.createElement('div')
    heading.className = 'row'
    const title = document.createElement('small')
    title.textContent = 'Staged privately'
    const merge = document.createElement('button')
    merge.type = 'button'
    merge.dataset.combine = ''
    merge.textContent = 'Combine'
    merge.hidden = !notes.some(ordinary)
    merge.disabled = !selected.size
    merge.onclick = () =>
      edit(() => {
        requireEmpty()
        accept(combine(notes.filter((n) => selected.has(n))))
        selected.clear()
        render()
        notify('Combined in draft. Staged notes kept.')
      })
    heading.append(title, merge)
    root.append(heading)
    notes.forEach((note, i) => {
      const row = document.createElement('div')
      const label = document.createElement(ordinary(note) ? 'label' : 'div')
      row.className = label.className = 'row'
      label.style.cssText = 'min-width:0;flex:1'
      if (ordinary(note)) {
        const box = document.createElement('input')
        box.type = 'checkbox'
        box.style.width = 'auto'
        box.checked = selected.has(note)
        box.onchange = () => {
          if (box.checked) selected.add(note)
          else selected.delete(note)
          merge.disabled = !selected.size
        }
        label.append(box)
      }
      const preview = document.createElement('span')
      preview.style.cssText = 'white-space:nowrap;overflow:hidden;text-overflow:ellipsis'
      const kind = note.parent
        ? note.answer === undefined ? 'Reply' : 'Answer ' + (note.answer + 1)
        : note.responds
        ? 'Return walk · step ' + (note.responds.step + 1)
        : note.walk
        ? 'Walk'
        : [...new Set(note.targets.map((t) => t.key))].join(' ')
      preview.textContent = kind + ' · ' + note.text
      const thread = note.parent ?? note.responds?.thread
      preview.title = preview.textContent + (thread ? ' · ' + thread : '')
      label.append(preview)
      const recall = document.createElement('button')
      recall.type = 'button'
      recall.dataset.recall = ''
      recall.ariaLabel = recall.title = 'Recall staged note ' + (i + 1) + ' · ' + kind +
        (thread ? ' · ' + thread : '')
      recall.innerHTML = glyph('write')
      recall.onclick = () =>
        edit(() => {
          requireEmpty()
          accept(checked(note, lookup))
          notify('Recalled in draft. Staged copy kept.')
        })
      const remove = document.createElement('button')
      remove.type = 'button'
      remove.dataset.delete = ''
      remove.ariaLabel = remove.title = 'Remove staged note ' + (i + 1)
      remove.textContent = 'Remove'
      remove.onclick = () =>
        edit(() => {
          save(notes.filter((n) => n !== note))
          const buttons = root.querySelectorAll<HTMLButtonElement>('[data-recall]')
          const focus = buttons[Math.min(i, notes.length - 1)] ?? root
          focus.focus()
        }, false)
      row.append(label, recall, remove)
      root.append(row)
    })
  }
  render()
  return stage
}
