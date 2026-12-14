// node ops-bench/tests/room-delivery.mjs CHROMIUM
// A disposable relay controls the receipt and snapshot paths independently.
// All successful writes go through the real room. No service or archive input.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { text } from 'node:stream/consumers'
import { fileURLToPath } from 'node:url'
import { chromium } from './browser.mjs'

const [browser] = process.argv.slice(2)
assert(browser, 'node room-delivery.mjs CHROMIUM')
const dir = mkdtempSync(join(tmpdir(), 'room-delivery-'))
writeFileSync(join(dir, 'a.html'), '<html><title>Walk</title><p>Subject</p></html>')
const server = spawn(process.execPath, [
  fileURLToPath(new URL('../review/server.mjs', import.meta.url)),
  '--designs',
  dir,
  '--data',
  dir,
  '--port',
  '0',
], { stdio: ['ignore', 'pipe', 'inherit'] })
const { open, use, stop, send, navigate, read, until, click, errors } = chromium(browser)
let origin, snapshot, mode = 'swap'
const state = async () => (await fetch(origin + '/state')).json()
const posts = [], peers = new Set()
const arrived = Promise.withResolvers(), dropResponse = Promise.withResolvers()
const relay = createServer(async (request, response) => {
  const path = request.url
  if (path === '/events') {
    peers.add(response)
    response.on('close', () => peers.delete(response))
    response.writeHead(200, { 'content-type': 'text/event-stream' })
    response.write('data: ' + JSON.stringify(snapshot) + '\n\n')
    return
  }
  if (path === '/messages') {
    const body = await text(request)
    posts.push(body)
    const upstream = await fetch(origin + path, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body,
    })
    const receipt = await upstream.json()
    if (mode === 'disconnect') return response.destroy()
    if (mode === 'hold' || mode === 'drop') {
      if (mode === 'hold') {
        arrived.resolve()
        await dropResponse.promise
      }
      // A close before headers on a reused connection can trigger a
      // transport replay. Cut the receipt in the middle of its first field.
      response.writeHead(upstream.status, {
        'content-type': 'application/json',
        'content-length': Buffer.byteLength(JSON.stringify(receipt)),
      })
      return response.write('{"id":"', () => response.destroy())
    }
    if (mode === 'swap') receipt.walk.reverse()
    response.writeHead(upstream.status, { 'content-type': 'application/json' })
    response.end(JSON.stringify(receipt))
    return
  }
  const upstream = await fetch(origin + path)
  response.writeHead(upstream.status, { 'content-type': upstream.headers.get('content-type') })
  response.end(Buffer.from(await upstream.arrayBuffer()))
})
async function release() {
  snapshot = await state()
  for (const peer of peers) peer.write('data: ' + JSON.stringify(snapshot) + '\n\n')
}
const draft = 'JSON.parse(localStorage.getItem("bench.room.v1.draft.new"))'
const value = 'document.querySelector("#text").value'
const status = 'document.querySelector("#saving").textContent'
const editable = '!document.querySelector("#text").readOnly'
async function set(selector, value) {
  await read(`(()=>{const e=document.querySelector(${JSON.stringify(selector)})
    e.value=${JSON.stringify(value)};e.dispatchEvent(new Event('input',{bubbles:true}))})()`)
}
async function compose() {
  await until('document.querySelector("iframe.current")')
  await read(
    'window.dispatchEvent(new KeyboardEvent("keydown",{code:"KeyM",ctrlKey:true,shiftKey:true}))',
  )
  await until('document.activeElement.id==="text"')
}
async function submit() {
  assert(!await read('document.querySelector("#send").disabled'))
  await click('#send')
  await until(editable)
}
try {
  const [address] = await once(server.stdout, 'data', { signal: AbortSignal.timeout(5000) })
  origin = new URL(address.toString().trim()).origin
  await release()
  relay.listen(0, '127.0.0.1')
  await once(relay, 'listening')
  const url = 'http://127.0.0.1:' + relay.address().port + '/#A'
  const first = await open()
  await navigate('Page.navigate', { url })
  await until('document.querySelector("iframe.current")')
  await set('#author', 'Writer')
  await click('#restore')
  await click('#recordWalk')
  for (const word of ['First', 'Second']) {
    await click('#walkNext')
    await click('.annotation.current .caption-sheet button')
    await set('.annotation.current [data-live-caption]', word)
  }
  await click('#walkStop')
  await until('document.querySelectorAll("#walkView textarea").length===2')
  await set('#text', 'A private draft')
  await submit()
  assert.equal(posts.length, 1)
  const initial = JSON.parse(posts[0])
  assert.deepEqual(initial.walk.map((c) => c.text), ['First', 'Second'])
  assert.equal(await read(value), 'A private draft', 'a reversed walk was acknowledged by ID alone')
  assert.match(await read(status), /unconfirmed/i)
  assert.equal(await read(draft + '.attempt.id'), initial.id)
  assert.equal((await state()).messages.length, 1)
  await click('#delivery')
  assert(await read('document.querySelector("#send").disabled'), 'uncertain post staged twice')
  // A snapshot containing this ID but different steps cannot confirm it.
  snapshot = await state()
  snapshot.messages[0].walk.reverse()
  mode = 'drop'
  await navigate('Page.reload')
  await compose()
  assert.match(await read(status), /unconfirmed/i)
  assert.equal(await read(value), 'A private draft')
  assert.deepEqual(await read(draft + '.walk'), initial.walk)
  assert.equal(await read('document.querySelector("#delivery").textContent'), 'Staged')
  await click('#delivery')
  assert.equal(posts.length, 1, 'an automatic retransmission occurred')
  await set('#author', 'Replacement')
  await submit()
  assert.equal(posts.length, 2, 'one explicit retry')
  assert.equal(posts[1], posts[0], 'a retry changed the ID, author or request')
  assert.match(await read(status), /unconfirmed/i)
  await release()
  await until(value + '===""')
  assert.match(await read(status), /Posted to room · 2 steps/)
  assert.equal(await read(draft + '.attempt ?? null'), null)
  assert.equal((await state()).messages.length, 1)
  // Loss after commit followed by a new edit. Neither the delayed old
  // snapshot nor a reload may erase the replacement or reuse the old ID.
  await set('#text', 'Lost receipt')
  await submit()
  assert.equal(posts.length, 3)
  assert.match(await read(status), /unconfirmed/i)
  await set('#text', 'Replacement draft')
  await release()
  await navigate('Page.reload')
  await compose()
  assert.equal(await read(value), 'Replacement draft')
  assert.equal(await read(draft + '.attempt ?? null'), null)
  await submit()
  assert.equal(posts.length, 4)
  assert.notEqual(JSON.parse(posts[2]).id, JSON.parse(posts[3]).id)
  snapshot = await state()
  await navigate('Page.reload')
  await compose()
  assert.equal(await read(value), '')
  assert.match(await read(status), /Posted to room/)
  assert.equal(posts.length, 4, 'reload retransmitted')
  // A failed intent write must stop before the network, even in a tab
  // whose in-memory draft remains editable.
  await set('#text', 'One tab')
  await read(`window.saveItem=Storage.prototype.setItem
    Storage.prototype.setItem=function(k,v){
      if(k.endsWith("draft.new")) throw new DOMException("Full","QuotaExceededError")
      return saveItem.call(this,k,v)
    };true`)
  await submit()
  assert.equal(posts.length, 4, 'POST without durable intent')
  assert.equal(await read(value), 'One tab')
  await read('Storage.prototype.setItem=saveItem;true')
  // Two real tabs in one storage partition load the same draft. The
  // second writer changes it while the first tab still shows old words.
  const { targetInfo: { browserContextId } } = await send('Target.getTargetInfo')
  const { targetId } = await send('Target.createTarget', { browserContextId, url: 'about:blank' })
  const { sessionId: second } = await send('Target.attachToTarget', { targetId, flatten: true })
  use(second)
  await send('Page.enable')
  await send('Runtime.enable')
  await send('Runtime.addBinding', { name: '__benchWaitState' })
  await send('Page.addScriptToEvaluateOnNewDocument', {
    source: `if (self === top) {
      const send = window.fetch
      window.submissions = []
      window.fetch = (...args) => {
        if (args[0] === '/messages') window.submissions.push(args[1].body)
        return send(...args)
      }
      const json = Response.prototype.json
      Response.prototype.json = function(...args) {
        const pending = json.apply(this,args)
        return this.url.endsWith('/messages') ? pending.finally(()=>{window.responseDone=true}) : pending
      }
      window.EventSource = class extends EventSource {
        constructor(...args) {
          super(...args)
          this.addEventListener('message', e => {
            window.snapshotSize = JSON.parse(e.data).messages.length
          })
        }
      }
    }`,
  })
  await send('Page.bringToFront')
  await navigate('Page.navigate', { url })
  await compose()
  assert.equal(await read(value), 'One tab')
  await set('#text', 'Other tab')
  // The tab that owns the current draft is allowed to submit. Keep its
  // response open until the stale tab has attempted to post and the
  // snapshot has arrived. The storage lock must not cover this wait.
  mode = 'hold'
  await click('#send')
  await Promise.race([
    arrived.promise,
    once(AbortSignal.timeout(5000), 'abort').then(() => {
      throw Error('No submission')
    }),
  ])
  assert.equal(posts.length, 5)
  assert.equal(await read('(async()=> (await navigator.locks.query()).held.length)()'), 0)
  assert.equal(await read(draft + '.attempt.body'), posts[4])
  use(first)
  await send('Page.bringToFront')
  await click('#send')
  await until(editable)
  assert.equal(posts.length, 5, 'stale tab minted an independent ID')
  assert.match(await read(status), /another tab/)
  assert.equal(await read(value), 'One tab')
  assert.equal(await read(draft + '.text'), 'Other tab')
  use(second)
  await send('Page.bringToFront')
  await release()
  await until('window.snapshotSize===4')
  assert(await read(editable), 'the matching snapshot waited for a lost HTTP response')
  assert.match(await read(status), /Posted to room/)
  assert.equal(await read(value), '')
  await set('#text', 'After confirmation')
  dropResponse.resolve()
  await until('window.responseDone===true')
  assert.equal(
    await read(value),
    'After confirmation',
    'late transport error erased the next draft',
  )
  assert.equal(posts.length, 5)
  assert.equal((await state()).messages.length, 4)
  // Lose the whole response before headers, independently of the strict
  // one-request truncations above. Count application sends and transport
  // attempts separately, and require exactly one persisted reply.
  mode = 'disconnect'
  assert.deepEqual(await read('window.submissions'), [posts[4]])
  await submit()
  assert.match(await read(status), /unconfirmed/i)
  const requests = await read('window.submissions')
  assert.equal(requests.length, 2, 'one action issued multiple application requests')
  const reply = JSON.parse(requests[1])
  assert.equal(reply.parent, JSON.parse(posts[4]).id)
  assert.equal(reply.text, 'After confirmation')
  const attempts = posts.slice(5)
  assert(attempts.length > 0 && attempts.every((body) => body === requests[1]))
  const committed = (await state()).messages
  assert.equal(committed.length, 5)
  assert.equal(committed.filter((m) => m.id === reply.id).length, 1)
  await release()
  await until(value + '===""')
  assert.match(await read(status), /Replied in room/)
  assert.equal(posts.length, 5 + attempts.length)
  console.log(
    'Before headers: 1 application send, ' + attempts.length +
      ' transport attempts, 1 saved reply.',
  )
  assert.deepEqual(errors, [])
  console.log(
    'Room delivery passed: receipt mismatch, lost response, retry, reload, later edit, storage refusal and stale writer.',
  )
} finally {
  dropResponse.resolve()
  stop()
  relay.close()
  relay.closeAllConnections()
  if (server.exitCode === null && server.signalCode === null) {
    const closed = once(server, 'close')
    server.kill()
    await closed
  }
  rmSync(dir, { recursive: true, force: true })
}
