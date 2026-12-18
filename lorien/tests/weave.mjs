// Exercise the packed drawing using only the host's visible controls.
import assert from 'node:assert/strict'
import { pathToFileURL } from 'node:url'
import { chromium } from '../../ops-bench/tests/browser.mjs'
const { open, send, read, until, navigate, stop, errors } = chromium(process.argv[2])
const url = pathToFileURL('target/weave.html').href
const grips = () =>
  read(`[...document.querySelectorAll('[role=slider]')].map(e=>{
 const r=e.getBoundingClientRect()
 return {x:r.x+r.width/2,y:r.y+r.height/2,value:+e.ariaValueNow}
})`)
const frames = () =>
  read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
async function key(key, code) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode: code })
  }
}
const mouse = (type, { x, y }) =>
  send('Input.dispatchMouseEvent', {
    type,
    x,
    y,
    button: 'left',
    buttons: type === 'mouseReleased' ? 0 : 1,
    clickCount: 1,
  })
try {
  await open()
  for (const [width, height, reduced] of [[1080, 680, false], [390, 740, true], [320, 320, true]]) {
    await send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    })
    await send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: reduced ? 'reduce' : 'no-preference' }],
    })
    await navigate('Page.navigate', { url })
    await until('document.querySelector("#bend")?.ariaValueNow')
    await frames()
    const start = await grips()
    assert.deepEqual(start.map((p) => p.value), [62, 58, 54])
    const pixels = () => read('document.querySelector("canvas").toDataURL()')
    const first = await pixels()
    for (const [i, p] of start.entries()) {
      const to = { x: p.x - (i === 1 ? 0 : width * .09), y: p.y + (i === 1 ? height * .1 : 0) }
      await mouse('mousePressed', p)
      await mouse('mouseMoved', to)
      await frames()
      const now = await grips()
      assert.notEqual(now[i].value, p.value)
      assert.equal(await read('document.activeElement.id'), ['bend', 'branch', 'fork'][i])
      for (const j of [0, 1, 2]) {
        if (j !== i) assert.equal(now[j].value, start[j].value)
        if (j < i) assert.deepEqual(now[j], start[j])
        if (j > i) assert.notDeepEqual(now[j], start[j])
      }
      if (i === 0) {
        assert(Math.abs(now[0].x - to.x) < 1)
        await key('Escape', 27)
        await mouse('mouseReleased', to)
      } else {
        await mouse('mouseReleased', to)
        await frames()
        assert.deepEqual(await grips(), now)
        await read('document.querySelector("button").click()')
      }
      await until(
        'document.querySelector("#bend").ariaValueNow==="62" && document.querySelector("#branch").ariaValueNow==="58" && document.querySelector("#fork").ariaValueNow==="54"',
      )
      await frames()
      assert.deepEqual(await grips(), start)
      assert((await pixels()) === first, 'return changed the canvas')
    }
    await read('document.querySelector("#fork").focus()')
    await key('ArrowLeft', 37)
    await until('document.querySelector("#fork").ariaValueNow==="52"')
    await frames()
    assert.deepEqual((await grips()).slice(0, 2), start.slice(0, 2))
    assert.equal(await read('document.activeElement.id'), 'fork')
    // Move a parent with an edited descendant. Cancelling must return to
    // the edit, even when the pointer was picked up off centre.
    const edited = await pixels()
    const pickup = { x: start[0].x - 8, y: start[0].y + 5 }
    const away = { x: pickup.x + width * .08, y: pickup.y }
    await mouse('mousePressed', pickup)
    await mouse('mouseMoved', away)
    await frames()
    const moved = await grips()
    assert(Math.abs(moved[0].x - start[0].x - width * .08) < 1)
    assert.equal(moved[2].value, 52)
    await key('Escape', 27)
    await mouse('mouseReleased', away)
    await until('document.querySelector("#bend").ariaValueNow==="62"')
    await frames()
    assert((await pixels()) === edited, 'cancel erased the fork edit')
    assert(
      await read(`new Promise(resolve=>{
      const observer = new MutationObserver(()=>{observer.disconnect();resolve(false)})
      observer.observe(document.querySelector('section'),{attributes:true,subtree:true})
      requestAnimationFrame(()=>requestAnimationFrame(()=>{observer.disconnect();resolve(true)}))
    })`),
      'settled controls keep changing',
    )
    assert.deepEqual(errors, [])
    console.log({ width, height, reduced, drag: 4, cancel: 2, reset: 2, keyboard: 'fork 54 → 52' })
  }
} finally {
  stop()
}
