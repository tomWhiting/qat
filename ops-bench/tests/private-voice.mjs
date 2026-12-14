// node ops-bench/tests/private-voice.mjs CHROMIUM
// Private dictation into a walk caption, observed as a caller of the room.
// The host page gets a recording WebSocket and a synthetic microphone before
// any room script runs. No device, real audio or address beyond the scratch
// server is used. All writing is synthetic and nothing is posted.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { cpSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from './browser.mjs'
import { stub } from './voice-fixture.mjs'

const [browser] = process.argv.slice(2)
assert(browser, 'node private-voice.mjs CHROMIUM')
const PORT = 43219
const STREAM = 'ws://127.0.0.1:' + PORT + '/v1/private/stream'
const HELLO = { sample_rate: 16000, channels: 1, format: 'f32le', private: true }
// Minimal projection of the Voicecore ears status and words messages.
const ACK = { type: 'status', private: true, model: 'fixture', gpu: 'cpu' }
const PARTIAL = { type: 'partial', text: 'rever' }
const FINAL = { type: 'final', text: 'reversal' }
const DONE = { type: 'done' }
const BEFORE = 'Start with the curve.', AFTER = 'Start with the reversal.'
// Longer than one caption line at the annotation's widest.
const LONG = 'Keep reading past the first line, because the reversal only appears ' +
  'once the nested shared figure is compared with the paired run at one revision'

const dir = mkdtempSync(join(tmpdir(), 'private-voice-'))
const designs = join(dir, 'designs')
cpSync(new URL('../review/designs', import.meta.url), designs, { recursive: true })
writeFileSync(
  join(designs, 'e.html'),
  `<!doctype html><html><title>Reading</title>
  <style>p { position:absolute; left:80px; margin:0; width:280px; height:60px }</style>
  <p data-review="opening" style="top:100px">Opening</p>
  <p data-review="promise" style="top:220px">Promise</p></html>`,
)
const server = spawn(process.execPath, [
  fileURLToPath(new URL('../review/server.mjs', import.meta.url)),
  '--designs',
  designs,
  '--data',
  dir,
  '--port',
  '0',
  '--voicecore-port',
  String(PORT),
], { stdio: ['ignore', 'pipe', 'inherit'] })
const client = chromium(browser)
const { open, stop, click, navigate, send, errors } = client
const dom = (expression) =>
  `(()=>{
  const $ = (id) => document.getElementById(id)
  const voice = window.__voice, events = voice.events
  const caption = document.querySelector('#walkView div:nth-child(1) textarea')
  const question = document.querySelector('#walkView div:nth-child(1) input')
  const strip = document.querySelector('.field-tools')
  const begin = strip?.querySelector('.field-start')
  const mic = strip?.querySelector('svg[data-glyph=mic]')?.closest('button')
  const active = strip?.querySelector('button[aria-pressed=true]')
  const marks = () => JSON.parse(localStorage.getItem('bench.room.v1.draft.new'))?.targets ?? []
  const count = (kind) => events.filter((e) => e[0] === kind).length
  return (${expression})
})()`
const read = (expression) => client.read(dom(expression))
const until = (expression) => client.until(dom(expression))
const frames = () =>
  read('new Promise(r=>{let n=6;(function f(){--n?requestAnimationFrame(f):r(true)})()})')
