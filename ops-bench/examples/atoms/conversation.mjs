import assert from 'node:assert/strict'
import { chromium } from '../../tests/browser.mjs'
const { open, stop, read, send, until, navigate, errors } = chromium(process.argv[2])
const reduced = process.argv.includes('--reduced')
async function press(x, y) {
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', {
      type,
      x,
      y,
      buttons: type === 'mousePressed' ? 1 : 0,
      button: 'left',
      clickCount: 1,
    })
  }
}
async function mid(q) {
  return await read(
    `(()=>{const b=document.querySelector('${q}').getBoundingClientRect();return [b.x+b.width/2,b.y+b.height/2]})()`,
  )
}
async function click(q) {
  await press(...await mid(q))
}
async function key(key) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code: key })
  }
}
const depth = (level) => until('document.body.dataset.depth==="' + level + '"')
const tick = () =>
  read('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(true))))')
const item = () =>
  read('[track.value,track.ariaValueText,document.querySelector("#preview .copy").textContent]')
try {
  await open()
  if (reduced) {
    await send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
    })
  }
  await send('Emulation.setDeviceMetricsOverride', {
    width: 1260,
    height: 780,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await navigate('Page.navigate', {
    url: new URL('../../../target/atoms/space.html', import.meta.url).href,
  })
  await depth('atom')
  assert.equal(await read('track.max'), '15')
  await click('#track')
  await key('End')
  const original = await item()
  assert.equal(original[0], '15')
  await key('Enter')
  if (!reduced) {
    await depth('moving')
    await key('Escape')
    await depth('atom')
    assert.deepEqual(await item(), original)
    await click('#counter')
  }
  await depth('space')
  assert.deepEqual(
    await read(
      '[document.querySelector("article[aria-current]").dataset.id,document.querySelector("article[aria-current] span").textContent]',
    ),
    ['talk:nova~astra/15', original[2]],
  )
  const scroll = await read('letters.scrollTop')
  assert(scroll > 0)
  await key('Escape')
  await depth('atom')
  // Upper arc on the left ring is the 14-message conversation.
  const other = await read('document.querySelector(\'.peer[aria-label$="14 messages with nova"]\').firstChild.data')
  const [x, y] = await mid('.home')
  await press(x, y - 159)
  await tick()
  await depth('atom')
  assert.equal(await read('pair.textContent'), 'nova · ' + other)
  assert.equal(await read('track.max'), '13')
  await click('.peer[aria-label^="astra "]:not([hidden])')
  await tick()
  await depth('atom')
  assert.deepEqual(await item(), original)
  await click('#preview')
  await depth('space')
  assert.equal(await read('letters.scrollTop'), scroll)
  await key('Escape')
  await depth('atom')
  for (const [width, height] of [[390, 844], [320, 568]]) {
    await send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    })
    await tick()
    for (const label of ['ada', 'kit', 'astra']) {
      await click('.peer[aria-label^="' + label + ' "]:not([hidden])')
      await tick()
      await depth('atom')
      assert.equal(await read('pair.textContent'), 'nova · ' + label)
      assert.deepEqual(
        await read(
          'Array.from(document.querySelectorAll("button:not([hidden]),#track")).filter(el=>!el.closest("[hidden]")).filter(el=>{const b=el.getBoundingClientRect();return b.x<0||b.right>innerWidth||b.bottom>innerHeight||!el.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2))}).map(el=>el.textContent)',
        ),
        [],
      )
    }
  }
  assert.deepEqual(errors, [])
  console.log(
    'Passed · ' + (reduced ? 'reduced' : 'moving') +
      ' · arc to thread, same last message and scroll, 390 and 320',
  )
} finally {
  stop()
}
