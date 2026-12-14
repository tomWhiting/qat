type Mode = 'ctrl' | 'meta' | 'alt'
type Host = { mode: () => string; trigger: (code: string) => void; taking: () => boolean }

// The sandbox receives this function as source before the proposal loads.
// Keep the matcher self-contained and identical on both sides of the frame.
// The preference travels as one string: the modifier, then any changed keys
// as `Action=Code` pairs, for example `alt KeyM=KeyN,Enter=KeyP`. An action
// is named by its default code, which is also what the host receives.
// An unchanged Control shortcut is left to the existing handling.
export function frameShortcuts(host?: Host): void {
  const defaults = [
    'Space',
    'Enter',
    'KeyM',
    'Digit1',
    'Digit2',
    'Digit3',
    'Digit4',
    'Digit5',
    'Period',
  ]
  let preference = 'ctrl'
  let taking = false
  if (!host) {
    addEventListener('message', (event: MessageEvent<unknown>) => {
      const data = event.data
      if (
        event.source !== parent || !data || typeof data !== 'object' ||
        !('kind' in data) || !('payload' in data)
      ) return
      const key = data.payload
      if (data.kind === 'mode') {
        taking = !!key && typeof key === 'object' && 'recording' in key && key.recording === true
      }
      if (
        data.kind === 'modifier' && typeof key === 'string' && /^(ctrl|meta|alt)( |$)/.test(key)
      ) preference = key
    })
  }
  addEventListener('keydown', (event) => {
    if (event.isComposing || event.defaultPrevented || !event.shiftKey) return
    if (Number(event.ctrlKey) + Number(event.metaKey) + Number(event.altKey) !== 1) return
    const [mode = 'ctrl', list = ''] = (host ? host.mode() : preference).split(' ')
    if (!event.ctrlKey && (mode === 'ctrl' || event.metaKey !== (mode === 'meta'))) return
    const bound: Record<string, string> = {}
    for (const pair of list.split(',')) {
      const [action = '', key = ''] = pair.split('=')
      if (key && defaults.includes(action)) bound[action] = key
    }
    const { code } = event
    const action = defaults.find((name) =>
      (bound[name] ?? name) === code && (name !== 'Period' || (host ? host.taking() : taking))
    )
    if (event.ctrlKey && action === code && action !== 'Period') return
    // A default that moved elsewhere must not fire through Control either.
    if (!action && !(event.ctrlKey && defaults.includes(code) && code !== 'Period')) return
    event.preventDefault()
    event.stopImmediatePropagation()
    if (!action || event.repeat) return
    if (host) host.trigger(action)
    else parent.postMessage({ kind: 'key', payload: action }, '*')
  }, true)
}

const options = {
  ctrl: ['Ctrl', 'Control'],
  meta: ['Command', 'Meta'],
  alt: ['Option', 'Alt'],
} as const
const storage = 'bench.room.v1.modifier'
const keyStorage = 'bench.room.v1.keys'
const digits = ['Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5']
const rows: [string, string[]][] = [
  ['Select elements', ['Enter']],
  ['Comment', ['KeyM']],
  ['Next walkthrough step', ['Period']],
  ['Show or hide tools', ['Space']],
  ['Change design', digits],
]
const allowed =
  /^(Key[A-Z]|Digit\d|Space|Enter|Minus|Equal|Comma|Period|Slash|Semicolon|Quote|Backquote|BracketLeft|BracketRight)$/
const keyName = (code: string) => code === 'Period' ? '.' : code.replace(/^(Key|Digit)/, '')

