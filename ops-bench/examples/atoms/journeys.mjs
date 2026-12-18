import assert from 'node:assert/strict'
import { chromium } from '../../tests/browser.mjs'

const { open, stop, send, read, navigate, until, errors } = chromium(process.argv[2])
const ready = () =>
  until('!study.busy() && document.querySelector("#metro:not([hidden]):not([inert])")')
const key = async (key) => {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code: key })
  }
}
const mid = (selector) =>
  read(
    `(()=>{const r=document.querySelector('${selector}').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`,
  )
async function click(selector) {
  const [x, y] = await mid(selector)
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
const event = () => read('document.querySelector("#metro .strip input").ariaValueText')
const here = () => read('study.here().at(-1)')
try {
  await open()
  const reduced = process.argv.includes('--reduced')
  if (reduced) {
    await send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
    })
  }
  await navigate('Page.navigate', {
    url: new URL('../../../target/atoms/liminal.html#metro', import.meta.url).href,
  })
  await ready()
  assert.equal(await here(), 'nova/talks')
  assert.equal(await event(), '09:11 · nova to astra · 1 of 57')
  if (!reduced) {
    const [x] = await mid('.car')
    await until(`document.querySelector('.car').getBoundingClientRect().x>${x + 40}`)
    assert.equal(await event(), '09:11 · nova to astra · 1 of 57')
  } else {assert.equal(
      await read('document.querySelector(".play").ariaLabel'),
      'Play messages in order',
    )}
  await click('.stop')
  assert.equal(await event(), '09:11 · nova to astra · 1 of 16')
  assert.equal(await read('document.querySelectorAll("#metro .work button").length'), 2)
  await click('.car')
  await until('!study.busy()')
  assert.equal(await here(), 'talk:nova~astra/0')
  await key('Escape')
  await ready()
  assert(await read('document.activeElement.classList.contains("car")'))
  await until('!document.querySelector(".work").getAnimations().length')
  await click('#metro .work button')
  await until('!study.busy()')
  assert.equal(await here(), 't-lines')
  await key('Escape')
  await ready()
  assert.equal(await event(), '09:11 · nova to astra · 1 of 16')
  assert(await read('document.activeElement.closest(".work") !== null'))
  await click('.strip input')
  assert(await read('document.activeElement.matches(".strip input")'))
  await key('Home')
  await key('ArrowRight')
  await until('document.querySelector("#metro .strip input").value==="1"')
  assert.match(await event(), /astra to nova · 2 of 16/)
  await until('new DOMMatrix(getComputedStyle(document.querySelector(".car")).transform).a<0')
  await key('Enter')
  await until('!study.busy()')
  assert.equal(await here(), 'talk:nova~astra/1')
  await key('Escape')
  await ready()
  const before = await event()
  for (const [width, height] of [[390, 844], [320, 568]]) {
    await send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    })
    await until(
      'document.querySelector("#metro").dataset.layout==="' + width + ':' + height + '"',
    )
    await ready()
    assert.equal(await event(), before)
    assert.deepEqual(
      await read(
        'Array.from(document.querySelectorAll("#metro button")).filter(el=>{const b=el.getBoundingClientRect();return !(b.left>=0 && b.right<=innerWidth && b.bottom<=innerHeight&&el.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2)))}).map(el=>[el.className,el.textContent,innerWidth])',
      ),
      [],
    )
  }
  await click('.centre')
  assert.match(await event(), /astra to nova · \d+ of 57/)
  assert.equal(await read('document.querySelectorAll("#metro .work button").length'), 0)
  assert.deepEqual(errors, [])
  console.log(
    'Passed · ' + (reduced ? 'reduced' : 'moving') +
      ' · message, shared work, direction, return and reach',
  )
} finally {
  stop()
}
