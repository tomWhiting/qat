// Quick toolbar and its transition to the full workspace, observed as a
// caller in the real room. Covers T01–T03, T05–T08, T11, T13–T14 and T16 with unmarked
// feedback, held Designs and a fixed launcher. Each journey gets its own
// browser. Navigation and feedback must settle on the same geometry
// with and without motion. The keyboard journey runs with motion off.
// A disposable archive holds the design copies and synthetic posts.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { chromium } from './browser.mjs'
const [browser] = process.argv.slice(2)
assert(browser, 'node toolbar.mjs CHROMIUM')
const dir = mkdtempSync(join(tmpdir(), 'toolbar-trace-'))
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
const digest = (html) => createHash('sha256').update(html).digest('hex')
const file = join(designs, 'a.html')
const initialHTML = readFileSync(file, 'utf8')
const original = digest(initialHTML)
const clients = []
let url, saved = false
const posted = async () => (await (await fetch(new URL('/state', url))).json()).messages
const round = (value) =>
  JSON.parse(JSON.stringify(value, (_, v) => typeof v === 'number' ? Math.round(v) : v))
const near = (a, b) => Math.abs(a - b) < 1
const noteOpen =
  '$("quick").hasAttribute("data-toolbar") && $("quick").contains($("composer")) && shown($("composer")) && $("drawer").inert'
const noteFolded = '!shown($("composer")) && $("drawer").inert'
const noteFull =
  '!$("drawer").inert && $("drawer").contains($("composer")) && shown($("composer")) && $("float").dataset.mode==="panel"'
const writing = '[text.value,text.selectionStart,text.selectionEnd,document.activeElement===text]'

