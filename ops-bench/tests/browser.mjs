// Run against generated HTML in an isolated Chromium profile. No microphone,
// downloads, network or existing browser profile required.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { getCallSites } from 'node:util'

// A predicate or protocol payload may contain private writing. Identify
// the caller by source line, including the call through a local wrapper.
function site() {
  return getCallSites(10).filter((frame) =>
    frame.scriptName !== import.meta.url && frame.scriptName.endsWith('.mjs')
  ).slice(0, 3).map((frame) => frame.scriptName.split('/').at(-1) + ':' + frame.lineNumber).join(
    ' ← ',
  )
}

const binding = '__benchWaitState'
const controls = [
  'restore',
  'pages',
  'versions',
  'older',
  'inbox',
  'write',
  'guide',
  'pick',
  'expand',
  'side',
  'dock',
  'tour',
  'send',
  'filter',
  'linkFilter',
]
// Runs in the existing until loop. Send changes only, with no text,
// arbitrary IDs, input values, URLs or extra polling.
function watch(report, ids, id) {
  let last
  return () => {
    const active = document.activeElement
    const focus = ids.includes(active?.id)
      ? active.id
      : ['body', 'button', 'iframe', 'textarea', 'input', 'select'].includes(active?.localName)
      ? active.localName
      : 'other'
    const mode = document.getElementById('float')?.dataset.mode
    const status = (key) => {
      const el = document.getElementById(key)
      return !el ? 'absent' : el.inert ? 'inert' : 'active'
    }
    const state = [
      id,
      focus,
      ['closed', 'quick', 'panel'].includes(mode) ? mode : 'absent',
      status('tools'),
      status('drawer'),
    ].join(' ')
    if (state !== last) report(state)
    last = state
  }
}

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
  const start = performance.now()
  const elapsed = () => Math.round(performance.now() - start)
  let loaded, loading, lastWait, lastStep, sample, stopped
  function phase(kind) {
    return { label: kind + ' #' + (serial + 1) + ' ' + site(), start: elapsed(), sessionId }
  }
  function completed(step) {
    lastStep = { ...step, end: elapsed() }
  }
  async function navigate(method, params) {
    const complete = new Promise((resolve) => {
      loaded = resolve
    })
    loading = phase(method)
    try {
      await send(method, params, loading)
      await complete
      if (stopped) throw stopped
      completed(loading)
    } finally {
      loaded = loading = undefined
    }
  }
  function send(method, params = {}, step = phase(method)) {
    if (stopped) return Promise.reject(stopped)
    const id = ++serial
    return new Promise((resolve, reject) => {
      calls.set(id, { step, reject, resolve })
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
      if (msg.method === 'Runtime.bindingCalled' && msg.params.name === binding) {
        const payload = msg.params.payload
        if (typeof payload !== 'string' || payload.length > 80) continue
        const [id, focus, mode, tools, drawer] = payload.split(' ')
        const step = calls.get(Number(id))?.step
        if (
          !step?.wait || step.sessionId !== msg.sessionId ||
          ![...controls, 'body', 'button', 'iframe', 'textarea', 'input', 'select', 'other']
            .includes(focus) ||
          !['closed', 'quick', 'panel', 'absent'].includes(mode) ||
          ![tools, drawer].every((s) => ['inert', 'active', 'absent'].includes(s))
        ) continue
        sample = {
          step,
          at: elapsed(),
          state: `focus=${focus} mode=${mode} tools=${tools} drawer=${drawer}`,
        }
      }
      const call = calls.get(msg.id)
      if (!call) continue
      calls.delete(msg.id)
      if (msg.error) call.reject(Error(msg.error.message))
      else {
        if (!call.step.wait && call.step !== loading) completed(call.step)
        call.resolve(msg.result)
      }
    }
  })
  child.once('close', () => {
    rmSync(profile, { recursive: true, force: true })
  })
  const deadline = setTimeout(() => {
    // A deadline can fall between load and the next call, with no
    // in-flight command to reject. Never send to the dead pipe.
    const now = elapsed()
    const pending = new Set([...calls.values()].map((call) => call.step))
    if (loading) pending.add(loading)
    const describe = (step) =>
      step ? `${step.label} at ${step.end}ms in ${step.end - step.start}ms` : 'none'
    const lines = [`Review trace stalled at ${now}ms`]
    for (const step of pending) lines.push(`pending: ${step.label} for ${now - step.start}ms`)
    if (!pending.size) {
      lines.push(`pending: none, between browser commands for ${now - (lastStep?.end ?? 0)}ms`)
    }
    lines.push(
      'last completed step: ' + describe(lastStep),
      'last completed wait: ' + describe(lastWait),
    )
    lines.push(
      sample
        ? `last observed: ${sample.state} at ${sample.at}ms during ${sample.step.label}`
        : 'last observed: none',
    )
    stopped = Error(lines.join('\n'))
    for (const call of calls.values()) call.reject(stopped)
    loaded?.()
    child.kill()
  }, 18000)
  async function read(expression, step) {
    const { result, exceptionDetails } = await send('Runtime.evaluate', {
      expression,
      returnByValue: true,
      awaitPromise: true,
    }, step)
    if (exceptionDetails) {
      throw Error(
        expression + ' ' + (exceptionDetails.exception?.description || exceptionDetails.text),
      )
    }
    return result.value
  }
  async function until(expression) {
    const step = { ...phase('until'), wait: true }
    const result = await read(
      'new Promise(resolve=>{const observe=(' + watch.toString() + ')(' + binding + ',' +
        JSON.stringify(controls) + ',' + (serial + 1) + ');function check(){observe();if(' +
        expression +
        ')resolve(true);else requestAnimationFrame(check)}check()})',
      step,
    )
    assert(result, expression)
    completed(step)
    lastWait = lastStep
  }
  const click = (selector) =>
    read('document.querySelector(' + JSON.stringify(selector) + ').click()')
  async function open() {
    sessionId = undefined
    const { browserContextId } = await send('Target.createBrowserContext')
    const { targetId } = await send('Target.createTarget', { url: 'about:blank', browserContextId })
    ;({ sessionId } = await send('Target.attachToTarget', { targetId, flatten: true }))
    await send('Page.enable')
    await send('Runtime.enable')
    await send('Runtime.addBinding', { name: binding })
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
