import { inline } from '../ui/inline.ts'
import { displayCaption } from '../ui/readings.ts'

// Only text and named elements are allowed. HTML sinks are absent.
class Part {
  name: string
  children: (string | Part)[] = []
  title = ''
  className = ''
  ownerDocument = { createElement: (name: string) => new Part(name) }
  constructor(name: string) {
    this.name = name
    Object.seal(this)
  }
  append(...parts: (string | Part)[]) {
    this.children.push(...parts)
  }
  replaceChildren(...parts: (string | Part)[]) {
    this.children = parts
  }
  get textContent(): string {
    return this.children.map((c) => typeof c === 'string' ? c : c.textContent).join('')
  }
  set textContent(s: string) {
    this.replaceChildren(s)
  }
  detail(): string {
    return this.children.map((c) =>
      typeof c === 'string' ? c : '[' + c.name + ':' + c.detail() + ']'
    ).join('')
  }
}
const out = new Part('caption')
const node = out as unknown as HTMLElement
function expect(value: string) {
  if (out.detail() !== value) {
    throw Error(out.detail().slice(0, 120) + ' differs from ' + value.slice(0, 120))
  }
}
inline(node, '🙂 **first** then *next* and `**plain**`\n_last_')
expect('🙂 [strong:first] then [em:next] and [code:**plain**]\n[em:last]')
for (
  const raw of [
    '_not_yet',
    'keep_this_name',
    '**open',
    '*open',
    '1 * 2 * 3',
    '***',
    'a'.repeat(4096),
    '*'.repeat(4096),
    '',
  ]
) {
  inline(node, raw)
  expect(raw)
}
inline(node, '<img onerror=run()> **<b>literal</b>** [link](https://example.com)')
expect('<img onerror=run()> [strong:<b>literal</b>] [link](https://example.com)')
displayCaption(node, {
  text: '🙂 **yes no**!',
  readings: [{ start: 5, end: 8, speaker: '<A>' }, { start: 9, end: 11, tone: 'dry' }],
})
expect('🙂 [small:<A>] [span:[strong:yes]][strong: ][small:dry] [span:[strong:no]]!')
displayCaption(node, { text: '**yes**', readings: [{ start: 0, end: 2, speaker: 'A' }] })
expect('[small:A] [span:**]yes**')
displayCaption(node, {
  text: '**ab**',
  readings: [{ start: 2, end: 3, speaker: 'A' }, { start: 3, end: 4, speaker: 'B' }],
})
expect('[small:A] [span:[strong:a]][small:B] [span:[strong:b]]')
inline(node, '__one__ and **two**\n*three*')
expect('[strong:one] and [strong:two]\n[em:three]')
console.log('Inline captions preserve literal content and exact reviewer spans')
