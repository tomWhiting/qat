// Open the result directly from disk. Inline just the study and its local imports.
import { unfold } from './liminal.mjs'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
const here = import.meta.url
const read = (name) => readFileSync(new URL(name, here), 'utf8')
const script = (name) => stripTypeScriptTypes(read(name))
const include = (name) =>
  'data:text/javascript;base64,' + Buffer.from(script(name)).toString('base64')
const main = script('study.ts').replace('./scene.ts', include('scene.ts'))
  .replace('./unfold.ts', include('unfold.ts'))
  .replace('./wheel.ts', include('wheel.ts'))
  .replace('./branches.ts', include('branches.ts'))
  .replace('./rings.ts', include('rings.ts'))
  .replace('../../ui/glyph.ts', include('../../ui/glyph.ts'))
const dest = new URL('../../../target/atoms/', here)
mkdirSync(dest, { recursive: true })
const study = process.argv[2] ? unfold(process.argv[2]) : null
if (study) writeFileSync(new URL('liminal.html', dest), study)
// Both versions read the same pinned, synthetic records. No console client.
const space = study && read('space.html')
  .replace('/* fonts */', () => study.match(/@font-face\{[^}]*\}/g).join('\n'))
  .replace(
    '/* records */',
    () => study.slice(study.indexOf('const STATE='), study.indexOf('const seed=')),
  )
  .replace('/* space */', () => read('space.js'))
if (space) writeFileSync(new URL('space.html', dest), space)
const through = space && space.replace('</style>', () => read('entry.css') + '</style>')
  .replace('</script>', () => read('entry.js') + '</script>')
if (through) writeFileSync(new URL('through.html', dest), through)
const zoom = study && read('zoom.html')
  .replace('/* fonts */', () => study.match(/@font-face\{[^}]*\}/g).join('\n'))
  .replace(
    '/* records */',
    () => study.slice(study.indexOf('const STATE='), study.indexOf('const seed=')),
  )
  .replace('/* painter */', () => read('strokes.js'))
  .replace('/* zoom */', () => read('zoom.js'))
if (zoom) writeFileSync(new URL('zoom.html', dest), zoom)
const small = read('small.html')
  .replace('/* fonts */', () => study?.match(/@font-face\{[^}]*\}/g)?.join('\n') ?? '')
  .replace('/* painter */', () => read('strokes.js'))
  .replace('/* small */', () => read('small.js'))
writeFileSync(new URL('small.html', dest), small)
const night = read('night.html')
  .replace('/* fonts */', () => study?.match(/@font-face\{[^}]*\}/g)?.join('\n') ?? '')
  .replace('/* painter */', () => read('strokes.js'))
  .replace('/* night */', () => read('night.js'))
writeFileSync(new URL('night.html', dest), night)
const drawings = script('field/instrument.ts')
  .replace('./signal.ts', include('field/signal.ts'))
  .replace('./passage.ts', include('field/passage.ts'))
const studio = read('field/studio.js')
  .replace('./motion.ts', include('field/motion.ts'))
  .replace(
    './instrument.ts',
    'data:text/javascript;base64,' + Buffer.from(drawings).toString('base64'),
  )
  .replace('./sounds.ts', include('field/sounds.ts'))
  .replace('../../../ui/glyph.ts', include('../../ui/glyph.ts'))
  .replace('../../../ui/match.ts', include('../../ui/match.ts'))
writeFileSync(
  new URL('field.html', dest),
  read('field/field.html')
    .replace('/* fonts */', () => study?.match(/@font-face\{[^}]*\}/g)?.join('\n') ?? '')
    .replace('/* painter */', () => read('strokes.js'))
    .replace('/* studio */', () => studio),
)
const pathModule = include('path/path.ts')
const scoreModule = script('path/score.ts').replace('./path.ts', pathModule)
const player = read('path/player.js')
  .replace('./path.ts', pathModule)
  .replace('./svg.ts', include('path/svg.ts'))
  .replace(
    './score.ts',
    'data:text/javascript;base64,' + Buffer.from(scoreModule).toString('base64'),
  )
  .replace('../../../ui/glyph.ts', include('../../ui/glyph.ts'))
writeFileSync(
  new URL('path.html', dest),
  read('path/study.html')
    .replace('/* fonts */', () => study?.match(/@font-face\{[^}]*\}/g)?.join('\n') ?? '')
    .replace('/* script */', () => player),
)
const curveModule = include('bend/path.ts')
const curvePlayer = read('bend/player.js')
  .replace('./path.ts', curveModule)
  .replace('../../../ui/glyph.ts', include('../../ui/glyph.ts'))
  .replace(/\.\/(svg|score|gpu|guest)\.(ts|js)/g, (_name, part, ext) => {
    const source = ext === 'ts' ? script('bend/' + part + '.ts') : read('bend/' + part + '.js')
    const module = source.replace('./path.ts', curveModule).replace(
      '/* painter */',
      () => read('strokes.js'),
    )
    return 'data:text/javascript;base64,' + Buffer.from(module).toString('base64')
  })
writeFileSync(
  new URL('bend.html', dest),
  read('bend/study.html')
    .replace('/* fonts */', () => study?.match(/@font-face\{[^}]*\}/g)?.join('\n') ?? '')
    .replace('/* script */', () => curvePlayer),
)
const inline = (s) => s ? JSON.stringify(s).replaceAll('<', '\\u003c') : 'null'
writeFileSync(
  new URL('index.html', dest),
  read('study.html')
    .replace('/* glyphs */', () => read('../../ui/glyph.css'))
    .replace('/* study */', () => main)
    .replace('/* context */', () => inline(study))
    .replace('/* space */', () => inline(space))
    .replace('/* through */', () => inline(through)),
)
