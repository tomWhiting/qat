// Emulated narrow input and deliberate loss of the test tab's own GPU
// device. The host, path and audio selection should be independent of it.
import assert from 'node:assert/strict'
import { chromium } from '../../../../tests/browser.mjs'
const { open, send, navigate, read, until, stop, errors } = chromium(process.argv[2])
const main = 'document.querySelector("main")'
const settled = () => until(main + '.dataset.settled==="true"')
const moment = () => read(main + '.ariaValueNow')
const next = () =>
  read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
const touch = (type, x, y) =>
  send('Input.dispatchTouchEvent', { type, touchPoints: x === undefined ? [] : [{ x, y, id: 1 }] })
async function tap(selector) {
  const [x, y] = await read(
    '(()=>{const r=document.querySelector(' + JSON.stringify(selector) +
      ').getBoundingClientRect(); return [r.x+r.width/2,r.y+r.height/2]})()',
  )
  await touch('touchStart', x, y)
  await touch('touchEnd')
  await next()
}
function observe() {
  const request = GPUAdapter.prototype.requestDevice
  GPUAdapter.prototype.requestDevice = async function (...args) {
    const device = await request.apply(this, args)
    globalThis.studyDevice = device
    return device
  }
  const arc = CanvasRenderingContext2D.prototype.arc
  CanvasRenderingContext2D.prototype.arc = function (x, y, r, ...args) {
    if (this.canvas.id === 'cursor' && r === 5) globalThis.at = [x, y]
    return arc.call(this, x, y, r, ...args)
  }
}
try {
  await open()
  await send('Emulation.setDeviceMetricsOverride', {
    width: 390,
    height: 844,
    deviceScaleFactor: 2,
    mobile: true,
  })
  await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 2 })
  await send('Page.addScriptToEvaluateOnNewDocument', { source: '(' + observe.toString() + ')()' })
  await navigate('Page.navigate', {
    url: new URL('../../../../../target/atoms/groove.html', import.meta.url).href,
  })
  await until(main + '.dataset.backend==="webgpu"')
  await tap('#line')
  await settled()
  assert.equal(await read(main + '.dataset.view'), 'line')
  const y = await read(main + '.getBoundingClientRect().top+' + main + '.clientHeight*.5')
  await touch('touchStart', 80, y)
  await touch('touchMove', 205, y)
  await touch('touchEnd')
  await next()
  const retained = await moment()
  assert.ok(+retained > 4.6 && +retained < 5)
  await touch('touchStart', 205, y)
  await touch('touchMove', 300, y)
  await next()
  assert.notEqual(await moment(), retained)
  await touch('touchCancel')
  await settled()
  assert.equal(await moment(), retained)
  await tap('#draw')
  await touch('touchStart', 50, 245)
  await touch('touchMove', 140, 310)
  await touch('touchMove', 275, 260)
  await touch('touchMove', 330, 550)
  await touch('touchEnd')
  await settled()
  assert.equal(await read(main + '.dataset.view'), 'draw')
  await tap('#inspect')
  await settled()
  assert.equal(await read(main + '.dataset.inspect'), 'true')
  const before = await read('globalThis.at')
  await read('studyDevice.destroy()')
  await until(main + '.dataset.backend==="canvas"')
  await next()
  assert.deepEqual(await read('globalThis.at'), before)
  assert.equal(await moment(), retained)
  await tap('#inspect')
  await tap('#loop')
  await settled()
  assert.equal(await moment(), retained)
  assert.equal(await read(main + '.dataset.view'), 'loop')
  assert.deepEqual(errors, [])
  console.log(
    '390×844 at 2x. Emulated touch seek, cancelled drag, trace, inspect, GPU loss and return kept',
    retained,
    'at',
    before,
  )
} finally {
  stop()
}
