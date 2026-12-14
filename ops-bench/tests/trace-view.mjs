// Exercise the exporter and actual file: viewer. With no recording supplied,
// use the pinned Git passage to make a deterministic four-step specimen.
import assert from 'node:assert/strict'
import { specimen, text } from './trace-fixture.mjs'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { render } from '../review/trace.mjs'
import { chromium } from './browser.mjs'

const [browser, file, screenshots] = process.argv.slice(2)
const record = file ? readFileSync(file, 'utf8') : specimen()
const output = render(record)
assert.throws(() => render(record.slice(0, -3)))
const folder = mkdtempSync(join(tmpdir(), 'trace-view-'))
const page = join(folder, 'record.html')
writeFileSync(page, output)
const { open, read, send, stop, click, navigate, errors } = chromium(browser)
const key = async (key) => {
  for (const type of ['rawKeyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key })
}
const state = () => read('[traceStep.dataset.id,traceStep.dataset.state]')
const marker = () =>
  read(
    '[...traceBody.querySelectorAll("mark")].map(x=>[x.dataset.byte,x.dataset.line,x.textContent])',
  )
async function visit(width, height, reduced) {
  await send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await send('Emulation.setEmulatedMedia', {
    features: [
      { name: 'prefers-reduced-motion', value: reduced ? 'reduce' : 'no-preference' },
      { name: 'prefers-color-scheme', value: reduced ? 'dark' : 'light' },
    ],
  })
  await navigate('Page.navigate', { url: pathToFileURL(page).href })
  assert.deepEqual(await state(), ['step-1', 'empty'])
  await key('ArrowRight')
  assert.deepEqual(await state(), ['step-2', 'ok'])
  assert.equal(await read('traceStep.dataset.view'), 'reading')
  assert(await read('traceBody.querySelector(".trace-reading h2").textContent.includes("D42")'))
  assert.equal(await read('traceBody.querySelector(".trace-reference").textContent'), 'R52')
  assert.equal(await read('traceBody.querySelectorAll("a").length'), 0)
  assert.equal(await read('traceBody.querySelector("pre").textContent'), text)
  await key('/')
  assert.equal(await read('document.activeElement.id'), 'traceFind')
  await send('Input.insertText', { text: 'R52' })
  const expected = [['35890', '633', 'R52']]
  assert.deepEqual(await marker(), expected)
  assert(
    await read(
      'document.documentElement.scrollWidth <= innerWidth && traceTools.getBoundingClientRect().right <= innerWidth',
    ),
  )
  await read('Promise.all(document.getAnimations().map(a=>a.finished)).then(()=>true)')
  if (screenshots) {
    const { data } = await send('Page.captureScreenshot', { format: 'png' })
    writeFileSync(join(screenshots, 'passage-' + width + '.png'), Buffer.from(data, 'base64'))
  }
  await key('Escape')
  await key('s')
  assert.equal(await read('traceStep.dataset.view'), 'source')
  assert.deepEqual(await marker(), expected)
  await click('#traceMode')
  assert.equal(await read('traceStep.dataset.view'), 'reading')
  assert.deepEqual(await marker(), expected)
  await click('#traceForward')
  assert.deepEqual(await state(), ['step-3', 'refused'])
  assert.equal(await read('traceBody.querySelector("pre")'), null)
  await key('ArrowRight')
  assert.deepEqual(await state(), ['step-4', 'ok'])
  assert.deepEqual(await marker(), [])
  await key('ArrowLeft')
  await key('ArrowLeft')
  assert.deepEqual(await marker(), expected)
  await click('#traceRecord')
  assert.deepEqual(await read('JSON.parse(traceRaw.textContent)'), JSON.parse(record).steps[1])
  if (file) {
    await key('End')
    assert.equal(await read('traceBody.querySelectorAll(".trace-table tbody tr").length'), 8)
  }
  await key('Home')
  assert.deepEqual(await state(), ['step-1', 'empty'])
  assert.deepEqual(
    await read(
      'performance.getEntriesByType("resource").filter(x=>!x.name.startsWith("data:")).map(x=>x.name)',
    ),
    [],
  )
}
try {
  await open()
  await visit(1100, 740, false)
  await visit(390, 660, true)
  assert.deepEqual(errors, [])
  console.log('Offline recording passed source, refusal, independent repeat and keyboard return')
} finally {
  stop()
  rmSync(folder, { recursive: true, force: true })
}
