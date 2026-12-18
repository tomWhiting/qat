// node ops-bench/examples/atoms/pack.mjs
// node ops-bench/examples/atoms/check.mjs /path/to/chrome-headless-shell
import assert from 'node:assert/strict'
import { chromium } from '../../tests/browser.mjs'
import { insert, slots, tau } from './rings.ts'
import { passage, stroke } from './scene.ts'

const line = stroke((f) => [f, 0], 2, 0)
const reverse = stroke((f) => [1 - f, 0], 2, 0)
const start = new Map([['x', line]])
assert.throws(() => passage(start, new Map([['y', line]])), /Missing/)
assert.deepEqual(passage(start, new Map([['x', reverse]]))(.5).get('x').points, reverse.points)

// Moving an off-centre grip must keep the grabbed point on the chosen bearing.
for (const grip of [-.5, -.25, 0, .25, .5]) {
  for (let i = 0; i < 36; i++) {
    const angle = i * tau / 36
    const ring = insert({ turn: -.3, ids: ['a', 'b', 'c'] }, 'd', angle, grip, 110, () => 20)
    const { mid, sweep } = slots(ring, 110, () => 20).get('d')
    assert(Math.abs(mid + grip * sweep - angle) < 1e-10)
  }
}
const { open, stop, send, read, navigate, until, errors } = chromium(process.argv[2])
const settled = () => until('document.querySelector("#field").dataset.moving==="false"')
const mid = (selector) =>
  read(
    `(()=>{const b=document.querySelector("${selector}").getBoundingClientRect();return [b.x+b.width/2,b.y+b.height/2]})()`,
  )
const mouse = (type, [x, y], buttons = 0) =>
  send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons, clickCount: 1 })
const press = async (selector) => {
  const at = await mid(selector)
  await mouse('mousePressed', at, 1)
  await mouse('mouseReleased', at)
}
const key = async (key) => {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code: key })
  }
}
const check = async (owner, view = 'crew') => {
  await settled()
  assert.deepEqual(
    await read(
      `[field.dataset.view, document.getElementById('cue-2')===window.original,window.original.ariaPressed,caption.value,caption.selectionStart,caption.selectionEnd,caption.selectionDirection,where.textContent,document.querySelectorAll('.tracks').length]`,
    ),
    [view, true, 'true', 'Kit', 0, 2, 'backward', owner + ' · 25 min', 1],
  )
}
try {
  await open()
  await navigate('Page.navigate', {
    url: new URL('../../../target/atoms/index.html', import.meta.url).href,
  })
  await settled()
  await read(
    `window.original=document.getElementById("cue-2");caption.focus();caption.select();true`,
  )
  await send('Input.insertText', { text: 'Kit' })
  await read("caption.setSelectionRange(0,2,'backward');true")
  await check('Stage')
  const near = (a, b) =>
    assert(Math.hypot(a[0] - b[0], a[1] - b[1]) < 1, 'missed intended location')
  const stage = '.hub:first-child .grip'
  const originalCenter = await mid(stage)
  const before = await mid('#cue-2 .pin')
  const shifted = ([x, y]) => [x + 50, y - 48]
  const reposition = async (cancel) => {
    const p = await mid(stage), to = shifted(p)
    await mouse('mousePressed', p, 1)
    await mouse('mouseMoved', to, 1)
    if (cancel) await key('Escape')
    await mouse('mouseReleased', to)
    await check('Stage')
  }
  await reposition(true)
  near(originalCenter, await mid(stage))
  await reposition(false)
  near(shifted(before), await mid('#cue-2 .pin'))
  await press('#time')
  await until(
    `field.dataset.moving==="true" && Math.abs(document.querySelector('#cue-2 .pin').getBoundingClientRect().x - ${
      shifted(before)[0]
    })>12`,
  )
  await press('#crew')
  await check('Stage')
  const radius = await read('Number(document.querySelector(".tracks circle").getAttribute("r"))')
  const to = (await mid('.hub:nth-child(2) .grip')).map((v) => v - radius / Math.sqrt(2))
  const drag = async (cancel) => {
    const from = await mid('#cue-2 .pin')
    await mouse('mousePressed', from, 1)
    await mouse('mouseMoved', to, 1)
    assert.equal(await read("!!document.querySelector('.offered')"), true)
    await settled()
    near(to, await mid('#cue-2 .pin'))
    assert.match(await read('where.textContent'), /Stage/)
    if (cancel) await key('Escape')
    await mouse('mouseReleased', to)
  }
  await drag(true)
  await check('Stage')
  near(shifted(before), await mid('#cue-2 .pin'))
  await drag(false)
  await check('Booth')
  near(to, await mid('#cue-2 .pin'))
  await press('#v1')
  await check('Booth')
  assert.equal(await read('field.dataset.version'), '1')
  assert((await mid('#cue-2 .pin'))[0] > to[0] + 50, 'V1 should expose the original repositioning')
  await press('#v2')
  await check('Booth')
  near(shifted(originalCenter), await mid(stage))
  near(to, await mid('#cue-2 .pin'))
  await press('#time')
  await check('Booth', 'time')
  await press('#fold')
  await settled()
  assert.equal(await read('seed.hidden'), false)
  await press('#seed')
  await check('Booth', 'time')
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
  })
  for (const [width, height] of [[390, 844], [320, 568]]) {
    await send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    })
    await until('innerWidth===' + width)
    for (const view of ['crew', 'time']) {
      await press('#' + view)
      await check('Booth', view)
      assert.deepEqual(
        await read(
          `Array.from(document.querySelectorAll('.item text,.node,.total')).flatMap(t=>{const r=t.getBoundingClientRect();return r.left>=0&&r.right<=innerWidth?[]:[[t.textContent,r.left,r.right,innerWidth,field.dataset.view]]})`,
        ),
        [],
      )
    }
  }
  await press('#crew')
  await settled()
  const smallCenter = await mid(stage)
  await read("document.querySelector('.hub').focus();true")
  await key('ArrowRight')
  near(await mid(stage), [smallCenter[0] + 12, smallCenter[1]])
  await key('Home')
  near(await mid(stage), smallCenter)
  await press('#time')
  await settled()
  await press('#handoff')
  await check('Stage', 'time')
  await read('window.original.focus();true')
  await key('ArrowRight')
  assert.equal(await read('document.activeElement.id'), 'cue-3')
  await key('Enter')
  assert.equal(await read('document.activeElement.id'), 'caption')
  assert.deepEqual(errors, [])
  console.log(
    'Passed identity, reversal, drag cancellation and handoff, fold, compact layouts, reduced motion and keyboard editing',
  )
} finally {
  stop()
}
