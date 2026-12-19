// Exercise the packed page and observe the slider, including on GPU loss.
import assert from 'node:assert/strict'
import { pathToFileURL } from 'node:url'
import { chromium } from '../../ops-bench/tests/browser.mjs'
const { open, send, read, navigate, until, errors, stop } = chromium(process.argv[2])
const renderer = process.argv[3] ?? 'canvas'
assert(['canvas', 'webgpu'].includes(renderer))
const url = pathToFileURL('target/ribbon.html').href
const frames = () =>
  read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
const grip = () =>
  read(`(()=>{
 const node=document.querySelector('#bend'), r=node.getBoundingClientRect()
 return {x:r.x+22,y:r.y+22,value:+node.ariaValueNow,focused:node===document.activeElement}
})()`)
const value = async (v) => {
  await until('+document.querySelector("#bend").ariaValueNow===' + v)
  await frames()
}
const mouse = (type, x, y) =>
  send('Input.dispatchMouseEvent', {
    type,
    button: 'left',
    x,
    y,
    buttons: type === 'mouseReleased' ? 0 : 1,
    clickCount: 1,
  })
const touch = (type, x, y) =>
  send('Input.dispatchTouchEvent', { type, touchPoints: x === undefined ? [] : [{ x, y, id: 1 }] })
async function key(key, code, modifiers = 0) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', {
      type,
      key,
      modifiers,
      code: key === 'r' ? 'KeyR' : key === '0' ? 'Digit0' : key,
      windowsVirtualKeyCode: code,
    })
  }
}
const screen = async (width, height) => {
  await send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await frames()
}
try {
  await open()
  if (renderer === 'webgpu') {
    await send('Page.addScriptToEvaluateOnNewDocument', {
      source: `
 const request=GPUAdapter.prototype.requestDevice
 GPUAdapter.prototype.requestDevice=async function(...args){
   return window.ribbonDevice=await request.apply(this,args)
 }`,
    })
  } else {
    await send('Page.addScriptToEvaluateOnNewDocument', {
      source: 'Object.defineProperty(navigator,"gpu",{value:undefined})',
    })
  }
  await screen(1080, 680)
  await navigate('Page.navigate', { url })
  await until('document.querySelector("section")?.dataset.renderer==="' + renderer + '"')
  await frames()
  const start = await grip()
  assert.equal(start.value, 72)
  const primary = () => read('document.querySelector("button").textContent')
  assert.equal(await primary(), 'Straighten')
  assert.match(
    await read('document.querySelector("#bend").getAttribute("aria-description")'),
    /Escape/,
  )
  const { x, y } = start
  await mouse('mousePressed', x + 5, y + 6)
  await mouse('mouseMoved', x + 5, y + 116)
  await frames()
  const moved = await grip()
  assert(Math.abs(moved.y - y - 110) < 1 && moved.focused)
  await key('Escape', 27)
  await mouse('mouseReleased', x + 5, y + 116)
  await value(72)
  assert.deepEqual(await grip(), { ...start, focused: true })
  await key('ArrowDown', 40)
  await value(67)
  await read('document.querySelector("button").click()')
  await until('+document.querySelector("#bend").ariaValueNow<60')
  await read('document.querySelector("button").click()')
  await until('+document.querySelector("#bend").ariaValueNow>=67')
  await frames()
  assert.equal((await grip()).value, 67, 'Restore should return to the edited bend')
  await read('document.querySelector("button").click()')
  await value(0)
  assert.equal((await grip()).y, 312)
  assert.equal(await primary(), 'Restore bend')
  assert.match(
    await read('document.querySelector("button").getAttribute("aria-description")'),
    /last bend/,
  )
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
  })
  await screen(390, 740)
  await send('Emulation.setTouchEmulationEnabled', { enabled: true })
  const flat = await grip()
  assert.equal(flat.x, 195)
  await touch('touchStart', flat.x, flat.y)
  await touch('touchMove', flat.x - 70, flat.y)
  await frames()
  assert(Math.abs((await grip()).x - flat.x + 70) < 1)
  await touch('touchCancel')
  await value(0)
  await key('r', 82)
  await value(67)
  await key('ArrowUp', 38, 8)
  await value(68)
  await key('r', 82)
  assert.equal((await grip()).value, 68)
  await key('0', 48)
  await value(0)
  await key('0', 48)
  assert.equal(await primary(), 'Restore bend')
  await touch('touchStart', flat.x, flat.y)
  await touch('touchMove', flat.x + 60, flat.y)
  await touch('touchEnd')
  await frames()
  const kept = await grip()
  assert(kept.focused && Math.abs(kept.x - flat.x - 60) < 1)
  await key('0', 48)
  await value(0)
  await key('r', 82)
  await value(kept.value)
  assert.deepEqual(await grip(), kept)
  if (renderer === 'webgpu') {
    await read('window.ribbonDevice.destroy()')
    await until('document.querySelector("section").dataset.renderer==="canvas"')
    assert.deepEqual(await grip(), kept)
  }
  await key('ArrowRight', 39)
  await value(kept.value + 5)
  assert(
    await read(`(()=>{
   const ctx=document.querySelector('canvas').getContext('2d')
   return ctx.getImageData(0,0,390,684).data.some(x=>x>0)
 })()`),
  )
  assert(
    await read(`new Promise(r=>{
   const obs=new MutationObserver(()=>{obs.disconnect();r(false)})
   obs.observe(document.querySelector('main'),{attributes:true,childList:true,subtree:true})
   requestAnimationFrame(()=>requestAnimationFrame(()=>{obs.disconnect();r(true)}))
 })`),
  )
  assert.deepEqual(errors, [])
  console.log(
    renderer,
    'mouse capture, cancel, keys, reverse, flat, reduced touch, touch cancel, idle DOM, loss exercised:',
    renderer === 'webgpu',
  )
} finally {
  stop()
}
