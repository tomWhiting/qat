// A diameter drawn in reverse has identical endpoints as a set.
// Directly sliding vertices through each other would erase the sound.
import assert from 'node:assert/strict'
import { chromium } from '../../../../tests/browser.mjs'
const { open, navigate, send, click, read, until, errors, stop } = chromium(process.argv[2])
const url = new URL('../../../../../target/atoms/groove.html?canvas', import.meta.url)
function watch() {
  const p = CanvasRenderingContext2D.prototype
  const clear = p.clearRect, line = p.lineTo
  globalThis.extents = []
  let frame
  p.clearRect = function (...args) {
    if (!this.canvas.id) {
      frame = [Infinity, Infinity, -Infinity, -Infinity, this.canvas.width, this.canvas.height]
      globalThis.extents.push(frame)
    }
    clear.apply(this, args)
  }
  p.lineTo = function (x, y) {
    if (!this.canvas.id) {
      frame[0] = Math.min(frame[0], x)
      frame[1] = Math.min(frame[1], y)
      frame[2] = Math.max(frame[2], x)
      frame[3] = Math.max(frame[3], y)
    }
    line.call(this, x, y)
  }
}
try {
  await open()
  await send('Page.addScriptToEvaluateOnNewDocument', { source: '(' + watch.toString() + ')()' })
  await navigate('Page.navigate', { url: url.href })
  const settled = () => until('document.querySelector("main").dataset.settled==="true"')
  await settled()
  await click('#line')
  await settled()
  const [w, y] = await read(
    '(()=>{const r=document.querySelector("main").getBoundingClientRect();return [r.width,r.y+r.height/2]})()',
  )
  const draw = async (a, b) => {
    await click('#draw')
    await send('Input.dispatchMouseEvent', {
      type: 'mousePressed',
      x: a * w,
      y,
      button: 'left',
      clickCount: 1,
    })
    await send('Input.dispatchMouseEvent', {
      type: 'mouseReleased',
      x: b * w,
      y,
      button: 'left',
      clickCount: 1,
    })
    await settled()
  }
  await draw(.1, .9)
  await read('globalThis.extents.length=0')
  await draw(.9, .1)
  const frames = await read('globalThis.extents')
  const min = Math.min(...frames.map(([a, b, c, d]) => Math.hypot(c - a, d - b)))
  const gap = Math.min(...frames.map(([a, b, c, d, w, h]) => Math.min(a, b, w - c, h - d)))
  console.log(frames.length, 'frames, minimum extent', min, 'clearance', gap)
  assert.ok(frames.length > 5 && min > w * .25 && gap >= 0)
  assert.deepEqual(errors, [])
} finally {
  stop()
}
