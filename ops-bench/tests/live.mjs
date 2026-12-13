// A live exchange between independent browser contexts. Only the scratch
// copies receive new revisions and all writing is synthetic.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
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
const client = chromium(browser)
const { open, use, stop, click, navigate, send, errors } = client
// Observe the room as a caller. Scope shortcuts to each DOM expression so a
// reload, second window or change to the host's module scope needs no hooks.
const dom = (expression) =>
  `(()=>{
  const $ = (id) => document.getElementById(id)
  const text = $('text'), frame = document.querySelector('iframe.current')
  const marks = () => JSON.parse(localStorage.getItem('bench.room.v1.draft.new'))?.targets ?? []
  const picking = $('pick')?.getAttribute('aria-pressed') === 'true'
  return (${expression})
})()`
const read = (expression) => client.read(dom(expression))
const until = (expression) => client.until(dom(expression))
// The proposal runs in a sandbox. Measure its displayed caption independently
// of the coordinates the proposal sends to the host.
async function nestedBounds() {
  const { root } = await send('DOM.getDocument', { depth: -1, pierce: true })
  const { nodeId } = await send('DOM.querySelector', { nodeId: root.nodeId, selector: 'iframe.current' })
  const { node } = await send('DOM.describeNode', { nodeId, depth: 1, pierce: true })
  const { nodeId: caption } = await send('DOM.querySelector', {
    nodeId: node.contentDocument.nodeId,
    selector: '[data-review="mark-nested"] [data-review-anchor]',
  })
  const { model } = await send('DOM.getBoxModel', { nodeId: caption })
  return { top: model.border[1], bottom: model.border[5] }
}
const digest = (html) => createHash('sha256').update(html).digest('hex')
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
async function identify(text) {
  await read('$("author").focus()')
  assert(await read('document.activeElement===$("author") && !$("author").value'))
  await send('Input.insertText', { text })
}
async function key(code, modifiers = 0) {
  for (const type of ['keyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, modifiers, code, key: code === 'Space' ? ' ' : code })
  }
}
const full = 'frame.offsetWidth===innerWidth && frame.offsetHeight===innerHeight'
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
  const file = join(designs, 'a.html')
  const initialHTML = readFileSync(file, 'utf8')
  const original = digest(initialHTML)
  assert(await read(full), 'The untouched design must occupy the viewport')
  const handle = await center('#restore')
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
  await until('picking && $("cursor").textContent')
  await key('Space')
  await until('marks().length===1')
  await key('ArrowRight')
  await key('Enter')
  await until('marks().length===2')
  await capture('keyboard')
  assert.deepEqual(await read('marks().map(t=>t.id)'), ['mark-flat', 'mark-nested'])
  assert(await read(full + ' && $("tools").inert'))
  await key('KeyC')
  await until('$("quick").contains(text) && document.activeElement===text')
  assert(await read('$("drawer").inert && $("noteScope").textContent.includes("2 marks")'))
  await identify('Reviewer')
  await type('Keep this')
  await capture('inline')
  const anchor = await nestedBounds()
  const note = await read('$("quick").getBoundingClientRect().toJSON()')
  assert(
    note.bottom <= anchor.top - 21 || note.top >= anchor.bottom,
    'Leave the mark and its label visible',
  )
  await key('Escape')
  await until('$("quick").querySelector("form")===null && picking')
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
  await until('!picking && $("drawer").inert')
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
  assert.deepEqual(await read('marks().map(t=>t.id)'), ['mark-nested'])
  await read('text.select()')
  await send('Input.insertText', { text: '' })
  await click('#targets .row button:last-child')
  await key('Escape')
  await settle()
  assert(await read(full))
  await pointer(...handle)
  await settle()
  await pointer(...await center('#pick'))
  await until('picking && $("tools").inert && $("cursor").textContent')
  await pointer(230, 348)
  await pointer(600, 432)
  await until('marks().length===2')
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
  await click('[data-similar="mark-flat"]')
  await until('!$("chooser").hidden && $("reason").textContent.includes("Same tag")')
  assert.deepEqual(await read('Array.from($("matches").children,b=>b.dataset.mark)'), ['mark-nested'])
  await click('#matches button')
  await until('marks().length===1')
  await click('#matches button')
  await until('marks().length===2')
  await key('Escape')
  assert(
    await read(
      full + ' && $("tools").getBoundingClientRect().bottom>=$("drawer").getBoundingClientRect().bottom',
    ),
  )
  const line = await center('#pages')
  const last = await center('#restore')
  assert(Math.abs(line[1] - last[1]) < 1 && last[0] - line[0] > 240 && last[1] > 800)
  assert(Math.hypot(last[0] - handle[0], last[1] - handle[1]) < 1, 'Launcher moved on expansion')
  assert.deepEqual(await read('marks().map(t=>t.id)'), ['mark-flat', 'mark-nested'])
  assert.equal(await read('marks().length'), 2)
  await click('#side')
  await settle()
  assert(await read(full + ' && $("float").getBoundingClientRect().left<25'))
  for (const edge of ['bottom', 'top', 'right']) {
    await click('#side')
    assert.equal(await read('$("float").dataset.edge'), edge)
  }
  await settle()
  await type('\nKeep the comparison linked to the source.')
  await click('#mic')
  assert.equal(await read('!!window.rec'), false)
  await click('#startVoice')
  // A late final cannot reclaim the provisional phrase after a keyboard correction.
  await read('rec.onresult({resultIndex:0,results:[{isFinal:false,0:{transcript:"Include others"}}]})')
  assert(await read('text.value.endsWith("Include others")'))
  await read('text.focus(),text.setSelectionRange(text.value.indexOf("others"),text.value.length)')
  await send('Input.insertText', { text: 'both' })
  await read('rec.onresult({resultIndex:0,results:[{isFinal:true,0:{transcript:"Include others"}}]})')
  assert(await read('text.value.endsWith("Include both")'))
  await click('#mic')
  await type(' cases.')
  await navigate('Page.reload')
  await until('document.querySelector("iframe.current")')
  await click('#write')
  assert.equal(await read('$("author").value'), 'Reviewer')
  assert.equal(
    await read('text.value'),
    '\nKeep the comparison linked to the source. Include both cases.',
  )
  const second = await start()
  // Alt enters the amount inside the large flat-workload button.
  await click('#pick')
  await pointer(220, 304, true)
  await until('marks().length===1')
  assert.match(await read('marks()[0].id'), /^@/)
  await pointer(220, 304, true)
  await until('!marks().length')
  await click('#pick')
  const revision = initialHTML.replace('Slipstream', 'Revised')
  const revised = digest(revision)
  assert(await read('document.activeElement===frame'))
  writeFileSync(file, revision)
  await until('frame.title==="A · Revised"')
  assert.notEqual(revised, original)
  assert(await read('document.activeElement===frame'), 'Refresh lost design keyboard focus')
  await key('Space', 10)
  await until("document.activeElement===$('pages')")
  await settle()
  await key('ArrowLeft')
  assert(await read('$("variants").contains(document.activeElement)'))
  await key('ArrowRight')
  assert(await read('document.activeElement===$("pages")'))
  await key('ArrowDown')
  assert(await read('document.activeElement===$("versions")'))
  await key('ArrowLeft')
  assert(await read('document.activeElement===$("older") && $("newer").disabled'))
  await capture('steps')
  await pointer(...await center('#older'))
  await until(
    '$("older").disabled && location.hash.split("/")[1]==="' + original +
      '" && frame.title==="A · Slipstream"',
  )
  await pointer(...await center('#newer'))
  await until(
    '$("newer").disabled && location.hash.split("/")[1]==="' + revised +
      '" && frame.title==="A · Revised"',
  )
  assert(await read(full + ' && $("drawer").inert'))
  await key('Escape')
  await key('Escape')
  use(first)
  await until('document.querySelector("#basis").textContent.includes("Newer")')
  assert.equal(await read('location.hash.split("/")[1]'), original)
  await click('#send')
  await until('document.querySelector("#discussion article")')
  await type('Unsent reply')
  use(second)
  await until('!document.querySelector("#unread").hidden')
  await click('#inbox')
  await click('#threads button')
  await until('location.hash.split("/")[1]==="' + original + '" && frame.title==="A · Slipstream"')
  assert.equal(await read('text.value'), '')
  await identify('Designer')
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
  assert(await read(full + ' && $("float").hasAttribute("data-tucked") && $("drawer").inert'))
  await key('Space', 10)
  await until('document.activeElement===text')
  assert(await read('!$("float").hasAttribute("data-tucked")'))
  assert.deepEqual(
    await read('[text.value,text.selectionStart,text.selectionEnd,location.hash.split("/").length===4]'),
    [
      'Unsent reply',
      2,
      6,
      true,
    ],
  )
  await click('#hide')
  assert(await read('$("float").hasAttribute("data-tucked") && $("drawer").inert'))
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
  assert.equal(await read('location.hash.split("/")[1]'), original)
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
  await until('location.hash==="#A" && frame.title==="A · Revised"')
  await click('#write')
  await type('Whole page')
  await click('#send')
  await until('document.querySelector("#discussion article")')
  assert.equal(await read('$("targets").querySelector(".tag + span").textContent'), 'Whole design')
  // Reverting restores the first page's content, but occupies a new stop.
  // The same conversation must not appear under it twice.
  await click('#versions')
  await click('#history .save')
  await until('location.hash==="#A/' + revised + '"')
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
  assert.equal(await read('location.hash.split("/")[1]'), original)
  await capture('revert')
  await click('#pages')
  for (const i of [2, 3, 4, 5]) {
    await click('#proposals button:nth-child(' + i + ')')
    await until('location.hash[1]==="' + 'ABCDE'[i - 1] + '"')
  }
  // A keyboard search can add named elements from two different pages.
  for (const key of ['E', 'B']) {
    if (key === 'B') {
      await click('#pages')
      await click('#proposals button:nth-child(2)')
      await until('location.hash[1]==="B"')
    }
    await click('#write')
    await click('#search')
    await until('!$("chooser").hidden && $("matches").children.length')
    await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter' })
    await until('$("chooser").hidden')
  }
  assert.deepEqual(await read('marks().map(t=>t.key)'), ['E', 'B'])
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
  await until('location.hash[1]==="E"')
  await until('location.hash.endsWith("/0")')
  await click('#discussion .concept')
  assert.equal(await read('$("find").value'), '[[reading order]]')
  assert.equal(await read('$("threads").querySelectorAll("button").length'), 1)
  await click('#restore')
  await click('#guide')
  await click('#theme')
  await click('#theme')
  assert.equal(await read('document.documentElement.dataset.theme'), 'light')
  await click('#restore')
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
  await click('#restore')
  await click('#restore')
  assert(await read(full + ' && !$("tools").inert'))
  await key('Escape')
  assert(await read('$("tools").inert'))
  // Post directly at the mark. The other browser must receive it while
  // the author stays on the proposal with no panel open.
  await key('Enter', 10)
  await until('picking && $("cursor").textContent')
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
  await until('!picking && $("quick").hidden')
  assert(await read(full + ' && $("drawer").inert'))
  use(first)
  await key('Space', 10)
  await click('#inbox')
  await until('$("threads").textContent.includes("Inline from the narrow screen")')
  const posted = async () => (await (await fetch(new URL('/state', url))).json()).messages
  const beforeStaging = await posted()
  const received = beforeStaging.at(-1)
  assert.equal(received.text, 'Inline from the narrow screen')
  assert.equal(received.targets.length, 1)

  // Docking reserves space for both panes. Moving the keyboard divider must
  // redistribute their height without shrinking the proposal a second time.
  await click('#pages')
  await click('#divide')
  await click('#dock')
  await settle()
  const width = await read('frame.offsetWidth')
  assert(width > 0 && width < await read('innerWidth'))
  assert(await read('frame.getBoundingClientRect().right <= $("float").getBoundingClientRect().left'))
  const heights = () => read('[$("pagesView").offsetHeight,$("versionsView").offsetHeight]')
  const [upper, lower] = await heights()
  assert(upper > 0 && lower > 0)
  await read('document.querySelector(".split-divider").focus()')
  await key('ArrowDown')
  const [taller, shorter] = await heights()
  assert(taller > upper && shorter < lower)
  assert.equal(await read('frame.offsetWidth'), width)
  await key('ArrowUp')
  assert.deepEqual(await heights(), [upper, lower])
  await click('#dock')
  await settle()
  assert(await read(full))
  await click('#divide')

  // Open the editor from the sandbox, using the modifier set in the host.
  await click('#guide')
  await read(
    '($("modifier").value="alt",$("modifier").dispatchEvent(new Event("change",{bubbles:true})))',
  )
  assert(await read('$("write").getAttribute("aria-keyshortcuts").includes("Alt+Shift+M")'))
  await click('#restore')
  await settle()
  await read('frame.focus()')
  assert(await read('document.activeElement===frame && $("drawer").inert'))
  await key('KeyM', 9)
  await until('document.activeElement===text && !$("drawer").inert')

  // Each note starts with mark 1 on its own proposal. Pick in reverse order.
  // Combining must rebase citations, retain both originals and publish neither.
  for (const [index, label] of ['First', 'Second'].entries()) {
    if (index) {
      await key('Digit2', 10)
      await until('location.hash[1]==="B"')
    }
    await click('#search')
    await until('!$("chooser").hidden && $("matches").children.length')
    await key('Enter')
    await until('marks().length===1')
    await type('[' + label + '](#1)')
    await click('#stage')
    await until(
      '!text.value && !marks().length && $("collection").querySelectorAll("input").length===' +
        (index + 1),
    )
  }
  await click('#collection .row:last-child input')
  await click('#collection .row:nth-child(2) input')
  await click('[data-combine]')
  await until('marks().length===2')
  assert.equal(await read('text.value'), '[First](#1)\n\n[Second](#2)')
  assert.deepEqual(await read('marks().map(t=>t.key)'), ['A', 'B'])
  assert.equal(await read('$("collection").querySelectorAll("input").length'), 2)
  assert.deepEqual(await posted(), beforeStaging)
  await click('#walk')
  assert(await read('$("send").disabled'))
  for (
    const [index, line, question] of [[1, 'Start with the curve.', ''], [
      2,
      'Now compare the reversal.',
      'Keep both?',
    ]]
  ) {
    for (const [tag, words] of [['textarea', line], ['input', question]]) {
      if (!words) continue
      await read('document.querySelector("#walkView div:nth-child(' + index + ') ' + tag + '").focus()')
      await send('Input.insertText', { text: words })
    }
  }
  await navigate('Page.reload')
  await until('frame')
  await click('#write')
  assert.equal(await read('$("walkView").querySelector("input:last-of-type").value'), '')
  assert.equal(await read('$("walkView").querySelector("div:last-child input").value'), 'Keep both?')
  await click('#send')
  await until('$("playWalk") && $("discussion").children.length===1')
  const walk = (await posted()).at(-1)
  assert.deepEqual(walk.walk, [{ text: 'Start with the curve.' }, {
    text: 'Now compare the reversal.',
    question: 'Keep both?',
  }])
  use(second)
  await key('Space', 10)
  await click('#inbox')
  await read('$("find").focus(),$("find").select()')
  await send('Input.insertText', { text: 'Keep both?' })
  await until('$("threads").textContent.includes("First")')
  await click('#root-' + walk.id)
  await until('$("caption")?.textContent==="Start with the curve." && location.hash.endsWith("/0")')
  await click('#nextStep')
  await until('$("question")?.textContent==="Keep both?" && location.hash.endsWith("/1")')
  assert.equal(await read('location.hash.split("/")[1]'), walk.targets[1].version)
  await click('#answerStep')
  await type('Only the second.')
  await click('#prevStep')
  await until('location.hash.endsWith("/0")')
  assert(await read('$("detachAnswer").textContent.includes("2")'))
  await click('#send')
  use(first)
  await until('$("discussion").textContent.includes("Only the second.")')
  const answer = (await posted()).at(-1)
  assert.equal(answer.answer, 1)
  assert.equal(answer.parent, walk.id)
  await click('#discussion article:last-child > button')
  await until('$("caption").textContent==="Now compare the reversal." && location.hash.endsWith("/1")')
  await capture('walk')
  // B is on screen. Read the first mark from A and check the source
  // line against the bytes of the revision that mark actually cited.
  await click('#targets .row:first-child [data-source]')
  await until('$("source").querySelector("pre")')
  const pinned = await (await fetch(new URL('/design/A/' + walk.targets[0].version, url))).text()
  const declaration = pinned.split('\n').findIndex((l) => l.includes("tag('tools',"))
  assert(declaration > 0)
  assert(
    await read(
      '$("source").querySelector("pre").textContent.startsWith("L' + (declaration + 1) + '  ")',
    ),
  )
  assert.equal(await read('$("source").querySelector("mark").textContent'), "tag('tools',")
  await click('#source button')
  // The return walk gets its own marks and question. Going back to the
  // previous walk must never create a second response or a new task.
  await click('#returnWalk')
  await until('marks().length===1 && $("walkView").querySelector("textarea")')
  assert.deepEqual(await read('marks()[0]'), walk.targets[1])
  await send('Input.insertText', { text: 'Try the other rail.' })
  await type('I propose this route.')
  await click('#send')
  await until('$("caption")?.textContent==="Try the other rail."')
  const returned = (await posted()).at(-1)
  assert.deepEqual(returned.responds, { thread: walk.id, step: 1 })
  await click('#discussion article > button')
  await until('$("caption")?.textContent==="Now compare the reversal." && location.hash.endsWith("/1")')
  await click('#discussion [data-returned]')
  await until('$("caption")?.textContent==="Try the other rail."')
  assert.equal((await posted()).length, beforeStaging.length + 3)
  assert.deepEqual(errors, [])
  console.log(
    'Floating tools, docking, split panes, modifiers, selection, staged citations, pinned revisions, corrected provisional speech, live replies, return walks and draft restoration passed.',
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
