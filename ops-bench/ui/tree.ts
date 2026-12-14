import { glyph } from './glyph.ts'

type Revision = { key: string; version: string; name: string; at: number }
type Visit = (revision: Revision) => void
type Scope = { recording: string | undefined; key: (name: string) => string }

const designs = new Map<string, readonly [string, string]>([
  ['A', ['safran_reader', 'Trace the flat gain and nested loss from the strokes to the table.']],
  ['B', ['safran_discovery', 'Compare elapsed times alongside the decision.']],
  ['C', ['father_bob', 'Revisit the comparison across saves and missing measurements.']],
  ['D', ['insane_clown', 'Compare both workloads against Paired.']],
  ['E', ['safran_design', 'Follow a measurement into the decision and proposed mixed trial.']],
])

function make<K extends keyof HTMLElementTagNameMap>(tag: K, text = '') {
  const node = document.createElement(tag)
  node.textContent = text
  return node
}

function button(icon: string, label: string) {
  const node = make('button')
  node.type = 'button'
  node.title = label
  node.setAttribute('aria-label', label)
  node.insertAdjacentHTML('afterbegin', glyph(icon))
  return node
}

const fields = ['Intent', 'Requirement', 'Measurement'] as const
const requestLimit = 32
type Draft = Record<typeof fields[number] | 'label', string> & { requests: string[] }

function valid(value: Partial<Draft> | null): value is Draft {
  return !!value && fields.every((k) => typeof value[k] === 'string' && value[k].length <= 4096) &&
    typeof value.label === 'string' && value.label.length <= 120 &&
    Array.isArray(value.requests) && value.requests.length <= requestLimit &&
    value.requests.every((r) => typeof r === 'string' && r.length <= 120)
}

// A request is a private child of one observed save. It has no preview or delivery action.
function notes(row: HTMLElement, id: string, target: string, store: string) {
  const status = make('small')
  status.setAttribute('role', 'status')
  const blocked = 'Only in this tab. Local storage unavailable.'
  const unreadable = 'Unreadable local notes preserved. Edits stay in this tab.'
  let previous: string | null = null
  let draft: Draft = { Intent: '', Requirement: '', Measurement: '', label: '', requests: [] }
  try {
    previous = localStorage.getItem(store)
    if (previous !== null) {
      const data = JSON.parse(previous)
      if (valid(data)) draft = data
      else status.textContent = unreadable
    }
  } catch {
    status.textContent = previous === null ? blocked : unreadable
  }

  const toggle = button('write', 'Private notes and request branches for ' + target)
  const editor = make('div')
  editor.id = 'tree-editor-' + id
  toggle.setAttribute('aria-controls', editor.id)
  editor.className = 'tree-editor'
  editor.hidden = true
  const requests = make('ul')
  requests.setAttribute('aria-label', 'Local requests from ' + target)
  function append(label: string) {
    const item = make('li')
    item.append(make('small', 'Local request · '), label)
    requests.append(item)
  }
  draft.requests.forEach(append)
  function mark() {
    const written = !!draft.label || fields.some((k) => !!draft[k])
    toggle.setAttribute('aria-expanded', String(!editor.hidden))
    toggle.toggleAttribute('data-written', written)
    toggle.setAttribute('aria-label', toggle.title + (written ? ' · Has draft' : ''))
  }
  function save() {
    mark()
    if (status.textContent) return
    try {
      if (localStorage.getItem(store) !== previous) {
        status.textContent = 'Local notes changed elsewhere. These edits stay in this tab.'
        return
      }
      const next = JSON.stringify(draft)
      localStorage.setItem(store, next)
      previous = next
    } catch {
      status.textContent = blocked
    }
  }
  mark()
  toggle.onclick = () => {
    if (!editor.childElementCount) build()
    editor.hidden = !editor.hidden
    mark()
  }
  editor.onkeydown = (e) => {
    if (e.key === 'Escape' && !e.isComposing) {
      e.stopPropagation()
      editor.hidden = true
      mark()
      toggle.focus()
    }
  }
  row.append(toggle, editor, requests)

  function build() {
    const form = make('form')
    const name = make('input')
    name.placeholder = 'Local request label'
    name.setAttribute('aria-label', 'Local request label for ' + target)
    name.maxLength = 120
    name.autocomplete = 'off'
    name.value = draft.label
    const add = button('split', 'Create local request branch from ' + target)
    add.append('Branch')
    add.type = 'submit'
    const feedback = make('small')
    feedback.setAttribute('role', 'status')
    function validate() {
      const label = name.value.trim()
      feedback.textContent = draft.requests.length >= requestLimit
        ? 'Limit of ' + requestLimit + ' requests for this save.'
        : draft.requests.includes(label)
        ? 'Already requested here.'
        : ''
      add.disabled = !label || !!feedback.textContent
    }
    validate()
    name.oninput = () => {
      draft.label = name.value
      validate()
      save()
    }
    form.onsubmit = (e) => {
      e.preventDefault()
      validate()
      if (add.disabled) return
      const label = name.value.trim()
      draft.requests.push(label)
      draft.label = name.value = ''
      append(label)
      save()
      validate()
      if (!feedback.textContent && !status.textContent) {
        feedback.textContent = 'Added locally to ' + target
      }
      name.focus()
    }
    form.append(name, add)
    editor.append(make('small', 'Private on this device · ' + target), status, form, feedback)
    for (const field of fields) {
      const label = make('label', field)
      const input = make('textarea')
      input.rows = 2
      input.maxLength = 4096
      input.value = draft[field]
      input.oninput = () => {
        draft[field] = input.value
        save()
      }
      label.append(input)
      editor.append(label)
    }
  }
}

