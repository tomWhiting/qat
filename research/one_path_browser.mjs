// Measure the app callback separately from frame scheduling and GPU completion.
// No instrumentation is compiled into the study.
import assert from 'node:assert/strict'
import { chromium } from '../ops-bench/tests/browser.mjs'
import { pathToFileURL } from 'node:url'
const { open, send, read, navigate, stop, errors, until } = chromium(process.argv[2])
const url = pathToFileURL(process.argv[4] ?? 'target/atoms/groove.html')
const engine = process.argv[3] ?? 'webgpu'
if (engine === 'canvas') url.search = 'canvas'
function install() {
  const raf = globalThis.requestAnimationFrame
  const samples = []
  let current
  globalThis.framesMeasured = samples
  globalThis.requestAnimationFrame = (fn) =>
    raf.call(
      globalThis,
      fn.name !== 'frame' ? fn : (t) => {
        const sample = { t }
        current = sample
        const start = performance.now()
        fn(t)
        sample.ms = performance.now() - start
        if (sample.q) {
          sample.q.onSubmittedWorkDone().then(() => sample.done = performance.now() - start)
          delete sample.q
        }
        current = null
        samples.push(sample)
      },
    )
  if (globalThis.GPUQueue) {
    const submit = GPUQueue.prototype.submit
    GPUQueue.prototype.submit = function (list) {
      if (current) current.q = this
      return submit.call(this, list)
    }
  }
}
async function travel() {
  const next = () => new Promise((resolve) => requestAnimationFrame(resolve))
  const main = document.querySelector('main')
  main.focus()
  for (let step = 0; step < 15; step++) {
    main.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }))
  }
  await next()
  const results = []
  for (
    const sel of [
      '#line',
      '#loop',
      '#line',
      '#loop',
      '#clips button:nth-child(3)',
      '#clips button:nth-child(3)',
      '#inspect',
      '#inspect',
    ]
  ) {
    const start = globalThis.framesMeasured.length
    document.querySelector(sel).click()
    do {
      await next()
    } while (main.dataset.settled !== 'true')
    const rows = globalThis.framesMeasured.slice(start)
    await next()
    results.push(rows.map(({ t, ms, done }, i) => [ms, i ? t - rows[i - 1].t : null, done]))
  }
  return results
}
function stats(v) {
  const a = v.filter(Number.isFinite).sort((x, y) => x - y)
  const q = (p) => Number(a[Math.ceil(a.length * p) - 1].toFixed(3))
  return a.length ? [a.length, q(.5), q(.9), q(.99), q(1)] : []
}
try {
  await open()
  await send('Emulation.setDeviceMetricsOverride', {
    width: 1280,
    height: 800,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await send('Page.addScriptToEvaluateOnNewDocument', { source: '(' + install.toString() + ')()' })
  await navigate('Page.navigate', { url: url.href })
  await until(
    'document.querySelector("main").dataset.backend==="' + engine + '" && framesMeasured.length',
  )
  const frames = await read('(' + travel.toString() + ')()')
  assert.deepEqual(errors, [])
  for (
    const [name, rows] of [['axis', frames.slice(2, 4).flat()], [
      'focus',
      frames.slice(4, 6).flat(),
    ], ['sample', frames.slice(6).flat()]]
  ) {
    assert.ok(rows.length > 3)
    if (engine === 'webgpu') {
      assert.ok(rows.filter((r) => Number.isFinite(r[2])).length >= rows.length - 2)
    }
    console.log(
      engine,
      name,
      'count/p50/p90/p99/max in ms',
      'callback',
      stats(rows.map((r) => r[0])),
      'interval',
      stats(rows.map((r) => r[1])),
      'submitted work finished',
      stats(rows.map((r) => r[2])),
    )
  }
} finally {
  stop()
}
