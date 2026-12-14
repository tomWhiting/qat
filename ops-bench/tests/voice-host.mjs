// A private scratch room and an inert loopback peer. Never call a speech service.
import { chromium } from './browser.mjs'
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const deadline = AbortSignal.timeout(12000)
const dir = mkdtempSync(join(tmpdir(), 'review-voice-'))
const calls = []
const sample = {
  words: ['swift', 'clear'],
  live: 'swift',
  loading: null,
  refused_model: null,
  runtime: 'cpu',
}
let reply = sample
const ready = Promise.withResolvers()
const filling = Promise.withResolvers()
let held = 0
const release = Promise.withResolvers()
const peer = createServer(async (req, res) => {
  let body = ''
  for await (const chunk of req) body += chunk
  calls.push([req.method, req.url, body, req.headers.cookie, req.headers.authorization])
  if (reply === 'hold') {
    if (++held === 1) filling.resolve()
    if (held === 4) ready.resolve()
    await release.promise
  }
  if (reply === 'hang') return
  if (reply === 'redirect') {
    res.writeHead(307, { location: '/elsewhere' })
    return res.end('secret')
  }
  if (reply === 'fixed') return res.writeHead(501).end('secret')
  if (reply === 'oversize') {
    res.writeHead(200, { 'content-type': 'application/json' })
    res.write(' '.repeat(65536))
    return res.end(JSON.stringify(sample))
  }
  const switchModel = req.method === 'POST'
  if (reply === 'wrong receipt' && switchModel) {
    return res.writeHead(202, { 'content-type': 'application/json' }).end(JSON.stringify(sample))
  }
  if (switchModel && reply === 'conflict') return res.writeHead(409).end('secret')
  const current = typeof reply === 'string' ? sample : reply
  res.writeHead(switchModel ? 202 : 200, { 'content-type': 'application/json' })
  res.end(
    JSON.stringify({
      ...current,
      loading: switchModel ? 'clear' : current.loading,
      refused: 'secret',
    }),
  )
})
let room, origin
async function stop() {
  if (!room || room.exitCode !== null || room.signalCode !== null) return
  const done = once(room, 'close')
  room.kill()
  await done
}
async function launch(...flags) {
  await stop()
  room = spawn(process.execPath, [
    fileURLToPath(new URL('../review/server.mjs', import.meta.url)),
    '--port',
    '0',
    '--data',
    dir,
    '--designs',
    dir,
    ...flags,
  ], { stdio: ['ignore', 'pipe', 'inherit'] })
  const [address] = await Promise.race([
    once(room.stdout, 'data', { signal: deadline }),
    once(room, 'close').then(() => {
      throw Error('Room failed to start')
    }),
  ])
  origin = address.toString().trim().replace(/\/$/, '')
  assert.match(origin, /^http:\/\/127\.0\.0\.1:\d+$/)
}
async function check(status, data, headers = {}) {
  const res = await fetch(origin + '/voice-models', {
    method: data === undefined ? 'GET' : 'POST',
    headers: {
      origin,
      'content-type': 'application/json',
      cookie: 'private',
      authorization: 'private',
      ...headers,
    },
    body: data === undefined ? undefined : typeof data === 'string' ? data : JSON.stringify(data),
    signal: deadline,
  })
  const out = await res.json()
  assert.equal(res.status, status, JSON.stringify(out))
  assert(!JSON.stringify(out).includes('secret'))
  if (status >= 400) assert.equal(typeof out.error, 'string')
  return out
}

