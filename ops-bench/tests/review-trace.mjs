// node ops-bench/tests/review-trace.mjs CHROMIUM [RECORDING.json]
// Room scope pins the input bytes, design E pins the generated HTML and
// each recorded read pins its own Git revision.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'
import { render } from '../review/trace.mjs'
import { chromium } from './browser.mjs'
import { specimen, text } from './trace-fixture.mjs'

const [browser, file] = process.argv.slice(2)
assert(browser, 'node review-trace.mjs CHROMIUM [RECORDING.json]')
// Whitespace changes the input digest even when the rendered page is identical.
const bytes = file ? readFileSync(file) : Buffer.from(specimen() + '\n')
const record = new TextDecoder('utf-8', { fatal: true }).decode(bytes)
const hash = createHash('sha256').update(bytes).digest('hex')
const prefix = 'bench.room.v1.record.' + hash + '.'
const ordinaryDraft = JSON.stringify({ text: 'Unrelated draft', targets: [], whole: null })
const { steps } = JSON.parse(record)
assert.equal(steps.length, file ? 6 : 4)
assert.equal(steps[1].reply.matches[0].text, text)
assert.equal(steps[1].reply.revision, '5c870c675ed8697b26386eee324e684e7cea610f')
assert.deepEqual(steps[2].reply, { result: 'refused', reason: 'revision unavailable' })
assert.deepEqual(steps[3].reply, steps[1].reply)
const html = render(record)
const policy = html.match(/<meta http-equiv="Content-Security-Policy" content="([^"]+)"/)?.[1]
assert.match(policy, /script-src 'sha256-[^']+'; style-src 'sha256-[^']+'; connect-src 'none'/)
const version = createHash('sha256').update(html).digest('hex')
assert.notEqual(hash, version)
const dir = mkdtempSync(join(tmpdir(), 'review-read-'))
const recording = join(dir, 'recording.json')
writeFileSync(recording, bytes, { flag: 'wx', mode: 0o600 })
const server = spawn(process.execPath, [
  fileURLToPath(new URL('../review/server.mjs', import.meta.url)),
  '--recording',
  recording,
  '--data',
  dir,
  '--port',
  '0',
], { stdio: ['ignore', 'pipe', 'inherit'] })
const client = chromium(browser)
const { open, use, send, navigate, click, stop, errors } = client
const dom = (expr) =>
  `(()=>{
    const $=id=>document.getElementById(id), frame=document.querySelector("iframe.current")
    const prefix=${JSON.stringify(prefix)}
    const draft=JSON.parse(localStorage.getItem(prefix+"draft.new"))
    const staged=JSON.parse(localStorage.getItem(prefix+"collection"))
    return (${expr})
  })()`
const read = (expr) => client.read(dom(expr))
const until = (expr) => client.until(dom(expr))

