import { rankChoices } from './match.ts'

// Wire a search field to real buttons. The caller keeps the underlying
// records and decides whether choosing one dismisses the list.
export function choices(
  input: HTMLInputElement,
  list: HTMLElement,
  labels: readonly string[],
  button: (index: number) => HTMLButtonElement,
  report?: (summary: string) => void,
) {
  const render = () => {
    const found = rankChoices(labels, input.value, 4096)
    report?.(
      [
        labels.length > 4096 ? 'First 4,096 elements only' : '',
        found.length > 80 ? 'Showing 80 of ' + found.length + ' · Type to narrow' : '',
      ].filter(Boolean).join(' · '),
    )
    list.replaceChildren(...found.slice(0, 80).map(button))
    if (!found.length) list.textContent = 'No matching elements'
    list.scrollTop = 0
  }
  input.maxLength = 120
  input.value = ''
  input.oninput = render
  input.onkeydown = (e) => {
    if (e.isComposing || (e.key !== 'ArrowDown' && e.key !== 'Enter')) return
    e.preventDefault()
    const first = list.querySelector('button')
    if (e.key === 'Enter') first?.click()
    else first?.focus()
  }
  list.onkeydown = (e) => {
    if (!(e.target instanceof HTMLButtonElement)) return
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
    e.preventDefault()
    const next = e.key === 'ArrowDown'
      ? e.target.nextElementSibling
      : e.target.previousElementSibling
    if (next instanceof HTMLButtonElement) next.focus()
    else input.focus()
  }
  render()
  input.focus()
}
