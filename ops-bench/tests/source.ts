import { declarations } from '../ui/source.ts'
const example = '<!-- example -->\n<nav data-review="tools">\n\n' + "tag('tools','Workspace')"
const hits = declarations(example, 'tools')
if (
  hits.length !== 2 || hits[0]?.line !== 2 || hits[1]?.line !== 4 || hits[1]?.match !== "tag('tools',"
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