try {
  for (const key of 'abcde') {
    writeFileSync(
      join(dir, key + '.html'),
      '<!doctype html><html><title>Demo</title><p>Local example</p></html>',
    )
  }
  peer.listen(0, '127.0.0.1')
  await once(peer, 'listening', { signal: deadline })
  const ears = ['--voicecore-port', String(peer.address().port)]
  const choose = { words: 'clear' }
  await launch()
  await check(404)
  await launch(...ears)
  await check(403, choose)
  assert.equal(calls.length, 0)
  assert.deepEqual(await check(200), { ...sample, canSwitch: false })
  await launch(...ears, '--allow-model-switch')
  await check(403, choose, { origin: '' })
  await check(403, choose, { origin: 'http://example.invalid' })
  await check(415, choose, { 'content-type': 'text/plain' })
  await check(400, { ...choose, url: 'ignored' })
  await check(400, '{')
  await check(413, ' '.repeat(1025))
  const chunked = await fetch(origin + '/voice-models', {
    method: 'POST',
    headers: { origin, 'content-type': 'application/json' },
    body: (async function* () {
      yield ' '.repeat(1024)
      yield JSON.stringify(choose)
    })(),
    duplex: 'half',
    signal: deadline,
  })
  assert.equal(chunked.status, 413)
  assert((await chunked.json()).error)
  assert.equal(calls.length, 1)
  await check(400, { words: 'undeclared' })
  assert.deepEqual(await check(202, choose), { ...sample, loading: 'clear', canSwitch: true })
  const query = ['GET', '/v1/models', '', undefined, undefined]
  assert.deepEqual(calls, [query, query, query, [
    'POST',
    '/v1/models',
    JSON.stringify(choose),
    undefined,
    undefined,
  ]])
  reply = { ...sample, live: 'clear' }
  assert.deepEqual(await check(200), { ...reply, canSwitch: true })
  reply = 'conflict'
  await check(409, choose)
  reply = { ...sample, loading: 'clear' }
  await check(409, choose)
  assert.equal(calls.filter((c) => c[0] === 'POST').length, 2)
  reply = 'hold'
  const first = check(202, choose)
  await Promise.race([
    filling.promise,
    once(deadline, 'abort').then(() => deadline.throwIfAborted()),
  ])
  await check(409, choose)
  const queued = Array.from({ length: 3 }, () => check(200))
  await Promise.race([ready.promise, once(deadline, 'abort').then(() => deadline.throwIfAborted())])
  await check(503)
  release.resolve()
  await Promise.all([first, ...queued])
  reply = 'wrong receipt'
  await check(502, choose)
  reply = 'fixed'
  await check(501)
  reply = 'redirect'
  await check(502)
  assert(calls.every((c) => c[1] === '/v1/models'))
  reply = 'oversize'
  await check(502)
  reply = { ...sample, words: ['clear', 'clear'] }
  await check(502)
  reply = { ...sample, words: Array.from({ length: 129 }, (_, i) => String(i)), live: '0' }
  await check(502)
  reply = 'hang'
  await check(504)
  reply = sample
  assert.deepEqual(await check(200), { ...sample, canSwitch: true })
  assert.deepEqual(
    (await (await fetch(origin + '/state', { signal: deadline })).json()).messages,
    [],
  )
  if (process.argv[2]) {
    const client = chromium(process.argv[2])
    try {
      const { read, until, click, navigate } = client
      await client.open()
      await navigate('Page.navigate', { url: origin + '/#A' })
      await until('document.querySelector("iframe.current")')
      await click('#restore')
      await click('#guide')
      await click('#allSettings')
      await click('#speechSettings summary')
      await until('document.getElementById("readingVoice").options.length')
      const count = calls.length
      await read(
        '(()=>{const rate=document.querySelector("#readingRate");rate.value="1.5";rate.dispatchEvent(new Event("change"));return true})()',
      )
      assert.equal(calls.length, count)
      await click('#checkModels')
      await until('document.querySelector("#modelStatus").textContent.includes("Active · swift")')
      await read(
        '(()=>{const s=document.querySelector("#wordsModel");s.value="clear";s.dispatchEvent(new Event("change"));return true})()',
      )
      assert(!await read('document.querySelector("#switchModel").disabled'))
      await click('#switchModel')
      await until('document.querySelector("#modelStatus").textContent.includes("Loading clear")')
      assert(
        await read('document.querySelector("#modelStatus").textContent.includes("Active · swift")'),
      )
      assert.equal(calls.length, count + 3)
      reply = { ...sample, live: 'clear' }
      await click('#checkModels')
      await until('document.querySelector("#modelStatus").textContent.includes("Active · clear")')
      await navigate('Page.reload')
      await until('document.querySelector("iframe.current")')
      assert.equal(await read('document.querySelector("#readingRate").value'), '1.5')
      assert.equal(calls.length, count + 4)
      assert.deepEqual(client.errors, [])
      console.log('Voice controls kept loaded, requested and saved settings separate.')
    } finally {
      client.stop()
    }
  }
  console.log('Voice model bridge passed read-only, explicit switch, bounds, refusals and timeout.')
} finally {
  await stop()
  const done = once(peer, 'close')
  peer.close()
  peer.closeAllConnections()
  await done
  rmSync(dir, { recursive: true, force: true })
}
