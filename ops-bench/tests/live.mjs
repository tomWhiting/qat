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
// Measure the actual captions and outlines, independently of coordinates
// posted to the host. CDP can inspect the bridge's closed shadow tree.
async function selectionBounds(room) {
  const { root } = await send('DOM.getDocument', { depth: -1, pierce: true })
  const { nodeId } = await send('DOM.querySelector', {
    nodeId: root.nodeId,
    selector: 'iframe.current',
  })
  const { node } = await send('DOM.describeNode', { nodeId, depth: 1, pierce: true })
  if (node.contentDocument) return measureSelection(node.contentDocument.nodeId)
  // Site isolation can put the sandbox in a separate renderer. Measure
  // the same DOM in that frame's session and restore the parent session.
  use(undefined)
  const { targetInfos } = await send('Target.getTargets')
  assert(targetInfos.some((t) => t.type === 'iframe' && t.targetId === node.frameId))
  const { sessionId } = await send('Target.attachToTarget', {
    targetId: node.frameId,
    flatten: true,
  })
  use(sessionId)
  try {
    const { root } = await send('DOM.getDocument', { depth: -1, pierce: true })
    return await measureSelection(root.nodeId)
  } finally {
    use(undefined)
    await send('Target.detachFromTarget', { sessionId })
    use(room)
  }
}
async function measureSelection(doc) {
  const { nodeId: cover } = await send('DOM.querySelector', {
    nodeId: doc,
    selector: 'body > div[aria-hidden=true]',
  })
  const { node: host } = await send('DOM.describeNode', { nodeId: cover, pierce: true })
  const shadow = host.shadowRoots[0].nodeId
  async function boxes(nodeId, selector) {
    const { nodeIds } = await send('DOM.querySelectorAll', { nodeId, selector })
    return Promise.all(nodeIds.map(async (nodeId) => {
      if (selector === '.group') {
        const { object } = await send('DOM.resolveNode', { nodeId })
        const result = await send('Runtime.callFunctionOn', {
          objectId: object.objectId,
          functionDeclaration:
            'function(){return Promise.allSettled(this.getAnimations().map(a=>a.finished))}',
          awaitPromise: true,
        })
        assert(!result.exceptionDetails)
      }
      const { model } = await send('DOM.getBoxModel', { nodeId })
      const [left, top, right, , , bottom] = model.border
      return { left, top, right, bottom }
    }))
  }
  const captions = await boxes(doc, '[data-review^="mark-"] [data-review-anchor]')
  const marks = await boxes(shadow, '.mark')
  const groups = await boxes(shadow, '.group')
  assert.equal(captions.length, 2)
  assert.equal(marks.length, 2)
  assert.equal(groups.length, 1)
  const [group] = groups
  for (const side of ['left', 'top', 'right', 'bottom']) {
    const lower = side === 'left' || side === 'top'
    const edge = (lower ? Math.min : Math.max)(...captions.map((r) => r[side]))
    assert(Math.abs(group[side] - edge - (lower ? -10 : 10)) <= 1, 'Combined selection ' + side)
    assert(
      marks.every((m) => lower ? m[side] > group[side] : m[side] < group[side]),
      'Mark outside group',
    )
  }
  return group
}
const digest = (html) => createHash('sha256').update(html).digest('hex')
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
async function identify(text) {
  await read('$("author").focus()')
  assert(await read('document.activeElement===$("author") && !$("author").value'))
  await send('Input.insertText', { text })
}
async function key(code, modifiers = 0) {
  for (const type of ['keyDown', 'keyUp']) {
    // A code-only Enter reaches key handlers but never activates a native
    // button in Chromium. Include the character on key down.
    const enter = code === 'Enter' && !modifiers
      ? { windowsVirtualKeyCode: 13, text: type === 'keyDown' ? '\r' : '' }
      : {}
    await send('Input.dispatchKeyEvent', {
      type,
      modifiers,
      code,
      key: code === 'Space' ? ' ' : code,
      ...enter,
    })
  }
}
const full = 'frame.offsetWidth===innerWidth && frame.offsetHeight===innerHeight'
const center = (id) =>
  read(
    `(()=>{const b=document.querySelector('${id}').getBoundingClientRect();return [b.x+b.width/2,b.y+b.height/2]})()`,
  )
