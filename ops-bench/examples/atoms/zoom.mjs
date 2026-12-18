import assert from 'node:assert/strict'
import { chromium } from '../../tests/browser.mjs'
const { open, stop, read, send, navigate, errors, until } = chromium(process.argv[2])
const gpu = process.argv.includes('--gpu')
const quiet = process.argv.includes('--reduced')
const state = 'document.querySelector("main").dataset'
const settled = () => until(state + '.settled==="true"')
const tick = () =>
  read('new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(true))))')
const key = async (key) => {
  for (const type of ['keyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key })
}
const size = async (width, height) => {
  await send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await tick()
}
const move = (x, y) => send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
const wheel = (x, y, deltaY) =>
  send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY })
async function zoomTo(z) {
  for (let i = 0; i < z * 2; i++) await key('+')
  await until(state + '.level==="' + z + '"')
}
async function home() {
  await key('Escape')
  await until(state + '.level==="0"')
}
const text = () =>
  read(
    'Array.from(document.querySelectorAll("article:not([hidden])")).find(a=>a.dataset.id===' +
      state + '.at)?.innerText',
  )
// Check the marker in the composited frame, including a nearby empty pixel.
async function marker(x, y, expected = 239) {
  const { data } = await send('Page.captureScreenshot', {
    format: 'png',
    clip: { x: x - 10, y: y - 10, width: 20, height: 20, scale: 1 },
  })
  const values = await read(
    `(async()=>{const img=new Image();img.src='data:image/png;base64,${data}';await img.decode();const c=document.createElement('canvas').getContext('2d');c.drawImage(img,0,0);return [10,3].map(n=>Math.min(...c.getImageData(n,n,1,1).data.slice(0,3)))})()`,
  )
  assert.ok(Math.abs(values[0] - expected) <= 3 && values[1] < 120, JSON.stringify(values))
}
try {
  await open()
  await size(1260, 780)
  if (quiet) {
    await send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
    })
  }
  const url = new URL('../../../target/atoms/zoom.html', import.meta.url)
  if (!gpu) url.search = 'canvas'
  await navigate('Page.navigate', { url: url.href })
  await until(state + '.renderer==="' + (gpu ? 'webgpu' : 'canvas') + '"')
  await tick()
  await move(641, 355)
  await until(state + '.at==="talk:nova~astra/8"')
  const original = await text()
  assert.match(original, /10:18/)
  await marker(641, 355)
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, x: 641, y: 355, button: 'left', clickCount: 1 })
  }
  await tick()
  assert.equal(await read(state + '.level'), '0')
  if (!quiet) {
    await wheel(641, 355, -200)
    await until('Number(' + state + '.level)>.1')
    await wheel(641, 355, 200)
    await tick()
    await settled()
    assert.equal(await read(state + '.level'), '0')
    await marker(641, 355)
  }
  await read(
    'window.times=[]; requestAnimationFrame(function log(t){times.push(t);if(times.length<180&&(!times[1]||document.querySelector("main").dataset.level!=="4"))requestAnimationFrame(log)})',
  )
  await zoomTo(4)
  const intervals = await read('times.slice(1).map((t,i)=>t-times[i]).sort((a,b)=>a-b)')
  assert.equal(await text(), original)
  await marker(641, 355)
  await home()
  await marker(641, 355)
  await move(296, 355)
  await tick()
  await wheel(296, 355, -200)
  await until('Number(' + state + '.level)>.1')
  await wheel(296, 355, -200)
  await until('document.querySelector("strong")?.getBoundingClientRect().y<200')
  await settled()
  await move(235, 219)
  await tick()
  const nested = await text()
  assert.notEqual(nested, original)
  assert.match(nested, /nova|astra/)
  await key('+')
  await tick()
  await settled()
  assert.equal(await text(), nested)
  await home()
  await key('Escape')
  await until(state + '.level==="-1"')
  await marker(630, 390, 181)
  await key('+')
  await key('+')
  await until(state + '.level==="0"')
  for (const [w, h] of [[390, 844], [320, 568]]) {
    await size(w, h)
    await move(w / 2 + w * .025, h * .475)
    await tick()
    assert.equal(await text(), original)
    await zoomTo(4)
    assert.equal(await text(), original)
    await home()
  }
  assert.equal(await read(state + '.renderer'), gpu ? 'webgpu' : 'canvas')
  assert.deepEqual(errors, [])
  console.log(
    gpu ? 'WebGPU' : 'Canvas',
    quiet ? 'reduced' : 'moving',
    original,
    nested,
    intervals.length,
    intervals[Math.floor(intervals.length * .95)],
  )
} finally {
  stop()
}
