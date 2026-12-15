// A disposable room without a Voicecore port. No microphone or provider.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from './browser.mjs'

const browser = process.argv[2]
assert(browser, 'node walk-browser.mjs CHROMIUM')
const dir = mkdtempSync(join(tmpdir(), 'walk-browser-'))
for (const key of 'abcde') {
  writeFileSync(
    join(dir, key + '.html'),
    '<!doctype html><html><title>Notes</title><p>One sentence</p></html>',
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
], { stdio: ['ignore', 'pipe', 'inherit'] })

function substitute() {
  const calls = globalThis.calls = []
  const refuse = () => {
    calls.push('unexpected microphone or socket')
    throw Error('unexpected')
  }
  if (navigator.mediaDevices) navigator.mediaDevices.getUserMedia = refuse
  globalThis.WebSocket = refuse
  globalThis.SpeechRecognition = globalThis.webkitSpeechRecognition = class {
    constructor() {
      calls.push('constructed')
      globalThis.current = this
    }
    start() {
      calls.push('start')
      queueMicrotask(() => this.onstart?.())
    }
    stop() {
      queueMicrotask(() => this.onend?.())
    }
    abort() {
      this.onend?.()
    }
    say(text, final) {
      this.onresult?.({ results: [{ isFinal: final, 0: { transcript: text } }] })
    }
  }
}

const { open, stop, send, navigate, errors, click, read, until } = chromium(browser)
function enter(type, autoRepeat = false) {
  return send('Input.dispatchKeyEvent', {
    type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13,
    text: type === 'keyDown' ? '\r' : '', autoRepeat,
  })
}
async function pressMic(clickCount = 1) {
  const hit = await read(`(() => {
    const el = document.getElementById('walkStart')
    const r = el.getBoundingClientRect()
    const x = r.left + r.width / 2, y = r.top + r.height / 2
    if (!el.contains(document.elementFromPoint(x, y)) ||
        el.scrollWidth > el.clientWidth + 1 || r.left < 0 || r.right > innerWidth) return null
    return {x, y}
  })()`)
  assert(hit, 'the labelled mic must be visible and reachable')
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, ...hit, button: 'left', clickCount })
  }
}
try {
  const [line] = await Promise.race([
    once(server.stdout, 'data', { signal: AbortSignal.timeout(5000) }),
    once(server, 'close').then(() => {
      throw Error('scratch server exited')
    }),
  ])
  const url = line.toString().trim()
  await open()
  await send('Page.addScriptToEvaluateOnNewDocument', { source: '(' + substitute + ')()' })
  await send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
  })
  for (const [width, keyboard] of [[390, false], [1200, false], [390, true], [1200, true]]) {
    await send('Emulation.setDeviceMetricsOverride', {
      width,
      height: 844,
      deviceScaleFactor: 1,
      mobile: width === 390,
    })
    await navigate('Page.navigate', { url: url + '?width=' + width + '#E' })
    await until('document.querySelector("iframe.current")')
    await click('#restore')
    await click('#recordWalk')
    await until('!document.getElementById("walkCapture").hidden')
    assert(await read('!document.getElementById("walkStart").hidden'), 'no browser option')
    if (keyboard) {
      await until('document.activeElement.id === "walkStart"')
      await enter('keyDown')
      assert.deepEqual(await read('calls'), [])
      await enter('keyDown', true)
      assert.deepEqual(await read('calls'), [], 'holding Enter cannot consent to browser speech')
      await enter('keyUp')
    } else {
      await pressMic()
      await pressMic(2)
    }
    assert.deepEqual(await read('calls'), [])
    assert(
      await read(`(() => {
      const el = document.getElementById("walkStatus")
      const r = el.getBoundingClientRect()
      return /provider/i.test(el.innerText) && r.width > 50 && r.top >= 0 &&
        r.bottom <= innerHeight && el.scrollWidth <= el.clientWidth + 1 &&
        el.scrollHeight <= el.clientHeight + 1
    })()`),
      'provider disclosure must be visible before starting',
    )
    if (keyboard) {
      await enter('keyDown')
      await enter('keyUp')
    } else await pressMic()
    await until('document.getElementById("walkCapture").dataset.mic==="listening"')
    assert.deepEqual(await read('calls'), ['constructed', 'start'])
    await read('current.say("Keep these words", false)')
    await read('current.say("Keep these words", true)')
    await read('current.say("Keep these words", true)')
    await click('#walkStop')
    await until('document.getElementById("walkCapture").hidden')
    await read('current.say("Too late", true)')
    const captions = await read(
      '[...document.querySelectorAll("#walkView textarea")].map(x=>x.value)',
    )
    assert.deepEqual(captions, ['Keep these words'])
    assert.deepEqual(await read('calls'), ['constructed', 'start'])
    assert.deepEqual((await (await fetch(new URL('/state', url))).json()).messages, [])
    await read('localStorage.clear(); sessionStorage.clear()')
  }
  assert.deepEqual(errors, [])
  console.log('Browser choice, disclosure, speech, late result and no post passed at both widths')
} finally {
  stop()
  if (server.exitCode === null && server.signalCode === null) {
    const exit = once(server, 'close')
    server.kill()
    await exit
  }
  rmSync(dir, { recursive: true, force: true })
}
