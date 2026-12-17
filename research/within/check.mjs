// Run with the repository's isolated browser driver and a checkout-local profile.
import assert from 'node:assert/strict'
import { writeFileSync, mkdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { chromium } from '../../ops-bench/tests/browser.mjs'

const output = new URL('../../target/', import.meta.url)
mkdirSync(output, {recursive:true})
process.env.TMPDIR = fileURLToPath(output)
const {open, stop, send, read, navigate, until, errors} = chromium(process.argv[2])
const size = (width, height) => send('Emulation.setDeviceMetricsOverride',
  {width, height, deviceScaleFactor:1, mobile:false})
async function shot(name) {
  if (!process.argv.includes('--pictures')) return
  const {data} = await send('Page.captureScreenshot', {format:'png'})
  writeFileSync(new URL('within-' + name + '.png', output), Buffer.from(data,'base64'))
}
async function click(selector) {
  const [x,y] = await read(`(() => {
    const b = document.querySelector('${selector}').getBoundingClientRect()
    return [b.x+b.width/2,b.y+b.height/2]
  })()`)
  for (const type of ['mousePressed','mouseReleased'])
    await send('Input.dispatchMouseEvent', {type,x,y,button:'left',clickCount:1})
}
async function key(key) {
  for (const type of ['keyDown','keyUp']) await send('Input.dispatchKeyEvent',{type,key})
}
const settle = position => until(`zoom === ${position} && !pending && !turning && !tween`)
const line = i => '#words [aria-label="Line ' + i + '"]'
const load = () => navigate('Page.navigate',{url:new URL('index.html',import.meta.url).href})
try {
  await open()
  await size(900,680)
  await load()
  await until('el("hint").textContent.length > 0')
  await shot('point')
  await click('#near')
  await settle(1)
  await shot('marks')
  await click('#marks button:nth-child(3)')
  await settle(2)
  await shot('words')
  await click(line(3))
  await read('document.activeElement.select()')
  await send('Input.insertText', {text:'A gull cries.'})
  await settle(2)
  assert.deepEqual(await read('[2,5,8].map(i => inputs.get(i).value)'),
    ['A gull cries.', 'The light stays on.', 'A gull cries.'])
  await read('document.activeElement.setSelectionRange(2,6)')
  await click('#order')
  await settle(2)
  assert(await read('inputs.get(2).offsetTop > inputs.get(4).offsetTop'))
  await shot('across')
  await key('Escape')
  await settle(1)
  await key('Escape')
  await settle(0)
  assert.equal(await read('words.childElementCount'),0)
  await key('+')
  await key('+')
  await settle(2)
  assert.equal(await read('words.querySelector(".current").getAttribute("aria-label")'),'Line 3')
  assert.deepEqual(await read('[document.activeElement.selectionStart,document.activeElement.selectionEnd]'),[2,6])
  await size(375,667)
  await until('width === 375 && !pending')
  await shot('phone')
  await click('#separate')
  await settle(2)
  assert.equal(await read('words.querySelectorAll(".linked").length'),1)
  await click('#link')
  await settle(2)
  await click(line(6))
  await settle(2)
  assert(await read('el("link").disabled'))
  await click(line(9))
  await settle(2)
  await click('#link')
  await settle(2)
  assert.equal(await read('words.querySelectorAll(".linked").length'),2)

  await send('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]})
  await load()
  await until('el("hint").textContent && reduced.matches')
  const paste = source => read(`(() => {
    const clipboardData = new DataTransfer()
    clipboardData.setData('text/plain',${source})
    document.dispatchEvent(new ClipboardEvent('paste',{clipboardData}))
  })()`)
  await paste("'x'.repeat(8193)")
  assert.match(await read('el("hint").textContent'),/8,192/)
  await paste("Array.from({length:100000},(_,i)=>String(i)).join('\\n')")
  await settle(1)
  assert.equal(await read('words.childElementCount'),0)
  // Follow the last mark through every group. Check the actual rendered controls.
  for (let level = 1; level <= 6; level++) {
    const n = await read('document.querySelectorAll("#marks button:not([hidden])").length')
    await click('#marks button:nth-child(' + n + ')')
    await settle(level+1)
  }
  assert.equal(await read('document.activeElement.value'),'99999')
  assert(await read('words.childElementCount <= 9'))
  await key('Escape')
  await settle(6)
  await click('#near')
  await settle(7)
  assert.equal(await read('document.activeElement.value'),'99999')
  assert.deepEqual(errors,[])
  console.log('Within browser checks passed')
} finally { stop() }
