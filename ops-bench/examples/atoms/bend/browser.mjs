import assert from 'node:assert/strict'
import { chromium } from '../../../tests/browser.mjs'

const { open, navigate, send, read, until, stop, errors } = chromium(process.argv[2])
const size = async (width, height) => {
  await send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await read('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
}
const range = 'document.querySelector("input").valueAsNumber'
const press = async (key) => {
  for (const type of ['keyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key })
}
const mouse = (type, x, y) =>
  send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
async function tap(selector) {
  const [x, y, hit] = await read(
    '(()=>{const e=document.querySelector(' + JSON.stringify(selector) +
      '),r=e.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;return [x,y,e.contains(document.elementFromPoint(x,y))]})()',
  )
  assert.ok(hit, selector)
  await mouse('mousePressed', x, y)
  await mouse('mouseReleased', x, y)
}
async function reduced(on) {
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: on ? 'reduce' : 'no-preference' }],
  })
}
try {
  await open()
  if (!process.argv.includes('--gpu')) {
    await send('Page.addScriptToEvaluateOnNewDocument', {
      source: 'Object.defineProperty(navigator,"gpu",{value:undefined})',
    })
  }
  await navigate('Page.navigate', {
    url: new URL('../../../../target/atoms/index.html', import.meta.url).href,
  })
  await until('!document.querySelector("#v15").hidden')
  for (
    const w of [
      320,
      390,
      550,
      610,
      660,
      661,
      710,
      711,
      930,
      931,
      1100,
      1151,
      1280,
      1661,
      1751,
      1861,
    ]
  ) {
    await size(w, 780)
    assert.ok(
      await read(
        '(()=>{const a=document.querySelector("#editions").getBoundingClientRect(),b=document.querySelector("nav").getBoundingClientRect();return a.right<=innerWidth+.1&&a.left>=0&&(a.top>=b.bottom||a.left>=b.right)})()',
      ),
      'chooser ' + w,
    )
  }
  await size(390, 844)
  await tap('#v15')
  await until('document.querySelectorAll("#paper path").length===8')
  if (process.argv.includes('--gpu')) {
    await until('document.body.dataset.renderer==="webgpu"')
    await reduced(true)
    await until('document.querySelector("#play").ariaLabel==="Next step"')
    for (let i = 0; i < 8; i++) {
      await tap('#steps button:nth-of-type(' + (i + 1) + ')')
      assert.equal(await read(range), i)
      assert.ok(
        await read(
          'document.body.dataset.renderer==="webgpu" && document.querySelector("canvas").checkVisibility()',
        ),
      )
    }
    await press('Home')
    await tap('#backend')
    assert.equal(await read('document.body.dataset.renderer'), 'svg')
  } else {
    assert.ok(
      await read(
        'document.querySelector("#backend").disabled && document.body.dataset.renderer==="svg"',
      ),
    )
  }
  await reduced(false)
  await until('document.querySelector("#play").ariaLabel==="Play"')
  await read('globalThis.start=[...document.querySelectorAll("#paper path")];true')
  const snapshot = () => read('document.querySelector("#paper").innerHTML')
  const first = await snapshot()
  await tap('#play')
  await until(range + '>.25')
  await tap('#play')
  const halted = await read(range)
  assert.ok(halted < 1)
  await press('ArrowLeft')
  // The input rounds to a .001 step before the final frame. Require the
  // unrounded destination and the player to settle before comparing SVG.
  await until(
    range +
      '===0 && document.querySelector("#play").ariaLabel==="Play" && document.querySelector("input").ariaValueText==="Eight pieces of a circle"',
  )
  assert.equal(first, await snapshot())
  await mouse('mousePressed', 50, 300)
  await mouse('mouseMoved', 185, 300)
  await mouse('mouseReleased', 185, 300)
  assert.ok(await read(range + '>.45&&' + range + '<.65'))
  const midway = await snapshot()
  await tap('#blend')
  assert.notEqual(midway, await snapshot())
  await tap('#blend')
  assert.equal(midway, await snapshot())
  await reduced(true)
  await until('document.querySelector("#play").ariaLabel==="Next step"')
  for (const [i, n] of [8, 8, 8, 8, 10, 8, 1, 8].entries()) {
    await tap('#steps button:nth-of-type(' + (i + 1) + ')')
    assert.equal(await read(range), i)
    assert.equal(await read('document.querySelectorAll("#paper path").length'), n)
    if (i === 4) assert.ok(await read('start[5]===document.querySelectorAll("#paper path")[7]'))
    if (i === 6) {
      assert.ok(
        await read('document.querySelector("#paper path").isPointInStroke(new DOMPoint(0,0))'),
      )
    }
  }
  assert.equal(first, await snapshot())
  await size(320, 568)
  await press('Home')
  await tap('#play')
  assert.equal(await read(range), 1)
  for (const id of ['#blend', '#backend', '#guest', '#ink']) {
    const fits = await read(
      'document.querySelector("' + id + '").getBoundingClientRect().right<=innerWidth',
    )
    assert.ok(fits, id)
  }
  await tap('#ink')
  const path = 'document.querySelector("#paper path")'
  const data = () => read(path + '.getAttribute("d")')
  const sample = await data()
  assert.equal(sample.split('M').length, 4)
  assert.equal(await read(path + '.isPointInFill(new DOMPoint(0,0))'), false)
  assert.equal(await read(path + '.isPointInFill(new DOMPoint(-90,0))'), true)
  const [x, y] = await read(
    '(()=>{const r=document.querySelector("#paper").getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]})()',
  )
  await mouse('mousePressed', x - 40, y - 40)
  for (const [a, b] of [[30, -30], [40, 30], [-30, 40]]) await mouse('mouseMoved', x + a, y + b)
  await mouse('mouseReleased', x - 30, y + 40)
  const drawn = await data()
  assert.notEqual(sample, drawn)
  await press('End')
  assert.ok((await data()).length > drawn.length * 10)
  await press('Home')
  assert.equal(await data(), drawn)
  await tap('#blend')
  assert.equal(await data(), sample)
  await tap('#guest')
  const notes = await snapshot()
  await tap('#play')
  assert.notEqual(notes, await snapshot())
  assert.equal(await read('document.querySelectorAll("#paper clipPath").length'), 1)
  await press('Home')
  assert.equal(notes, await snapshot())
  await tap('#ring')
  assert.equal(await read(range), 1)
  assert.deepEqual(errors, [])
  console.log(
    'Chooser, pause, reverse, drag, blend, split, join, exact SVG return, freehand holes, zoom and Flight passed',
  )
} finally {
  stop()
}
