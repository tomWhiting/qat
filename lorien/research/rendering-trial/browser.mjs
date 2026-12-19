import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { observe } from '../../tests/observe.mjs'
import { chromium } from './target/browser-driver.mjs'
const { open, navigate, send, read, until, errors, stop } = chromium(
  process.argv[2] || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
)
const key = async (key, windowsVirtualKeyCode) => {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, windowsVirtualKeyCode })
  }
}
async function press(x, y) {
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
  }
}
const lines = process.argv.includes('--lines')
const canvas = 'document.querySelector("canvas")'
async function snapshot(name) {
  const { data } = await send('Page.captureScreenshot', { format: 'png' })
  writeFileSync('target/' + name + '.png', Buffer.from(data, 'base64'))
  return data
}
async function settle(n, t) {
  await until(canvas + '.dataset.state==="' + n + '"&&' + canvas + '.dataset.phase==="' + t + '"')
  await read('submissions.onSubmittedWorkDone().then(()=>true)')
}
try {
  await open()
  await observe(send)
  // Only the deterministic reversal pauses the application's frame clock.
  await send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
 const realFrame=window.requestAnimationFrame.bind(window)
 const origin=performance.now.bind(performance)
 window.draws=0
 window.pending=null
 window.manual=false
 window.requestAnimationFrame=fn=>{
   if(fn.name!=='present')return realFrame(fn)
   if(window.manual){window.pending=fn;return 1}
   return realFrame(t=>{window.draws++;fn(t)})
 }
 performance.now=()=>window.manual?window.clock:origin()
 window.advance=dt=>{
   const fn=window.pending
   if(!fn)throw Error('no pending draw')
   window.pending=null;window.clock+=dt;fn(window.clock)
 }
 window.bufferBytes=0
 window.prefix=0
 window.maxUpload=0
 if(window.GPUQueue){
   const old=GPUQueue.prototype.writeBuffer
   GPUQueue.prototype.writeBuffer=function(buffer,offset,data,at=0,size){
     const n=(size??((data.length??data.byteLength)-at))*(data.BYTES_PER_ELEMENT??1)
     if(offset+n>buffer.size)throw Error('buffer overrun')
     window.prefix+=n
     return old.apply(this,arguments)
   }
   const submit=GPUQueue.prototype.submit
   GPUQueue.prototype.submit=function(...args){
     window.maxUpload=Math.max(window.maxUpload,window.prefix)
     window.prefix=0
     return submit.apply(this,args)
   }
 }
 if(window.GPUDevice){
   const create=GPUDevice.prototype.createBuffer
   GPUDevice.prototype.createBuffer=function(d){
     const b=create.call(this,d)
     window.bufferBytes+=b.size
     return b
   }
 }
 `,
  })
  for (const [width, height] of [[390, 640], [1280, 720]]) {
    await send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      mobile: false,
      deviceScaleFactor: 1,
    })
    await send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }],
    })
    await navigate('Page.navigate', {
      url: new URL(lines ? './target/lines.html' : './target/playback.html', import.meta.url).href +
        '?w=' + width,
    })
    await until(canvas + '.dataset.state||document.querySelector("output")?.textContent')
    assert.equal(await read('document.querySelector("output").textContent'), '')
    await settle(-4, 0)
    const first = await read('performance.now()')
    if (lines) {
      await snapshot('lines-' + width + '-start')
      const gap = Math.min(height * .135, 91)
      // Compare with keyboard focus on both sides of Escape.
      await key('Tab', 9)
      await read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
      const patch = async (x, y) =>
        (await send('Page.captureScreenshot', {
          format: 'png',
          clip: { x: Math.round(x) - 5, y: Math.round(y) - 5, width: 10, height: 10, scale: 1 },
        })).data
      const drag = async (x, y, dx, dy, cancel) => {
        const stop = await patch(x, y)
        const before = await snapshot('lines-' + width + '-before')
        await send('Input.dispatchMouseEvent', {
          type: 'mousePressed',
          button: 'left',
          buttons: 1,
          clickCount: 1,
          x,
          y,
        })
        await send('Input.dispatchMouseEvent', {
          type: 'mouseMoved',
          button: 'left',
          buttons: 1,
          x: x + dx,
          y: y + dy,
        })
        await read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
        const held = await snapshot('lines-' + width + '-drag')
        assert.notEqual(held === before, true, 'grabbed stop stayed still')
        assert.equal(await patch(x + dx, y + dy) === stop, true, 'stop left the pointer')
        if (cancel) await key('Escape', 27)
        await send('Input.dispatchMouseEvent', {
          type: 'mouseReleased',
          button: 'left',
          clickCount: 1,
          x: x + dx,
          y: y + dy,
        })
        return before
      }
      const before = await drag(width / 2, height / 2 - gap, 37, 31, true)
      await settle(-4, 0)
      await read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
      assert.equal(
        await snapshot('lines-' + width + '-cancel') === before,
        true,
        'cancel lost the original view',
      )
      await drag(width / 2, height / 2 - gap, 53, 68, false)
      await settle(-4, 0)
      await press(width / 2 + 53, height / 2 - gap + 68)
      await settle(2, 1)
      await key('Home', 36)
      await read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
      await settle(2, 1)
      assert.match(await read(canvas + '.ariaValueText'), /Express.*Park.*08:06/)
      const shot = await snapshot('lines-' + width + '-express')
      await read('window.clock=1000;window.manual=true')
      await key('Escape', 27)
      await read('advance(200)')
      await settle(-2, .5)
      const half = await snapshot('lines-' + width + '-half')
      assert.notEqual(half, shot)
      await key('Enter', 13)
      await read('advance(0)')
      await settle(2, .5)
      assert.equal(await snapshot('lines-' + width + '-reverse'), half)
      await read('advance(200);window.manual=false')
      await settle(2, 1)
      await key('ArrowRight', 39)
      await settle(3, 1)
      await key('Escape', 27)
      await settle(-2, 0)
      await send('Input.dispatchMouseEvent', {
        type: 'mouseWheel',
        x: width / 2,
        y: height / 2 + gap,
        deltaY: -100,
        deltaX: 0,
      })
      await until(canvas + '.dataset.phase==="-1"')
      assert.match(await read(canvas + '.ariaValueText'), /Local/)
      await snapshot('lines-' + width + '-local')
      await key('Escape', 27)
      await until(canvas + '.dataset.phase==="0"')
    } else {
      await snapshot(width + '-start')
      await press(width / 2, height / 2)
      await settle(4, 1)
      // Block 2, independently calculated from its 6.8 ms reading.
      await press(width * .226, height * .5629)
      await settle(2, 1)
      const name = await read(canvas + '.ariaValueText')
      assert.match(name, /Block 2.*6\.8 ms/)
      // Compare like with like. Move into keyboard focus and back to the same sample.
      await key('ArrowRight', 39)
      await settle(3, 1)
      await key('ArrowLeft', 37)
      await settle(2, 1)
      const selected = await snapshot(width + '-selected')
      await read('window.clock=1000;window.manual=true')
      await key('Escape', 27)
      await read('advance(200)')
      await settle(-2, .5)
      const halfway = await snapshot(width + '-half')
      assert.notEqual(halfway, selected)
      await key('Enter', 13)
      await read('advance(0)')
      await settle(2, .5)
      assert.equal(
        (await snapshot(width + '-reverse')) === halfway,
        true,
        'reversal changed the submitted image',
      )
      await read('advance(200);window.manual=false')
      await settle(2, 1)
      assert.equal(
        (await snapshot(width + '-returned')) === selected,
        true,
        'return changed the reading',
      )
      await key('ArrowRight', 39)
      await settle(3, 1)
      assert.match(await read(canvas + '.ariaValueText'), /Block 3.*6\.4 ms/)
    }
    const idle = await read('[draws,evidence.frames]')
    await read(
      'new Promise(resolve=>{let n=10;function tick(){if(--n)requestAnimationFrame(tick);else resolve(true)}requestAnimationFrame(tick)})',
    )
    assert.deepEqual(await read('[draws,evidence.frames]'), idle)
    const result = await read('evidence')
    assert.deepEqual(result.contexts, ['webgpu'])
    assert.equal(result.paper, 0)
    for (const k of ['strings', 'ink', 'fills']) assert.equal(result[k], result.frames)
    assert(result.frames >= 7)
    assert.deepEqual(result.errors, [])
    assert.deepEqual(errors, [])
    const maxUpload = await read('maxUpload')
    assert(maxUpload > 0 && maxUpload <= 16 + 512 * 32 + 260 * 60 + 64 * 48)
    console.log({
      width,
      height,
      first,
      bytes: await read('bufferBytes'),
      maxUpload,
      idle: 0,
      ...result,
    })
    if (width === 1280) {
      await read('loseDevice()')
      await until('document.querySelector("output").textContent.includes("WebGPU unavailable")')
      assert.deepEqual(await read('evidence.contexts'), ['webgpu'])
    }
  }
} finally {
  try {
    await send('Browser.close')
  } finally {
    stop()
  }
}
