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
    await send('Input.dispatchKeyEvent', {
      type,
      key,
      code: key,
      ...key === 'Enter' ? { windowsVirtualKeyCode: 13, text: type === 'keyDown' ? '\r' : '' } : {},
    })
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
    url: new URL('../../../target/atoms/through.html', import.meta.url).href,
  })
  await depth('dot')
  await click('#seed')
  await depth('atom')
  const active = '.dialogue:not([hidden])'
  const id = () => read('document.querySelector("' + active + '").dataset.message')
  const walk = async (selector, f) => {
    const [x, y] = await read(
      '(()=>{const b=document.querySelector("' + selector +
        '").getBoundingClientRect();return [b.x+b.width*' + f + ',b.y+b.height/2]})()',
    )
    await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y, buttons: 0 })
    await tick()
    return [x, y]
  }
  const pin = await walk('#track', .67)
  const focus = await item()
  assert.equal(focus[0], '10')
  await press(...pin)
  if (!reduced) {
    await depth('moving')
    await until('document.querySelector(".rim")?.offsetWidth>140')
    await key('Escape')
    await depth('atom')
    assert.deepEqual(await item(), focus)
    await key('Enter')
  }
  await depth('dialogue')
  assert.equal(await id(), 'talk:nova~astra/10')
  assert.equal(
    await read("document.querySelector('.turn[aria-current] span').lastChild.textContent"),
    focus[2],
  )
  assert.ok(Math.abs((await mid('.turn[aria-current]'))[1] - 390) < 1)
  await key('ArrowDown')
  assert.equal(await id(), 'talk:nova~astra/11')
  const offset = await read('document.querySelector(".roll").scrollTop')
  await click('.roles button:last-child')
  await depth('person')
  assert.equal(await read('document.querySelector(".person h1").textContent'), 'astra')
  const ada = '.friend[aria-label^=ada] .pulses'
  const seek = await walk(ada, .75)
  const txt = await read('document.querySelector(".echo").textContent')
  await press(...seek)
  await depth('dialogue')
  assert.equal(await id(), 'talk:astra~ada/6')
  assert.ok(
    txt.endsWith(
      await read(
        'document.querySelector("' + active + ' .turn[aria-current] span").lastChild.textContent',
      ),
    ),
  )
  await key('Escape')
  await depth('person')
  assert.equal(await read('document.activeElement.dataset.thread'), 'talk:astra~ada')
  await key('ArrowRight')
  await key('Enter')
  await depth('dialogue')
  assert.equal(await id(), 'talk:astra~ada/7')
  await key('Escape')
  await depth('person')
  await key('Escape')
  await depth('dialogue')
  assert.equal(await id(), 'talk:nova~astra/11')
  assert.equal(await read('document.querySelector(".roll").scrollTop'), offset)
  await key('Escape')
  await depth('atom')
  assert.deepEqual(await item(), focus)
  const other = await read('document.querySelector(\'.peer[aria-label$="14 messages with nova"]\').firstChild.data')
  const [x, y] = await mid('.home')
  await press(x, y - 159)
  await depth('dialogue')
  assert.equal((await id()).split('/')[0], 'talk:nova~' + other)
  await key('Escape')
  await depth('atom')
  assert.deepEqual(await item(), focus)
  await key('Escape')
  await depth('dot')
  await key('Enter')
  await depth('atom')
  assert.deepEqual(await item(), focus)
  for (const [width, height] of [[390, 844], [320, 568]]) {
    await send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    })
    await tick()
    await click('.home')
    await depth('person')
    assert.equal(await read('document.querySelector(".person h1").textContent'), 'nova')
    assert.equal(
      await read(
        'Array.from(document.querySelectorAll(".friend")).filter(n=>{const b=n.getBoundingClientRect();return b.x>=0&&b.right<=innerWidth&&n.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2))}).length',
      ),
      6,
    )
    await click('nav button')
    await depth('atom')
  }
  assert.deepEqual(errors, [])
  console.log(
    'Passed · ' + (reduced ? 'reduced' : 'moving') +
      ' · through the point, person, second exchange and back, arc, dot, 390 and 320',
  )
} finally {
  stop()
}