// One isolated browser on the room. `still` passes must show no running
// animation after a gesture and reach the settled geometry at once.
async function room(pass, holdDeparture = false) {
  const still = pass !== 'motion'
  const client = chromium(browser)
  clients.push(client)
  const { send } = client
  const dom = (expression) =>
    `(()=>{
  const $ = (id) => document.getElementById(id)
  const text = $('text'), frame = document.querySelector('iframe.current')
  const shown = (el) => !!el && el.checkVisibility() && !el.closest('[inert]')
  const mid = (el) => { const b = el.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2] }
  // [id, x, y, tool]. Tools form the horizontal row beside the launcher.
  const tools = () => Array.from($('tools').querySelectorAll('button')).filter(shown)
    .map((b) => [b.id, ...mid(b), b.hasAttribute('data-tool')])
  const focused = () => document.activeElement !== document.body && shown(document.activeElement)
  return (${expression})
})()`
  const read = (expression) => client.read(dom(expression))
  const until = (expression) => client.until(dom(expression))
  const settle = () =>
    read(
      'new Promise(resolve=>requestAnimationFrame(()=>Promise.all(document.getAnimations().map(a=>a.finished.catch(()=>{}))).then(()=>resolve(true))))',
    )
  const at = (selector) => read('mid(document.querySelector(' + JSON.stringify(selector) + '))')
  const move = (x, y) => send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
  async function press(x, y) {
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
  async function key(code, modifiers = 0) {
    for (const type of ['keyDown', 'keyUp']) {
      // Chromium activates a native button only when Enter carries text.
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
  // Sample the running transitions at their midpoint without a timing
  // threshold, then let them continue from the visible position.
  const midway = (probe) =>
    read(`(()=>{
    getComputedStyle($('float')).width
    const list=document.getAnimations().filter(a=>a.playState==='running')
    for(const a of list){a.pause();a.currentTime=a.effect.getComputedTiming().endTime/2}
    const value=(${probe})
    for(const a of list)a.play()
    return {count:list.length,value,launcher:mid($('restore'))}
  })()`)
  await client.open()
  if (pass === 'reduced') {
    await send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
    })
  }
  if (holdDeparture) {
    // Install before the host listener. Only defer the current design's
    // notification, preserving its original source and event payload.
    await send('Page.addScriptToEvaluateOnNewDocument', {
      source: `
      if (self===top) addEventListener('message',event=>{
        if (!window.holdEdge || event.data?.kind!=='leftEdge' ||
          event.source!==document.querySelector('iframe.current')?.contentWindow) return
        event.stopImmediatePropagation()
        window.releaseEdge=()=>{
          window.holdEdge=false
          dispatchEvent(new MessageEvent('message',{data:event.data,source:event.source,origin:event.origin}))
        }
      },true)`,
    })
  }
  await client.navigate('Page.navigate', { url })
  await until('document.querySelector("iframe.current")')
  if (pass === 'off') await read('document.documentElement.dataset.motion="off"')
  if (!saved) {
    // A second save of A gives the quick history somewhere to go.
    writeFileSync(file, initialHTML.replace('</body>', "<!-- tag('tools', 'example') -->\n</body>"))
    assert.notEqual(digest(readFileSync(file, 'utf8')), original)
    saved = true
  }
  await until('!$("older").disabled')
  await settle()
  const handle = await at('#restore')
  assert(handle[0] > 1380 && handle[1] > 840, 'Launcher should rest in the lower right corner')
  assert(
    await read(
      'frame.offsetWidth===innerWidth && frame.offsetHeight===innerHeight && $("tools").inert && $("drawer").inert',
    ),
    'The design must fill the window while the tools are away',
  )
  const fixed = async (when, [x, y] = []) => {
    if (x === undefined) [x, y] = await at('#restore')
    assert(Math.hypot(x - handle[0], y - handle[1]) < 1, pass + ': launcher moved ' + when)
  }
  // After a gesture: nothing may still be travelling when motion is off.
  async function calm(when) {
    if (!still) return
    await read('new Promise(resolve=>requestAnimationFrame(()=>resolve(true)))')
    assert.equal(
      await read('document.getAnimations().filter(a=>a.playState==="running").length'),
      0,
      pass + ': motion is off but something animates ' + when,
    )
  }
  // Navigation is one column above the launcher, constant pitch, workspace
  // switch nearest. Tools are one low row leftwards from the launcher.
  function column(all, when) {
    toolRow(all.filter((b) => b[3]), when)
    const list = all.filter((b) => !b[3])
    const sorted = list.toSorted((a, b) => a[2] - b[2])
    assert(sorted.length > 3, pass + ': quick column missing ' + when)
    assert(
      sorted.every(([, x]) => near(x, handle[0])),
      pass + ': quick action left the column ' + when,
    )
    const nearest = sorted.at(-1)
    assert.equal(nearest[0], 'expand', pass + ': nearest action above the launcher ' + when)
    assert(
      nearest[2] < handle[1] && handle[1] - nearest[2] < 50,
      pass + ': switch not beside launcher ' + when,
    )
    const pitch = nearest[2] - sorted.at(-2)[2]
    for (let i = 1; i < sorted.length; i++) {
      assert(near(sorted[i][2] - sorted[i - 1][2], pitch), pass + ': icon pitch changed ' + when)
    }
    return pitch
  }
  function toolRow(list, when) {
    assert(list.length >= 2, pass + ': quick tool row missing ' + when)
    const sorted = list.toSorted((a, b) => b[1] - a[1])
    assert(
      sorted.every(([, x, y]) =>
        near(y, sorted[0][2]) && x < handle[0] && Math.abs(y - handle[1]) < 20
      ),
      pass + ': quick tools left the launcher row ' + when,
    )
    assert.equal(sorted[0][0], 'pick', pass + ': first tool not beside the launcher ' + when)
    assert(handle[0] - sorted[0][1] < 50, pass + ': tool row detached from launcher ' + when)
    const pitch = sorted[0][1] - sorted[1][1]
    assert(pitch >= 24, pass + ': tool targets overlap ' + when)
    for (let i = 1; i < sorted.length; i++) {
      assert(near(sorted[i - 1][1] - sorted[i][1], pitch), pass + ': tool pitch changed ' + when)
    }
  }
  // Destinations run through the launcher's centre along the other axis.
  // Quick tools belong to quick mode only.
  function row(list, when) {
    assert(list.every((b) => !b[3]), pass + ': quick tools shown in the workspace ' + when)
    assert(list.length > 3, pass + ': destinations missing ' + when)
    assert(
      list.every(([, , y]) => near(y, handle[1])),
      pass + ': destination off the launcher axis ' + when,
    )
    const nearest =
      list.toSorted((a, b) => Math.abs(a[1] - handle[0]) - Math.abs(b[1] - handle[0]))[0]
    assert.equal(nearest[0], 'expand', pass + ': nearest action beside the launcher ' + when)
    assert(Math.abs(nearest[1] - handle[0]) < 50, pass + ': switch not beside launcher ' + when)
  }
  return {
    pass,
    still,
    client,
    send,
    read,
    until,
    settle,
    at,
    move,
    press,
    key,
    midway,
    handle,
    fixed,
    calm,
    column,
    row,
  }
}

// T01, T07, T05, T06 and held Designs by pointer.
async function navigation(pass) {
  const r = await room(pass)
  const { read, until, settle, at, move, press, handle, fixed, still } = r
  await move(...handle)
  await until('!$("tools").inert')
  const rise = await r.midway('tools()')
  await r.calm('after hover')
  await settle()
  await fixed('on hover')
  const quick = await read('tools()')
  const pitch = r.column(quick, 'on hover')
  if (rise.count) {
    // The column rises as one unit. Its spacing mid-rise is the settled one.
    await fixed('mid-rise', rise.launcher)
    const ys = rise.value.filter((b) => !b[3]).map(([, , y]) => y).sort((a, b) => a - b)
    for (let i = 1; i < ys.length; i++) {
      assert(near(ys[i] - ys[i - 1], pitch), 'Icon pitch changed while the column rose')
    }
    const row = rise.value.filter((b) => b[3])
    assert(row.every(([, , y]) => near(y, row[0][2])), 'The tool row tilted while it arrived')
  } else assert(still, 'No transition observed on hover')
  assert(await read('$("restore").ariaExpanded==="true" && tools().every(([id])=>$(id).ariaLabel)'))
  await move(500, 100)
  await until('$("tools").inert')
  await fixed('after leaving a hover')
  await move(...handle)
  await until('!$("tools").inert')
  await settle()
  // T07. A steep path to the last design, then straight to the next action.
  const [x, y] = await at('#pages')
  await move(x, y)
  await until('!$("variants").inert')
  await settle()
  const [endX, endY] = await at('#variants button:last-child')
  const edge = await read('$("variants").getBoundingClientRect().right')
  const dx = x - edge
  assert(dx > 0 && endY > y + 90)
  for (const part of [.36, .65, .89, 1.1]) {
    await move(x - part * dx, y + (endY - y) * part * dx / (x - endX))
    assert(
      await read('!$("variants").inert'),
      pass + ': lost the diagonal before entering the choices',
    )
  }
  await move(endX, endY)
  assert(await read('!$("variants").inert'))
  await move(x, y)
  // T05. The clock turns into the root direction where it stands.
  const clock = await at('#versions')
  const resting = await read('$("versions").ariaLabel')
  await move(...clock)
  assert(
    await read('$("variants").inert && $("versions").ariaExpanded==="true" && !$("steps").inert'),
    pass + ': a direct move to the neighbouring action must work at once',
  )
  const pair = '[mid($("versions")),mid($("older")),$("steps").querySelectorAll("button").length]'
  const level = ([root, other, count], when) => {
    assert(near(root[0], clock[0]) && near(root[1], clock[1]), pass + ': clock moved ' + when)
    assert(near(other[1], root[1]), pass + ': revision pair not level ' + when)
    assert(other[0] < root[0], pass + ': companion should emerge on the left ' + when)
    assert.equal(count, 1, 'Only one companion slides out')
  }
  const slide = await r.midway(pair)
  await r.calm('opening revisions')
  if (slide.count) level(slide.value, 'mid-slide')
  // Reverse midway by going straight to the next action.
  await move(...await at('#inbox'))
  assert(await read('$("steps").inert && $("versions").ariaExpanded==="false"'))
  await settle()
  assert.equal(await read('$("versions").ariaLabel'), resting)
  assert.deepEqual(round(await at('#versions')), round(clock), 'Clock moved after a reversed slide')
  await move(...clock)
  await until('!$("steps").inert')
  await settle()
  level(await read(pair), 'settled')
  const names = await read('[$("versions").ariaLabel,$("older").ariaLabel]')
  assert(
    names[0] && names[1] && names[0] !== names[1] && names[0] !== resting,
    'Name each current action',
  )
  assert(
    await read(
      '$("versions").ariaDisabled==="true" && shown($("versions")) && !$("older").disabled',
    ),
    'At the latest save, show the unavailable direction in place',
  )
  const older = await at('#older')
  await move(...older)
  assert(await read('!$("steps").inert'), pass + ': lost the companion on the way across')
  await press(...older)
  await until('location.hash==="#A/' + original + '"')
  await settle()
  level(await read(pair), 'after stepping back')
  assert(
    await read(
      '$("older").disabled && $("older").checkVisibility() && $("versions").ariaDisabled==="false" && $("drawer").inert',
    ),
    'At the first save, keep Back in place and unavailable',
  )
  await press(...clock)
  await until('location.hash[1]==="A" && !location.hash.endsWith("' + original + '")')
  await fixed('after stepping revisions')
  // Held Designs. A click keeps the choices after the pointer leaves.
  await move(x, y)
  await until('!$("variants").inert')
  await press(x, y)
  await move(500, 100)
  await r.calm('holding Designs')
  await settle()
  assert(
    await read(
      '!$("variants").inert && !$("tools").inert && $("drawer").inert && $("float").dataset.mode==="quick"',
    ),
    pass + ': clicking Designs must hold its choices without opening the workspace',
  )
  await fixed('with Designs held')
  assert.deepEqual(round(await read('tools()')), round(quick), 'Holding Designs moved the column')
  // T06. A design gives way to its saves in the same place, with a way back.
  const saves = 'Array.from($("variants").querySelectorAll("[data-save]")).filter(shown)'
  const choices = 'Array.from($("variants").querySelectorAll("[data-key]")).filter(shown)'
  await r.client.click('#variants [data-key=A]')
  await until(saves + '.length>=2')
  assert(await read('$("drawer").inert && location.hash[1]==="A" && !$("variants").inert'))
  assert(
    await read(
      '(()=>{const b=Array.from($("variants").querySelectorAll("button:not([data-save])")).find(shown);b?.click();return !!b})()',
    ),
    'Saves need a way back to the designs',
  )
  await until(saves + '.length===0 && ' + choices + '.length>=2')
  await r.client.click('#variants [data-key=A]')
  await until(saves + '.length>=2')
  await read(saves + '.sort((a,b)=>a.dataset.save-b.dataset.save)[0].click()')
  await until('location.hash==="#A/' + original + '"')
  await settle()
  assert(
    await read('$("drawer").inert && focused()'),
    'Reaching an earlier save opened the workspace or lost focus',
  )
  await fixed('after choosing an earlier save')
  // Activating the launcher again dismisses the held column.
  await press(...handle)
  await until('$("tools").inert')
  await settle()
  await fixed('after dismissal')
  assert(
    await read(
      'frame.offsetWidth===innerWidth && frame.offsetHeight===innerHeight && $("restore").ariaExpanded==="false"',
    ),
  )
  assert.deepEqual(await posted(), [])
  assert.deepEqual(r.client.errors, [])
  r.client.stop()
  return { quick: round(quick) }
}

// Unmarked feedback beside the column, T02, T03 and T14 by pointer.
async function feedback(pass) {
  const r = await room(pass)
  const { read, until, settle, move, press, handle, fixed, client } = r
  const draft = ['Whole design note', 6, 12, true]
  await press(...handle)
  await until('!$("tools").inert')
  await move(500, 100)
  await settle()
  assert(
    await read('!$("tools").inert && $("float").dataset.mode==="quick"'),
    'A click holds the column',
  )
  const quick = await read('tools()')
  r.column(quick, 'held')
  // Quick retains its outside grip. A one-pixel nudge along that
  // edge after tucking must not reveal the column again.
  const [, edgeY] = await r.at('#hide')
  await press(...await r.at('#hide'))
  await settle()
  assert(await read('$("float").hasAttribute("data-tucked") && $("tools").inert'))
  await move(1437, edgeY + 1)
  assert(await read('$("float").hasAttribute("data-tucked") && $("tools").inert'))
  await move(500, 100)
  await move(1437, edgeY)
  await until('!$("tools").inert')
  await settle()
  // The empty Conversations menu should fit its one label. An extra
  // character of space is ample, even if the label changes on hover.
  await client.click('#inbox')
  await settle()
  const spare = await read(`(()=>{
    const text=document.createRange()
    text.selectNodeContents($('allThreads'))
    return $('recent').offsetWidth - text.getBoundingClientRect().width
  })()`)
  assert(spare >= 0 && spare <= 26, 'Excess space around All conversations: ' + spare)
  await client.click('#inbox')
  assert(await read('$("recent").inert && !$("tools").inert'))
  const labels = [await read('$("expand").ariaLabel')]
  await client.click('#write')
  await until(noteOpen)
  await r.calm('opening the small editor')
  await settle()
  assert(await read('document.activeElement===text'), 'Writing starts in the small editor')
  await r.send('Input.insertText', { text: draft[0] })
  await read('text.setSelectionRange(6,12)')
  await fixed('with the small editor open')
  const editor = await read(
    '(()=>{const a=$("quick").getBoundingClientRect(),b=$("restore").getBoundingClientRect();return {left:a.left,top:a.top,right:a.right,bottom:a.bottom,clear:!(a.left<b.right&&b.left<a.right&&a.top<b.bottom&&b.top<a.bottom),inside:a.left>=0&&a.top>=0&&a.right<=innerWidth&&a.bottom<=innerHeight}})()',
  )
  assert(
    editor.clear && editor.inside,
    pass + ': the small editor covers the launcher or leaves the window',
  )
  // Fold by its control and by Escape. Each return restores the writing.
  for (const fold of ['#returnToMarks', 'Escape']) {
    if (fold === 'Escape') await r.key('Escape')
    else await client.click(fold)
    await until(noteFolded)
    assert(await read('focused()'), pass + ': focus was lost folding the note with ' + fold)
    await fixed('with the note folded')
    await client.click('#write')
    await until(noteOpen)
    assert.deepEqual(
      await read(writing),
      draft,
      'Reopening must restore draft, selection and focus after ' + fold,
    )
  }
  // The distinct full editor action carries the writing into the workspace.
  await client.click('#expandNote')
  await until(noteFull)
  const widen = await r.midway('0')
  await r.calm('opening the workspace')
  if (widen.count) await fixed('while the workspace opened', widen.launcher)
  await settle()
  await fixed('in the workspace')
  assert.deepEqual(
    await read(writing),
    draft,
    'Opening the workspace must keep draft, selection and focus',
  )
  const panel = await read('tools()')
  r.row(panel, 'in the workspace')
  labels.push(await read('$("expand").ariaLabel'))
  assert(
    labels[0] && labels[1] && labels[0] !== labels[1],
    'Name the switch for its current action',
  )
  assert(await read('$("restore").ariaExpanded==="true"'))
  // T02 and T03. Back to quick tools, then out again and reverse midway.
  await client.click('#expand')
  await until('$("drawer").inert && $("float").dataset.mode==="quick"')
  await r.calm('returning to quick tools')
  await settle()
  await fixed('back in quick tools')
  assert(
    await read('focused() && text.value==="Whole design note"'),
    'Returning to quick tools lost focus or the draft',
  )
  assert.deepEqual(
    round(await read('tools()')),
    round(quick),
    'The column changed after visiting the workspace',
  )
  assert.equal(await read('$("expand").ariaLabel'), labels[0])
  await client.click('#expand')
  const out = await r.midway('0')
  if (out.count) await fixed('midway to the workspace', out.launcher)
  await client.click('#expand')
  await settle()
  await fixed('after reversing midway')
  assert(
    await read(
      '$("drawer").inert && $("float").dataset.mode==="quick" && focused() && text.value==="Whole design note"',
    ),
    pass + ': a reversed expansion must settle in quick tools with the draft',
  )
  assert.deepEqual(
    round(await read('tools()')),
    round(quick),
    'A reversed expansion left the column displaced',
  )
  await client.click('#expand')
  await until('!$("drawer").inert && $("float").dataset.mode==="panel"')
  await settle()
  assert.deepEqual(
    round(await read('tools()')),
    round(panel),
    'Destinations moved on the second visit',
  )
  assert.deepEqual(
    await read(writing),
    draft,
    'T14: quick and back must keep draft, selection and focus',
  )
  // The grip nearest the work tucks on click and resizes on drag. An
  // aborted drag must deliver neither a resize nor a synthetic click.
  const [gripX, gripY] = await r.at('#hide')
  const start = await read('$("float").offsetWidth')
  assert(
    near(gripX, await read('$("float").getBoundingClientRect().left')),
    'Grip faces away from the work',
  )
  async function drag(dx, cancel) {
    const [x, y] = await r.at('#hide')
    await move(x, y)
    await r.send('Input.dispatchMouseEvent', {
      type: 'mousePressed',
      x,
      y,
      button: 'left',
      buttons: 1,
      clickCount: 1,
    })
    await r.send('Input.dispatchMouseEvent', {
      type: 'mouseMoved',
      x: x + dx,
      y,
      button: 'left',
      buttons: 1,
    })
    await until('$("float").dataset.resizing==="width"')
    assert.equal(await read('$("float").offsetWidth'), start - dx)
    if (cancel) await r.key('Escape')
    await r.send('Input.dispatchMouseEvent', {
      type: 'mouseReleased',
      x: x + dx,
      y,
      button: 'left',
      buttons: 0,
      clickCount: 1,
    })
    await settle()
    assert(await read('!$("drawer").inert && !$("float").hasAttribute("data-tucked")'))
    assert.equal(await read('$("float").offsetWidth'), cancel ? start : start - dx)
  }
  // Changing coordinate spaces cancels even a press below the drag
  // threshold. Chrome can still synthesise a click at release.
  const mouse = (type) =>
    r.send('Input.dispatchMouseEvent', {
      type,
      x: gripX,
      y: gripY,
      button: 'left',
      buttons: type === 'mousePressed' ? 1 : 0,
      clickCount: 1,
    })
  const height = (h) =>
    r.send('Emulation.setDeviceMetricsOverride', {
      width: 1440,
      height: h,
      deviceScaleFactor: 1,
      mobile: false,
    })
  await mouse('mousePressed')
  assert.equal(await read('$("canvas").dataset.resizing'), 'pending')
  await height(898)
  await until('!$("canvas").dataset.resizing')
  await mouse('mouseReleased')
  assert(await read('!$("float").hasAttribute("data-tucked")'), 'Aborted resize tucked the panel')
  await height(900)
  await settle()
  await drag(-18, true)
  await drag(-32, false)
  await read('document.querySelector(".surface-width").focus()')
  await r.key('Enter')
  await settle()
  assert.equal(await read('$("float").offsetWidth'), start)
  await press(gripX, gripY)
  await settle()
  assert(await read('$("drawer").inert && $("float").hasAttribute("data-tucked")'))
  await r.key('Space', 10)
  await until('!$("drawer").inert')
  await settle()
  await fixed('restoring after a resize')
  // Clicking the landmark closes the open workspace.
  await press(...handle)
  await until('$("drawer").inert')
  await settle()
  await fixed('after closing the workspace')
  assert.equal(await read('text.value'), draft[0])
  assert.deepEqual(await posted(), [], 'Composing, folding and expanding must post nothing')
  assert.deepEqual(client.errors, [])
  client.stop()
  return { quick: round(quick), panel: round(panel), editor: round(editor) }
}

// T11–T14. Keep the two reading positions and the unsent selection
// independent when the panel, its divider or its companion changes.
async function panes() {
  const r = await room('off')
  const { client, read, until, send, key, settle, at, move, press } = r
  await send('Emulation.setDeviceMetricsOverride', {
    width: 1000,
    height: 540,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await key('Space', 10)
  await until('!$("tools").inert')
  await client.click('#expand')
  await client.click('#divide')
  await settle()
  const grip = '.split-divider'
  await read('document.querySelector(".split-divider").focus()')
  await key('Home')
  await read('$("pagesView").scrollTop=$("pagesView").scrollHeight,$("versionsView").scrollTop=45')
  const positions =
    '[$("pagesView").scrollTop,$("versionsView").scrollTop,document.querySelector(".split-divider")?.ariaValueNow]'
  const before = await read(positions)
  assert(before[0] > 0 && before[1] > 0 && before[2] === '20')
  await client.click('#expand')
  await settle()
  await client.click('#expand')
  await settle()
  assert.deepEqual(await read(positions), before, 'Quick changed the two scroll positions')
  const [x, y] = await at(grip)
  const mouse = (type, dy) =>
    send('Input.dispatchMouseEvent', {
      type,
      x,
      y: y + dy,
      buttons: type === 'mouseReleased' ? 0 : 1,
      button: 'left',
      clickCount: 1,
    })
  await mouse('mousePressed', 0)
  await mouse('mouseMoved', 48)
  await until('document.querySelector(".split-divider").ariaValueNow!=="20"')
  assert((await read(positions))[0] < before[0], 'Preview did not exercise scroll clamping')
  await key('Escape')
  await mouse('mouseReleased', 48)
  assert(await read('!$("drawer").inert'), 'Escape closed the workspace during a drag')
  assert.deepEqual(await read(positions), before, 'Cancel should restore both panes')
  await mouse('mousePressed', 0)
  await mouse('mouseMoved', 55)
  await mouse('mouseReleased', 55)
  assert(Number((await read(positions))[2]) > 20, 'Release did not commit the new share')
  await client.click('#divide')
  await read('$("versions").focus()')
  await key('ArrowUp')
  assert.equal(
    await read('document.activeElement.id'),
    'tabSplit',
    'Arrow toward panel must reach Split',
  )
  await key('Escape')
  assert(
    await read(
      'document.activeElement===$("versions") && !$("drawer").inert && !document.querySelector(".split-divider")',
    ),
  )
  await key('ArrowUp')
  await key('Enter')
  assert(
    await read(
      'shown($("versionsView")) && shown($("pagesView")) && document.activeElement===$("versions")',
    ),
  )
  await key('ArrowUp')
  assert.equal(await read('document.activeElement.dataset.icon'), 'joinRows')
  await key('Enter')
  assert(await read('$("versionsView").hidden && shown($("pagesView"))'))
  await key('KeyM', 10)
  await until('document.activeElement===text')
  await send('Input.insertText', { text: 'Keep these words' })
  await read('text.setSelectionRange(5,10,"backward")')
  // Cross before the preview timer is eligible, even if a protocol call
  // takes longer than a deliberate hover. Keep the browser's hit testing,
  // pointerleave and cancellation, and the driver's real 18s deadline.
  const [tab, footer] = await read('[mid($("versions")),mid($("basis"))]')
  await read(`$("versions").addEventListener("pointerenter",()=>{
    window.crossingStart = performance.now()
    window.crossingBlocked = !$("tabSplit").hidden
  },{once:true})`)
  await send('Emulation.setVirtualTimePolicy', { policy: 'pause' })
  await move(...tab)
  await move(...footer)
  assert.equal(
    await read('window.crossingBlocked'),
    false,
    'Crossing the tab immediately blocked the footer',
  )
  assert(await read('$("basis").matches(":hover")'))
  assert(await read('window.crossingStart===performance.now() && $("tabSplit").hidden'))
  // Now dwell on the same tab until the actual preview opens.
  await send('Emulation.setVirtualTimePolicy', { policy: 'advance' })
  await move(...await at('#versions'))
  await until('shown($("tabSplit"))')
  await settle()
  await press(...await at('#tabSplit'))
  assert(await read('shown($("versionsView")) && shown($("writeView"))'))
  await client.click('#expand')
  await client.click('#expand')
  assert.deepEqual(await read(writing), ['Keep these words', 5, 10, true])
  assert.equal(await read('text.selectionDirection'), 'backward')
  await press(...await at('#versions'))
  assert(
    await read(
      'shown($("versionsView")) && $("writeView").hidden && !document.querySelector(".split-divider")',
    ),
    'Ordinary tab activation must still switch views',
  )
  await client.click('#side')
  await client.click('[data-dock-edge=top]')
  await settle()
  await read('$("pages").focus()')
  await key('ArrowDown')
  assert(
    await read(
      'document.activeElement===$("tabSplit") && mid($("tabSplit"))[1]>mid($("pages"))[1]',
    ),
  )
  await key('ArrowUp')
  assert(await read('document.activeElement===$("pages") && $("tabSplit").hidden'))
  await key('Enter', 8)
  assert(await read('shown($("pagesView")) && shown($("versionsView"))'))
  await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 })
  await settle()
  const [tx, ty] = await at(grip)
  const dividerTouch = (type, dy) =>
    send('Input.dispatchTouchEvent', {
      type,
      touchPoints: dy === undefined ? [] : [{ x: tx, y: ty + dy, id: 1 }],
    })
  await dividerTouch('touchStart', 0)
  await dividerTouch('touchMove', 30)
  await until('document.querySelector(".split-divider").ariaValueNow!=="50"')
  await dividerTouch('touchCancel')
  await settle()
  assert.equal((await read(positions))[2], '50', 'Touch cancellation changed the split')
  await read('$("pages").focus()')
  await key('Enter', 8)
  assert(await read('$("pagesView").hidden && shown($("versionsView"))'))
  assert.deepEqual(await posted(), [])
  assert.deepEqual(client.errors, [])
  client.stop()
}

// Cross the frame boundary along the edge, then travel away and back
// inside the design. A direct diagonal can give the parent both a distant
// pointerover on the iframe and a large movement on return. Either signal
// legitimately rearms Quick without waiting for the frame's message.
async function lateEdge() {
  const { client, read, until, settle, at, key, move, press } = await room('reduced', true)
  await key('KeyM', 10)
  await until('!$("drawer").inert')
  for (const edge of ['right', 'left', 'top', 'bottom']) {
    if (edge !== 'right') {
      await client.click('#side')
      await client.click('[data-dock-edge=' + edge + ']')
    }
    await client.click('#expand')
    await settle()
    assert.equal(await read('$("float").dataset.edge'), edge)
    for (const late of [true, false]) {
      await read('window.releaseEdge=null,window.holdEdge=true')
      await press(...await at('#hide'))
      await settle()
      const [x, y] = await at('#hide')
      const side = edge === 'left' || edge === 'right'
      await move(x + (side ? 0 : 1), y + (side ? 1 : 0))
      assert(
        await read('$("float").hasAttribute("data-tucked") && $("tools").inert'),
        edge + ': nudge reopened Quick',
      )
      // Outside the short grip but still in its 24px suppression zone.
      // Only the frame sees the excursion to the middle of the design.
      const along = side ? [x, 300] : [500, y]
      assert(
        await read('document.elementFromPoint(' + along.join() + ')===frame'),
        edge + ': expected the design alongside the grip',
      )
      await move(...along)
      assert(await read('!window.releaseEdge'), edge + ': moving along the edge counted as leaving')
      await move(500, 300)
      await until('!!window.releaseEdge')
      await move(...along)
      assert(await read('$("tools").inert'), edge + ': leaving should not restore Quick')
      if (late) {
        await move(x, y)
        assert(await read('$("tools").inert'), edge + ': return must exercise the held departure')
      }
      await read('window.releaseEdge()')
      if (!late) {
        assert(await read('$("tools").inert'), edge + ': an earlier nudge counted as a return')
        await move(x, y)
      }
      await settle()
      assert(
        await read('!$("tools").inert && $("float").dataset.mode==="quick"'),
        edge + ': lost the only return move, late=' + late,
      )
    }
    await client.click('#expand')
    await settle()
  }
  assert.deepEqual(client.errors, [])
  client.stop()
}

// Touch dispatch exercises the browser’s click synthesis and pointer capture.
// The entire return target must remain visible, even with the rail tucked.
async function touchEdges() {
  const r = await room('reduced')
  const { read, send, settle, client, until, at, key } = r
  await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 })
  const touch = (type, x, y) =>
    send('Input.dispatchTouchEvent', {
      type,
      touchPoints: x === undefined ? [] : [{ x, y, id: 1 }],
    })
  await send('Emulation.setDeviceMetricsOverride', {
    width: 820,
    height: 680,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await settle()
  assert(await read('matchMedia("(pointer:coarse)").matches'))
  async function tap(selector) {
    const xy = await at(selector)
    await touch('touchStart', ...xy)
    await touch('touchEnd')
    await settle()
  }
  const tucked = '$("float").hasAttribute("data-tucked")'
  async function roundTrip(mode) {
    await tap('#hide')
    assert(
      await read(tucked + ' && $("tools").inert && $("drawer").inert'),
      mode + ': tap did not tuck',
    )
    assert(
      await read(
        '(()=>{const b=$("hide").getBoundingClientRect();return b.left>=0 && b.top>=0 && b.bottom<=innerHeight && b.right<=innerWidth && b.width>=24 && b.height>=24})()',
      ),
      mode + ': restore grip is clipped or too small',
    )
    await tap('#hide')
    assert(
      await read('!' + tucked + ' && $("float").dataset.mode==="' + mode + '"'),
      mode + ': tap did not restore',
    )
  }
  await roundTrip('closed')
  await tap('#restore')
  assert(await read('!$("tools").inert'), 'One tap should reopen a restored launcher')
  await tap('#pages')
  await tap('#variants [data-key=A]')
  await roundTrip('quick')
  assert(
    await read('shown($("variants").querySelector("[data-save]"))'),
    'Lost the held revision deck',
  )
  await tap('#pages')
  await tap('#write')
  await send('Input.insertText', { text: 'Stay here' })
  await read('text.setSelectionRange(1,4)')
  await key('Space', 10)
  assert(await read(tucked + ' && $("quick").inert'))
  await key('Space', 10)
  await until('!' + tucked)
  assert.deepEqual(await read(writing), ['Stay here', 1, 4, true])
  await roundTrip('quick')
  assert.deepEqual(await read(writing), ['Stay here', 1, 4, true], 'Tap return lost draft focus')
  await tap('#expandNote')
  assert(await read('!$("drawer").inert'))
  for (const edge of ['right', 'left', 'top', 'bottom']) {
    if (edge !== 'right') {
      await tap('#side')
      await tap('[data-dock-edge=' + edge + ']')
    }
    assert.equal(await read('$("float").dataset.edge'), edge)
    const horizontal = edge === 'left' || edge === 'right'
    const direction = edge === 'right' || edge === 'bottom' ? -1 : 1
    const size = horizontal ? '$("float").offsetWidth' : '$("float").offsetHeight'
    const length = await read(size)
    const [x, y] = await at('#hide')
    const dx = horizontal ? direction * 28 : 0, dy = horizontal ? 0 : direction * 28
    for (const cancel of [true, false]) {
      await touch('touchStart', x, y)
      await touch('touchMove', x + dx, y + dy)
      await until('$("float").hasAttribute("data-resizing")')
      assert.equal(await read(size), length + 28, edge + ': wrong resize direction')
      await touch(cancel ? 'touchCancel' : 'touchEnd')
      await settle()
      assert.equal(await read(size), length + (cancel ? 0 : 28), edge + ': resize outcome')
      assert(await read('!' + tucked + ' && !$("canvas").hasAttribute("data-resizing")'))
    }
    await roundTrip('panel')
    assert.equal(await read(size), length + 28)
    assert.equal(await read('text.value'), 'Stay here')
    await tap('#expand')
    assert(
      await read(`(()=>{
      const b=$('versions').getBoundingClientRect()
      return [b.left+1,b.right-1].every(x=>document.elementFromPoint(x,b.top+b.height/2)?.closest('button')===$('versions'))
    })()`),
      edge + ': grip stole part of the clock',
    )
    await tap('#versions')
    assert(
      await read('!$("steps").inert && $("basis").textContent.includes("v2 ·")'),
      edge + ': first tap only reveals the pair',
    )
    await tap(edge === 'left' ? '#versions' : '#older')
    await until('location.hash==="#A/' + original + '"')
    await tap(edge === 'left' ? '#older' : '#versions')
    await until('$("basis").textContent.includes("v2 ·")')
    await tap('#expand')
  }
  assert.deepEqual(await posted(), [])
  assert.deepEqual(client.errors, [])
  client.stop()
}

// Preserve the clock under the pointer on every edge. On the left the
// fixed button is Previous, so the reading direction stays left to right.
async function edgeClock() {
  const r = await room('motion')
  const { client, read, until, move, at, settle, key, send } = r
  await key('KeyM', 10)
  await settle()
  for (const edge of ['top', 'bottom', 'left']) {
    await client.click('#side')
    await client.click('[data-dock-edge=' + edge + ']')
    if (edge === 'left') await client.click('#dock')
    await settle()
    assert.equal(await read('$("float").dataset.edge'), edge)
    await client.click('#expand')
    await settle()
    const clock = await at('#versions')
    const left = edge === 'left'
    const check = ([root, other]) => {
      assert(
        near(root[0], clock[0]) && near(root[1], clock[1]) && near(root[1], other[1]),
        edge + ': clock pair moved off axis',
      )
      assert(left ? other[0] > root[0] : other[0] < root[0], edge + ': wrong side')
    }
    await move(...clock)
    await until('!$("steps").inert')
    const pair = '[mid($("versions")),mid($("older"))]'
    const sample = await r.midway(pair)
    assert(sample.count, edge + ': expected an animated pair')
    check(sample.value)
    await move(...await at('#inbox'))
    assert(await read('$("steps").inert'))
    await move(...clock)
    await settle()
    check(await read(pair))
    assert.match(
      await read('$("versions").ariaLabel'),
      left ? /^Previous revision/ : /^Next revision/,
    )
    assert.equal(await read('$("older").ariaLabel'), left ? 'Next revision' : 'Previous revision')
    const directions = await read(`['timeForward','timeBack'].map(name=>{
      const path=document.querySelector('[data-glyph="'+name+'"] g path')
      const x=d=>path.getPointAtLength(d).matrixTransform(path.getScreenCTM()).x
      return Math.sign(x(path.getTotalLength()/2)-x(0))
    })`)
    assert.deepEqual(
      directions,
      left ? [-1, 1] : [1, -1],
      edge + ': visible arrows disagree with action names',
    )
    assert.equal(await read('$("older").disabled'), left)
    await r.press(...await at(left ? '#versions' : '#older'))
    await until('location.hash==="#A/' + original + '"')
    await settle()
    check(await read(pair))
    assert.equal(await read('$("older").disabled'), !left)
    if (!left) {
      await r.press(...clock)
      await until('$("basis").textContent.includes("v2 ·")')
      await client.click('#expand')
      await settle()
    }
  }
  // A narrow window cannot push a left sheet. The bottom drawer keeps
  // the same revision but its stationary button now goes forward.
  await key('ArrowRight')
  assert.equal(await read('document.activeElement.id'), 'older')
  await send('Emulation.setDeviceMetricsOverride', {
    width: 420,
    height: 700,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await until('$("float").dataset.edge==="bottom"')
  await settle()
  assert.equal(
    await read('document.activeElement.id'),
    'versions',
    'Lost keyboard focus during reflow',
  )
  assert(
    await read(
      '!$("steps").inert && $("older").disabled && $("versions").ariaDisabled==="false" && $("basis").textContent.includes("v1 ·")',
    ),
  )
  await key('Enter')
  await until('$("basis").textContent.includes("v2 ·")')
  assert.deepEqual(await posted(), [])
  assert.deepEqual(client.errors, [])
  client.stop()
}

// The same route from the keyboard with motion switched off by the room.
async function keyboard() {
  const r = await room('off')
  const { read, until, settle, key, fixed, client } = r
  const active = (id) => 'document.activeElement===$("' + id + '")'
  const resting = await read('$("versions").ariaLabel')
  await key('Space', 10)
  await until('!$("tools").inert && ' + active('pages'))
  await r.calm('revealing by keyboard')
  await settle()
  const quick = await read('tools()')
  r.column(quick, 'by keyboard')
  // Inward from the nearest destination or the launcher visits the tool
  // row. Up reaches the switch, down the launcher, back returns to origin.
  for (const origin of ['expand', 'restore']) {
    await read('$("' + origin + '").focus()')
    await key('ArrowLeft')
    await until(active('pick'))
    await key('ArrowLeft')
    await until(active('recordWalk'))
    await key('ArrowRight')
    await until(active('pick'))
    await key('ArrowRight')
    await until(active(origin))
  }
  await key('ArrowLeft')
  await key('ArrowUp')
  await until(active('expand'))
  await key('ArrowLeft')
  await key('ArrowDown')
  await until(active('restore') + ' && !$("tools").inert')
  assert.deepEqual(round(await read('tools()')), round(quick), 'Keyboard travel moved the toolbar')
  await read('$("pages").focus()')
  await until(active('pages') + ' && $("variants").inert')
  await key('ArrowLeft')
  await until('$("variants").contains(document.activeElement) && $("pages").ariaExpanded==="true"')
  await read('$("variants").querySelector("[data-key=A]").focus()')
  await key('Enter')
  await until(
    'Array.from($("variants").querySelectorAll("[data-save]")).filter(shown).length>=2 && $("variants").contains(document.activeElement)',
  )
  assert(await read('$("drawer").inert && location.hash[1]==="A"'))
  await key('Escape')
  assert(
    await read(
      'document.activeElement.dataset.key==="A" && !$("variants").inert && !$("variants").querySelector("[data-save]")',
    ),
    'Escape returns one level to the same design',
  )
  await key('Escape')
  await until(active('pages') + ' && $("variants").inert')
  await key('ArrowDown')
  await until(active('versions') + ' && $("versions").ariaExpanded==="true" && !$("steps").inert')
  assert.notEqual(
    await read('$("versions").ariaLabel'),
    resting,
    'Focus should name the clock for its direction',
  )
  await key('ArrowLeft')
  await until(active('older'))
  await key('Enter')
  // Back is now unavailable. Focus returns to its root.
  await until('location.hash==="#A/' + original + '" && ' + active('versions'))
  for (let i = 0; i < 6 && !await read(active('write')); i++) await key('ArrowDown')
  assert(
    await read(active('write') + ' && $("steps").inert'),
    'Arrow keys should reach Comment and release the pair',
  )
  await key('Enter')
  await until(noteOpen + ' && document.activeElement===text')
  await r.calm('opening the small editor by keyboard')
  await r.send('Input.insertText', { text: 'Keyboard note' })
  await key('Escape')
  await until(noteFolded)
  assert(await read('focused()'), 'Escape folded the note and dropped focus')
  await read('$("write").focus()')
  await key('Enter')
  await until(noteOpen)
  assert.deepEqual(
    await read(writing),
    ['Keyboard note', 13, 13, true],
    'Reopening by keyboard restores the caret',
  )
  await read('$("expandNote").focus()')
  await key('Enter')
  await until(noteFull)
  await r.calm('opening the workspace by keyboard')
  assert.deepEqual(await read(writing), ['Keyboard note', 13, 13, true])
  r.row(await read('tools()'), 'by keyboard')
  await fixed('in the workspace by keyboard')
  await read('$("expand").focus()')
  await key('Enter')
  await until('$("drawer").inert && $("float").dataset.mode==="quick"')
  await r.calm('returning to quick tools by keyboard')
  assert(
    await read('focused() && text.value==="Keyboard note"'),
    'Returning by keyboard lost focus or the draft',
  )
  assert.deepEqual(round(await read('tools()')), round(quick))
  for (let i = 0; i < 3 && !await read('$("tools").inert'); i++) await key('Escape')
  await until(
    '$("tools").inert && ' + active('restore') + ' && $("restore").ariaExpanded==="false"',
  )
  await fixed('after Escape')
  await key('Enter')
  await client.click('#write')
  await until(noteOpen)
  await client.click('#delivery')
  await client.click('#send')
  await until(noteFolded)
  assert(await read(active('write')), 'Staging must restore focus to Comment')
  await key('KeyM', 10)
  await until('!$("drawer").inert && $("collection").querySelector("[data-recall]")')
  assert(await read('!text.value && $("collection").textContent.includes("Keyboard note")'))
  // Search the actual page, then carry the result across designs. A
  // citation is an edit, even when the form already has a valid draft.
  await client.click('#search')
  await until('document.activeElement===$("filter")')
  await r.send('Input.insertText', { text: 'Nstd' })
  await key('ArrowDown')
  assert.equal(await read('document.activeElement.dataset.mark'), 'mark-nested')
  await key('Enter')
  await until('$("chooser").hidden')
  await key('Digit2', 10)
  await until('location.hash==="#B"')
  await client.click('#search')
  await until('document.activeElement===$("filter") && $("matches").firstElementChild')
  await key('Enter')
  await key('Escape')
  await until('shown(document.querySelector(".ob-tray-pen"))')
  assert.deepEqual(
    await read(
      'Array.from($("selectionTray").querySelectorAll(".ob-tray-where"), el=>el.textContent[0])',
    ),
    ['A', 'B'],
  )
  await client.click('.ob-tray-pen')
  await until('$("quick").contains(text) && document.activeElement===text')
  await r.send('Input.insertText', { text: 'Keep these words' })
  await read('text.setSelectionRange(5,10)')
  await client.click('#insertMark')
  await until('document.activeElement===$("linkFilter")')
  await r.send('Input.insertText', { text: 'nstd' })
  await key('Enter')
  assert.deepEqual(await read('[text.value,document.activeElement===text,$("citations").hidden]'), [
    'Keep [these](#1) words',
    true,
    true,
  ])
  await key('Escape')
  await until('document.activeElement.matches(".ob-tray-pen")')
  await key('ArrowUp', 1)
  assert.equal(await read('$("selectionTray").dataset.dock'), 'top')
  await read('document.querySelector(".ob-tray-item").focus()')
  assert(
    await read(
      'shown(document.querySelector(".ob-tray-caption")) && document.querySelector(".ob-tray-caption").textContent.includes("Design A")',
    ),
    'Clipped mark needs a caption with its origin',
  )
  await key('ArrowRight')
  await key('Delete')
  assert(
    await read(
      'document.activeElement===document.querySelector(".ob-tray-remove") && $("selectionTray").querySelectorAll("li").length===2',
    ),
    'Refused removal moved focus or dropped a cited mark',
  )
  await client.click('.ob-tray-clear')
  await until('$("clearPrompt").open')
  await client.click('#clearPrompt [value=cancel]')
  assert.equal(await read('$("selectionTray").querySelectorAll("li").length'), 2)
  await client.click('.ob-tray-clear')
  await client.click('#clearPrompt [value=clear]')
  await until('$("selectionTray").hidden')
  await key('KeyM', 10)
  await until(noteFull)
  assert.deepEqual(
    await read(
      '[text.value,$("clearMarks").hidden,$("collection").querySelectorAll("[data-recall]").length]',
    ),
    ['Keep these words', true, 1],
    'Clearing a collection must keep prose and leave staging alone',
  )
  await client.click('#tour')
  await until('document.querySelector(".ob-guide-note")')
  assert(
    await read(
      '$("tour").ariaPressed==="true" && document.querySelectorAll(".ob-guide-note").length===document.querySelectorAll(".ob-guide > svg path:not(.ob-guide-merged)").length',
    ),
    'Help should open on one connector per group',
  )
  await r.move(...await r.at('#side'))
  await until(
    'document.querySelector(".ob-guide-note.ob-guide-current")?.textContent.includes("Pick an edge")',
  )
  assert(
    await read(
      'document.querySelectorAll(".ob-guide > svg path.ob-guide-current").length===1 && $("side").hasAttribute("aria-describedby")',
    ),
  )
  await r.move(500, 100)
  await client.click('.ob-guide-actions button')
  await until('!document.querySelector(".ob-guide-current")')
  await until('$("surfaceEdges").hidden')
  await key('Escape')
  assert(
    await read(
      '!$("float").hasAttribute("data-ob-guide") && $("tour").ariaPressed==="false" && !$("side").hasAttribute("aria-describedby")',
    ),
  )
  await r.send('Emulation.setDeviceMetricsOverride', {
    width: 390,
    height: 640,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await settle()
  await client.click('#tour')
  await until('document.querySelectorAll(".ob-guide-note").length>=3')
  await settle()
  assert(
    await read(`(()=>{
    const boxes=Array.from(document.querySelectorAll('.ob-guide-note,.ob-guide-actions'),el=>el.getBoundingClientRect())
    const field=text.getBoundingClientRect()
    return boxes.every((a,i)=>a.left>=0 && a.right<=innerWidth && a.top>=0 && a.bottom<=innerHeight &&
      [...boxes.slice(i+1),field].every(b=>a.left>=b.right || a.right<=b.left || a.top>=b.bottom || a.bottom<=b.top))
  })()`),
    'Help groups must stay separate and leave the draft visible at 390px',
  )
  await read('$("guide").focus()')
  await until('shown(document.querySelector(".ob-guide-topics [data-topic=author]"))')
  await key('Tab')
  assert.equal(await read('document.activeElement.dataset.topic'), 'author')
  await key('Enter')
  await until('document.activeElement===$("author") && shown($("guideView"))')
  assert.equal(await read('$("tour").ariaPressed'), 'false')
  assert.equal(await read('text.value'), 'Keep these words')
  await client.click('#resetAccent')
  for (let i = 0; i < 2; i++) {
    await client.click('#theme')
    assert(
      await read(
        '$("accent").value===getComputedStyle(document.documentElement).getPropertyValue("--accent").trim()',
      ),
      'Theme and accent swatch disagree',
    )
  }
  assert(
    await read(
      '$("accent").offsetWidth <= 48 && $("accent").offsetHeight >= 24 && $("guideView").scrollWidth===$("guideView").clientWidth',
    ),
    'Accent or settings expanded beyond their column',
  )
  // A revert reuses the content URL. Reloading in this tab must
  // preserve the actual stop, including which save follows it.
  await key('Digit1', 10)
  await until('location.hash==="#A" && $("basis").textContent.includes("v2 ·")')
  // The second save also contains an example in a comment. Neither
  // literal is proof of a binding. Let the reader inspect both.
  await key('KeyM', 10)
  await until(noteFull)
  await client.click('#search')
  await until('document.activeElement===$("filter")')
  await r.send('Input.insertText', { text: 'Workspace tools' })
  await key('Enter')
  await until('$("targets").querySelector("[data-source=tools]")')
  await client.click('#targets [data-source=tools]')
  await until('$("source").querySelector("mark")')
  const currentLine = 'document.querySelector("#source [data-source-hit] code").textContent'
  const before = await read(currentLine)
  assert.match(before, /Workspace tools/)
  await client.click('[data-action="source.next"]')
  assert.match(await read(currentLine), /<!-- .*example.* -->/)
  await client.click('[data-action="source.previous"]')
  assert.equal(await read(currentLine), before)
  await key('Escape')
  assert(await read('$("source").hidden && document.activeElement.dataset.source==="tools"'))
  await client.click('#clearMarks')
  await until('$("clearMarks").hidden')
  await client.click('#versions')
  writeFileSync(file, initialHTML)
  await until('$("history").children.length===3')
  await client.click('#expand')
  await client.click('#pages')
  await client.click('#variants [data-key=A]')
  await client.click('#variants [data-save="0"]')
  await until('$("basis").textContent.includes("v1 ·") && location.hash==="#A/' + original + '"')
  await client.navigate('Page.reload')
  await until('frame && $("basis").textContent')
  assert.match(
    await read('$("basis").textContent'),
    /v1 ·/,
    'Reload jumped to identical later bytes',
  )
  await key('Space', 10)
  await until('document.activeElement===$("pages")')
  await settle()
  await key('ArrowDown')
  await key('Enter')
  await until('$("basis").textContent.includes("v2 ·")')
  assert.deepEqual(await posted(), [])
  // Without the tab's matching save metadata, a content URL resolves
  // to the newest matching save. Stale metadata must not override it.
  await read('history.replaceState({occurrence:0,at:-1},"","#A/' + original + '")')
  await client.navigate('Page.reload')
  await until('frame && $("basis").textContent')
  assert.match(await read('$("basis").textContent'), /v3 ·/)
  await hinge(r)
  assert.deepEqual(client.errors, [])
  client.stop()
  return { quick: round(quick) }
}

// Post one parent in this disposable room. Resuming a
// reply, following a different save and opening Comment must post nothing.
async function replyReturn() {
  const { client, read, until, key, send, settle } = await room('off')
  const insert = (text) => send('Input.insertText', { text })
  await key('KeyM', 10)
  await until('document.activeElement===text')
  await client.click('#versions')
  // The keyboard journey has already reverted A when run as a suite.
  if (readFileSync(file, 'utf8') !== initialHTML) writeFileSync(file, initialHTML)
  await until('document.getElementById("save-A-2")')
  await client.click('#save-A-0')
  await until('$("basis").textContent.includes("v1 ·")')
  await client.click('#write')
  for (const term of ['nested', 'flat']) {
    await client.click('#search')
    await until('document.activeElement===$("filter")')
    await insert(term)
    await client.click('#matches [data-mark=mark-' + term + ']')
  }
  await read('text.focus()')
  await insert('Compare the two rows. '.repeat(80))
  await client.click('#send')
  await until('document.activeElement===$("author")')
  await insert('Reader')
  await client.click('#send')
  await until('document.activeElement===text && $("discussion").querySelector("article")')
  const parent = await posted()
  assert.equal(parent.length, 1)
  await insert('A private reply')
  await client.click('#targets .row:nth-child(2) button')
  await until('location.hash.endsWith("/1")')
  assert.match(
    await read('$("basis").textContent'),
    /v1 ·/,
    'Selecting the next mark jumped to the revert',
  )
  const link = await read('location.hash')
  await read('text.setSelectionRange(2,9,"backward")')
  async function leaveReply() {
    await read('$("versions").focus()')
    await key('Enter', 8)
    assert(await read('shown($("writeView")) && shown($("versionsView"))'))
    await read('$("writeView").scrollTop=38')
    assert.equal(await read('$("writeView").scrollTop'), 38)
    await key('Enter')
    assert(await read('shown($("versionsView")) && $("writeView").hidden'))
  }
  await leaveReply()
  assert.equal(await read('$("write").ariaLabel'), 'Resume reply')
  assert.equal(await read('$("write").ariaKeyShortcuts'), null)
  await client.click('#tour')
  await read('$("write").focus()')
  await until(
    'document.querySelector(".ob-guide-note.ob-guide-current")?.textContent.includes("Resume reply")',
  )
  assert.match(
    await read('document.querySelector(".ob-guide-note.ob-guide-current").textContent'),
    /Shift Enter keeps Revisions/,
  )
  await key('Escape')
  await client.click('#expand')
  await client.click('#write')
  assert.equal(await read('$("write").ariaKeyShortcuts'), 'Control+Shift+M')
  assert.deepEqual(await read(writing), ['', 0, 0, true])
  await insert('Separate comment')
  await key('Escape')
  await client.click('#expand')
  await read('$("write").focus()')
  await key('Enter')
  await settle()
  assert.deepEqual(await read(writing), ['A private reply', 2, 9, true])
  assert.equal(await read('text.selectionDirection'), 'backward')
  assert.equal(await read('$("writeView").scrollTop'), 38)
  assert.equal(await read('location.hash'), link)
  await leaveReply()
  await read('$("write").focus()')
  await key('Enter', 8)
  assert(await read('shown($("versionsView")) && shown($("writeView")) && !$("back").hidden'))
  assert.equal(await read('location.hash'), link)
  await client.click('#expand')
  await client.click('#expand')
  assert.equal(await read('location.hash'), link, 'Quick changed the selected mark')
  assert.deepEqual(await read(writing), ['A private reply', 2, 9, true])
  await client.click('#versions')
  assert.equal(await read('$("write").ariaLabel'), 'Resume reply')
  await client.click('#save-A-1')
  await until('$("basis").textContent.includes("v2 ·")')
  assert.equal(await read('$("write").ariaLabel'), 'Comment')
  await key('KeyM', 10)
  assert.deepEqual(await read(writing), ['Separate comment', 16, 16, true])
  assert(await read('$("back").hidden && $("send").dataset.icon==="send"'))
  await client.click('#pages')
  await client.click('#divide')
  const row = 'thread-A-0-' + parent[0].id
  await read('document.getElementById("' + row + '").focus()')
  const scroll = await read('$("versionsView").scrollTop')
  await key('Enter')
  await until('!$("back").hidden && location.hash.endsWith("/0")')
  assert.match(
    await read('$("basis").textContent'),
    /v1 ·/,
    'Thread must open at its own history row',
  )
  assert.equal(await read('$("back").ariaLabel'), 'Back to revisions')
  assert.equal(await read('text.value'), 'A private reply')
  await client.click('#back')
  assert(
    await read(
      'shown($("pagesView")) && shown($("versionsView")) && $("pages").ariaPressed==="true"',
    ),
  )
  assert.equal(await read('document.activeElement.id'), row)
  assert.equal(await read('$("versionsView").scrollTop'), scroll)
  await client.click('#expand')
  await client.click('#versions')
  await client.click('#versions')
  await until('$("basis").textContent.includes("v2 ·")')
  await client.click('#expand')
  await client.click('#' + row)
  await until('!$("back").hidden && location.hash.endsWith("/0")')
  await client.navigate('Page.reload')
  await until('frame && !$("back").hidden && text.value==="A private reply"')
  assert.match(
    await read('$("basis").textContent'),
    /v1 ·/,
    'Reload lost the pinned thread occurrence',
  )
  assert.deepEqual(await posted(), parent)
  assert.deepEqual(client.errors, [])
  client.stop()
}

// Reuse the two actual marks from replyReturn. A walkthrough opened at
// the first save should stay there even after a byte-identical reversion.
async function walkReturn() {
  const [parent] = await posted()
  const other = {
    key: 'B',
    version: digest(readFileSync(join(designs, 'b.html'))),
    label: 'Compare',
  }
  const id = crypto.randomUUID()
  const res = await fetch(new URL('/messages', url), {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      id,
      author: 'Reader',
      parent: null,
      text: 'Two rows',
      targets: [...parent.targets, other],
      walk: [{ text: 'Nested' }, { text: 'Flat', question: 'Why?' }, { text: 'Another design' }],
    }),
  })
  assert.equal(res.status, 201)
  const before = await posted()
  const { client, read, until, key } = await room('off')
  await key('KeyM', 10)
  await until('document.activeElement===text')
  await client.click('#versions')
  await client.click('#save-A-1')
  await until('$("basis").textContent.includes("v2 ·")')
  await client.click('#thread-A-0-' + id)
  await until('location.hash.endsWith("/' + id + '/0") && $("caption")?.textContent==="Nested"')
  assert.match(await read('$("basis").textContent'), /v1 ·/, 'Walk jumped from v1 to the revert')
  await client.click('#nextStep')
  await until('location.hash.endsWith("/1") && $("caption").textContent==="Flat"')
  assert.match(await read('$("basis").textContent'), /v1 ·/, 'Next step changed save')
  await client.navigate('Page.reload')
  await until('frame && $("caption")?.textContent==="Flat" && location.hash.endsWith("/1")')
  assert.match(await read('$("basis").textContent'), /v1 ·/, 'Walk reload changed save')
  await client.click('#nextStep')
  await until('location.hash.startsWith("#B/") && location.hash.endsWith("/2")')
  await client.navigate('Page.reload')
  await until(
    'frame && $("caption")?.textContent==="Another design" && location.hash.endsWith("/2")',
  )
  await client.click('#prevStep')
  await until('location.hash.startsWith("#A/") && location.hash.endsWith("/1")')
  assert.match(await read('$("basis").textContent'), /v1 ·/, 'Design detour lost the first save')
  await client.click('#prevStep')
  await until('location.hash.endsWith("/0")')
  assert.match(await read('$("basis").textContent'), /v1 ·/, 'Previous step changed save')
  // A copied URL carries content, never the sending tab's local position.
  await read('history.replaceState(null, "", location.href)')
  // Hold the real readiness notification for B until the panel has
  // folded. Loading that frame must not navigate behind the reader.
  await client.send('Page.addScriptToEvaluateOnNewDocument', {
    source: `if (self===top) addEventListener('message',event=>{
      if (!window.holdDesign || event.data?.kind!=='ready') return
      event.stopImmediatePropagation()
      window.releaseDesign=()=>{
        window.holdDesign=false
        dispatchEvent(new MessageEvent('message',{data:event.data,source:event.source,origin:event.origin}))
      }
    },true)`,
  })
  await client.navigate('Page.reload')
  await until('frame && $("caption")?.textContent==="Nested" && location.hash.endsWith("/0")')
  assert.match(await read('$("basis").textContent'), /v3 ·/, 'Content link inherited a local save')
  // Open the original occurrence again. A layout change pauses the
  // walkthrough without sending an answer or stepping back to the start.
  await client.click('#versions')
  await client.click('#thread-A-0-' + id)
  await until('$("basis").textContent.includes("v1 ·") && location.hash.endsWith("/0")')
  await client.click('#nextStep')
  await until('location.hash.endsWith("/1")')
  await client.click('#answerStep')
  await client.send('Input.insertText', { text: 'An unsent answer' })
  await read('text.setSelectionRange(3,9,"backward")')
  const question = await read('location.hash')
  await client.click('#playWalk')
  assert.equal(await read('$("playWalk").textContent'), 'Pause')
  await read('window.holdDesign=true')
  await client.click('#nextStep')
  await until('!!window.releaseDesign && $("caption").textContent==="Another design"')
  await client.click('#expand')
  const folded = await read('location.hash')
  await read('window.releaseDesign()')
  assert.equal(await read('location.hash'), folded, 'Retired walkthrough changed the folded page')
  assert(await read('frame.title.startsWith("A ·") && $("drawer").inert'))
  await client.click('#expand')
  await until('location.hash.startsWith("#B/") && location.hash.endsWith("/2")')
  assert.equal(await read('$("caption").textContent'), 'Another design')
  await client.click('#prevStep')
  await until('location.hash.startsWith("#A/") && location.hash.endsWith("/1")')
  assert.match(await read('$("basis").textContent'), /v1 ·/)
  await client.click('#playWalk')
  assert.equal(await read('$("playWalk").textContent'), 'Pause')
  await client.click('#expand')
  await client.click('#expand')
  assert.equal(await read('location.hash'), question)
  assert.deepEqual(
    await read(
      '[$("caption").textContent,$("question").textContent,$("playWalk").textContent,$("answerStep").hidden]',
    ),
    ['Flat', 'Why?', 'Play', false],
    'Returning from Quick should show the paused question',
  )
  assert.deepEqual(await read(writing), ['An unsent answer', 3, 9, true])
  assert.equal(await read('text.selectionDirection'), 'backward')
  await client.click('#nextStep')
  await until('location.hash.startsWith("#B/") && location.hash.endsWith("/2")')
  await client.click('#expand')
  await client.click('#expand')
  assert.equal(await read('$("caption").textContent'), 'Another design')
  assert(await read('$("nextStep").disabled && !$("prevStep").disabled'))
  await read('$("versions").focus()')
  await key('Enter', 8)
  await key('Enter')
  assert.equal(await read('$("write").ariaLabel'), 'Resume reply')
  await client.click('#write')
  assert.equal(await read('$("caption").textContent'), 'Another design')
  await client.click('#prevStep')
  await until('location.hash.startsWith("#A/") && location.hash.endsWith("/1")')
  assert.equal(await read('location.hash'), question)
  assert.match(await read('$("basis").textContent'), /v1 ·/, 'Layout change lost walk origin')
  assert.match(await read('$("detachAnswer").textContent'), /step 2/)
  // Browsing a different design is not a pending step. Keep the
  // paused question while the reader looks at the other page.
  await key('Digit3', 10)
  await until('frame.title.startsWith("C ·")')
  await client.click('#expand')
  await client.click('#expand')
  await read('new Promise(resolve=>requestAnimationFrame(()=>resolve(true)))')
  assert(await read('frame.title.startsWith("C ·")'), 'Resume overrode a deliberate design change')
  assert.equal(await read('$("question").textContent'), 'Why?')
  assert.deepEqual(await read(writing), ['An unsent answer', 3, 9, true])
  assert.deepEqual(await posted(), before)
  assert.deepEqual(client.errors, [])
  client.stop()
}

async function hinge(r) {
  const { key, until, read, client } = r
  await key('Digit3', 10)
  await until('frame?.title==="C · Hinge"')
  // The same scratch file outside its opaque sandbox lets the test inspect
  // the selected workload, clipping and actual hit target without a bridge.
  await client.navigate('Page.navigate', { url: pathToFileURL(join(designs, 'c.html')).href })
  const last = '[data-review=row-unrelated]', link = '[data-review=exception-row]'
  assert.equal(await read('document.querySelectorAll("#rows .row").length'), 8)
  assert(await read('document.querySelector("#rows .row.sel").dataset.v==="flat"'))
  assert.equal(
    await read('document.querySelector("[data-review=row-nested] .val").textContent'),
    '1.28 ms slower',
  )
  assert.equal(
    await read('document.querySelector("#rows li:last-child .row").dataset.v'),
    'unrelated',
  )
  assert.equal(
    await read('document.querySelector("[data-review=exception-row]").textContent'),
    'Unrelated field query, 1.32 ms slower',
  )
  await r.press(...await r.at(link))
  assert.equal(await read('document.querySelector("#rows .row.sel").dataset.v'), 'unrelated')
  assert.match(await read('$("statement").textContent'), /177.08 ms to 178.40 ms/)
  const [stageX, stageY] = await r.at('#stage')
  await r.send('Input.dispatchMouseEvent', {
    type: 'mouseWheel',
    x: stageX,
    y: stageY,
    deltaX: 0,
    deltaY: 900,
  })
  await until(
    '$("stage").scrollTop>0 && document.querySelector("[data-review=row-unrelated]").getBoundingClientRect().bottom<=$("stage").getBoundingClientRect().bottom',
  )
  const [x, y] = await r.at(last)
  assert(
    await read(
      '$("stage").scrollTop>0 && document.elementFromPoint(' + x + ',' + y +
        ').closest(".row")?.dataset.v==="unrelated"',
    ),
    'Eighth row is unreachable after scrolling',
  )
}

try {
  const [address] = await once(server.stdout, 'data', { signal: AbortSignal.timeout(5000) })
  url = address.toString().trim()
  const moving = { ...await navigation('motion'), ...await feedback('motion') }
  const reduced = { ...await navigation('reduced'), ...await feedback('reduced') }
  assert.deepEqual(reduced, moving, 'Reduced motion must settle on the same geometry')
  await panes()
  await lateEdge()
  await touchEdges()
  await edgeClock()
  const keyed = await keyboard()
  assert.deepEqual(keyed.quick, moving.quick, 'Motion off must settle on the same column')
  await replyReturn()
  await walkReturn()
  console.log(
    'Quick column, held Designs, mirrored revision pairs, touch grips, split and join, divider cancellation, pane scroll, reply and mark return, saves, unmarked feedback, fold and resume, workspace switch, reversal, reduced motion, cross-design links, clearing, Help, source matches, pinned reload, Hinge and keyboard passed.',
  )
} finally {
  for (const client of clients) client.stop()
  if (server.exitCode === null && server.signalCode === null) {
    const exit = once(server, 'close')
    server.kill()
    await exit
  }
  rmSync(dir, { recursive: true, force: true })
}