export function shortcuts(
  select: HTMLSelectElement,
  trigger: (code: string) => void,
  broadcast: (mode: string) => void,
  taking: () => boolean,
): () => string {
  let selected: Mode = 'ctrl'
  const bound: Record<string, string> = {}
  const titles: Record<string, string> = {}
  for (const [title, actions] of rows) {
    actions.forEach((action, index) => {
      bound[action] = action
      titles[action] = actions.length > 1 ? title + ' ' + (index + 1) : title
    })
  }
  const key = (action: string) => bound[action] ?? action
  const changed = () => Object.keys(bound).filter((action) => key(action) !== action)
  const wire = () => {
    const pairs = changed().map((action) => action + '=' + key(action))
    return pairs.length ? selected + ' ' + pairs.join(',') : selected
  }
  for (const [key, [label, name]] of Object.entries(options)) {
    const title = key === 'ctrl' ? label : label + ' / ' + name
    select.add(new Option(title + ' + Shift', key))
  }

  // One quiet row per action, directly after the modifier choice.
  const box = document.createElement('div')
  box.className = 'keymap'
  box.setAttribute('role', 'group')
  box.setAttribute('aria-label', 'Key for each review action')
  const buttons = new Map<string, HTMLButtonElement>()
  for (const [title, actions] of rows) {
    const line = document.createElement('div')
    line.className = 'keymap-row'
    const name = document.createElement('span')
    name.textContent = title
    line.append(name)
    for (const action of actions) {
      const button = document.createElement('button')
      button.type = 'button'
      button.className = 'keymap-key'
      button.dataset.action = action
      buttons.set(action, button)
      line.append(button)
    }
    box.append(line)
  }
  const foot = document.createElement('div')
  foot.className = 'keymap-row'
  const note = document.createElement('span')
  note.className = 'keymap-note'
  note.setAttribute('role', 'status')
  const reset = document.createElement('button')
  reset.type = 'button'
  reset.className = 'keymap-reset'
  reset.textContent = 'Use defaults'
  foot.append(note, reset)
  box.append(foot)
  ;(select.closest('label') ?? select).after(box)

  function localOnly() {
    select.title = 'Preference applies in this tab only'
    select.setAttribute('aria-description', select.title)
  }
  const hints = new Map<Element, string[]>()
  function paint() {
    const [label, name] = options[selected]
    for (const [action, button] of buttons) {
      button.textContent = keyName(key(action))
      button.removeAttribute('aria-pressed')
      button.setAttribute(
        'aria-label',
        (titles[action] ?? action) + ': ' + label + ' Shift ' + keyName(key(action)) +
          '. Change key',
      )
    }
    reset.hidden = !changed().length
    for (const node of document.querySelectorAll('.modifier')) {
      const after = node.nextSibling
      let actions = hints.get(node)
      if (!actions) {
        const text = (after?.textContent ?? '').replace(/^\s*⇧\s*/, '').trim()
        actions = text === '1–5'
          ? digits
          : text === 'Enter'
          ? ['Enter']
          : text === 'M'
          ? ['KeyM']
          : text === '.'
          ? ['Period']
          : text === 'Space'
          ? ['Space']
          : []
        hints.set(node, actions)
      }
      node.textContent = label
      if (!after || !actions.length) continue
      const plain = actions.length > 1 && actions.every((action) => key(action) === action)
      after.textContent = ' ⇧ ' +
        (plain ? '1–5' : actions.map((action) => keyName(key(action))).join(' '))
    }
    for (
      const [id, action] of Object.entries({
        pick: 'Enter',
        walkPoint: 'Enter',
        walkNext: 'Period',
        write: 'KeyM',
        hide: 'Space',
        restore: 'Space',
      })
    ) {
      const node = document.getElementById(id)
      if (!node) continue
      const suffix = keyName(key(action))
      const fallback = 'Control+Shift+' + suffix
      node.setAttribute(
        'aria-keyshortcuts',
        selected === 'ctrl' ? fallback : name + '+Shift+' + suffix + ' ' + fallback,
      )
      node.dataset.keys = '   ' + label + ' ⇧ ' + suffix
      if (id === 'hide') node.title = 'Tuck or restore review tools · ' + label + ' Shift ' + suffix
    }
  }
  function update(value: string | null) {
    selected = value === 'meta' || value === 'alt' ? value : 'ctrl'
    select.value = selected
    paint()
  }
  function save() {
    try {
      localStorage.setItem(storage, selected)
      const kept: Record<string, string> = {}
      for (const action of changed()) kept[action] = key(action)
      localStorage.setItem(keyStorage, JSON.stringify(kept))
      select.removeAttribute('title')
      select.removeAttribute('aria-description')
    } catch {
      localOnly()
    }
    broadcast(wire())
  }

  let armed: HTMLButtonElement | null = null
  function disarm(text = '') {
    armed = null
    note.textContent = text
    paint()
  }
  box.addEventListener('click', (event) => {
    const button = event.target instanceof Element ? event.target.closest('button') : null
    if (!button) return
    if (button === reset) {
      for (const action of Object.keys(bound)) bound[action] = action
      disarm('Default keys restored')
      save()
      buttons.get('Enter')?.focus()
    } else if (armed === button) disarm()
    else {
      disarm()
      armed = button
      button.textContent = 'Press a key'
      button.setAttribute('aria-pressed', 'true')
      note.textContent = 'Esc cancels. Backspace restores the default.'
    }
  })
  box.addEventListener('keydown', (event) => {
    if (!armed || event.isComposing) return
    if (event.code === 'Tab') return disarm()
    event.preventDefault()
    event.stopPropagation()
    if (event.code === 'Escape') return disarm()
    const action = armed.dataset.action ?? ''
    const code = event.code === 'Backspace' || event.code === 'Delete' ? action : event.code
    if (!allowed.test(code)) return
    // Swap with the current holder so no two actions share a key.
    const other = Object.keys(bound).find((name) => name !== action && key(name) === code)
    if (other) bound[other] = key(action)
    bound[action] = code
    disarm(other ? (titles[other] ?? other) + ' now uses ' + keyName(key(other)) : '')
    save()
  })
  box.addEventListener('focusout', (event) => {
    if (armed && event.target === armed) disarm()
  })

  let initial = null
  try {
    initial = localStorage.getItem(storage)
    const saved: unknown = JSON.parse(localStorage.getItem(keyStorage) ?? '{}')
    if (saved && typeof saved === 'object') {
      const proposed = { ...bound }
      for (const [action, code] of Object.entries(saved)) {
        if (Object.hasOwn(bound, action) && typeof code === 'string' && allowed.test(code)) {
          proposed[action] = code
        }
      }
      // Older keymaps could already use Period. Keep that binding and
      // inherit a freed key. Restore swaps together, independent of order.
      const actions = Object.keys(bound)
      if (
        !Object.hasOwn(saved, 'Period') &&
        actions.some((a) => a !== 'Period' && proposed[a] === 'Period')
      ) {
        proposed.Period = actions.find((a) => !Object.values(proposed).includes(a)) ?? 'Period'
      }
      if (new Set(Object.values(proposed)).size === actions.length) Object.assign(bound, proposed)
    }
  } catch {
    localOnly()
  }
  update(initial)
  select.onchange = () => {
    update(select.value)
    save()
  }
  frameShortcuts({ mode: wire, trigger, taking })
  return wire
}
