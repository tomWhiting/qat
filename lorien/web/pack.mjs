import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
const here = (path) => new URL(path, import.meta.url)
const read = (path) => readFileSync(here(path), 'utf8')
const script = (source) => 'data:text/javascript;base64,' + Buffer.from(source).toString('base64')
const wasm = readFileSync(here('../target/wasm32-unknown-unknown/release/lorien_web.wasm'))
const body = read('duet.mjs')
  .replace('/* wasm */', () => wasm.toString('base64'))
  .replace('/* painter */', () => read('../../ops-bench/examples/atoms/strokes.js'))
  .replace('./margin.mjs', () => script(read('margin.mjs')))
  .replace('./travel.mjs', () => script(read('travel.mjs')))
  .replace('./guide.mjs', () => script(read('guide.mjs')))
  .replace('./gesture.mjs', () => script(read('gesture.mjs')))
  .replace('./voice.mjs', () => script(read('voice.mjs')))
  .replace(
    '../../ops-bench/ui/glyph.ts',
    () => script(stripTypeScriptTypes(read('../../ops-bench/ui/glyph.ts'))),
  )
mkdirSync(here('../target/'), { recursive: true })
writeFileSync(
  here('../target/index.html'),
  read('index.html').replace('/* margin styles */', () => read('margin.css')).replace(
    '/* script */',
    () => body,
  ),
)
