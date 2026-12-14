import { glyph } from './glyph.ts'

type Design = { key: string; name: string; saves: number[] }
type Actions = {
  choose(key: string): void
  save(index: number): void
  full(): void
}

// Keep the selected button under the hand. Its exposed end becomes the
// return path while the other designs give way to up to four recent saves.
export function designDeck(menu: HTMLElement, actions: Actions) {
  const cards = new Map<string, HTMLButtonElement>()
  const sheets: HTMLButtonElement[] = []
  let designs: Design[] = []
  let selected: string | undefined
  let current = '', occurrence = -1

  // Keep the rail-side anchor fixed while the shared backdrop fits only
  // the visible rows. CSS reflects the same indices on the top edge.
  function layout(start: number, rows: number) {
    menu.style.setProperty('--deck-start', String(start))
    menu.style.setProperty('--deck-rows', String(rows))
  }

  function button(row: number) {
    const b = document.createElement('button')
    b.type = 'button'
    b.style.setProperty('--deck-index', String(row))
    menu.append(b)
    return b
  }

  function mark() {
    for (const [key, card] of cards) {
      const back = selected === key
      card.disabled = selected !== undefined && !back
      card.inert = card.disabled
      card.toggleAttribute('data-return', back)
      if (back) {
        card.removeAttribute('aria-pressed')
        card.ariaLabel = 'Back to Designs from ' + card.title
      } else {
        card.ariaLabel = card.title
        card.ariaPressed = String(key === current)
      }
    }
    for (const sheet of sheets) {
      const save = sheet.dataset.save
      if (save === undefined) sheet.disabled = current !== selected
      else sheet.ariaPressed = String(current === selected && Number(save) === occurrence)
    }
  }

  function reset() {
    if (selected === undefined) return
    selected = undefined
    for (const sheet of sheets) sheet.remove()
    sheets.length = 0
    menu.ariaLabel = 'Switch design'
    layout(0, designs.length)
    mark()
  }

  function back() {
    const origin = selected === undefined ? undefined : cards.get(selected)
    reset()
    origin?.focus({ preventScroll: true })
  }

  // The palette handles ordinary traversal and the final step to the rail.
  menu.addEventListener('keydown', (event) => {
    const edge = menu.closest('.palette')?.getAttribute('data-edge')
    const left = edge === 'left'
    if (edge === 'top' && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) {
      const items = Array.from(menu.querySelectorAll<HTMLButtonElement>('button:enabled'))
      const index = items.findIndex((item) => item === event.target)
      if (index < 0) return
      const step = event.key === 'ArrowUp' ? 1 : -1
      items[(index + step + items.length) % items.length]?.focus({ preventScroll: true })
    } else if (selected === undefined) {
      return
    } else if (event.key === 'Escape' || event.key === (left ? 'ArrowLeft' : 'ArrowRight')) {
      back()
    } else if (
      event.target === cards.get(selected) && event.key === (left ? 'ArrowRight' : 'ArrowLeft')
    ) {
      sheets[0]?.focus({ preventScroll: true })
    } else return
    event.preventDefault()
    event.stopImmediatePropagation()
  }, true)

  function choose(key: string) {
    if (selected !== undefined) return back()
    const index = designs.findIndex((item) => item.key === key)
    const design = designs[index]
    if (!design) return
    const { saves } = design
    actions.choose(key)
    if (!saves.length) return
    selected = key
    menu.ariaLabel = 'Revisions of ' + design.name
    // Keep short lists beside the breadcrumb, even for the bottom card.
    const recent = saves.slice(-4).reverse()
    const rows = Math.min(saves.length, 5)
    const start = Math.min(index, Math.max(0, designs.length - rows))
    layout(start, rows)
    for (const [offset, save] of recent.entries()) {
      const sheet = button(start + offset)
      sheet.dataset.save = String(save)
      const letter = document.createElement('b'), label = document.createElement('span')
      letter.textContent = key
      label.textContent = 'Revision ' + (saves.length - offset)
      sheet.ariaLabel = key + ' · ' + label.textContent
      sheet.append(letter, label)
      sheet.onclick = () => actions.save(save)
      sheets.push(sheet)
    }
    if (saves.length > recent.length) {
      const full = button(start + recent.length)
      full.textContent = 'Full history'
      full.onclick = () => actions.full()
      sheets.push(full)
    }
    mark()
    cards.get(key)?.focus({ preventScroll: true })
  }

  function update(items: Design[], active: string, index: number) {
    designs = items
    current = active
    occurrence = index
    // An incoming save must never retarget a button under the pointer.
    // Keep the open set until return unless an occurrence has disappeared.
    if (selected !== undefined) {
      const design = items.find((item) => item.key === selected)
      if (
        !design ||
        sheets.some((b) =>
          b.dataset.save !== undefined && !design.saves.includes(Number(b.dataset.save))
        )
      ) back()
    }
    for (const [key, card] of cards) {
      if (items.some((item) => item.key === key)) continue
      card.remove()
      cards.delete(key)
    }
    for (const [row, { key, name }] of items.entries()) {
      let card = cards.get(key)
      if (!card) {
        card = button(row)
        card.dataset.key = key
        const letter = document.createElement('b')
        letter.textContent = key
        card.append(letter, document.createElement('span'))
        card.insertAdjacentHTML('beforeend', glyph('forward'))
        card.onclick = () => choose(key)
        cards.set(key, card)
      }
      card.style.setProperty('--deck-index', String(row))
      card.title = key + ' · ' + name
      const label = card.querySelector('span')
      if (label) label.textContent = name
    }
    if (selected === undefined) layout(0, items.length)
    mark()
  }
  return { update, reset }
}
