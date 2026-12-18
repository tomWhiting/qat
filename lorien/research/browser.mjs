// Observe the cost of the page's own frame callback, excluding the test's
// observers. This measures scripting and submission, never time on screen.
import assert from 'node:assert/strict'
import { chromium } from '../../ops-bench/tests/browser.mjs'

const [, , binary, renderer] = process.argv
assert(
  binary && ['webgpu', 'canvas'].includes(renderer),
  'Supply Chromium path and webgpu or canvas',
)
const { open, stop, read, send, click, navigate, until, errors } = chromium(binary)
const settle = () =>
  until(
    "document.querySelector('main').dataset.settled==='true' && document.querySelector('#margin').dataset.settled==='true'",
  )
function report(samples) {
  const sorted = samples.slice().sort((a, b) => a - b)
  const readAt = (p) => sorted[Math.floor(p * sorted.length)].toFixed(2)
  return { n: sorted.length, median: readAt(.5), p95: readAt(.95), max: sorted.at(-1).toFixed(2) }
}
async function leg(name, act) {
  await read('window.costs.length = 0')
  await act()
  await settle()
  const costs = await read('window.costs.slice()')
  assert(costs.length > 1, name + ' needs interior frames')
  console.log(name, report(costs))
}
try {
  await open()
  await send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
   window.costs=[]
   const frame=window.requestAnimationFrame.bind(window)
   window.requestAnimationFrame=fn=>fn.name!=='draw'?frame(fn):frame(time=>{
     const start=performance.now()
     fn(time)
     window.costs.push(performance.now()-start)
   })
 `,
  })
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }],
  })
  const url = new URL('../target/index.html', import.meta.url)
  if (renderer === 'canvas') url.search = '?canvas'
  await navigate('Page.navigate', { url: url.href })
  await settle()
  assert.equal(await read("document.querySelector('main').dataset.renderer"), renderer)
  console.log(renderer, (await send('Browser.getVersion')).product, '1440 × 900, callback ms')
  await leg('Gather', () => click('#back'))
  await leg('Divide', () => click('#middle'))
  await leg('Enter', () => click('#tide'))
  await leg('Unroll', () => click('#flat'))
  await leg('Roll', () => click('#round'))
  const enterNote = async () => {
    await read("document.querySelector('#note-0-1').focus()")
    for (const type of ['keyDown', 'keyUp']) {
      await send('Input.dispatchKeyEvent', {
        type,
        key: 'Enter',
        code: 'Enter',
        windowsVirtualKeyCode: 13,
      })
    }
  }
  await leg('Inspect', enterNote)
  assert.equal(await read("document.querySelector('main').dataset.mode"), 'detail')
  await leg('Separate', enterNote)
  assert.equal(await read("document.querySelector('main').dataset.mode"), 'sources')
  await leg('Rejoin', () => click('#back'))
  await leg('Back', () => click('#back'))
  await leg('Tools', () => click('#launcher'))
  await leg('Push', () => click('#expand'))
  await leg('Tuck', () => click('#tuck'))
  const idle = await read('window.costs.length')
  await read(
    'new Promise(resolve=>{let n=15;function tick(){if (--n===0)resolve(true);else requestAnimationFrame(tick)}requestAnimationFrame(tick)})',
  )
  assert.equal(await read('window.costs.length'), idle)
  assert.deepEqual(errors, [])
  console.log('idle drawing callbacks 0 over 15 display opportunities')
} finally {
  try {
    await send('Browser.close')
  } finally {
    stop()
  }
}
