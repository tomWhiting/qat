import assert from 'node:assert/strict'
import { chromium } from '../../tests/browser.mjs'
const { open, stop, send, read, navigate, errors, until } = chromium(process.argv[2])
const settle = () => until('field.dataset.moving==="false"')
const mid = (selector) =>
  read(
    `(()=>{const r=document.querySelector('${selector}').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`,
  )
const mouse = async (type, [x, y]) =>
  await send('Input.dispatchMouseEvent', {
    type,
    x,
    y,
    button: 'left',
    buttons: type === 'mouseReleased' ? 0 : 1,
    clickCount: 1,
  })
async function press(selector) {
  const p = await mid(selector)
  await mouse('mousePressed', p)
  await mouse('mouseReleased', p)
}
const drums = '#cue-2 .pin', bass = '#cue-3 .pin'
const same = (a, b) => assert(Math.hypot(a[0] - b[0], a[1] - b[1]) < .5, JSON.stringify([a, b]))
const note = () =>
  read(
    '[caption.value,document.querySelector(".phase input").value,document.querySelector(".phase input").selectionStart,document.querySelector(".phase input").selectionEnd,document.querySelector(".phase input").selectionDirection]',
  )
const lines = () =>
  read(
    `Array.from(document.querySelectorAll('#sheet .phase'),el=>{const b=el.getBoundingClientRect();return [b.x,b.y,b.width,b.height]})`,
  )
const circumference = () =>
  read(
    `(()=>{const {x,y,width,height}=document.querySelector('.tracks circle').getBoundingClientRect();return Array.from(document.querySelectorAll('.item:not(.pocket) .pin'),el=>{const r=el.getBoundingClientRect();return Math.hypot(2*(r.x+r.width/2-x)/width-1,2*(r.y+r.height/2-y)/height-1)})})()`,
  )
try {
  await open()
  await navigate('Page.navigate', {
    url: new URL('../../../target/atoms/index.html', import.meta.url).href,
  })
  await settle()
  await press(bass)
  await settle()
  assert.equal(await read('field.dataset.version'), '5')
  assert.equal((await note())[0], 'Bass')
  await read('const line=document.querySelector(".phase input");line.focus();line.select();true')
  await send('Input.insertText', { text: 'Cabinet gain' })
  await read('line.setSelectionRange(2,7,"backward");true')
  const stored = ['Bass', 'Cabinet gain', 2, 7, 'backward']
  assert.deepEqual(await note(), stored)
  const top = await mid(bass), initial = await lines()
  await press('#before')
  await until(
    'field.dataset.moving==="true"&&Math.abs(document.querySelector("#cue-3 .pin").getBoundingClientRect().x-innerWidth/2)>32',
  )
  assert.deepEqual(await lines(), initial)
  const distances = await circumference()
  assert.equal(distances.length, 6)
  for (const d of distances) assert(Math.abs(d - 1) < .001)
  assert(await read('!!document.querySelector(".leaving")'))
  await press('#next')
  await settle()
  assert.deepEqual(await note(), stored)
  assert.equal(await read("document.querySelectorAll('.leaving').length"), 0)
  same(top, await mid(bass))
  for (const cancel of [true, false]) {
    const from = await mid(drums)
    await mouse('mousePressed', from)
    await mouse('mouseMoved', top)
    same(top, await mid(drums))
    assert.deepEqual(await note(), stored)
    if (cancel) {
      for (const type of ['keyDown', 'keyUp']) {
        await send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape' })
      }
    }
    await mouse('mouseReleased', top)
    await settle()
    same(top, await mid(cancel ? bass : drums))
    assert.equal((await note())[0], cancel ? 'Bass' : 'Drums')
    assert.deepEqual(await lines(), initial)
  }
  await press(bass)
  await settle()
  assert.deepEqual(await note(), stored)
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
    await until(
      'innerWidth===' + width +
        ' && Math.abs(document.querySelector("#cue-3 .pin").getBoundingClientRect().x+5-innerWidth/2)<1',
    )
    const start = await mid(bass)
    await press('#before')
    await settle()
    same(start, await mid(drums))
    assert.equal((await note())[0], 'Drums')
    assert(
      await read(
        'Array.from(document.querySelectorAll(".item:not(.pocket) text")).every(el=>{const r=el.getBoundingClientRect();return r.left>=0 && r.right<=innerWidth})',
      ),
    )
    await press('#next')
    await settle()
    assert.deepEqual(await note(), stored)
  }
  assert.deepEqual(errors, [])
  console.log(
    'Bass to Drums keeps the rows and six points on the rim. Reversal, drag, cancel, backward selection and both narrow widths passed.',
  )
} finally {
  stop()
}
