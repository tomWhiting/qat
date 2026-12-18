import assert from 'node:assert/strict'
import { chromium } from '../../tests/browser.mjs'
const { open, stop, send, read, navigate, until, errors } = chromium(process.argv[2])
const ready = () => until('!study.busy() && !hour.hidden && !hour.inert')
async function key(key) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code: key })
  }
}
async function press(target, fraction = .5) {
  const [x, y] = await read(
    `(()=>{const b=document.querySelector('#${target}').getBoundingClientRect();return [b.x+b.width*${fraction},b.y+b.height/2]})()`,
  )
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', {
      type,
      x,
      y,
      button: 'left',
      clickCount: 1,
      buttons: type === 'mousePressed' ? 1 : 0,
    })
  }
}
const selected = () =>
  read(
    '[study.here().at(-1),scrub.value,scrub.ariaValueText,document.getElementById("origin").textContent]',
  )
async function resize(width, height) {
  await send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await until(
    'innerWidth===' + width +
      ' && document.querySelector("#scrub").offsetWidth === Math.round(Math.min(710,innerWidth*.78))',
  )
  await ready()
}
try {
  await open()
  await navigate('Page.navigate', {
    url: new URL('../../../target/atoms/liminal.html', import.meta.url).href,
  })
  await ready()
  const meter = 'nova/meter'
  assert.deepEqual((await selected()).slice(0, 3), [meter, '10', '10:50 · 27 messages'])
  await press('scrub', 4 / 11)
  await key('ArrowLeft')
  const low = await selected()
  assert.deepEqual(low.slice(0, 3), [meter, '3', '10:15 · 2 messages'])
  assert.match(low[3], /^2 messages/)
  await key('Enter')
  await until('!study.busy() && hour.hidden')
  assert.equal(await read('study.here().at(-1)'), meter + '/3')
  await key('Escape')
  await ready()
  assert.deepEqual(await selected(), low)
  assert.equal(await read('document.activeElement.id'), 'scrub')
  await press('rows')
  await until('!study.busy() && hour.hidden')
  assert.equal(await read('study.here().at(-1)'), meter)
  await key('Escape')
  await ready()
  for (const [w, h] of [[390, 844], [320, 568]]) {
    await resize(w, h)
    assert.deepEqual(await selected(), low)
  }
  await read('study.go("mac/mailbox/m");true')
  await ready()
  const service = await selected()
  assert.deepEqual(service.slice(0, 3), ['mac/mailbox/m', '10', '10:50 · 51 ms'])
  await press('scrub', 7 / 11)
  const changed = await selected()
  assert.equal(changed[1], '7')
  await press('origin')
  await until('!study.busy() && hour.hidden')
  assert.equal(await read('study.here().at(-1)'), 'mac/mailbox/m/7')
  await key('Escape')
  await ready()
  assert.deepEqual(await selected(), changed)
  await read('study.go("nova/meter");true')
  await ready()
  assert.deepEqual(await selected(), low)
  assert.deepEqual(errors, [])
  console.log('Readings · source, rows, focus, resize, count and latency retain independent places')
} finally {
  stop()
}
