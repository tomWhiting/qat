import { readFileSync, writeFileSync } from 'node:fs'
const read = (path) => readFileSync(path, 'utf8')
const wasm = readFileSync('target/wasm32-unknown-unknown/release/examples/ribbon.wasm')
const host = read('web/ribbon.mjs')
  .replace('/* wasm */', () => wasm.toString('base64'))
  .replace('/* painter */', () => read('../ops-bench/examples/atoms/strokes.js'))
  .replace(
    './travel.mjs',
    () => 'data:text/javascript;base64,' + Buffer.from(read('web/travel.mjs')).toString('base64'),
  )
writeFileSync(
  'target/ribbon.html',
  read('components/examples/ribbon/index.html').replace('/* host */', () => host),
)
