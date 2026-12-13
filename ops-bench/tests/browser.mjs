// Run against generated HTML in an isolated Chromium profile. No microphone,
// downloads, network or existing browser profile required.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

export function chromium(browser) {
  const profile = mkdtempSync(join(tmpdir(), 'bench-review-'))
  const child = spawn(browser, [
    '--headless',
    '--disable-background-networking',
    '--no-first-run',
    '--remote-debugging-pipe',
    '--user-data-dir=' + profile,
  ], { stdio: ['ignore', 'ignore', 'inherit', 'pipe', 'pipe'] })
  let serial = 0, sessionId, pending = ''
  const calls = new Map(), errors = []
  let loaded, waiting, stopped
  async function navigate(method, params) {
    const complete = new Promise((resolve) => {
      loaded = resolve
    })
    await send(method, params)
    await complete
  }
  function send(method, params = {}) {
    if (stopped) return Promise.reject(stopped)
    const id = ++serial
    return new Promise((resolve, reject) => {
      calls.set(id, (msg) => msg.error ? reject(Error(msg.error.message)) : resolve(msg.result))
      child.stdio[3].write(JSON.stringify({ id, sessionId, method, params }) + '\0')
    })
  }
  child.stdio[4].setEncoding('utf8').on('data', (chunk) => {
    const messages = (pending + chunk).split('\0')
    pending = messages.pop()
    for (const message of messages) {
      const msg = JSON.parse(message)
      if (msg.method === 'Page.loadEventFired' && msg.sessionId === sessionId) loaded?.()
      if (msg.method === 'Runtime.exceptionThrown') errors.push(msg.params.exceptionDetails)
      calls.get(msg.id)?.(msg)
      calls.delete(msg.id)
    }
  })
  child.once('close', () => {
    rmSync(profile, { recursive: true, force: true })
  })
  const deadline = setTimeout(() => {
    // A deadline can fall between load and the next call, with no
    // in-flight command to reject. Never send to the dead pipe.
    stopped = Error('Review trace stalled: ' + waiting)
    for (const fail of calls.values()) fail({ error: { message: stopped.message } })
    loaded?.()
    child.kill()
  }, 18000)
  async function read(expression) {
    const { result, exceptionDetails } = await send('Runtime.evaluate', {
      expression,
      returnByValue: true,
      awaitPromise: true,
    })
    if (exceptionDetails) {
      throw Error(expression + ' ' + (exceptionDetails.exception?.description || exceptionDetails.text))
    }
    return result.value
  }
  async function until(expression) {
    waiting = expression
    const result = await read(
      'new Promise(resolve=>{function check(){if(' + expression +
        ')resolve(true);else requestAnimationFrame(check)}check()})',
    )
    assert(result, expression)
  }
  const click = (selector) => read('document.querySelector(' + JSON.stringify(selector) + ').click()')
  async function open() {
    sessionId = undefined
    const { browserContextId } = await send('Target.createBrowserContext')
    const { targetId } = await send('Target.createTarget', { url: 'about:blank', browserContextId })
    ;({ sessionId } = await send('Target.attachToTarget', { targetId, flatten: true }))
    await send('Page.enable')
    await send('Runtime.enable')
    await send('Emulation.setDeviceMetricsOverride', {
      width: 1440,
      height: 900,
      deviceScaleFactor: 1,
      mobile: false,
    })
    return sessionId
  }
  function stop() {
    clearTimeout(deadline)
    child.kill()
  }
  return {
    open,
    use: (id) => {
      sessionId = id
    },
    stop,
    click,
    navigate,
    send,
    read,
    until,
    errors,
  }
}
