// node ops-bench/tests/walk-controls.mjs CHROMIUM
// A separate profile and deadline for narrow capture and on-demand timings.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from './browser.mjs'
import { stub } from './voice-fixture.mjs'

const [browser] = process.argv.slice(2)
assert(browser, 'node walk-controls.mjs CHROMIUM')
const dir = mkdtempSync(join(tmpdir(), 'walk-controls-'))
for (const key of 'abcde') {
  writeFileSync(
    join(dir, key + '.html'),
    '<!doctype html><html><title>Fixture</title>' +
      '<button data-review="focus" style="margin:60px;height:60px;width:180px">Subject</button></html>',
  )
}
const server = spawn(process.execPath, [
  fileURLToPath(new URL('../review/server.mjs', import.meta.url)),
  '--designs',
  dir,
  '--data',
  dir,
  '--port',
  '0',
  '--voicecore-port',
  '43219',
], { stdio: ['ignore', 'pipe', 'inherit'] })
const client = chromium(browser)
const { open, stop, send, navigate, errors, click } = client
const dom = (expr) =>
  '(()=>{const $=id=>document.getElementById(id),v=window.__voice,' +
  'strip=$("walkCapture"),timing=$("walkTiming"),active=document.activeElement;return (' + expr +
  ')})()'
const read = (expr) => client.read(dom(expr))
const until = (expr) => client.until(dom(expr))
const emit = (message) => 'v.sockets.at(-1).serve(' + JSON.stringify(JSON.stringify(message)) + ')'
const serve = (event) => read(emit(event))
async function key(code, modifiers = 0, repeat = false) {
  const key = code === 'Period' ? '>' : code
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', {
      type,
      code,
      key,
      modifiers,
      autoRepeat: repeat && type === 'keyDown',
    })
  }
}
async function press(selector) {
  const [x, y] = await read(
    '(()=>{const e=document.querySelector(' + JSON.stringify(selector) +
      '), b=e.getBoundingClientRect();return [b.x+b.width/2,b.y+b.height/2]})()',
  )
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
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
async function stripGeometry() {
  return read(`[...strip.querySelectorAll('button:not([hidden])')].map(b=>{
    const r=b.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2,
      g=b.querySelector('svg').getBoundingClientRect()
    return {id:b.id,x,y,visible:r.left>=0 && r.right<=innerWidth && r.bottom<=innerHeight &&
      r.top>=0 && b.contains(document.elementFromPoint(x,y)), width:r.width,height:r.height,
      glyph:g.width,dy:Math.abs(g.top+g.height/2-y)}
  })`)
}
try {
  const [address] = await Promise.race([
    once(server.stdout, 'data', { signal: AbortSignal.timeout(5000) }),
    once(server, 'close').then(() => {
      throw Error('scratch server exited')
    }),
  ])
  const url = address.toString().trim()
  await open()
  await send('Page.addScriptToEvaluateOnNewDocument', { source: '(' + stub + ')(' + 43219 + ')' })
  await send('Emulation.setDeviceMetricsOverride', {
    width: 390,
    height: 844,
    deviceScaleFactor: 1,
    mobile: true,
  })
  await send('Emulation.setTouchEmulationEnabled', { enabled: true })
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
  })
  await navigate('Page.navigate', { url: url + '#E' })
  await until('document.querySelector("iframe.current")')
  await click('#restore')
  await click('#recordWalk')
  await until('!strip.hidden && active===$("walkStart")')
  const cold = await stripGeometry()
  assert.equal(await read('$("walkNext").getAttribute("aria-keyshortcuts")'), 'Control+Shift+.')
  await key('ArrowRight')
  assert.equal(await read('active.id'), cold[1].id)
  await key('End')
  assert.equal(await read('active.id'), 'walkCancel')
  await key('Home')
  assert.equal(await read('active.id'), 'walkStart')
  await press('iframe.current')
  await until('active.matches("iframe.current")')
  await key('Escape')
  await until('$("walkPause").ariaPressed==="true" && active===$("walkPause")')
  await key('Period', 10)
  assert.equal(await read('document.querySelectorAll(".annotation").length'), 0)
  await key('Home')
  assert.equal(await read('active.id'), 'walkTranscript')
  await press('#walkPause')
  assert.equal(await read('$("walkPause").ariaPressed'), 'false')
  await press('#walkStart')
  await until('v.sockets.length===1 && v.sockets[0].readyState===1')
  await serve({ type: 'status', private: true, model: 'fixture', gpu: 'cpu' })
  await until('strip.dataset.mic==="listening" && v.events.some(([k])=>k==="binary")')
  const hot = await stripGeometry()
  assert(
    hot.every((b) => b.visible && b.width >= 30 && b.height >= 40 && b.glyph === 19 && b.dy < 1),
    JSON.stringify(hot),
  )
  for (const item of hot) {
    const old = cold.find((b) => b.id === item.id)
    assert(
      Math.abs(old.x - item.x) < 1 && Math.abs(old.y - item.y) < 1,
      item.id + ' moved when the mic opened ' + JSON.stringify({ old, item }),
    )
  }
  await press('iframe.current')
  await until('active.matches("iframe.current")')
  await key('Period', 10)
  await until('document.querySelectorAll(".annotation").length===1')
  await key('Period', 10, true)
  await key('Period', 10)
  await until('document.querySelectorAll(".annotation").length>=2')
  assert.equal(await read('document.querySelectorAll(".annotation").length'), 2, 'repeat advanced')
  assert.equal(await read('v.sockets.length'), 1)
  await serve({ type: 'partial', text: 'first words' })
  await until('timing.dataset.state==="frame"')
  await press('.annotation.current .caption-sheet button')
  await until('active.matches("[data-live-caption]")')
  await send('Input.insertText', { text: 'My edit' })
  await read('active.setSelectionRange(1,4)')
  await key('Period', 10)
  assert.deepEqual(
    await read(
      '[active.value,active.selectionStart,active.selectionEnd,document.querySelectorAll(".annotation").length]',
    ),
    ['My edit', 1, 4, 3],
  )
  await serve({ type: 'vad', speaking: false })
  await serve({ type: 'final', cause: 'endpoint', text: 'preview' })
  assert(await read('$("voiceSession").textContent.includes("ms from speech-end notice")'))
  await press('#walkStop')
  await until('v.events.filter(([k])=>k==="text").length===2')
  await serve({ type: 'vad', speaking: false })
  await serve({ type: 'final', cause: 'flush', text: 'last' })
  assert(!await read('$("voiceSession").textContent.includes("ms from speech-end notice")'))
  await serve({ type: 'done' })
  await until('strip.hidden && !$("drawer").inert')
  await click('#guide')
  await click('#speechSettings summary')
  await click('#walkTiming summary')
  assert(
    await read(
      'timing.open && timing.checkVisibility() && timing.scrollWidth<=timing.clientWidth+1',
    ),
  )
  assert(!await read('timing.innerText.includes("My edit")'))
  assert.deepEqual((await (await fetch(new URL('/state', url))).json()).messages, [])
  // Swap two keys through Settings and confirm that both bindings survive reload.
  await read('document.querySelector(".keymap-key[data-action=Period]").focus()')
  await click('.keymap-key[data-action=Period]')
  await key('KeyM')
  assert.equal(await read('$("walkNext").getAttribute("aria-keyshortcuts")'), 'Control+Shift+M')
  await navigate('Page.reload')
  await until('document.querySelector("iframe.current")')
  assert.equal(await read('$("walkNext").getAttribute("aria-keyshortcuts")'), 'Control+Shift+M')
  assert.equal(await read('$("write").getAttribute("aria-keyshortcuts")'), 'Control+Shift+.')
  await click('#restore')
  await click('#recordWalk')
  await until('active===$("walkStart")')
  await key('KeyM', 10)
  assert.equal(await read('document.querySelectorAll(".annotation").length'), 1)
  await click('#walkCancel')
  assert.deepEqual(errors, [])
  console.log(
    '390px capture passed: strip, manual advance, caret, stream, endpoint and flush, timing view.',
  )
} finally {
  stop()
  if (server.exitCode === null && server.signalCode === null) {
    const exit = once(server, 'close')
    server.kill()
    await exit
  }
  rmSync(dir, { recursive: true, force: true })
}
