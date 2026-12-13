type Mode = 'ctrl' | 'meta' | 'alt'
type Host = { mode: () => Mode; trigger: (code: string) => void }

// The sandbox receives this function as source before the proposal loads.
// Keep the matcher self-contained and identical on both sides of the frame.
// Existing Control shortcuts remain available if an OS intercepts another key.
export function frameShortcuts(host?: Host): void {
  let preference: Mode = 'ctrl'
  if (!host) {
    addEventListener('message', (event: MessageEvent<unknown>) => {
      const data = event.data
      if (
        event.source !== parent || !data || typeof data !== 'object' ||
        !('kind' in data) || data.kind !== 'modifier' || !('payload' in data)
      ) return
      const key = data.payload
      if (key === 'alt' || key === 'meta' || key === 'ctrl') preference = key
    })
  }
  addEventListener('keydown', (event) => {
    if (event.isComposing || event.defaultPrevented || !event.shiftKey || event.ctrlKey) return
    const mode = host ? host.mode() : preference
    if (mode === 'ctrl' || event.metaKey !== (mode === 'meta') || event.altKey !== (mode === 'alt')) {
      return
    }
    const { code } = event
    if (!/^(Space|Enter|KeyM|Digit[1-5])$/.test(code)) return
    event.preventDefault()
    event.stopImmediatePropagation()
    if (event.repeat) return
    if (host) host.trigger(code)
    else parent.postMessage({ kind: 'key', payload: code }, '*')
  }, true)
}

const options = {
  ctrl: ['Ctrl', 'Control'],
  meta: ['Command', 'Meta'],
  alt: ['Option', 'Alt'],
} as const
const storage = 'bench.room.v1.modifier'

export function shortcuts(
  select: HTMLSelectElement,
  trigger: (code: string) => void,
  broadcast: (mode: string) => void,
): () => Mode {
  let selected: Mode = 'ctrl'
  for (const [key, [label, name]] of Object.entries(options)) {
    const title = key === 'ctrl' ? label : label + ' / ' + name
    select.add(new Option(title + ' + Shift', key))
  }
  function localOnly() {
    select.title = 'Preference applies in this tab only'
    select.setAttribute('aria-description', select.title)
  }
  function update(value: string | null) {
    selected = value === 'meta' || value === 'alt' ? value : 'ctrl'
    select.value = selected
    const [label, key] = options[selected]
    for (const node of document.querySelectorAll('.modifier')) node.textContent = label
    for (
      const [id, suffix] of Object.entries({
        pick: 'Enter',
        write: 'M',
        hide: 'Space',
        restore: 'Space',
      })
    ) {
      const node = document.getElementById(id)
      if (!node) continue
      const fallback = 'Control+Shift+' + suffix
      node.setAttribute(
        'aria-keyshortcuts',
        selected === 'ctrl' ? fallback : key + '+Shift+' + suffix + ' ' + fallback,
      )
      node.dataset.keys = '   ' + label + ' ⇧ ' + suffix
      if (id === 'hide') node.title = 'Tuck or restore review tools · ' + label + ' Shift Space'
    }
  }
  let initial = null
  try {
    initial = localStorage.getItem(storage)
  } catch {
    localOnly()
  }
  update(initial)
  select.onchange = () => {
    update(select.value)
    try {
      localStorage.setItem(storage, selected)
      select.removeAttribute('title')
      select.removeAttribute('aria-description')
    } catch {
      localOnly()
    }
    broadcast(selected)
  }
  const mode = () => selected
  frameShortcuts({ mode, trigger })
  return mode
}
