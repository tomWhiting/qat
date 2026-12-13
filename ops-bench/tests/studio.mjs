// Run against generated HTML in an isolated Chromium profile. No microphone,
// downloads, network or existing browser profile required.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
const [browser, file] = process.argv.slice(2)
assert(browser && file, 'node studio.mjs CHROMIUM STUDIO_HTML')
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
let loaded
async function navigate(method, params) {
  const complete = new Promise((resolve) => {
    loaded = resolve
  })
  await send(method, params)
  await complete
}
function send(method, params = {}) {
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
    if (msg.method === 'Page.loadEventFired') loaded?.()
    if (msg.method === 'Runtime.exceptionThrown') errors.push(msg.params.exceptionDetails)
    calls.get(msg.id)?.(msg)
    calls.delete(msg.id)
  }
})
child.once('close', () => {
  rmSync(profile, { recursive: true, force: true })
})
const deadline = setTimeout(() => {
  child.kill()
  throw Error('Review trace stalled')
}, 45000)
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
  const result = await read(
    'new Promise(resolve=>{function check(){if(' + expression +
      ')resolve(true);else requestAnimationFrame(check)}check()})',
  )
  assert(result, expression)
}
const click = (selector) => read('document.querySelector(' + JSON.stringify(selector) + ').click()')
async function tab(n) {
  await click('#designs button:nth-child(' + n + ')')
  await until('current().ready && index===' + (n - 1))
}
async function select(label) {
  await click('#elements')
  await until('document.querySelector(".matches button")')
  const before = await read('document.querySelectorAll("#targets .chip").length')
  await read(
    'Array.from(document.querySelectorAll(".matches button")).find(x=>x.textContent.toLowerCase().includes(' +
      JSON.stringify(label) + ')).click()',
  )
  await until('document.querySelectorAll("#targets .chip").length===' + (before + 1))
}
const type = async (text) => {
  await read('document.querySelector("#text").focus()')
  await send('Input.insertText', { text })
}
try {
  const { targetId } = await send('Target.createTarget', { url: 'about:blank' })
  ;({ sessionId } = await send('Target.attachToTarget', { targetId, flatten: true }))
  await send('Page.enable')
  await send('Runtime.enable')
  await send('Emulation.setDeviceMetricsOverride', {
    width: 1440,
    height: 900,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
    window.SpeechRecognition=class {
      start(){window.rec=this;this.onstart()}
      stop(){this.onend()}
    }
    const create=URL.createObjectURL.bind(URL)
    URL.createObjectURL=blob=>{window.output=blob.text();return create(blob)}
    HTMLAnchorElement.prototype.click=function(){if(!this.download)throw Error('Unexpected link')}
  `,
  })
  await navigate('Page.navigate', { url: pathToFileURL(file).href })
  await until('document.querySelectorAll("#designs button").length===5 && current().ready')
  for (let i = 1; i <= 5; i++) {
    await tab(i)
    await select('')
  }
  assert.equal(await read('document.querySelector("#context").textContent'), '5 selected')
  for (let i = 0; i < 5; i++) await click('#targets .chip button:last-child')
  await tab(1)
  await click('#pick')
  // Select actual chart marks without triggering the proposal's navigation.
  for (const [x, y] of [[195, 357], [539, 430]]) {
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
  await until('document.querySelectorAll("#targets .chip").length===2')
  await tab(2)
  await read(
    'const lensControl=document.querySelector("#lens");lensControl.value="1";lensControl.dispatchEvent(new Event("change"))',
  )
  await select('region')
  await type('\nCross-design note')
  await navigate('Page.reload')
  await until('current().ready && document.querySelectorAll("#targets .chip").length===3')
  assert.equal(await read('document.querySelector("#text").value'), '\nCross-design note')
  await click('#mic')
  assert.equal(await read('!!window.rec'), false)
  await click('#body .solid')
  await read('rec.onresult({resultIndex:0,results:[{isFinal:true,0:{transcript:"dictated"}}]})')
  await click('#mic')
  await type(' corrected')
  await click('#add')
  await click('article .chip button')
  await until('current().ready && index===0')
  await click('[aria-label="Edit note"]')
  await click('#targets .chip:nth-child(2) button:last-child')
  await click('#add')
  await type('unpublished draft')
  await click('#export')
  await read(
    'Array.from(document.querySelectorAll("#body button")).find(b=>b.textContent==="Download JSON").click()',
  )
  const saved = JSON.parse(await read('window.output'))
  assert.equal(saved.notes.length, 1)
  assert.equal(saved.notes[0].text, '\nCross-design note dictated corrected')
  assert.deepEqual(saved.notes[0].targets.map((t) => t.key), ['A', 'B'])
  for (const t of saved.notes[0].targets) {
    assert(t.id && t.label && t.version.length === 64)
    assert(!('notes' in t.state || 'draft' in t.state))
  }
  assert(!JSON.stringify(saved).includes('unpublished draft'))
  await click('#close')
  await click('#hide')
  await until('current().frame.offsetWidth===innerWidth')
  assert.deepEqual(errors, [])
  console.log(
    'Five proposals, grouped selection, reload, simulated speech, edit and private export passed.',
  )
} finally {
  clearTimeout(deadline)
  child.kill()
}
