// Exercise the packed file, including the trip reached by several routes.
import assert from 'node:assert/strict'
import { chromium } from '../../tests/browser.mjs'
const { open, stop, read, send, navigate, until, errors } = chromium(process.argv[2])
const data = 'document.querySelector("main").dataset'
const at = (id) => until(data + '.settled==="true" && ' + data + '.room==="' + id + '"')
const see = () => read('document.querySelector("main").innerText')
async function key(key) {
  for (const type of ['keyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key })
}
async function screen(width, height) {
  await send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await read('new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(true))))')
}
async function click(selector) {
  const q = JSON.stringify(selector)
  const { x, y, hit } = await read(
    '(()=>{let el=document.querySelector(' + q +
      '), r=el.getBoundingClientRect(), x=r.left+r.width/2,y=r.top+r.height/2;return {x,y,hit:el.contains(document.elementFromPoint(x,y))}})()',
  )
  assert.ok(hit, selector + ' unreachable')
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
  }
}
async function go(key, id = key) {
  await click('[data-key="' + key + '"]')
  await at(id)
}
const back = async (id) => {
  await key('Escape')
  await at(id)
}
const home = async () => {
  await key('Home')
  await at('home')
}
const motion = async (value) =>
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value }],
  })
const move = (x, y) => send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
const wheel = (x, y, deltaY) =>
  send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY })
try {
  await open()
  await screen(1260, 780)
  const url = new URL('../../../target/atoms/night.html', import.meta.url)
  const canvas = process.argv.includes('--canvas')
  if (canvas) url.search = 'canvas'
  await navigate('Page.navigate', { url: url.href })
  await at('home')
  if (!canvas) await until('document.body.dataset.renderer==="webgpu"')
  assert.equal(await read('document.body.dataset.renderer'), canvas ? 'canvas' : 'webgpu')
  await move(364, 318)
  assert.match(await read('document.querySelector("#hint").textContent'), /43 dropped/)
  await wheel(417, 318, -60)
  await until(data + '.settled==="false"')
  await key('Escape')
  await at('home')
  await go('chart')
  await go('b6', 'rows6')
  assert.equal(await read('document.querySelector("[data-active=true]").dataset.key'), 'b6')
  await go('b6', 'build6')
  assert.match(await see(), /00:18 +missing/)
  await motion('reduce')
  await click('article button')
  assert.match(await see(), /00:18 +listed/)
  await click('#pin')
  await go('route')
  await go('stop4')
  assert.match(await see(), /00:35\s+Listed/)
  await click('#kept')
  await at('build6')
  await click('article button')
  await back('stop4')
  assert.match(await see(), /00:35\s+Missing/)
  await home()
  await screen(390, 844)
  await go('people')
  await go('person1')
  await click('input')
  await send('Input.insertText', { text: '00:18' })
  await key('Enter')
  await at('trip3')
  assert.match(await see(), /00:35 +Hilltop/)
  await back('person1')
  assert.equal(await read('document.activeElement.value'), '00:18')
  await back('people')
  await home()
  await go('messages')
  await go('msg0')
  await click('textarea')
  await send('Input.insertText', { text: 'Keep this selection' })
  await read('document.activeElement.setSelectionRange(5,9,"backward");true')
  await go('stop0')
  await back('msg0')
  assert.deepEqual(
    await read(
      '[document.activeElement.value,document.activeElement.selectionStart,document.activeElement.selectionEnd,document.activeElement.selectionDirection]',
    ),
    ['Keep this selection', 5, 9, 'backward'],
  )
  await back('messages')
  assert.match(await see(), /Draft/)
  await home()
  await screen(320, 568)
  await go('work')
  await go('task2')
  await click('article button')
  await back('work')
  assert.match(await see(), /3 \/ 3/)
  await home()
  assert.match(await see(), /3 of 3 done/)
  await go('route')
  await go('stop0')
  await go('trip3')
  assert.match(await see(), /Missing from the board/)
  await go('build6')
  await click('article button')
  assert.match(await see(), /00:18 +listed/)
  await home()
  await back('dot')
  await key('+')
  await at('home')
  assert.match(await see(), /4 of 4 listed/)
  assert.deepEqual(errors, [])
  console.log(
    'All five routes, reversal, bookmark, draft, query, check and local cutoff passed on ' +
      (canvas ? 'Canvas' : 'WebGPU'),
  )
} finally {
  stop()
}