// A trusted press, so an audio context may start as it would for a person.
// The panel and the strip move while opening. Aim only once they are still.
async function press(target) {
  await read(
    'new Promise(resolve=>requestAnimationFrame(()=>Promise.all(document.getAnimations().map(a=>a.finished.catch(()=>{}))).then(()=>resolve(true))))',
  )
  const [x, y] = await read(
    `(()=>{const e=(${target}),b=e.getBoundingClientRect(),x=b.x+b.width/2,y=b.y+b.height/2;return [x,y,e.contains(document.elementFromPoint(x,y))]})()`,
  ).then(([x, y, reachable]) => {
    assert(reachable, 'the control is covered or clipped at its centre: ' + target)
    return [x, y]
  })
  await pointer(x, y)
}
async function pointer(x, y) {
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
const serve = (message) =>
  read('voice.sockets.at(-1).serve(' + JSON.stringify(JSON.stringify(message)) + ')')
const since = (from) => read('events.slice(' + from + ')')
const draft = () =>
  read('[caption.value, caption.selectionStart, caption.selectionEnd, voice.inputs]')

// Focus the caption with "curve" selected, disclose, then start explicitly.
// Returns the index of this attempt's first event.
async function start(sockets) {
  const from = await read('events.length')
  await read('(caption.focus(), caption.setSelectionRange(15, 20), true)')
  await until('document.activeElement===caption && strip && !strip.hidden && mic')
  await press('mic')
  await until('begin && !begin.hidden')
  assert(
    await read('strip.textContent.includes("Voicecore") && strip.textContent.includes("43219")'),
    'no disclosure',
  )
  await frames()
  assert.deepEqual(await since(from), [], 'nothing may open before the explicit start')
  await press('begin')
  await frames()
  assert.equal(
    await read('count("recognition")'),
    0,
    'browser recognition started in place of the private stream',
  )
  await until('count("socket")===' + sockets + ' && count("text")>=' + sockets)
  const [[kind, address], [, hello]] = await since(from)
  assert.deepEqual([kind, address], ['socket', STREAM])
  assert.deepEqual(JSON.parse(hello), HELLO)
  await frames()
  assert.equal((await since(from)).length, 2, 'only the hello may precede the acknowledgement')
  return from
}

try {
  const listening = once(server.stdout, 'data', { signal: AbortSignal.timeout(5000) })
  const [address] = await Promise.race([
    listening,
    once(server, 'close').then(() => {
      throw Error('The review server exited before listening. Does it accept --voicecore-port?')
    }),
  ])
  const url = address.toString().trim()
  const posted = async () => (await (await fetch(new URL('/state', url))).json()).messages
  await open()
  await send('Page.addScriptToEvaluateOnNewDocument', { source: '(' + stub + ')(' + PORT + ')' })
  // Begin with no selection. Capture two ordinary clicks under one stream.
  await navigate('Page.navigate', { url: url + '#E' })
  await until('document.querySelector("iframe.current")')
  await press('$("restore")')
  await press('$("recordWalk")')
  await until('!$("walkCapture").hidden && !$("walkStart").hidden')
  assert.deepEqual(await read('events'), [])
  await press('$("walkStart")')
  await until('count("text")===1')
  assert.deepEqual(await read('events.map(e=>e[0])'), ['socket', 'text'])
  await serve(ACK)
  await until('count("binary")>0')
  await pointer(124, 120)
  await until('$("walkStatus").textContent.includes("1 · Opening")')
  const current = 'document.querySelector(".annotation.current")'
  await serve({ type: 'partial', text: 'Keep it' })
  await until(current + '?.querySelector(".unsettled").textContent==="Keep it"')
  const timings = '$("walkTiming")'
  const interval = (name) => timings + '.querySelector("[data-interval=' + name + ']").textContent'
  await until(timings + '.dataset.state==="frame"')
  assert.equal(await read(interval('notice')), 'Unknown', 'no reported speech onset')
  assert.equal(await read(timings + '.open'), false, 'diagnostics opened without a request')
  await until('!document.getAnimations().length')
  const coords = await read(
    '(()=>{const r=' + current +
      '.getBoundingClientRect();return [r.left,r.top,r.right,r.bottom]})()',
  )
  assert(
    coords[0] >= 360 && coords[1] >= 90 && coords[1] < 160 && coords[2] <= await read('innerWidth'),
    'live words beside Opening',
  )
  assert.equal(await read('$("walkStatus").textContent.includes("Keep it")'), false)
  await serve({ type: 'final', text: 'Keep **it**' })
  await until(current + '?.querySelector("strong")?.textContent==="it"')
  await press(current + '.querySelector("button")')
  await until('document.activeElement.matches("[data-live-caption]")')
  await read('document.activeElement.select()')
  await send('Input.insertText', { text: 'Keep this' })
  await serve({ type: 'partial', text: 'later' })
  assert.deepEqual(
    await read('[document.activeElement.value,document.activeElement.selectionStart]'),
    ['Keep this', 9],
  )
  await serve({ type: 'partial', text: '' })
  const local = current + '.querySelector("textarea")'
  const position = current + '.querySelector(".caption-position")'
  await read(local + '.setSelectionRange(5,9)')
  await serve({ type: 'final', text: 'please' })
  await until(local + '.value==="Keep this please"')
  assert.deepEqual(await read('[' + local + '.selectionStart,' + local + '.selectionEnd]'), [5, 9])
  await press(position)
  await until(position + '.dataset.mode==="caret"')
  await serve({ type: 'final', text: 'that' })
  await until(local + '.value==="Keep that please"')
  await read(local + '.setSelectionRange(4,4)')
  await press(position)
  await until(position + '.dataset.mode==="anchor"')
  await read(local + '.setSelectionRange(0,0)')
  await serve({ type: 'final', text: 'only' })
  await until(local + '.value==="Keep only that please"')
  assert.equal(await read(local + '.selectionStart'), 0)
  await read(local + '.select()')
  await send('Input.insertText', { text: 'Keep this' })
  await pointer(124, 240)
  await until('$("walkStatus").textContent.includes("2 · Promise")')
  await until('document.querySelectorAll(".annotation").length===2')
  await until(
    current + '.getBoundingClientRect().top>=210 && ' + current +
      '.getBoundingClientRect().top<280',
  )
  await press('$("walkStop")')
  await until('count("text")===2')
  await serve({
    type: 'final',
    text: 'Clarify',
    audio_ms: 1,
    infer_ms: 0,
    spans: [{ text: 'Clarify', start_ms: 0, end_ms: 1, confidence: 0.95 }],
  })
  await serve(DONE)
  await until('caption && $("walkView").children.length===2 && $("walkCapture").hidden')
  const captions = '[...$("walkView").querySelectorAll("textarea")].map(t=>t.value)'
  assert.equal(await read('document.querySelectorAll(".annotation").length'), 0)
  assert.deepEqual(await read(captions), ['Keep this', 'Clarify'])
  assert.deepEqual(await read('marks().map(t=>t.id)'), ['opening', 'promise'])
  assert.equal(await read('count("socket")'), 1)
  // One click can contain two speakers, with different intent.
  const label = async (start, end, name, tone) => {
    await read('(caption.focus(), caption.setSelectionRange(' + start + ',' + end + '), true)')
    await click('#walkView .walk-label')
    await until('document.activeElement.placeholder==="Speaker"')
    await send('Input.insertText', { text: name })
    if (tone) {
      await read('document.querySelector(".walk-labels input[placeholder^=Tone]").focus()')
      await send('Input.insertText', { text: tone })
    }
    await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter' })
    await until('document.activeElement===caption')
  }
  await label(0, 4, 'A', 'unsure')
  await click('#walkView .walk-reading')
  await click('#walkView .walk-labels > button:first-of-type')
  assert.equal(await read('document.querySelectorAll(".walk-reading").length'), 0)
  await label(0, 4, 'A', '')
  await label(5, 9, 'A', 'sincere')
  await click('#walkView .walk-reading:nth-child(2)')
  await send('Input.insertText', { text: 'B' })
  await read('document.querySelector(".walk-labels input[placeholder^=Tone]").select()')
  await send('Input.insertText', { text: 'sarcastic' })
  await click('#walkView .walk-labels > button:last-child')
  const labels = [{ start: 0, end: 4, speaker: 'A' }, {
    start: 5,
    end: 9,
    speaker: 'B',
    tone: 'sarcastic',
  }]
  assert.deepEqual(
    await read('JSON.parse(localStorage.getItem("bench.room.v1.draft.new")).walk[0].readings'),
    labels,
  )
  await click('#walkView [data-move=down]')
  assert.deepEqual(await read(captions), ['Clarify', 'Keep this'])
  assert.deepEqual(await read('marks().map(t=>t.id)'), ['promise', 'opening'])
  assert(
    await read(
      '$("walkView").firstElementChild.querySelector("summary").textContent.includes("1 timed")',
    ),
  )
  await read(
    '[...$("walkView").querySelectorAll("button")].find(b=>b.textContent==="Group above").click()',
  )
  await until('$("walkView").querySelectorAll("[data-grouped]").length===2')
  // A second take must not change the existing grouped draft when discarded,
  // even if recognition is still draining after Pause.
  const draftKey = 'localStorage.getItem("bench.room.v1.draft.new")'
  const saved = await read(draftKey)
  assert.deepEqual(JSON.parse(saved).walk[1].readings, labels)
  await click('#recordWalkPanel')
  await until('!$("walkCapture").hidden && !$("walkStart").hidden')
  await press('$("walkStart")')
  await until('count("text")===3')
  await serve(ACK)
  await until('voice.streams.length===2 && events.at(-1)[0]==="binary"')
  await pointer(124, 120)
  await until('$("walkStatus").textContent.includes("1 · Opening")')
  await press('$("walkPause")')
  await until('count("text")===4 && $("walkPause").ariaPressed==="true"')
  await press('$("walkCancel")')
  await until('$("walkCapture").hidden && count("close")===2')
  await read('voice.sockets[1].onmessage({data:JSON.stringify({type:"final",text:"stale"})})')
  assert.equal(await read(draftKey), saved)
  assert(await read('voice.streams.every(s=>s.getTracks().every(t=>t.readyState==="ended"))'))
  await click('#write')
  await until('caption && !$("walkView").hidden')
  assert.deepEqual(await read(captions), ['Clarify', 'Keep this'])
  await click('#delivery')
  await click('#send')
  await until('!marks().length && document.querySelector("[data-recall]")')
  assert.deepEqual(await posted(), [])
  assert(!await read('JSON.stringify(localStorage).includes("confidence")'))
  assert.deepEqual(
    await read(
      'JSON.parse(localStorage.getItem("bench.room.v1.collection")).at(-1).walk[1].readings',
    ),
    labels,
  )
  console.log(
    'Walkthrough captured two marks, drained speech, reordered, grouped and staged locally.',
  )

  await navigate('Page.navigate', { url: url + '?manual#A' })
  await until('document.querySelector("iframe.current")')
  assert.deepEqual(await posted(), [])

  // Author a walk on a real mark and write its first caption.
  await click('#write')
  await until('document.activeElement===$("text") && !$("drawer").inert')
  await click('#search')
  await until('!$("chooser").hidden && $("matches").children.length')
  await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter' })
  await until('marks().length===1 && !$("walk").hidden')
  await click('#walk')
  await until('caption && !$("walkView").hidden')
  await read('(caption.focus(), true)')
  await send('Input.insertText', { text: BEFORE })
  await until('caption.value===' + JSON.stringify(BEFORE))
  await read('(caption.addEventListener("input", () => voice.inputs++), true)')
  assert.deepEqual(await read('events'), [], 'writing alone opened something')

  // A service that does not confirm privacy gets no audio and no fallback.
  for (const [n, wrong] of [{ type: 'status', private: false }, { type: 'status' }].entries()) {
    const from = await start(n + 1)
    await serve(wrong)
    await until('count("close")===' + (n + 1) + ' && !active')
    await frames()
    assert.deepEqual((await since(from)).map((e) => e[0]), ['socket', 'text', 'close'])
    assert.deepEqual(await draft(), [BEFORE, 15, 20, 0])
  }
  assert.equal(await read('count("media")+count("binary")+count("recognition")+count("other")'), 0)

  // Confirmed private: capture starts, a partial changes nothing, the final lands once.
  const from = await start(3)
  await serve(ACK)
  await until('count("media")===1 && count("binary")>0 && active')
  const opening = (await since(from)).map((e) => e[0])
  assert.deepEqual(
    opening.slice(0, 3),
    ['socket', 'text', 'media'],
    'audio before the acknowledgement',
  )
  assert(JSON.parse((await since(from))[2][1]).audio, 'the capture must ask for audio only')
  assert(
    await read('events.every((e) => e[0] !== "binary" || e[1] === 320 * 4)'),
    'f32le frames',
  )
  await serve(PARTIAL)
  await frames()
  assert.deepEqual(await draft(), [BEFORE, 15, 20, 0], 'a partial result edited the caption')
  await serve(FINAL)
  await until('caption.value===' + JSON.stringify(AFTER))
  await frames()
  assert.deepEqual(
    (await draft()).filter((_, i) => i !== 1 && i !== 2),
    [AFTER, 1],
    'final applied once',
  )

  // Stopping finishes the stream, waits for done and releases the capture.
  await press('active')
  await until('count("text")===4')
  const finish = await read('events.findLastIndex((e) => e[0] === "text")')
  assert.deepEqual(JSON.parse((await since(finish))[0][1]), { type: 'finish' })
  await serve(DONE)
  await until('count("close")===3 && !active')
  await frames()
  assert(!(await since(finish)).some((e) => e[0] === 'binary'), 'audio sent after finish')
  assert(
    await read(
      'voice.streams.length===1 && voice.streams[0].getTracks().every((t) => t.readyState==="ended")',
    ),
  )
  assert.equal(
    await read('count("media")+" "+count("recognition")+" "+count("other")+" "+count("socket")'),
    '1 0 0 3',
  )
  assert.deepEqual(await draft(), [
    AFTER,
    await read('caption.selectionStart'),
    await read('caption.selectionEnd'),
    1,
  ])

  // A late callback for an abandoned caption cannot change the question.
  await start(4)
  await serve(ACK)
  await until('voice.streams.length===2 && events.at(-1)[0]==="binary"')
  await read('(question.focus(),true)')
  await until(
    'count("close")===4 && !active && voice.streams[1].getTracks()[0].readyState==="ended"',
  )
  await read('voice.sockets[3].onmessage({data:JSON.stringify({type:"final",text:"stale"})})')
  assert.deepEqual(await read('[caption.value, question.value, voice.inputs]'), [AFTER, '', 1])
  await press('mic')
  await press('begin')
  await until('count("socket")===5 && count("text")===6')
  await serve(ACK)
  await until('voice.streams.length===3 && events.at(-1)[0]==="binary"')
  await press('active')
  await until('count("text")===7')
  await serve({ type: 'final', text: 'Why here?' })
  await serve(DONE)
  await until('count("close")===5 && !active')
  assert.deepEqual(
    await read('[caption.value, question.value, count("recognition"), count("other")]'),
    [AFTER, 'Why here?', 0, 0],
  )

  // The caption and question are saved drafts. Reload starts nothing.
  await navigate('Page.reload')
  await until('document.querySelector("iframe.current")')
  await click('#write')
  await until('caption && !$("walkView").hidden')
  assert.equal(await read('caption.value'), AFTER)
  assert.equal(await read('question.value'), 'Why here?')
  assert.deepEqual(await read('events'), [], 'a reload reopened the stream')
  assert(
    await read(
      'performance.getEntriesByType("resource").every((r) => r.name.startsWith(location.origin + "/") || /^(blob|data):/.test(r.name))',
    ),
    'a request left the scratch server',
  )
  assert.deepEqual(await posted(), [])
  assert.deepEqual(errors, [])
  console.log(
    'Private dictation passed with synthetic audio. Two refusals, selection edit, switch, stale callback, final question after stop, restored draft and no posts.',
  )

  // One continuous take with a manual advance. Next repeats the current mark
  // as its own step. Long speech stays readable. An early caption reopens for
  // typing while dictation continues on the newest step.
  await navigate('Page.navigate', { url: url + '#E' })
  await until('document.querySelector("iframe.current")')
  await press('$("restore")')
  await press('$("recordWalk")')
  await until('!$("walkCapture").hidden && !$("walkStart").hidden')
  const mic = '$("walkCapture").dataset.mic'
  assert.equal(await read(mic), 'off', 'the microphone reads as on before Start')
  await press('$("walkStart")')
  await until('count("text")===1')
  assert.equal(await read(mic), 'opening', 'listening shown before privacy was confirmed')
  await serve(ACK)
  await until(mic + '==="listening" && count("binary")>0')
  await until('parseFloat($("walkCapture").style.getPropertyValue("--input-level"))>0')
  assert(await read('$("voiceSession").textContent.includes("fixture")'))
  await pointer(124, 120)
  await until('$("walkStatus").textContent.includes("1 · Opening")')
  const says = (note, text) =>
    note + '.querySelector("button").ariaLabel.endsWith(' + JSON.stringify(text) + ')'
  // Gate the scripted sender until we have seen a real audio block. A
  // rejected preview produces no observation, even after the VAD notice.
  await serve({ type: 'vad', speaking: true })
  await serve({ type: 'partial', text: '  ' })
  assert.equal(await read(timings + '.dataset.state'), 'waiting')
  const dispatch = (message) =>
    'voice.sockets.at(-1).serve(' + JSON.stringify(JSON.stringify(message)) + ')'
  assert.equal(
    await read('(' + dispatch({ type: 'partial', text: LONG }) + ',' + timings + '.dataset.state)'),
    'scheduled',
    'a synchronous DOM change was counted as a frame',
  )
  await until(timings + '.dataset.state==="frame"')
  const first = await read(timings + '.textContent')
  assert(!first.includes(LONG), 'private words in timings')
  for (const key of ['stream', 'notice', 'dispatch', 'accept', 'present', 'frame']) {
    assert.match(await read(interval(key)), /ms$/, key)
  }
  await until(
    current + '?.querySelector(".unsettled").textContent.trim()===' + JSON.stringify(LONG),
  )
  await until('!document.getAnimations().length')
  assert(
    await read(`(()=>{
      const note=${current},lines=note.querySelector('.unsettled').getClientRects()
      const sheet=note.querySelector('.caption-sheet').getBoundingClientRect()
      const box=note.getBoundingClientRect(),last=lines[lines.length-1]
      return lines.length>1 && last.top>=sheet.top-1 && last.bottom<=sheet.bottom+1 &&
        box.bottom<=innerHeight && box.right<=innerWidth
    })()`),
    'long speech was held to one line or its newest words are out of view',
  )
  await serve({ type: 'vad', speaking: false })
  await serve({ type: 'final', text: LONG, cause: 'endpoint' })
  await until(says(current, LONG) + ' && !' + current + '.querySelector(".unsettled").textContent')
  assert(await read('$("voiceSession").textContent.includes("ms from speech-end notice")'))
  const sockets = await read('count("socket")')
  await press('$("walkNext")')
  await until(
    'document.querySelectorAll(".annotation").length===2 && ' +
      '$("walkStatus").textContent.includes("2 · Opening")',
  )
  await until(current + '?.querySelector(".ordinal").textContent==="2"')
  const earlier = 'document.querySelector(".annotation:not(.current)")'
  assert(
    await read(`(()=>{
      const e=${earlier},c=${current},a=e.getBoundingClientRect(),b=c.getBoundingClientRect()
      return !e.hidden && e.querySelector('.ordinal').textContent==='1' && ${says('e', LONG)} &&
        (a.bottom<=b.top || b.bottom<=a.top || a.right<=b.left || b.right<=a.left)
    })()`),
    'the earlier step on the same mark is unreadable, renumbered or covered',
  )
  await serve({ type: 'vad', speaking: false })
  // Withhold the cut across a frame. The old endpoint remains until
  // the actual final arrives. A window cut can never inherit its time.
  await read('new Promise(done=>requestAnimationFrame(()=>done(true)))')
  assert(await read('$("voiceSession").textContent.includes("ms from speech-end notice")'))
  await serve({ type: 'final', text: 'Then compare', cause: 'window' })
  await until(says(current, 'Then compare'))
  assert(
    !await read('$("voiceSession").textContent.includes("ms from speech-end notice")'),
    'a window cut inherited an endpoint delay',
  )
  assert(await read(says(earlier, LONG)), 'a final after Next changed the earlier caption')
  assert.equal(await read('count("socket")'), sockets, 'Next restarted the stream')
  assert.equal(await read(mic), 'listening', 'Next interrupted listening')
  await press('$("walkTranscript")')
  await until('$("annotations").classList.contains("flow")')
  const transcript = await read('$("annotations").innerText')
  assert(transcript.includes(LONG) && transcript.includes('Then compare'), 'incomplete transcript')
  await press('$("walkTranscript")')
  await until('!$("annotations").classList.contains("flow")')
  // Type into the first caption while the stream keeps writing the second.
  const field = earlier + '.querySelector("textarea")'
  await press(earlier + '.querySelector("button")')
  await until('document.activeElement===' + field)
  await read('document.activeElement.select()')
  await send('Input.insertText', { text: 'Early edit' })
  await serve({ type: 'partial', text: 'and' })
  await serve({ type: 'final', text: 'onward' })
  await until(says(current, 'Then compare onward'))
  assert.deepEqual(
    await read(
      '[' + field + '.value,' + field + '.selectionStart,document.activeElement===' +
        field + ']',
    ),
    ['Early edit', 10, true],
    'dictation disturbed the reopened caption',
  )
  // The flow continues to a new mark under the same stream.
  await pointer(124, 240)
  await until('$("walkStatus").textContent.includes("3 · Promise")')
  await serve({ type: 'final', text: 'Last' })
  await until(says(current, 'Last'))
  assert.equal(
    await read(timings + '.textContent'),
    first,
    'later updates rewrote the first preview',
  )
  assert(!await read('JSON.stringify(localStorage).includes("toFrame")'))
  await press('$("walkStop")')
  await until('count("text")===2')
  assert.equal(await read(mic), 'waiting', 'Stop read as finished before the last words')
  await serve(DONE)
  await until(mic + '==="off" && $("walkCapture").hidden && caption')
  assert.deepEqual((await read(captions)).slice(-3), ['Early edit', 'Then compare onward', 'Last'])
  assert.deepEqual((await read('marks().map(t=>t.id)')).slice(-3), [
    'opening',
    'opening',
    'promise',
  ])
  assert.equal(await read('count("socket")+" "+count("recognition")+" "+count("other")'), '1 0 0')
  assert.deepEqual(await posted(), [])
  assert.deepEqual(errors, [])
  console.log(
    'Continuous walk passed. Mic states, long speech, manual Next on one mark, early caption edited during dictation and continued flow.',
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
