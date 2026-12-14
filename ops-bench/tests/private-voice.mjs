// node ops-bench/tests/private-voice.mjs CHROMIUM
// Private dictation into a walk caption, observed as a caller of the room.
// The host page gets a recording WebSocket and a synthetic microphone before
// any room script runs. No device, real audio or address beyond the scratch
// server is used. All writing is synthetic and nothing is posted.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { cpSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from './browser.mjs'

const [browser] = process.argv.slice(2)
assert(browser, 'node private-voice.mjs CHROMIUM')
const PORT = 43219
const STREAM = 'ws://127.0.0.1:' + PORT + '/v1/private/stream'
const HELLO = { sample_rate: 16000, channels: 1, format: 'f32le', private: true }
// Minimal projection of the Voicecore ears status and words messages.
const ACK = { type: 'status', private: true }
const PARTIAL = { type: 'partial', text: 'rever' }
const FINAL = { type: 'final', text: 'reversal' }
const DONE = { type: 'done' }
const BEFORE = 'Start with the curve.', AFTER = 'Start with the reversal.'

// Runs in every new document. Sandboxed proposals keep their own globals.
function stub(port) {
  if (self !== top) return
  const voice = { events: [], sockets: [], streams: [], inputs: 0 }
  Object.defineProperty(globalThis, '__voice', { value: voice })
  const note = (kind, detail) => voice.events.push([kind, detail])
  class Socket extends EventTarget {
    CONNECTING = 0
    OPEN = 1
    CLOSING = 2
    CLOSED = 3
    readyState = 0
    binaryType = 'blob'
    onopen = null
    onmessage = null
    onclose = null
    onerror = null
    constructor(url) {
      super()
      this.url = url
      voice.sockets.push(this)
      note('socket', url)
      setTimeout(() => {
        if (this.readyState !== 0) return
        this.readyState = 1
        this.emit(new Event('open'))
      })
    }
    emit(event) {
      this.dispatchEvent(event)
      this['on' + event.type]?.call(this, event)
    }
    send(data) {
      if (this.readyState !== 1) throw new DOMException('Socket is not open', 'InvalidStateError')
      if (typeof data === 'string') note('text', data)
      else note('binary', data.byteLength ?? data.size ?? -1)
    }
    close(code = 1000, reason = '') {
      if (this.readyState > 1) return
      this.readyState = 3
      note('close', code)
      this.emit(new CloseEvent('close', { code, reason, wasClean: true }))
    }
    // The test plays the service. A closed socket delivers nothing.
    serve(message) {
      if (this.readyState === 1) this.emit(new MessageEvent('message', { data: message }))
    }
  }
  globalThis.WebSocket = new Proxy(globalThis.WebSocket, {
    construct(target, args) {
      let address
      try {
        address = new URL(args[0], location.href)
      } catch {
        return Reflect.construct(target, args)
      }
      if (address.port === String(port)) return new Socket(String(args[0]))
      note('other', String(args[0]))
      return Reflect.construct(target, args)
    },
  })
  // An oscillator stands in for the microphone. No device is opened.
  const media = navigator.mediaDevices ??
    Object.defineProperty(navigator, 'mediaDevices', { value: {} }).mediaDevices
  Object.defineProperty(media, 'getUserMedia', {
    configurable: true,
    value: (constraints) => {
      note('media', JSON.stringify(constraints))
      const context = new AudioContext()
      const tone = context.createOscillator(), out = context.createMediaStreamDestination()
      tone.connect(out)
      tone.start()
      voice.streams.push(out.stream)
      return Promise.resolve(out.stream)
    },
  })
  // Browser recognition would be a fallback to a provider. Record any use.
  for (const name of ['SpeechRecognition', 'webkitSpeechRecognition']) {
    globalThis[name] = class {
      constructor() {
        note('recognition', name)
      }
      start() {
        note('recognition', 'start')
        this.onstart?.()
      }
      stop() {
        this.onend?.()
      }
      abort() {
        this.onend?.()
      }
    }
  }
}

const dir = mkdtempSync(join(tmpdir(), 'private-voice-'))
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
  await navigate('Page.navigate', { url })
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
} finally {
  stop()
  if (server.exitCode === null && server.signalCode === null) {
    const exit = once(server, 'close')
    server.kill()
    await exit
  }
  rmSync(dir, { recursive: true, force: true })
}
