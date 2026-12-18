// Keep one source for both scores. The second import of each score uses
// the numeric Wasm adapter. Initialise it before handoff builds its route.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
const here = import.meta.url
const read = (name) => readFileSync(new URL(name, here), 'utf8')
const ts = (name) => stripTypeScriptTypes(read(name))
const data = (s) => 'data:text/javascript;base64,' + Buffer.from(s).toString('base64')
const wasm = readFileSync(new URL('core/target/wasm32-unknown-unknown/release/one_path.wasm', here))
  .toString('base64')
const bridge = data(read('bridge.mjs'))
const core = data(ts('path.ts'))
let code = read('compare.mjs').replace('./bridge.mjs', bridge).replace('./path.ts', core)
  .replace('../../../ui/glyph.ts', data(ts('../../../ui/glyph.ts'))).replace('/* wasm */', wasm)
for (const id of ['score', 'handoff', 'svg']) {
  const src = ts(id + '.ts')
  code = code.replace('./' + id + '.ts', data(src.replace('./path.ts', core)))
    .replace('./rust-' + id, data(src.replace('./path.ts', bridge)))
}
const html = read('study.html').replace(
  "script-src 'unsafe-inline'",
  "script-src 'wasm-unsafe-eval' 'unsafe-inline'",
).replace('V15 · Bend', 'One path · Two engines')
  .replace(
    /<header>[^]*?<\/header>/,
    `<header><nav aria-label="Study"><button id="orbit">Orbit</button><button id="handoff">Handoff</button></nav>
 <nav aria-label="Geometry engine"><button id="ts" aria-pressed="true">TypeScript</button><button id="rust" aria-pressed="false">Rust</button></nav></header>`,
  )
  .replace(
    '/* fonts */',
    'nav button{min-width:40px;padding:0 4px}nav button[aria-pressed=true]{text-decoration:underline;text-underline-offset:6px;text-decoration-color:#8cbfff}',
  )
  .replace('/* script */', () => code)
const dir = new URL('../../../../target/atoms/', here)
mkdirSync(dir, { recursive: true })
writeFileSync(new URL('compare.html', dir), html)