// Observe the room's real commands without changing the viewer state
// or synthesizing a successful response.
function observe(seed) {
  const seen = globalThis.traceChecks = {
    policy: [],
    writes: [],
    providers: [],
    events: [],
    designs: [],
    ordinary: [],
    recording: false,
    jump: null,
    jumps: 0,
  }
  addEventListener('securitypolicyviolation', (e) => seen.policy.push(e.effectiveDirective))
  if (self !== top) {
    addEventListener('message', (e) => {
      if (e.source !== parent) return
      if (e.data.kind === 'mode') seen.recording = e.data.payload.recording
      if (e.data.kind === 'jump') {
        seen.jump = e.data.payload.id
        seen.jumps++
      }
    })
    return
  }
  // Use a real, valid draft from the ordinary room. Never reseed on reload,
  // which would mask a recording room clearing another room's draft.
  if (!sessionStorage.seeded) {
    localStorage.setItem('bench.room.v1.draft.new', seed)
    sessionStorage.seeded = 'yes'
  }
  for (const op of ['getItem', 'setItem', 'removeItem']) {
    const original = Storage.prototype[op]
    Storage.prototype[op] = function (key, ...args) {
      if (this === localStorage && /^bench\.room\.v1\.(draft\.|collection$)/.test(key)) {
        seen.ordinary.push([op, key])
      }
      return original.call(this, key, ...args)
    }
  }
  globalThis.EventSource = class extends EventSource {
    constructor(...args) {
      super(...args)
      seen.events.push(this.url)
    }
  }
  function refuse(name) {
    return function () {
      seen.providers.push(name)
      throw Error('Unexpected provider ' + name)
    }
  }
  for (const api of ['getUserMedia', 'getDisplayMedia']) {
    if (navigator.mediaDevices?.[api]) navigator.mediaDevices[api] = refuse(api)
  }
  for (const api of ['SpeechRecognition', 'webkitSpeechRecognition', 'WebSocket']) {
    if (globalThis[api]) globalThis[api] = refuse(api)
  }
  if (globalThis.speechSynthesis) globalThis.speechSynthesis.speak = refuse('speak')
  const original = globalThis.fetch
  globalThis.fetch = (url, options) => {
    const method = options?.method ?? url?.method ?? 'GET'
    if (method !== 'GET') seen.writes.push(method)
    const target = new URL(url?.url ?? url, document.baseURI)
    if (target.pathname.includes('/design/')) seen.designs.push(target.href)
    return original(url, options)
  }
}
async function key(key, code = key, modifiers = 0) {
  for (const type of ['rawKeyDown', 'keyUp']) {
    await send('Input.dispatchKeyEvent', { type, key, code, modifiers })
  }
}
let room, child, page, doc, url
async function connect() {
  await until('frame?.title.startsWith("E · ")')
  assert.equal(await read('frame.sandbox.value'), 'allow-scripts')
  assert.equal(await read('frame.contentDocument'), null)
  const { root } = await send('DOM.getDocument', { depth: 1 })
  const { nodeId } = await send('DOM.querySelector', {
    nodeId: root.nodeId,
    selector: 'iframe.current',
  })
  const { node } = await send('DOM.describeNode', { nodeId, depth: 1, pierce: true })
  doc = node.contentDocument?.nodeId
  // As in live.mjs, the browser may put the opaque sandbox in another process.
  if (!doc) {
    use(undefined)
    child =
      (await send('Target.attachToTarget', { targetId: node.frameId, flatten: true })).sessionId
    use(child)
    doc = (await send('DOM.getDocument', { depth: 1 })).root.nodeId
  }
  page = (await send('DOM.resolveNode', { nodeId: doc })).object.objectId
  use(room)
  const policies = await inside(
    `[...d.querySelectorAll('meta[http-equiv="Content-Security-Policy"]')].map(el=>el.content)`,
  )
  assert.equal(policies.length, 2)
  assert.equal(policies[1], policy)
  await scoped()
}
async function disconnect() {
  if (child) {
    use(undefined)
    await send('Target.detachFromTarget', { sessionId: child })
    child = undefined
    use(room)
  }
}
async function inside(expr) {
  use(child ?? room)
  try {
    const { result, exceptionDetails } = await send('Runtime.callFunctionOn', {
      objectId: page,
      returnByValue: true,
      awaitPromise: true,
      functionDeclaration: `function(){
        const d=this,w=d.defaultView,q=s=>d.querySelector(s), main=q('#traceStep')
        return (${expr})
      }`,
    })
    if (exceptionDetails) {
      throw Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
    }
    return result.value
  } finally {
    use(room)
  }
}
async function position(index, state) {
  assert.deepEqual(await inside('[main.dataset.id,main.dataset.state]'), [steps[index].id, state])
  assert.deepEqual(await inside('JSON.parse(q("#traceRaw").textContent)'), steps[index])
  assert.equal(await inside('q("#traceRevision").textContent'), steps[index].request.revision)
}
async function marker(view) {
  assert.equal(await inside('main.dataset.view'), view)
  assert.deepEqual(
    await inside(
      `[...q('#traceBody').querySelectorAll('mark')].map(m=>[m.textContent,m.dataset.line,m.dataset.byte,m.checkVisibility()])`,
    ),
    [['R52', '633', '35890', true]],
  )
}
const ids = [
  'trace-step-2-p1-reading-633-35890',
  'trace-step-2-p1-source-633-35889',
  'trace-step-3-reason',
]
const captions = [
  'Where the decision cites R52',
  'What the source says',
  'Why this read was refused',
]
const cite = { passage: 0, line: 633, byte: 35890, end: 35893 }
const selection = {
  anchor: { passage: 0, line: 633, byte: 35890 },
  focus: { passage: 0, line: 633, byte: 35893 },
}
function checkPin(view, index) {
  const ordinal = index === 2 ? 2 : 1
  const step = steps[ordinal]
  assert.equal(view.step, step.id)
  assert.equal(view.index, ordinal)
  assert.equal(view.revision, step.request.revision)
  assert.equal(view.view, index === 0 ? 'reading' : 'source')
  assert.equal(view.raw, false)
  assert.equal(view.find, false)
  assert(Number.isFinite(view.scroll) && view.scroll >= 0)
  assert.deepEqual(view.citation, index === 2 ? undefined : cite)
  assert.deepEqual(view.selection, index === 1 ? selection : undefined)
  for (const field of ['query', 'notes', 'draft', 'caret']) assert(!Object.hasOwn(view, field))
}
async function waitFrame(predicate) {
  await inside(`new Promise(resolve=>{
    function check(){
      if(${predicate})w.requestAnimationFrame(()=>w.requestAnimationFrame(()=>resolve(true)))
      else w.requestAnimationFrame(check)
    }
    check()
  })`)
}
async function revisit(index, id) {
  const before = await inside('w.traceChecks.jumps')
  await read(`document.querySelectorAll("#walkView .walk-target")[${index}].click()`)
  await waitFrame(`w.traceChecks.jumps > ${before}`)
  assert.deepEqual(await inside('[w.traceChecks.jumps,w.traceChecks.jump]'), [before + 1, id])
}
async function refusal() {
  await position(2, 'refused')
  assert.equal(await inside('q("#traceBody h2").textContent'), 'Read refused')
  assert.equal(await inside('q("#traceBody p").textContent'), steps[2].reply.reason)
  assert.equal(await inside('q("#traceBasis").textContent'), 'Requested revision')
  assert.equal(await inside('q("#traceBody pre, #traceBody mark, .trace-reading")'), null)
}
async function capture(index) {
  const id = ids[index]
  const [x, y, label, width] = await inside(`(()=>{
    const target=q('[data-review="${id}"]')
    const hit=target.querySelector('mark')??target
    const range=d.createRange()
    range.selectNodeContents(hit)
    const r=range.getBoundingClientRect()
    const x=r.x+r.width/2,y=r.y+r.height/2
    if(!target.contains(d.elementFromPoint(x,y)))throw Error('obscured '+target.dataset.review)
    return [x,y,target.dataset.label,r.width]
  })()`)
  const [left, top] = await read(
    '(()=>{const r=frame.getBoundingClientRect();return [r.left,r.top]})()',
  )
  assert(
    await read(`document.elementFromPoint(${left + x},${top + y})===frame`),
    id + ' obscured by room',
  )
  const delta = index === 1 ? width / 2 - 1 : 0
  for (
    const [type, offset, buttons] of [
      ['mouseMoved', -delta, 0],
      ['mousePressed', -delta, 1],
      ...(delta ? [['mouseMoved', delta, 1]] : []),
      ['mouseReleased', delta, 0],
    ]
  ) {
    await send('Input.dispatchMouseEvent', {
      type,
      x: left + x + offset,
      y: top + y,
      button: 'left',
      buttons,
      clickCount: 1,
    })
  }
  if (index === 1) assert.equal(await inside('d.getSelection().toString()'), 'R52')
  await until(`document.querySelectorAll('.annotation').length>=${index + 1}`)
  assert.equal(await read('document.querySelectorAll(".annotation").length'), index + 1)
  assert(label)
  return index === 1 ? 'R52' : label
}
// Measure the bridge in the actual closed shadow tree. A stored mark alone
// cannot tell us whether the report's own stylesheet policy hid its outline.
async function outlines() {
  use(child ?? room)
  try {
    const { nodeId } = await send('DOM.querySelector', {
      nodeId: doc,
      selector: 'body > div[aria-hidden=true]',
    })
    const { node } = await send('DOM.describeNode', { nodeId, pierce: true })
    const { object } = await send('DOM.resolveNode', { nodeId: node.shadowRoots[0].nodeId })
    const { result, exceptionDetails } = await send('Runtime.callFunctionOn', {
      objectId: object.objectId,
      returnByValue: true,
      functionDeclaration: `function(){
        return [...this.querySelectorAll('.mark')].map(el=>{
          const style=el.ownerDocument.defaultView.getComputedStyle(el)
          const {x,y,width,height}=el.getBoundingClientRect()
          return {number:Number(el.textContent),position:style.position,shadow:style.boxShadow,
            box:[x+2,y+2,width-4,height-4]}
        })
      }`,
    })
    assert(!exceptionDetails, exceptionDetails?.text)
    return result.value
  } finally {
    use(room)
  }
}
async function outline(index) {
  const target = await inside(`(()=>{
    const el=q('[data-review="${ids[index]}"]')
    const {x,y,width,height}=el.getBoundingClientRect()
    return [x,y,width,height]
  })()`)
  const boxes = await outlines()
  assert.deepEqual(boxes.map((b) => b.number), [index + 1], 'wrong outline for ' + ids[index])
  const [actual] = boxes
  assert.equal(actual.position, 'absolute')
  assert.notEqual(actual.shadow, 'none')
  assert(
    target[2] > 0 && target[3] > 0 && actual.box.every((v, i) => Math.abs(v - target[i]) < 1),
    JSON.stringify({ target, actual }),
  )
}
async function scoped() {
  assert.equal(await read('location.origin + location.pathname'), url)
  assert.deepEqual(await read('window.traceChecks.events'), [url + 'events'])
  assert.deepEqual(await read('window.traceChecks.designs'), [url + 'design/E/' + version])
  assert.deepEqual(await read('window.traceChecks.ordinary'), [])
  assert.equal(await read('localStorage["bench.room.v1.draft.new"]'), ordinaryDraft)
  assert.equal(await read('localStorage["bench.room.v1.collection"] ?? null'), null)
}
async function privateOnly() {
  await scoped()
  assert.deepEqual(await read('window.traceChecks.writes'), [])
  assert.deepEqual(await read('window.traceChecks.providers'), [])
  assert.deepEqual(await inside('w.traceChecks.policy'), [])
  assert.deepEqual(await read('window.traceChecks.policy'), [])
  assert.deepEqual(await inside('w.performance.getEntriesByType("resource").map(e=>e.name)'), [])
  assert.deepEqual(errors, [])
}
// Corrupt only the disposable draft after the complete stage and replay.
// Each sibling borrows the genuine quote. Even when R52 is still selected
// from a previous jump, the wrong address must not light up.
async function rejectQuotes(source) {
  const cases = Array.from({ length: 5 }, () => structuredClone(source))
  delete cases[0].state.selection
  cases[2].state.selection.anchor.byte--
  cases[3].state.revision = '0'.repeat(40)
  cases[4].id = await inside('q(\'.trace-line[data-line="632"]\').dataset.review')
  assert(cases[4].id && cases[4].id !== source.id)
  await read(`(()=>{
    draft.targets=${JSON.stringify(cases)}
    draft.walk=draft.targets.map(()=>draft.walk[1])
    localStorage.setItem(prefix+'draft.new',JSON.stringify(draft))
  })()`)
  await disconnect()
  await navigate('Page.reload')
  await connect()
  await key('M', 'KeyM', 10)
  await until('document.querySelectorAll("#walkView .walk-target").length===5')
  for (
    const [index, quote] of [[1, 'R52'], [3, 'R52'], [0, ''], [2, '[R52'], [4, 'R52'], [1, 'R52']]
  ) {
    await revisit(index, cases[index].id)
    await marker('source')
    assert.equal(await inside('d.getSelection().toString()'), quote)
    if (index === 1) await outline(1)
    else assert.deepEqual(await outlines(), [], 'invalid quoted target ' + index)
  }
  await inside('d.getSelection().removeAllRanges()')
  await waitFrame('d.getSelection().rangeCount === 0')
  assert.deepEqual(await outlines(), [], 'cleared selection kept a stale outline')
}
try {
  const output = createInterface({ input: server.stdout })
  const [address] = await Promise.race([
    once(output, 'line', { signal: AbortSignal.timeout(5000) }),
    once(output, 'close').then(() => {
      throw Error('Review server exited before announcing the recording room')
    }),
  ])
  url = address
  const { origin } = new URL(url)
  assert.match(origin, /^http:\/\/127\.0\.0\.1:\d+$/)
  assert.equal(url, origin + '/r/' + hash + '/')
  const get = (endpoint) =>
    fetch(endpoint, { redirect: 'error', signal: AbortSignal.timeout(5000) })
  const state = async () => {
    const response = await get(url + 'state')
    assert.equal(response.status, 200)
    return response.json()
  }
  const initial = await state()
  assert.deepEqual(initial.revisions.map((r) => [r.key, r.version]), [['E', version]])
  assert.deepEqual(initial.messages, [])
  const other = hash.replace(/^./, (ch) => ch === '0' ? '1' : '0')
  const missing = async (endpoint) => {
    const response = await get(endpoint)
    await response.body?.cancel()
    assert.equal(response.status, 404, endpoint)
  }
  for (const base of [origin + '/', origin + '/r/' + other + '/']) {
    for (const path of ['', 'state', 'events', 'messages', 'design/E/' + version]) {
      await missing(base + path)
    }
  }
  for (const key of 'ABCD') await missing(url + 'design/' + key + '/' + version)
  room = await open()
  await send('Page.addScriptToEvaluateOnNewDocument', {
    source: '(' + observe + ')(' + JSON.stringify(ordinaryDraft) + ')',
  })
  await send('Emulation.setDeviceMetricsOverride', {
    width: 1200,
    height: 780,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
  })
  await navigate('Page.navigate', { url: url + '#E' })
  await connect()
  assert.deepEqual(await read('[draft,staged]'), [null, null])
  await position(0, 'empty')
  await read('frame.focus()')
  await key('ArrowRight')
  await position(1, 'ok')
  assert(await inside('q(".trace-reading h2").textContent.includes("D42")'))
  assert.equal(await inside('q(".trace-reference").textContent'), 'R52')
  assert.equal(await inside('q(".trace-source").textContent'), text)
  await key('/', 'Slash')
  assert.equal(await inside('d.activeElement.id'), 'traceFind')
  await send('Input.insertText', { text: 'R52' })
  await key('Escape')
  await marker('reading')
  await key('s', 'KeyS')
  await marker('source')
  await key('s', 'KeyS')
  await marker('reading')
  assert.equal(await inside('typeof w.reviewState'), 'function')
  assert.equal(await inside('typeof w.reviewRestore'), 'function')
  await click('#restore')
  await click('#recordWalk')
  // No port. The mic appears only as an explicit browser choice, and
  // showing it constructs no recogniser.
  await until(
    '!$("walkCapture").hidden && $("walkStart").hidden === !(window.SpeechRecognition || window.webkitSpeechRecognition)',
  )
  assert.equal(await read('$("walkStart").hidden || $("walkStart").textContent.includes("Browser dictation")'), true)
  await waitFrame('w.traceChecks.recording')
  await click('#walkPoint')
  await waitFrame('d.documentElement.hasAttribute("data-picking")')
  assert.deepEqual(
    await inside(`(()=>{
    const style=w.getComputedStyle(q('.trace-reference'))
    return [style.cursor,style.userSelect]
  })()`),
    ['crosshair', 'none'],
  )
  await click('#walkPoint')
  await waitFrame('!d.documentElement.hasAttribute("data-picking") && w.traceChecks.recording')
  const labels = [await capture(0)]

  // Change presentation while paused. The mode button itself must not
  // become a fourth step, and both sides of the switch still refer to R52.
  await click('#walkPause')
  await waitFrame('!w.traceChecks.recording')
  await read('frame.focus()')
  await key('s', 'KeyS')
  await marker('source')
  await click('#walkPause')
  await waitFrame('w.traceChecks.recording')
  labels.push(await capture(1))
  await key('ArrowRight')
  await refusal()
  labels.push(await capture(2))
  await key('ArrowRight')
  await position(3, 'ok')
  assert.equal(await inside('q("#traceBody mark")'), null, 'duplicate read inherited the search')
  if (file) {
    await key('End')
    await position(5, 'ok')
    const rows = await inside(
      '[...d.querySelectorAll(".trace-table tbody tr")].map(r=>r.innerText)',
    )
    assert.equal(rows.length, 8)
    assert.match(rows[7], /Unrelated field query.*185\.08.*177\.08/)
  }
  await click('#walkStop')
  await until('document.querySelectorAll("#walkView textarea").length===3')
  assert.equal(await read('draft.text'), 'Walkthrough · ' + labels[0])
  const targets = await read('draft.targets')
  assert.deepEqual(targets.map((t) => t.id), ids)
  for (const [index, target] of targets.entries()) {
    assert.equal(target.key, 'E')
    assert.equal(target.version, version)
    assert.equal(target.label, labels[index])
    checkPin(target.state, index)
    await read(`document.querySelectorAll("#walkView textarea")[${index}].select()`)
    await send('Input.insertText', { text: captions[index] })
  }
  assert.deepEqual(await read('draft.walk.map(c=>c.text)'), captions)
  await click('#delivery')
  assert.equal(await read('$("delivery").textContent'), 'Staged')
  await click('#send')
  await until('!draft.targets.length && staged?.length===1')
  const saved = await read('staged[0]')
  assert.deepEqual(saved.targets, targets)
  assert.deepEqual(saved.walk.map((c) => c.text), captions)
  await privateOnly()
  assert.deepEqual((await state()).messages, [])

  // Throw away the entire viewer, including its local search. Only the
  // staged public addresses can now recover the two views and the refusal.
  await disconnect()
  await navigate('Page.reload')
  await connect()
  await position(0, 'empty')
  await key('M', 'KeyM', 10)
  await until('document.querySelector("[data-recall]") && !$("composer").hidden')
  await click('[data-recall]')
  await until('document.querySelectorAll("#walkView .walk-target").length===3')
  for (const index of [2, 1, 0]) {
    await revisit(index, ids[index])
    if (index === 2) await refusal()
    else {
      await position(1, 'ok')
      await marker(index === 0 ? 'reading' : 'source')
    }
    checkPin(await inside('w.reviewState()'), index)
    assert.equal(await inside('d.getSelection().toString()'), index === 1 ? 'R52' : '')
    assert.equal(await inside('q("#traceFind").value'), '', 'private search was replayed')
    await outline(index)
    assert.equal(await read('location.hash'), '#E/' + version)
    assert.deepEqual(await read('draft.targets'), targets)
    assert.deepEqual(await read('draft.walk.map(c=>c.text)'), captions)
  }
  assert.deepEqual(await read('staged'), [saved])
  await privateOnly()
  await rejectQuotes(targets[1])
  assert.deepEqual(await read('staged'), [saved])
  await privateOnly()
  assert.deepEqual(await state(), initial)
  console.log(
    'Trace review passed: ' + steps.length +
      ' reads, R52 reading and source, refusal, recording-only stage, reload, three restored marks, four invalid quotes rejected, ordinary draft intact, no posts.',
  )
} finally {
  stop()
  if (server.exitCode === null && server.signalCode === null) {
    const done = once(server, 'close')
    server.kill()
    await done
  }
  rmSync(dir, { recursive: true, force: true })
}
