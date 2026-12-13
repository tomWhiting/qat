// A live exchange between independent browser contexts. Only the scratch
// copies receive new revisions and all writing is synthetic.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from './browser.mjs'
const [browser, shots] = process.argv.slice(2)
assert(browser, 'node live.mjs CHROMIUM [SCREENSHOT_DIRECTORY]')
const dir = mkdtempSync(join(tmpdir(), 'review-trace-'))
const designs = join(dir, 'designs')
cpSync(new URL('../review/designs', import.meta.url), designs, { recursive: true })
const server = spawn(process.execPath, [
  fileURLToPath(new URL('../review/server.mjs', import.meta.url)),
  '--designs',
  designs,
  '--data',
  dir,
  '--port',
  '0',
], { stdio: ['ignore', 'pipe', 'inherit'] })
const { open, use, stop, click, navigate, send, read, until, errors } = chromium(browser)
const settle = () =>
  read(
    'new Promise(resolve=>requestAnimationFrame(()=>Promise.all(document.getAnimations().map(a=>a.finished.catch(()=>{}))).then(()=>resolve(true))))',
  )
async function capture(name) {
  if (!shots) return
  await settle()
  const { data } = await send('Page.captureScreenshot')
  writeFileSync(join(shots, 'room-' + name + '.png'), Buffer.from(data, 'base64'))
}
async function pointer(x, y, alt = false) {
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', {
      type,
      x,
      y,
      button: 'left',
      buttons: type === 'mousePressed' ? 1 : 0,
      clickCount: 1,
      modifiers: alt ? 1 : 0,
    })
  }
}
async function type(text) {
  await read('document.querySelector("#text").focus()')
  await send('Input.insertText', { text })
}
try {
  const [address] = await once(server.stdout, 'data', { signal: AbortSignal.timeout(5000) })
  const url = address.toString().trim()
  const start = async () => {
    const session = await open()
    await send('Page.addScriptToEvaluateOnNewDocument', {
      source:
        'window.SpeechRecognition=class{start(){window.rec=this;this.onstart()}stop(){this.onend()}abort(){this.onend()}}',
    })
    await navigate('Page.navigate', { url })
    await until('document.querySelector("iframe.current")')
    await settle()
    return session
  }
  const first = await start()
  await capture('idle')
  const original = await read('page.version')
  await click('#pick')
  await pointer(230, 348)
  await pointer(600, 432)
  await click('#write')
  // Sample an actual transition at its midpoint without a timing threshold.
  assert(
    await read(`(async()=>{
    const drawer=$('drawer')
    const slide=drawer.getAnimations().find(a=>a.transitionProperty==='transform')
    if(!slide)return false
    slide.pause()
    slide.currentTime=slide.effect.getTiming().duration/2
    const {left,width}=drawer.getBoundingClientRect()
    slide.play()
    return left>innerWidth-width && left<innerWidth
  })()`),
  )
  await settle()
  await capture('marks')
  assert.deepEqual(await read('draft().targets.map(t=>t.id)'), ['mark-flat', 'mark-nested'])
  assert.equal(await read('draft().targets.length'), 2)
  await type('\nKeep the comparison linked to the source.')
  await click('#mic')
  assert.equal(await read('!!window.rec'), false)
  await click('#startVoice')
  await read('rec.onresult({resultIndex:0,results:[{isFinal:true,0:{transcript:"Include both"}}]})')
  await click('#mic')
  await type(' cases.')
  await navigate('Page.reload')
  await until('document.querySelector("iframe.current")')
  await click('#write')
  assert.equal(
    await read('text.value'),
    '\nKeep the comparison linked to the source. Include both cases.',
  )
  const second = await start()
  // Alt enters the amount inside the large flat-workload button.
  await click('#pick')
  await pointer(220, 304, true)
  await until('draft().targets.length===1')
  assert.match(await read('draft().targets[0].id'), /^@/)
  await pointer(220, 304, true)
  await until('!draft().targets.length')
  await click('#pick')
  const file = join(designs, 'a.html')
  writeFileSync(file, readFileSync(file, 'utf8').replace('Slipstream', 'Revised'))
  await until('page && page.name==="Revised"')
  const revised = await read('page.version')
  assert.notEqual(revised, original)
  use(first)
  await until('document.querySelector("#basis").textContent.includes("Newer")')
  assert.equal(await read('page.version'), original)
  await click('#send')
  await until('document.querySelector("#discussion article")')
  await type('Unsent reply')
  use(second)
  await until('!document.querySelector("#unread").hidden')
  await click('#inbox')
  await click('#threads button')
  await until('page.version==="' + original + '"')
  assert.equal(await read('text.value'), '')
  await read('$("author").value="Designer"')
  await type('Do the two marks still read clearly together?')
  await click('#send')
  await until('document.querySelectorAll("#discussion article").length===2')
  await capture('conversation')
  use(first)
  await until('document.querySelectorAll("#discussion article").length===2')
  assert.equal(await read('text.value'), 'Unsent reply')
  assert.equal(await read('document.activeElement.id'), 'text')
  await click('#hide')
  await settle()
  assert.equal(await read('document.querySelector("iframe.current").offsetWidth===innerWidth'), true)
  use(second)
  await click('#targets .row:nth-child(2) button')
  await until('location.hash.endsWith("/1")')
  await navigate('Page.reload')
  await until('document.querySelectorAll("#discussion article").length===2')
  assert.equal(await read('page.version'), original)
  assert.equal(await read('location.hash.endsWith("/1")'), true)
  await click('#versions')
  await capture('versions')
  await click('#follow')
  await until('page.version==="' + revised + '"')
  await click('#write')
  await type('Whole page')
  await click('#send')
  await until('document.querySelector("#discussion article")')
  assert.equal(await read('rootFor(reply).targets[0].label'), 'Whole design')
  await click('#pages')
  for (const i of [2, 3, 4, 5]) {
    await click('#proposals button:nth-child(' + i + ')')
    await until('page.key==="' + 'ABCDE'[i - 1] + '"')
  }
  // A keyboard search can add named elements from two different pages.
  for (const key of ['E', 'B']) {
    if (key === 'B') {
      await click('#pages')
      await click('#proposals button:nth-child(2)')
      await until('page.key==="B"')
    }
    await click('#write')
    await click('#search')
    await until('!$("chooser").hidden && $("matches").children.length')
    await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter' })
    await until('$("chooser").hidden')
  }
  assert.deepEqual(await read('draft().targets.map(t=>t.key)'), ['E', 'B'])
  await type('Link the two')
  await click('#send')
  await until('document.querySelector("#discussion article")')
  await click('#targets .row:first-child button')
  await until('page.key==="E"')
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
  })
  await send('Emulation.setDeviceMetricsOverride', {
    width: 390,
    height: 844,
    mobile: true,
    deviceScaleFactor: 1,
  })
  await click('#inbox')
  await settle()
  await capture('narrow')
  assert(
    await read(
      'document.querySelector("iframe.current").getBoundingClientRect().bottom<=document.querySelector("#tools").getBoundingClientRect().top',
    ),
  )
  assert.equal(await read('document.getAnimations().length'), 0)
  assert.deepEqual(errors, [])
  console.log(
    'Live update, original marks, reload, simulated speech, replies, focus and whole-page feedback passed.',
  )
} finally {
  stop()
  const exit = once(server, 'close')
  server.kill()
  await exit
  rmSync(dir, { recursive: true, force: true })
}
