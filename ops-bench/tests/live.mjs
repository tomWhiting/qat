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
  await settle()
  if (!shots) return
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
async function key(code, modifiers = 0) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, modifiers, code, key: code === 'Space' ? ' ' : code })
  }
}
const full = 'page.frame.offsetWidth===innerWidth && page.frame.offsetHeight===innerHeight'
const center = (id) =>
  read(
    `(()=>{const b=document.querySelector('${id}').getBoundingClientRect();return [b.x+b.width/2,b.y+b.height/2]})()`,
  )
const move = (x, y) => send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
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
  assert(await read(full), 'The untouched design must occupy the viewport')
  const handle = await read(
    'const r=$("restore").getBoundingClientRect();[r.x+r.width/2,r.y+r.height/2]',
  )
  assert(handle[0] > 1380 && handle[1] > 840, 'Toolbox should start in the bottom right corner')
  await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: handle[0], y: handle[1] })
  await until('!$("tools").inert')
  await capture('peek')
  assert(await read(full))
  const [x, y] = await center('#pages')
  assert(Math.abs(handle[0] - x) < 1 && y < handle[1], 'Expand in the same column')
  await move(x, y)
  await until('!$("variants").inert')
  await capture('flyout')
  const [endX, endY] = await center('#variants button:last-child')
  // Track a steep path into the low end of the menu over the next tool.
  const edge = await read('$("variants").getBoundingClientRect().right')
  const dx = x - edge
  assert(dx > 0 && endY > y + 90)
  for (const part of [.36, .65, .89, 1.1]) {
    await move(x - part * dx, y + (endY - y) * part * dx / (x - endX))
    assert(await read('!$("variants").inert'), 'Lost the diagonal before entering the menu')
  }
  await move(endX, endY)
  assert(await read('!$("variants").inert'))
  await move(x, y)
  await move(...await center('#pick'))
  assert(await read('$("variants").inert'), 'Vertical motion should leave the menu')
  await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 500, y: 100 })
  await until('$("tools").inert')
  await key('Enter', 10)
  await until('pick && $("cursor").textContent')
  await key('Space')
  await until('draft().targets.length===1')
  await key('ArrowRight')
  await key('Enter')
  await until('draft().targets.length===2')
  await capture('keyboard')
  assert.deepEqual(await read('draft().targets.map(t=>t.id)'), ['mark-flat', 'mark-nested'])
  assert(await read(full + ' && $("tools").inert'))
  await key('KeyC')
  await until('$("quick").contains(text) && document.activeElement===text')
  assert(await read('$("drawer").inert && $("noteScope").textContent.includes("2 marks")'))
  await type('Keep this')
  await capture('inline')
  assert(
    await read(
      '$("quick").getBoundingClientRect().bottom <= anchor.top - 21 || $("quick").getBoundingClientRect().top >= anchor.bottom',
    ),
    'Leave the mark and its label visible',
  )
  await key('Escape')
  await until('$("quick").querySelector("form")===null && pick')
  await key('KeyC')
  await until('$("quick").contains(text)')
  await read('text.setSelectionRange(5,9)')
  await click('#expandNote')
  assert(
    await read(
      'document.activeElement===text && text.value.slice(text.selectionStart,text.selectionEnd)==="this"',
    ),
  )
  await key('Escape')
  await until('!pick && !panel')
  await settle()
  await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: handle[0], y: handle[1] })
  await until('!$("tools").inert')
  await key('Escape')
  await settle()
  await until('$("tools").inert')
  await key('KeyM', 10)
  await until('document.activeElement===text && $("targets").children.length===2')
  assert.equal(await read('text.value'), 'Keep this')
  await read('text.setSelectionRange(5,9)')
  await click('#targets .row:nth-child(2) .cite')
  assert.equal(await read('text.value'), 'Keep [this](#2)')
  await click('#targets .row button:last-child')
  assert.equal(await read('text.value'), 'Keep [this](#1)')
  await click('#targets .row button:last-child')
  assert.deepEqual(await read('draft().targets.map(t=>t.id)'), ['mark-nested'])
  await read('text.select()')
  await send('Input.insertText', { text: '' })
  await click('#targets .row button:last-child')
  await key('Escape')
  await settle()
  assert(await read(full))
  await pointer(...handle)
  await settle()
  await pointer(
    ...await read('const pickRect=$("pick").getBoundingClientRect();[pickRect.x+18,pickRect.y+18]'),
  )
  await until('pick && $("tools").inert && $("cursor").textContent')
  await pointer(230, 348)
  await pointer(600, 432)
  await until('draft().targets.length===2')
  await click('#write')
  // Sample an actual transition at its midpoint without a timing threshold.
  assert(
    await read(`(async()=>{
    const drawer=$('float')
    const slide=drawer.getAnimations().find(a=>a.transitionProperty==='width')
    if(!slide)return false
    slide.pause()
    slide.currentTime=slide.effect.getTiming().duration/2
    const {width}=drawer.getBoundingClientRect()
    slide.play()
    return width>46 && width<$('drawer').offsetWidth
  })()`),
  )
  await settle()
  await capture('marks')
  assert(
    await read(
      full + ' && $("tools").getBoundingClientRect().bottom>=$("drawer").getBoundingClientRect().bottom',
    ),
  )
  const line = await center('#pages')
  const last = await center('#hide')
  assert(Math.abs(line[1] - last[1]) < 1 && last[0] - line[0] > 240 && last[1] > 800)
  assert.deepEqual(await read('draft().targets.map(t=>t.id)'), ['mark-flat', 'mark-nested'])
  assert.equal(await read('draft().targets.length'), 2)
  await click('#side')
  await settle()
  assert(await read(full + ' && $("float").getBoundingClientRect().left<25'))
  await click('#side')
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
  const initialHTML = readFileSync(file, 'utf8')
  writeFileSync(file, initialHTML.replace('Slipstream', 'Revised'))
  await until('page && page.name==="Revised"')
  const revised = await read('page.version')
  assert.notEqual(revised, original)
  await key('Space', 10)
  await settle()
  await key('ArrowLeft')
  assert(await read('$("variants").contains(document.activeElement)'))
  await key('ArrowRight')
  assert(await read('document.activeElement===$("pages")'))
  for (let n = 0; n < 4; n++) await key('ArrowDown')
  await key('ArrowLeft')
  assert(await read('document.activeElement===$("older") && $("newer").disabled'))
  await capture('steps')
  await pointer(...await center('#older'))
  await until('$("older").disabled && page.version==="' + original + '"')
  await pointer(...await center('#newer'))
  await until('$("newer").disabled && page.version==="' + revised + '"')
  assert(await read(full + ' && $("drawer").inert'))
  await key('Escape')
  await key('Escape')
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
  await read('text.setSelectionRange(2,6)')
  await key('Space', 10)
  await settle()
  assert(await read(full))
  await key('Space', 10)
  await until('document.activeElement===text')
  assert.deepEqual(await read('[text.value,text.selectionStart,text.selectionEnd,!!reply]'), [
    'Unsent reply',
    2,
    6,
    true,
  ])
  await click('#hide')
  use(second)
  await click('#targets .row:nth-child(2) button')
  await until('location.hash.endsWith("/1")')
  await key('Space', 10)
  await until('$("drawer").inert')
  await key('Space', 10)
  await until('!$("drawer").inert')
  assert(await read('location.hash.endsWith("/1")'))
  await navigate('Page.reload')
  await until('document.querySelectorAll("#discussion article").length===2')
  assert.equal(await read('page.version'), original)
  assert.equal(await read('location.hash.endsWith("/1")'), true)
  await click('#versions')
  await capture('versions')
  assert.equal(await read('$("history").querySelectorAll(".feedback").length'), 1)
  assert(
    await read(
      '$("history").lastElementChild.querySelector(".feedback").textContent.includes("1 reply")',
    ),
  )
  await click('#history .feedback')
  await until('location.hash.endsWith("/0") && $("discussion").children.length===2')
  await click('#back')
  assert(await read('!$("versionsView").hidden'))
  await click('#follow')
  await until('page.version==="' + revised + '"')
  await click('#write')
  await type('Whole page')
  await click('#send')
  await until('document.querySelector("#discussion article")')
  assert.equal(await read('rootFor(reply).targets[0].label'), 'Whole design')
  // Reverting restores the first page's content, but occupies a new stop.
  // The same conversation must not appear under it twice.
  await click('#versions')
  await click('#history .save')
  await until('!following')
  writeFileSync(file, initialHTML)
  await until('$("history").children.length===3')
  assert.equal(await read('$("history").querySelectorAll(".feedback").length'), 2)
  assert.equal(await read('$("history").querySelector(".repeat").textContent'), 'Same page as v1')
  await click('#history section:last-child .save')
  await until('$("position").textContent.includes("v1 / 3")')
  assert(await read('$("older").disabled && !$("newer").disabled'))
  await click('#history .save')
  await until('$("position").textContent.includes("v3 / 3")')
  assert(await read('!$("older").disabled && $("newer").disabled'))
  assert.equal(await read('page.version'), original)
  await capture('revert')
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
  await read('text.setSelectionRange(9,12)')
  await click('#targets .row:first-child .cite')
  await type(' for ')
  await click('#topic')
  await type('reading order')
  await click('#send')
  await until('document.querySelector("#discussion article")')
  assert.equal(await read('$("discussion").querySelector(".citation").textContent'), 'two')
  await click('#discussion .citation')
  await until('page.key==="E"')
  await until('location.hash.endsWith("/0")')
  await click('#discussion .concept')
  assert.equal(await read('$("find").value'), '[[reading order]]')
  assert.equal(await read('$("threads").querySelectorAll("button").length'), 1)
  await click('#close')
  await click('#guide')
  await click('#theme')
  await click('#theme')
  assert.equal(await read('document.documentElement.dataset.theme'), 'light')
  await click('#close')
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
      full + ' && $("float").offsetWidth<innerWidth && $("float").offsetHeight<innerHeight',
    ),
  )
  assert.equal(await read('document.getAnimations().length'), 0)
  await click('#close')
  await click('#restore')
  assert(await read(full + ' && !$("tools").inert'))
  await key('Escape')
  assert(await read('$("tools").inert'))
  // Post directly at the mark. The other browser must receive it while
  // the author stays on the proposal with no panel open.
  await key('Enter', 10)
  await until('pick && $("cursor").textContent')
  await key('Space')
  await until('!$("quick").hidden')
  await settle()
  await pointer(...await center('#commentHere'))
  await until('$("quick").contains(text) && document.activeElement===text')
  await type('Inline from the narrow')
  await click('#mic')
  await click('#startVoice')
  await read('rec.onresult({resultIndex:0,results:[{isFinal:true,0:{transcript:"screen"}}]})')
  await click('#mic')
  await read('text.focus()')
  await key('Enter', 2)
  await until('!pick && $("quick").hidden')
  assert(await read(full + ' && $("drawer").inert'))
  use(first)
  await until('messages.at(-1)?.text==="Inline from the narrow screen"')
  assert.equal(await read('messages.at(-1).targets.length'), 1)
  assert.deepEqual(errors, [])
  console.log(
    'Floating tools, full-width picker, inline feedback, linked phrases, topics, pinned revisions, simulated speech, live replies and draft restoration passed.',
  )
} finally {
  stop()
  const exit = once(server, 'close')
  server.kill()
  await exit
  rmSync(dir, { recursive: true, force: true })
}
