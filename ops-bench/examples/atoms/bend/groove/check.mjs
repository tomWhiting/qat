import { rate, render, score } from '../../field/sounds.ts'
// Real pointer and key input on the packed file. Sound goes to a disconnected
// sink so the AudioContext runs without playing into the room.
import assert from 'node:assert/strict'
import { chromium } from '../../../../tests/browser.mjs'
const { open, send, read, until, navigate, stop, errors } = chromium(process.argv[2])
const url = new URL('../../../../../target/atoms/groove.html', import.meta.url)
const paper = process.argv.includes('--canvas')
if (paper) url.search = 'canvas'
const size = (width, height) =>
  send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false })
const mouse = (type, x, y) =>
  send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
const down = (x, y) => mouse('mousePressed', x, y)
const up = (x, y) => mouse('mouseReleased', x, y)
async function key(key) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code: key })
  }
}
async function tap(sel) {
  const [x, y, ok] = await read(
    '(()=>{const e=document.querySelector(' + JSON.stringify(sel) +
      '),r=e.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;return [x,y,e.contains(document.elementFromPoint(x,y))]})()',
  )
  assert.ok(ok, sel)
  await down(x, y)
  await up(x, y)
}
const main = 'document.querySelector("main")'
const value = () => read('Number(' + main + '.ariaValueNow)')
const settled = () => until(main + '.dataset.settled==="true"')
const next = () =>
  read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
const mark = () => read('globalThis.lastMark')
const distance = ([x, y], [u, v]) => Math.hypot(x - u, y - v)
async function trace(from, to) {
  await tap('#draw')
  await down(...from)
  await mouse('mouseMoved', (from[0] + to[0]) / 2, from[1])
  await mouse('mouseMoved', to[0] - 12, to[1] - 5)
  await up(...to)
}
function observe() {
  const proto = CanvasRenderingContext2D.prototype, arc = proto.arc
  globalThis.historyOfMarks = []
  proto.arc = function (x, y, r, ...args) {
    if (this.canvas.id === 'cursor' && r === 5) {
      globalThis.lastMark = [x, y]
      globalThis.historyOfMarks.push([x, y])
    }
    return arc.call(this, x, y, r, ...args)
  }
  const connect = AudioBufferSourceNode.prototype.connect
  AudioBufferSourceNode.prototype.connect = function () {
    globalThis.recorded = this.buffer.length
    return connect.call(this, this.context.createMediaStreamDestination())
  }
}
try {
  await open()
  await size(1100, 720)
  await send('Page.addScriptToEvaluateOnNewDocument', { source: '(' + observe.toString() + ')()' })
  await navigate('Page.navigate', { url: url.href })
  await settled()
  if (!paper) await until(main + '.dataset.backend==="webgpu"')
  await next()
  const start = await mark()
  assert.ok(await read('globalThis.recorded===undefined'))
  await tap('#line')
  await until('globalThis.lastMark[0]<430')
  await tap('#loop')
  await settled()
  assert.ok(distance(start, await mark()) < .01)
  await tap('#line')
  await settled()
  const y = await read(main + '.getBoundingClientRect().top+' + main + '.clientHeight*.5')
  await down(550, y)
  await up(550, y)
  await next()
  const pos = await value()
  assert.ok(Math.abs(pos - 4.6) < .002)
  await key('ArrowRight')
  await next()
  const moved = await value()
  assert.ok(Math.abs(moved - pos - .05) < 1e-5)
  const marker = await mark()
  const raw = render(score(1))
  const index = Math.round(moved * rate)
  const heading = () => read('document.querySelector("#time").textContent')
  await tap('#inspect')
  await settled()
  assert.ok(distance(marker, await mark()) < .01)
  assert.ok((await heading()).startsWith('Sample ' + index))
  await key('ArrowRight')
  await next()
  assert.equal(Math.round(await value() * rate), index + 1)
  const current = await heading()
  assert.ok(
    current.includes('L ' + raw.left[index + 1].toFixed(3)) &&
      current.includes('R ' + raw.right[index + 1].toFixed(3)),
  )
  const after = await mark()
  assert.ok(after[0] - marker[0] > 5, 'adjacent samples still overlap')
  await down(marker[0], y)
  await up(marker[0], y)
  await next()
  assert.equal(await value(), moved)
  await key('ArrowLeft')
  await next()
  await key('Escape')
  await settled()
  assert.equal(await value(), moved)
  assert.ok(distance(marker, await mark()) < .01)
  await tap('#clips button:nth-child(2)')
  await settled()
  assert.equal(await value(), 2.2)
  await key('Escape')
  await settled()
  assert.equal(await value(), moved)
  await trace([130, 200], [940, 520])
  await settled()
  assert.equal(await value(), moved)
  const first = await mark()
  await read('globalThis.historyOfMarks.length=0')
  await trace([130, 510], [930, 205])
  await settled()
  const second = await mark()
  const gap = distance(first, second)
  const steps = await read('globalThis.historyOfMarks')
  const biggest = Math.max(...steps.slice(1).map((p, i) => distance(steps[i], p)))
  console.log('redraw', gap, 'largest step', biggest, 'frames', steps.length)
  assert.ok(gap > 100 && biggest < gap * .4, 'new trace snapped')
  await size(390, 844)
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
  })
  await next()
  const saved = await mark()
  await tap('#loop')
  await settled()
  assert.equal(await value(), moved)
  await tap('#draw')
  await settled()
  await key('Escape')
  await next()
  assert.ok(distance(saved, await mark()) < .01, 'custom axis was lost')
  assert.equal(await read(main + '.dataset.drawing'), 'false')
  await tap('#draw')
  await key('ArrowRight')
  await key('ArrowUp')
  await key('Enter')
  await settled()
  assert.equal(await read(main + '.dataset.view'), 'draw')
  await tap('#clips button:nth-child(3)')
  await settled()
  await tap('#inspect')
  await settled()
  await read('document.querySelector("main").focus()')
  await key('End')
  await next()
  assert.ok((await heading()).startsWith('Sample 177599'), await heading())
  await key('Escape')
  await settled()
  await tap('#play')
  await until('globalThis.recorded===220800 && Number(' + main + '.ariaValueNow)>' + moved)
  await tap('#play')
  await next()
  const paused = await value()
  assert.ok(paused > moved && paused < 7.4)
  await tap('#line')
  await settled()
  assert.equal(await value(), paused)
  await key('Escape')
  await settled()
  assert.equal(await value(), moved)
  await size(320, 568)
  await next()
  assert.ok(
    await read(
      'document.documentElement.scrollWidth===320 && document.documentElement.scrollHeight===568',
    ),
  )
  await next()
  const before = await read('historyOfMarks.length')
  await next()
  assert.equal(await read('historyOfMarks.length'), before)
  assert.deepEqual(errors, [])
  console.log(
    await read(main + '.dataset.backend'),
    'reversal, seek, focus, back, redraw, resize, reduced, keyboard, audio clock, idle OK',
  )
} finally {
  stop()
}
