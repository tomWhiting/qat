import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
const read = (name) => readFileSync(new URL(name, import.meta.url), 'utf8')
const data = (code) => 'data:text/javascript;base64,' + Buffer.from(code).toString('base64')
const wasm = readFileSync(
  new URL('../core/target/wasm32-unknown-unknown/release/one_path.wasm', import.meta.url),
).toString('base64')
let script = read('groove.mjs').replace('/* wasm */', wasm)
  .replace('./peaks.mjs', data(read('peaks.mjs')))
  .replace('../bridge.mjs', data(read('../bridge.mjs')))
  .replace('/* painter */', () => read('../../strokes.js'))
for (const src of ['../../field/sounds.ts', '../../../../ui/glyph.ts']) {
  script = script.replace(src, data(stripTypeScriptTypes(read(src))))
}
const dir = new URL('../../../../../target/atoms/', import.meta.url)
mkdirSync(dir, { recursive: true })
writeFileSync(
  new URL('groove.html', dir),
  read('groove.html').replace('/* script */', () => script),
)
