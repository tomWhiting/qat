import { glyph } from './glyph.ts'

export type Target = {
  key: string
  version: string
  label: string
  id?: string | null
  state?: Record<string, unknown> | null
}
export type Note = { text: string; targets: Target[] }

const storage = 'bench.room.v1.collection'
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
    const offset = targets.length
    if (!Array.isArray(note.targets) || !note.targets.length || offset + note.targets.length > limit) {
      throw new RangeError('Choose 1–32 marks')
    }
    for (const target of note.targets) {
      if (!valid(target)) throw new RangeError('Invalid mark in this note')
      targets.push(target)
    }
    if (offset) text += '\n\n'
    text += note.text.replace(links, (link, words: string, id: string | undefined) => {
      if (!id) return link
      if (id.startsWith('0') || +id > note.targets.length) throw new RangeError('Invalid mark reference')
      return '[' + words + '](#' + (offset + Number(id)) + ')'
    })
    if (text.length > 12000) throw new RangeError('Combined text exceeds 12,000 characters')
  }
  return { text, targets: structuredClone(targets) }
}

type Options = {
  root: HTMLElement
  take: () => Note
  accept: (note: Note) => void
  notify: (message: string) => void
}

export function collect({ root, take, accept, notify }: Options): void {
  const button = document.getElementById('stage')
  if (!(button instanceof HTMLButtonElement)) throw Error('Missing stage button')
  const stage = button
  const selected = new Set<Note>()
  let raw: string | null
  let notes: Note[]
  try {
    raw = localStorage.getItem(storage)
    const items: unknown = JSON.parse(raw ?? '[]')
    if (!Array.isArray(items) || items.length > limit) throw Error()
    notes = items.map((item: unknown) => {
      if (
        !object(item) || Object.keys(item).length !== 2 ||
        typeof item.text !== 'string' || !Array.isArray(item.targets)
      ) throw Error()
      return combine([{ text: item.text, targets: item.targets }])
    })
  } catch {
    stage.onclick = () => notify('Cannot read staged notes. Draft kept.')
    return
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
  stage.onclick = () =>
    edit(() => {
      if (stage.disabled) return
      if (notes.length >= limit) throw Error('32 notes staged. Remove one to make space.')
      const note = combine([take()])
      save([...notes, note])
      accept({ text: '', targets: [] })
      notify('Staged privately')
    })

  function render() {
    root.replaceChildren()
    if (!notes.length) return
    const heading = document.createElement('div')
    heading.className = 'row'
    const title = document.createElement('strong')
    title.textContent = 'Staged privately · ' + notes.length
    const merge = document.createElement('button')
    merge.type = 'button'
    merge.dataset.combine = ''
    merge.textContent = 'Combine'
    merge.disabled = !selected.size
    merge.onclick = () =>
      edit(() => {
        const draft = take()
        if (draft.text || draft.targets.length) throw Error('Stage or clear the current draft first')
        accept(combine(notes.filter((n) => selected.has(n))))
        selected.clear()
        render()
        notify('Combined in draft. Staged notes kept.')
      })
    heading.append(title, merge)
    root.append(heading)
    notes.forEach((note, i) => {
      const row = document.createElement('div')
      const label = document.createElement('label')
      row.className = label.className = 'row'
      label.style.cssText = 'min-width:0;flex:1;cursor:pointer'
      const box = document.createElement('input')
      box.type = 'checkbox'
      box.style.width = 'auto'
      box.checked = selected.has(note)
      box.onchange = () => {
        if (box.checked) selected.add(note)
        else selected.delete(note)
        merge.disabled = !selected.size
      }
      const preview = document.createElement('span')
      preview.style.cssText = 'white-space:nowrap;overflow:hidden;text-overflow:ellipsis'
      preview.textContent = [...new Set(note.targets.map((t) => t.key))].join(' ') + ' · ' + note.text
      preview.title = note.text
      label.append(box, preview)
      const remove = document.createElement('button')
      remove.type = 'button'
      remove.dataset.delete = ''
      remove.ariaLabel = remove.title = 'Delete staged note ' + (i + 1)
      remove.innerHTML = glyph('close')
      remove.onclick = () =>
        edit(() => {
          save(notes.filter((n) => n !== note))
          const boxes = root.querySelectorAll('input')
          const focus = boxes[Math.min(i, notes.length - 1)] ?? stage
          focus.focus()
        }, false)
      row.append(label, remove)
      root.append(row)
    })
  }
  render()
}
