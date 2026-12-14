import { codeLines, tokens } from '../ui/code.ts'
import { declarations } from '../ui/source.ts'
const example = '<!-- example -->\n<nav data-review="tools">\n\n' + "tag('tools','Workspace')"
const hits = declarations(example, 'tools')
if (
  hits.length !== 2 || hits[0]?.line !== 2 || hits[1]?.line !== 4 ||
  hits[1]?.match !== "tag('tools',"
) throw Error('Keep both candidates and their source line')
if (declarations("tag('mark-'+id,'Example')", 'mark-flat').length) {
  throw Error('Invented a runtime binding')
}
if (declarations(example, 'tool').length || declarations(example, '@1').length) {
  throw Error('Wrong declaration')
}
if (
  declarations(example.repeat(10), 'tools').length !== 6 ||
  declarations(example.repeat(50000), 'tools').length
) throw Error('Unbounded source')

const html = [
  'const prompt = "<script>unsafe()</script>"',
  '<div data-review="tools">🌿</div>',
  'return count + 42 // end',
  'tag("tools", text)',
].join('\r\n')
const rows = declarations(html, 'tools')
const view = codeLines(html, rows[0]!, 2)
if (
  view.length !== 4 || view[0]?.line !== 1 || view.at(-1)?.line !== 4 ||
  view[1]?.hit !== 'data-review="tools"' || view[1]?.after !== '>🌿</div>'
) {
  throw Error('Keep real neighbours, line numbers and the exact declaration')
}
for (const row of view) {
  const line = row.before + row.hit + row.after
  if (tokens(line).map((t) => t.text).join('') !== line || line.includes('\r')) {
    throw Error('Lost source characters')
  }
}
const kinds = tokens(html.split('\r\n')[2]!).map((t) => t.kind)
if (!kinds.includes('keyword') || !kinds.includes('comment') || !kinds.includes('number')) {
  throw Error('Missing source styling')
}
const two = 'tag("tools",1); tag("tools",2)'
const second = codeLines(two, declarations(two, 'tools')[1]!, 2)
if (second[0]?.before !== 'tag("tools",1); ') throw Error('Selected the wrong occurrence')
const long = '🌿'.repeat(10000) + 'tag("tools",1)' + 'x'.repeat(50000)
const [clipped] = codeLines(long, declarations(long, 'tools')[0]!, 2)
if (
  !clipped || !clipped.before.startsWith('…') || !clipped.after.endsWith('…') ||
  clipped.before.length > 200 || clipped.after.length > 200 ||
  /[\uDC00-\uDFFF]/.test(clipped.before[1]!)
) throw Error('Long line budget')
if (
  codeLines(html, { ...rows[0]!, offset: -1 }, 2).length || codeLines(html, rows[0]!, 99).length
) throw Error('Outside viewer bounds')
