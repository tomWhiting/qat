import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { gzipSync } from 'node:zlib'
import assert from 'node:assert/strict'
const read = (p) => readFileSync(p, 'utf8')
const name = process.argv[2] || 'playback'
const lines = name === 'lines'
const font = readFileSync(process.argv[3] || 'target/font.bin')
process.chdir(fileURLToPath(new URL('.', import.meta.url)))
assert.equal(font.length, 4198400)
const missing = []
for (
  const c of new Set(
    'PlaybackBlock0123456789ms./ ' +
      (lines ? 'HarbourMuseumExpressLocalQuayParkLakePierMillHillArts:' : ''),
  )
) {
  const id = c.charCodeAt(0)
  const x = 64 * (id % 32), y = 64 * Math.floor(id / 32)
  const ink = Array.from({ length: 64 }, (_, i) => 4096 + (y + i) * 2048 + x).some((a) =>
    font.subarray(a, a + 64).some((b) => b > 0)
  )
  if (!(font.readFloatLE(id * 4) > 0) || (!ink && c !== ' ')) missing.push(c)
}
assert.deepEqual(missing, [], 'Missing atlas glyphs: ' + missing.join(''))
const layers = read('../../web/gpu.mjs').replace('ATLAS', gzipSync(font).toString('base64'))
const wasm = readFileSync('target/wasm32-unknown-unknown/release/playback.wasm')
writeFileSync('target/' + name + '.wasm', wasm)
const host = read('host.mjs').replace('/* labels */', lines ? '16' : '0')
  .replace('./gpu.mjs', 'data:text/javascript;base64,' + Buffer.from(layers).toString('base64'))
  .replace('/* wasm */', wasm.toString('base64'))
  .replace('/* painter */', () => read('../../../ops-bench/examples/atoms/strokes.js'))
writeFileSync(
  'target/' + name + '.html',
  read('index.html').replace('Playback', lines ? 'Harbour to Museum' : 'Playback').replace(
    '/* host */',
    () => host,
  ),
)
if (process.argv[3]) process.exit(0) // Gallery only
// Reuse Ribbon's exact Metal stroke shader without importing its window or controls.
const shader = read('../../components/examples/ribbon/macos.m').match(
  /static NSString \*const source =[\s\S]*?";\n/,
)
assert(shader)
writeFileSync('target/stroke.inc', shader[0])
console.log({ wasm: wasm.length, atlas: font.length, missing })
// Keep the disposable test profile inside this trial's build directory.
const driver = read('../../../ops-bench/tests/browser.mjs')
const local = driver.replace(
  "join(tmpdir(), 'bench-review-')",
  "join(process.cwd(), 'target', 'chrome-')",
)
assert.notEqual(driver, local)
writeFileSync('target/browser-driver.mjs', local)