function proposal(key: string, submitter: string, description: string) {
  const root = make('details')
  const title = make('summary')
  const name = make('span')
  title.append(make('b', key), name)
  const info = make('small')
  info.append(make('span', submitter), description)
  const list = make('ol')
  list.setAttribute('aria-label', key + ' observed saves')
  root.append(title, info, list)
  return { key, root, name, list }
}

// Keep mounted fields, selection and IME composition intact across snapshot replacement.
// Only the latest snapshot's objects are valid arguments for visit.
function mount(root: HTMLElement, scope: Scope) {
  const groups = scope.recording
    ? [proposal('E', 'Recorded reads', 'Recording ' + scope.recording.slice(0, 12))]
    : Array.from(designs, ([key, metadata]) => proposal(key, ...metadata))
  root.append(...groups.map((group) => group.root))
  const saves = new Map<string, { row: HTMLElement; open: HTMLButtonElement }>()
  let current = ''
  return (revisions: readonly Revision[], occurrence: number, visit: Visit) => {
    const remaining = new Set(saves.keys())
    for (const group of groups) {
      const key = group.key
      const records = revisions.filter((r) => r.key === key)
      const name = records.at(-1)?.name ?? 'No saves yet'
      if (name !== group.name.textContent) group.name.textContent = name
      group.root.toggleAttribute('data-current', key === revisions[occurrence]?.key)
      for (const [index, r] of records.entries()) {
        const n = index + 1
        const id = [key, n, r.at, r.version].join('.')
        remaining.delete(id)
        let save = saves.get(id)
        if (!save) {
          const row = make('li')
          const target = key + ' v' + n
          const hash = r.version.slice(0, 7)
          const open = button(
            'time',
            'View ' + target + ' ' + hash + ' · ' + r.name + ' · ' +
              new Date(r.at).toLocaleString(),
          )
          open.append('v' + n, make('small', hash))
          row.append(open)
          notes(row, id, target, scope.key('tree.' + id))
          save = { row, open }
          saves.set(id, save)
          group.list.append(row)
        }
        save.open.onclick = () => visit(r)
        if (r === revisions[occurrence]) {
          save.open.setAttribute('aria-current', 'page')
          if (current !== id) group.root.open = true
          current = id
        } else save.open.removeAttribute('aria-current')
      }
    }
    for (const id of remaining) {
      saves.get(id)?.row.remove()
      saves.delete(id)
    }
  }
}

const trees = new WeakMap<HTMLElement, ReturnType<typeof mount>>()

export function tree(
  root: HTMLElement,
  revisions: readonly Revision[],
  occurrence: number,
  visit: Visit,
  scope: Scope,
): void {
  let update = trees.get(root)
  if (!update) {
    update = mount(root, scope)
    trees.set(root, update)
  }
  update(revisions, occurrence, visit)
}