const move = (x, y) => send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
// Hold the replacement HTML until the shortcut has reached the host.
// The response, snapshot and frame commands all come from the real room.
function holdRevision() {
  const current = () => document.querySelector('iframe.current').contentWindow
  const probe = globalThis.revisionProbe = { keys: [] }
  const get = globalThis.fetch
  globalThis.fetch = async (...args) => {
    const response = await get(...args)
    if (response.ok && new URL(response.url).pathname.startsWith('/design/A/')) {
      globalThis.fetch = get
      await new Promise((release) => {
        probe.release = release
      })
    }
    return response
  }
  addEventListener('keydown', (e) => {
    if (e.code === 'Space') probe.keys.push('host')
  }, true)
  addEventListener('message', (event) => {
    if (event.source !== current()) return
    const { kind, payload } = event.data
    if (kind === 'snapshot') probe.from = payload.focus
    if (kind === 'key' && payload === 'Space') probe.keys.push('frame')
    if (kind === 'list') probe.restored = [payload.state.focus, payload.state.tab]
  }, true)
}
async function restoredFocus() {
  // The list reply from the new frame is ordered after reviewRestore.
  await read('revisionProbe.restored=null,frame.contentWindow.postMessage({kind:"list"},"*")')
  await until('!!revisionProbe.restored')
  await settle()
  return read(
    '[document.activeElement.id || document.activeElement.localName,$("float").dataset.mode,...revisionProbe.restored]',
  )
}
async function lateRevision(file, revision, initialHTML) {
  await pointer(220, 304)
  assert(await read('document.activeElement===frame'))
  await read('(' + holdRevision + ')()')
  writeFileSync(file, revision)
  await until('!!revisionProbe.release')
  assert.equal(await read('revisionProbe.from'), 'mark-flat')
  assert.deepEqual(
    await read('[document.activeElement===frame,frame.title,$("tools").inert]'),
    [true, 'A · Slipstream', true],
  )
  await key('Space', 10)
  await until('document.activeElement===$("pages")')
  assert.deepEqual(await read('revisionProbe.keys'), ['frame'])
  await read('revisionProbe.release()')
  await until('frame.title==="A · Revised"')
  assert.deepEqual(
    await restoredFocus(),
    ['pages', 'quick', '', 'evidence'],
    'A late revision took focus from Designs',
  )
  await key('ArrowLeft')
  assert(await read('$("variants").contains(document.activeElement)'))
  // With no intervening shortcut, the design must keep keyboard focus.
  await key('Escape')
  await key('Escape')
  await pointer(600, 432)
  assert(await read('document.activeElement===frame && $("tools").inert'))
  writeFileSync(file, initialHTML)
  await until('frame.title==="A · Slipstream"')
  assert.deepEqual(
    await restoredFocus(),
    ['iframe', 'closed', 'mark-nested', 'evidence'],
    'A focused design lost its keyboard destination on refresh',
  )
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
  const posted = async () => (await (await fetch(new URL('/state', url))).json()).messages
  const first = await start()
  await capture('idle')
  const file = join(designs, 'a.html')
  const initialHTML = readFileSync(file, 'utf8')
  const original = digest(initialHTML)
  assert(await read(full), 'The untouched design must occupy the viewport')
  const handle = await center('#restore')
  const glyph = await center('#restore svg')
  const aligned = async () => {
    const [x, y] = await center('#restore svg')
    assert(Math.hypot(x - handle[0], y - handle[1]) < 1, 'Launcher glyph off centre')
    assert(Math.hypot(x - glyph[0], y - glyph[1]) < 1, 'Launcher glyph moved')
  }
  await aligned()
  assert(handle[0] > 1380 && handle[1] > 840, 'Toolbox should start in the bottom right corner')
  await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: handle[0], y: handle[1] })
  await until('!$("tools").inert')
  await settle()
  await capture('peek')
  await click('#expand')
  await settle()
  await aligned()
  assert(await read('!$("drawer").inert && $("expand").ariaLabel==="Quick actions"'))
  const switchAt = await center('#expand')
  assert(Math.abs(switchAt[1] - handle[1]) < 1 && Math.abs(switchAt[0] - handle[0]) < 50)
  await click('#expand')
  await settle()
  await aligned()
  const backAt = await center('#expand')
  assert(Math.abs(backAt[0] - handle[0]) < 1 && Math.abs(backAt[1] - handle[1]) < 50)
  await click('#restore')
  await settle()
  await move(500, 100)
  await move(...handle)
  await settle()
  assert(await read(full))
  const [x, y] = await center('#pages')
  assert(Math.abs(handle[0] - x) < 1 && y < handle[1], 'Expand in the same column')
  await move(x, y)
  await until('!$("variants").inert')
  await settle()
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
  // Choose the upper left caption last. A pen following the last selection
  // would now miss the group's far corner, even with the correct padding.
  await key('ArrowRight')
  await key('Space')
  await until('marks().length===1')
  await key('ArrowLeft')
  await key('Enter')
  await until('marks().length===2')
  await settle()
  await capture('keyboard')
  assert.deepEqual(await read('marks().map(t=>t.id)'), ['mark-nested', 'mark-flat'])
  assert(await read(full + ' && $("tools").inert'))
  await aligned()
  assert(
    await read(
      '!/[0-9]/.test($("restore").innerText) && getComputedStyle($("restore")).backgroundColor==="rgba(0, 0, 0, 0)"',
    ),
    'Selection filled or numbered the launcher',
  )
  assert(
    await read(
      '!$("selectionTray").hidden && $("selectionTray").querySelectorAll("li").length===2',
    ),
    'Two marks should be available in the selection tray',
  )
  const group = await selectionBounds(first)
  const pen = await read('$("quick").getBoundingClientRect().toJSON()')
  assert(
    Math.abs(pen.left - group.right - 8) <= 1 && Math.abs(pen.top - group.bottom - 8) <= 1,
    'Pen must sit diagonally beyond the combined selection',
  )
  await key('KeyC')
  await until('$("quick").contains(text) && document.activeElement===text')
  assert(await read('$("drawer").inert && $("noteScope").textContent.includes("2 marks")'))
  await type('Keep this')
  await settle()
  await capture('inline')
  assert(
    await read(
      `!Array.from(document.querySelectorAll('#noteBar,#foldNote,#quick #author,#quick [data-listen=draft]')).some(el=>el.checkVisibility())`,
    ),
    'Unexpected controls in the inline draft',
  )
  const note = await read('$("quick").getBoundingClientRect().toJSON()')
  assert(
    note.bottom <= group.top - 21 || note.top >= group.bottom,
    'Leave the mark and its label visible',
  )
  await click('#send')
  await identify('Reviewer')
  assert.deepEqual(await posted(), [])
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
  assert(
    await read(`(() => {
    const count=$('count')
    if (!count.checkVisibility() || count.textContent !== '2') return false
    const style=getComputedStyle(count)
    return style.position==='absolute' && parseFloat(style.borderRadius)>=count.offsetHeight/2
  })()`),
    'Selection count should be a round badge',
  )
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
  assert.deepEqual(await read('marks().map(t=>t.id)'), ['mark-flat'])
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
  await click('#tour')
  assert(await read('$("float").hasAttribute("data-ob-guide")'))
  await key('Escape')
  assert(
    await read(
      '!$("float").hasAttribute("data-ob-guide") && !$("drawer").inert && $("tour").ariaPressed==="false" && !$("side").hasAttribute("aria-describedby")',
    ),
  )
  await click('[data-suggest="mark-flat"]')
  await until('!$("proposal").hidden')
  await read('document.querySelector("#proposal [tabindex]").focus()')
  await key('ArrowLeft')
  assert(await read('!document.querySelector(".ob-suggest-undo").disabled'))
  await click('.ob-suggest-undo')
  await key('Escape')
  assert(await read('$("proposal").hidden && !$("drawer").inert'))
  await click('[data-similar="mark-flat"]')
  await until('!$("chooser").hidden && $("reason").textContent.includes("Same tag")')
  assert.deepEqual(await read('Array.from($("matches").children,b=>b.dataset.mark)'), [
    'mark-nested',
  ])
  await click('#matches button')
  await until('marks().length===1')
  await click('#matches button')
  await until('marks().length===2')
  await key('Escape')
  assert(
    await read(
      full +
        ' && $("tools").getBoundingClientRect().bottom>=$("drawer").getBoundingClientRect().bottom',
    ),
  )
  const line = await center('#pages')
  const last = await center('#restore')
  assert(Math.abs(line[1] - last[1]) < 1 && last[0] - line[0] > 240 && last[1] > 800)
  await aligned()
  assert(Math.hypot(last[0] - handle[0], last[1] - handle[1]) < 1, 'Launcher moved on expansion')
  assert.deepEqual(await read('marks().map(t=>t.id)'), ['mark-flat', 'mark-nested'])
  assert.equal(await read('marks().length'), 2)
  await click('#side')
  assert(await read('!$("surfaceEdges").hidden && $("float").dataset.edge==="right"'))
  assert(
    await read(
      '$("surfaceEdges").getBoundingClientRect().bottom<=$("composer").getBoundingClientRect().top',
    ),
    'The edge picker must leave the draft and Send visible',
  )
  await key('ArrowLeft')
  assert.equal(await read('document.activeElement.dataset.dockEdge'), 'left')
  await key('Escape')
  assert(
    await read(
      '$("surfaceEdges").hidden && document.activeElement===$("side") && $("float").dataset.edge==="right"',
    ),
  )
  await key('Enter')
  await key('ArrowLeft')
  await key('Enter')
  await settle()
  assert(await read(full + ' && $("float").getBoundingClientRect().left<25'))
  for (const edge of ['bottom', 'top', 'right']) {
    await click('#side')
    await click('#surfaceEdges [data-dock-edge=' + edge + ']')
    assert.equal(await read('$("float").dataset.edge'), edge)
  }
  await settle()
  await type('\nKeep the comparison linked to the source.')
  await click('#mic')
  assert.equal(await read('!!window.rec'), false)
  await click('#startVoice')
  // A late final cannot reclaim the provisional phrase after a keyboard correction.
  await read(
    'rec.onresult({resultIndex:0,results:[{isFinal:false,0:{transcript:"Include others"}}]})',
  )
  assert(await read('text.value.endsWith("Include others")'))
  await read('text.focus(),text.setSelectionRange(text.value.indexOf("others"),text.value.length)')
  await send('Input.insertText', { text: 'both' })
  await read(
    'rec.onresult({resultIndex:0,results:[{isFinal:true,0:{transcript:"Include others"}}]})',
  )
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
  assert(
    await read(
      '!picking && $("tools").inert && !$("float").hasAttribute("data-tucked") && $("float").dataset.mode==="closed"',
    ),
    'Unexpected tool state before the revision shortcut',
  )
  await key('Space', 10)
  await until("document.activeElement===$('pages')")
  await settle()
  assert(
    await read(
      'document.activeElement===$("pages") && !$("tools").inert && $("float").dataset.mode==="quick"',
    ),
    'Quick lost focus after the revision shortcut',
  )
  await key('ArrowLeft')
  assert(await read('$("variants").contains(document.activeElement)'))
  // The same flyout trades proposals for the selected design's saves.
  await key('Enter')
  assert.deepEqual(
    await read('Array.from($("variants").querySelectorAll("[data-save]"), b=>b.textContent)'),
    ['ARevision 2', 'ARevision 1'],
  )
  assert(await read('document.activeElement === $("variants").firstElementChild'))
  await key('Enter')
  assert(
    await read('document.activeElement?.dataset.key==="A" && $("variants").children.length===5'),
  )
  await key('ArrowRight')
  assert(await read('document.activeElement===$("pages")'))
  const clock = await center('#versions svg[data-glyph=time]')
  await key('ArrowDown')
  assert(
    await read('document.activeElement===$("versions") && $("versions").ariaDisabled==="true"'),
  )
  await key('ArrowLeft')
  assert(await read('document.activeElement===$("older")'))
  await key('ArrowRight')
  assert(await read('document.activeElement===$("versions")'))
  await key('Escape')
  assert(await read('$("steps").inert && !$("tools").inert'))
  await move(...clock)
  await until('!$("steps").inert')
  await settle()
  await capture('steps')
  assert(
    await read(
      '!$("position") && !$("newer") && $("versions").ariaDisabled==="true" && !$("versions").disabled',
    ),
  )
  const next = await center('#versions svg[data-glyph=timeForward]')
  const prev = await center('#older svg[data-glyph=timeBack]')
  assert(
    Math.hypot(next[0] - clock[0], next[1] - clock[1]) < 1,
    'Clock should become Forward in place',
  )
  assert(prev[0] < next[0] && Math.abs(prev[1] - next[1]) < 1, 'Back and Forward glyphs must align')
  await pointer(...await center('#older'))
  await until(
    '$("older").disabled && location.hash.split("/")[1]==="' + original +
      '" && frame.title==="A · Slipstream"',
  )
  await pointer(...next)
  await until(
    '$("versions").ariaDisabled==="true" && location.hash.split("/")[1]==="' + revised +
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
  await type('Do the two marks still read clearly together?')
  await click('#send')
  await identify('Designer')
  assert.equal((await posted()).length, 1)
  await click('#send')
  await until('document.querySelectorAll("#discussion article").length===2')
  await capture('conversation')
  use(first)
  await until('document.querySelectorAll("#discussion article").length===2')
  assert.equal(await read('text.value'), 'Unsent reply')
  assert.equal(await read('document.activeElement.id'), 'text')
  await read('text.setSelectionRange(2,6)')
  await click('#expand')
  assert(await read('$("float").dataset.mode==="quick"'))
  await click('#expand')
  assert.deepEqual(await read('[text.value,text.selectionStart,text.selectionEnd]'), [
    'Unsent reply',
    2,
    6,
  ])
  await read('$("versions").dispatchEvent(new MouseEvent("click",{shiftKey:true,bubbles:true}))')
  assert(await read('!$("versionsView").hidden && !$("writeView").hidden && !$("composer").hidden'))
  await click('#divide')
  assert(await read('$("versionsView").hidden && !$("writeView").hidden'))
  await key('Space', 10)
  await settle()
  assert(await read(full + ' && $("float").hasAttribute("data-tucked") && $("drawer").inert'))
  await key('Space', 10)
  await until('document.activeElement===text')
  assert(await read('!$("float").hasAttribute("data-tucked")'))
  assert.deepEqual(
    await read(
      '[text.value,text.selectionStart,text.selectionEnd,location.hash.split("/").length===4]',
    ),
    [
      'Unsent reply',
      2,
      6,
      true,
    ],
  )
  // The moving edge crosses the stationary pointer. A scripted click
  // would miss the resulting leave/enter pair and immediate reopening.
  await settle()
  const [edgeX, edgeY] = await center('#hide')
  await pointer(edgeX, edgeY)
  await settle()
  assert(await read('$("float").hasAttribute("data-tucked") && $("drawer").inert'))
  await move(edgeX, edgeY + 1)
  assert(await read('$("drawer").inert'), 'A small nudge at the grip reopened the workspace')
  await move(500, 100)
  await move(1437, edgeY)
  await until('!$("drawer").inert')
  assert.equal(await read('text.value'), 'Unsent reply')
  // Hover leaves keyboard focus in the design. The shortcut comes
  // back to the parent asynchronously via the frame bridge.
  await key('Space', 10)
  await until('$("float").hasAttribute("data-tucked") && $("drawer").inert')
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
  await until('$("basis").textContent.includes("v1 ·") && $("history").children.length===3')
  assert(await read('$("older").disabled && $("versions").dataset.canAdvance==="true"'))
  await click('#history .save')
  await until('$("basis").textContent.includes("v3 ·") && $("history").children.length===3')
  assert(await read('!$("older").disabled && $("versions").dataset.canAdvance==="false"'))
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
  await click('#insertMark')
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
  await click('#expand')
  await click('#guide')
  assert(await read('!$("preferences").inert && $("drawer").inert'))
  await click('#appearance')
  await click('#appearance')
  await click('#motion')
  assert.equal(await read('document.documentElement.dataset.motion'), 'off')
  await click('#motion')
  assert.equal(await read('document.documentElement.dataset.motion'), 'system')
  await click('#allSettings')
  assert(await read('!$("guideView").hidden && !$("drawer").inert'))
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
  await click('#restore')
  await click('#inbox')
  await click('#allThreads')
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
  await until('!$("drawer").inert')
  await click('#expand')
  await until('$("unread").hidden===false')
  await click('#inbox')
  assert(await read('!$("recent").inert && $("drawer").inert'))
  await click('#allThreads')
  await until('$("threads").textContent.includes("Inline from the narrow screen")')
  const beforeStaging = await posted()
  const received = beforeStaging.at(-1)
  assert.equal(received.text, 'Inline from the narrow screen')
  assert.equal(received.targets.length, 1)

  // Docking reserves space for both panes. Moving the keyboard divider must
  // redistribute their height without shrinking the proposal a second time.
  await click('#pages')
  await click('#integrate')
  assert(await read('$("inlineHistory").contains($("tree")) && $("tree").childElementCount>0'))
  await click('#integrate')
  await click('#divide')
  await click('#dock')
  await settle()
  const width = await read('frame.offsetWidth')
  assert(width > 0 && width < await read('innerWidth'))
  assert(
    await read('frame.getBoundingClientRect().right <= $("float").getBoundingClientRect().left'),
  )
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
    if (!index) await click('#delivery')
    assert(await read('$("delivery").textContent==="Staged" && $("send").dataset.icon==="stage"'))
    await click('#send')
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
  assert(await read('$("send").disabled && $("delivery").textContent==="Staged"'))
  await click('#delivery')
  assert(await read('$("send").disabled && $("delivery").textContent==="Live"'))
  for (
    const [index, line, question] of [[1, 'Start with the curve.', ''], [
      2,
      'Now compare the reversal.',
      'Keep both?',
    ]]
  ) {
    for (const [tag, words] of [['textarea', line], ['input', question]]) {
      if (!words) continue
      await read(
        'document.querySelector("#walkView div:nth-child(' + index + ') ' + tag + '").focus()',
      )
      await send('Input.insertText', { text: words })
    }
  }
  await read('document.querySelector("#walkView textarea").setSelectionRange(15,20)')
  await click('#walkView .walk-label')
  await until('document.activeElement.placeholder==="Speaker"')
  await send('Input.insertText', { text: 'A' })
  await read('document.querySelector(".walk-labels input[placeholder^=Tone]").focus()')
  await send('Input.insertText', { text: 'wry' })
  await click('.walk-labels > button:last-child')
  await click('#delivery')
  await click('#send')
  await until(
    '!text.value && !marks().length && document.querySelectorAll("[data-recall]").length===3',
  )
  await click('#collection .row:last-child [data-recall]')
  await until('marks().length===2')
  assert.deepEqual(await posted(), beforeStaging)
  await click('#delivery')
  await navigate('Page.reload')
  await until('frame')
  await click('#write')
  assert.equal(await read('$("walkView").querySelector("input:last-of-type").value'), '')
  assert.equal(
    await read('$("walkView").querySelector("div:last-child input").value'),
    'Keep both?',
  )
  await click('#send')
  await until('$("playWalk") && $("discussion").children.length===1')
  const walk = (await posted()).at(-1)
  assert.match(await read('$("saving").textContent'), /Posted to room · 2 steps · /)
  assert.equal(await read('JSON.parse(localStorage.getItem("bench.room.v1.lastPost"))'),walk.id)
  assert.deepEqual(walk.walk, [{
    text: 'Start with the curve.',
    readings: [{ start: 15, end: 20, speaker: 'A', tone: 'wry' }],
  }, {
    text: 'Now compare the reversal.',
    question: 'Keep both?',
  }])
  use(second)
  await key('Space', 10)
  await until('!$("tools").inert')
  await click('#inbox')
  assert(await read('!$("recent").inert && $("drawer").inert'))
  await click('#allThreads')
  await read('$("find").focus(),$("find").select()')
  await send('Input.insertText', { text: 'Keep both?' })
  await until('$("threads").textContent.includes("First")')
  await click('#root-' + walk.id)
  await until(
    '$("caption")?.textContent==="Start with the A · wry curve." && location.hash.endsWith("/0")',
  )
  assert.equal(await read('$("caption").querySelector(".walk-phrase").textContent'), 'curve')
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
  await until(
    '$("caption").textContent==="Now compare the reversal." && location.hash.endsWith("/1")',
  )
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
      '$("source").querySelector("pre[data-source-hit]").textContent.startsWith("L' +
        (declaration + 1) + '  ")',
    ),
  )
  assert.equal(await read('$("source").querySelector("mark").textContent'), "tag('tools',")
  assert.deepEqual(
    await read('Array.from($("source").querySelectorAll("pre code"),el=>el.textContent)'),
    pinned.split('\n').slice(declaration - 2, declaration + 3).map((line) =>
      line.length > 160 ? line.slice(0, 160) + '…' : line
    ),
  )
  assert(await read('$("source").querySelector("[data-syntax=keyword]")'))
  await click('#source .ob-source-bar:last-child button')
  assert.equal(await read('$("source").querySelectorAll("pre").length'), 17)
  assert(
    await read(
      '(()=>{const a=$("source").querySelector("mark").getBoundingClientRect(), b=$("source").querySelector(".ob-code").getBoundingClientRect();return a.top>=b.top && a.bottom<=b.bottom})()',
    ),
  )
  await click('#source button')
  assert(await read('$("source").hidden && document.activeElement.dataset.source==="tools"'))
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
  await until(
    '$("caption")?.textContent==="Now compare the reversal." && location.hash.endsWith("/1")',
  )
  await click('#discussion [data-returned]')
  await until('$("caption")?.textContent==="Try the other rail."')
  assert.equal((await posted()).length, beforeStaging.length + 3)
  await start()
  await lateRevision(file, revision, initialHTML)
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
