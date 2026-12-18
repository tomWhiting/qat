import { readFileSync, writeFileSync } from 'node:fs'

const read = (name) => readFileSync(name, 'utf8')
const wasm = readFileSync('target/wasm32-unknown-unknown/release/examples/weave.wasm')
const host = read('web/weave.mjs')
  .replace(
    './travel.mjs',
    'data:text/javascript;base64,' + Buffer.from(read('web/travel.mjs')).toString('base64'),
  )
  .replace('/* wasm */', wasm.toString('base64'))
writeFileSync(
  'target/weave.html',
  read('examples/weave/index.html').replace('/* host */', () => host),
)
