// Classic script payloads work over file: without a server or a file fetch grant.
import { gzipSync } from 'node:zlib'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
const read = (path) => readFileSync(path, 'utf8')
mkdirSync('target/studies', { recursive: true })
function pack(key, html) {
  writeFileSync(
    'target/studies/' + key + '.js',
    'document.currentScript.study = ' + JSON.stringify(html) + '\n',
  )
  return key
}
const wasm = readFileSync('target/wasm32-unknown-unknown/release/lorien_web.wasm').toString(
  'base64',
)
pack('geometry', wasm)
const atlas = readFileSync(process.env.LORIEN_ATLAS || 'target/font.bin')
if (atlas.length !== 4198400) throw Error('Expected a 2048² coverage atlas and 1024 advances')

function modules(source) {
  return source.replace(
    /from '(\.\/[\w/-]+\.mjs)'/g,
    (_, file) =>
      "from 'data:text/javascript;base64," + Buffer.from(
        file === './gpu.mjs'
          ? read('web/gpu.mjs').replace(
            'ATLAS',
            gzipSync(atlas).toString('base64'),
          )
          : read('web/' + file),
      ).toString('base64') +
      "'",
  )
}
const host = read('web/studies.mjs')
  .replace('/* painter */', () => read('../ops-bench/examples/atoms/strokes.js'))
function study(group, imports, make, css = '') {
  const code = host.replace('/* study imports */', () => imports).replace(
    '/* make study */ null',
    () => make,
  )
  pack(
    group,
    read('web/studies.html')
      .replace('</style>', () => css + '</style>')
      .replace('/* host */', () => modules(code)),
  )
}
study('scores', "import {studies} from './scores.mjs'", '(name,api,core)=>studies[name](api,core)')
study(
  'agents',
  "import {workstation} from './workstation.mjs'\nimport {lab} from './agents.mjs'",
  '(_,api,core)=>workstation(api,lab(core))',
  read('web/workstation.css'),
)
const relayInk = readFileSync('target/wasm32-unknown-unknown/release/examples/relay_ink.wasm')
  .toString('base64')
study(
  'relay',
  `import {relay} from './relay.mjs'
import {layers,lettering} from './gpu.mjs'
import {recorder} from './ink.mjs'
const {instance: inkModule} = await WebAssembly.instantiate(Uint8Array.from(atob('${relayInk}'), c => c.charCodeAt(0)))
const checked = recorder(inkModule.exports)`,
  '(_,api,core)=>Object.assign(relay(api,core,checked.marks),{layers:layers(checked),lettering})',
  read('web/relay.css'),
)
const examples = [
  ['Plot', 'M3 17L8 9L14 13L21 4M3 21H21'],
  ['Pulse', 'M2 12H7L10 4L14 20L17 12H22'],
  ['History', 'M4 3V21M9 6H20M9 12H17M9 18H19'],
  ['Mixer', 'M3 10V14M7 6V18M12 3V21M17 8V16M21 11V13'],
  ['Station', 'M9 9L3 3M15 15L21 21M15 9L21 3M16 12A4 4 0 1 1 8 12A4 4 0 1 1 16 12'],
  ['Agents', 'M3 6h5m-5 6h5m-5 6h5M12 7l5 5-5 5m5 0h4', 'agents'],
  ['Relay', 'M3 12a9 9 0 1 1 18 0m0 0a9 9 0 0 1-18 0M2 12h6l3-5 3 10 2-5h6', 'relay'],
  [
    'Lines',
    'M2 12Q12 1 22 12Q12 23 2 12M12 6v2M7 15v2M17 15v2',
    pack('lines', read('research/rendering-trial/target/lines.html')),
  ],
  [
    'Ribbon',
    'M2 12Q12 -4 22 12Q12 28 2 12ZM2 12Q12 6 22 12Q12 18 2 12',
    pack('ribbon', read('target/ribbon.html')),
  ],
  [
    'Weave',
    'M3 4C3 17 21 7 21 20M12 3V12M3 20C3 14 21 10 21 4',
    pack('weave', read('target/weave.html')),
  ],
  ['Duet', 'M12 12C-1 -10 -1 34 12 12S25 34 12 12Z', pack('duet', read('target/index.html'))],
]
const script = read('web/gallery.mjs').replace(
  '/* examples */ []',
  () => JSON.stringify(examples).replaceAll('<', '\\u003c'),
)
writeFileSync('target/lorien.html', read('web/gallery.html').replace('/* gallery */', () => script))
