// After pack.mjs, run with the headless shell path as the only argument.
import assert from 'node:assert/strict'
import { chromium } from '../../tests/browser.mjs'
const { open, stop, send, read, navigate, until, errors } = chromium(process.argv[2])
const settled = () => until("field.dataset.moving==='false'")
const at = (selector) =>
  read(
    `(()=>{const b=document.querySelector('${selector}').getBoundingClientRect();return [b.x+b.width/2,b.y+b.height/2]})()`,
  )
async function press(selector) {
  const [x, y] = await at(selector)
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', {
      type,
      x,
      y,
      button: 'left',
      buttons: type === 'mousePressed' ? 1 : 0,
      clickCount: 1,
    })
  }
}
async function key(key) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code: key })
  }
}
async function check(level) {
  await settled()
  assert.equal(await read('field.dataset.level'), level)
  assert.equal(await read("document.querySelectorAll('.tracks').length"), 1)
}
const hub = '.hub:first-child .grip', cue = '#cue-2 .pin'
try {
  await open()
  await navigate('Page.navigate', {
    url: new URL('../../../target/atoms/index.html#dot', import.meta.url).href,
  })
  await settled()
  await press('#seed')
  await check('wide')
  const point = await at(cue)
  const [x, y] = await at(hub)
  const wheel = async (deltaY) => {
    await send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaY, deltaX: 0 })
  }
  await wheel(-90)
  await until("field.dataset.level==='inside'")
  await check('inside')
  await press(cue)
  await check('cue')
  assert.equal(await read('heading.textContent'), 'Drums')
  assert.equal(await read("document.activeElement===document.querySelector('.phase input')"), true)
  await read('document.activeElement.select();true')
  await send('Input.insertText', { text: 'Listen for rattle' })
  await press('.phase button')
  assert.equal(await read('document.querySelector(".phase button").ariaPressed'), 'true')
  await press('#before')
  await check('cue')
  assert.equal(await read('heading.textContent'), 'Room tone')
  assert.equal(await read('trail.textContent'), 'Booth')
  await press('#next')
  await check('cue')
  assert.equal(await read('trail.textContent'), 'Stage')
  await key('Escape')
  await check('inside')
  assert.equal(await read('document.activeElement.id'), 'cue-2')
  await wheel(90)
  await until("field.dataset.level==='wide'")
  await check('wide')
  assert.deepEqual(await at(cue), point)
  assert.equal(
    await read("document.querySelector('#cue-2').ariaLabel.includes('1 of 3 complete')"),
    true,
  )
  await press(hub)
  await until("field.dataset.level==='inside'&&field.dataset.moving==='true'")
  await key('Escape')
  await check('wide')
  assert.deepEqual(await at(cue), point)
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
      "document.querySelector('.tracks circle').r.baseVal.value<" + (width === 390 ? 110 : 80),
    )
    await press(hub)
    await check('inside')
    await press(hub)
    await check('cue')
    assert.equal(await read('document.querySelector(".phase input").value'), 'Listen for rattle')
    assert.equal(await read('document.querySelector(".phase button").ariaPressed'), 'true')
    assert(
      await read(
        "Array.from(document.querySelectorAll('.phase input,.phase button,#along button,#editions button,nav button')).every(el=>{const b=el.getBoundingClientRect();return el.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2))})",
      ),
    )
    await press('#trail')
    await check('inside')
    await press('#trail')
    await check('wide')
  }
  await press('#time')
  await check('wide')
  await press(cue)
  await check('cue')
  await key('Escape')
  await check('wide')
  assert.equal(await read('field.dataset.view'), 'time')
  await press('#v2')
  await press('#crew')
  await press(hub)
  await check('wide')
  await press('#v3')
  await press(cue)
  await check('cue')
  assert.equal(await read('document.querySelector(".phase input").value'), 'Listen for rattle')
  assert.deepEqual(errors, [])
  console.log(
    'Passed wheel, unfolding, edit, other crew, return, interruption, reduced motion, narrow hit tests, Time and versions',
  )
} finally {
  stop()
}
