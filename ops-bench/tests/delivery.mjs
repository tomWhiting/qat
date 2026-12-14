// node ops-bench/tests/delivery.mjs
// One disposable room. The relay drops the receipt only after a second
// client sees the committed walk. The writer can recover only by its ID.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { once } from 'node:events'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { text } from 'node:stream/consumers'
import { fileURLToPath } from 'node:url'

const dir = mkdtempSync(join(tmpdir(), 'ops-delivery-'))
const designs = join(dir, 'designs')
const signal = AbortSignal.timeout(12000)
const executable = fileURLToPath(new URL('../review/server.mjs', import.meta.url))
const relay = createServer()
let server, origin

async function start() {
  server = spawn(process.execPath, [
    executable,
    '--port',
    '0',
    '--data',
    join(dir, 'data'),
    '--designs',
    designs,
  ], { stdio: ['ignore', 'pipe', 'inherit'] })
  const lines = createInterface({ input: server.stdout })
  const [line] = await Promise.race([
    once(lines, 'line', { signal }),
    once(lines, 'close').then(() => {
      throw Error('Room did not start')
    }),
  ])
  origin = new URL(line).origin
  assert.match(origin, /^http:\/\/127\.0\.0\.1:\d+$/)
}

async function stop(check = true) {
  if (!server || server.exitCode !== null || server.signalCode !== null) {
    if (check) assert.fail('Room exited before shutdown')
    return
  }
  const done = once(server, 'close')
  server.kill()
  const exit = await done
  if (check) assert.deepEqual(exit, [null, 'SIGTERM'])
}

async function post(body, status) {
  const res = await fetch(origin + '/messages', {
    method: 'POST',
    signal,
    headers: { 'Content-Type': 'application/json' },
    body,
  })
  const response = await res.json()
  assert.equal(res.status, status, JSON.stringify(response).slice(0, 160))
  return response
}

async function state() {
  const res = await fetch(origin + '/state', { signal })
  assert.equal(res.status, 200)
  return (await res.json()).messages
}

try {
  mkdirSync(designs)
  writeFileSync(join(designs, 'a.html'), '<html><title>Trial</title></html>')
  await start()
  const stream = await fetch(origin + '/events', { signal })
  assert.equal(stream.status, 200)
  const events = stream.body.pipeThrough(new TextDecoderStream()).getReader()
  let pending = ''
  const next = async () => {
    while (!pending.includes('\n\n')) {
      const { value, done } = await events.read()
      assert(!done, 'event stream closed')
      pending += value
    }
    const [event, ...rest] = pending.split('\n\n')
    pending = rest.join('\n\n')
    assert.match(event, /^data: /)
    return JSON.parse(event.slice(6))
  }
  const { revisions, messages } = await next()
  assert.deepEqual(messages, [])
  const mark = { key: 'A', version: revisions[0].version, label: 'Curve', id: 'curve' }
  const walk = {
    id: randomUUID(),
    author: 'Writer',
    text: 'Two steps on one mark',
    parent: null,
    targets: [mark, mark],
    walk: [
      { text: 'Start here', question: 'Why?' },
      { text: 'Move left', question: 'How far?' },
    ],
  }
  const saved = JSON.stringify(walk)

  relay.listen(0, '127.0.0.1')
  await once(relay, 'listening', { signal })
  const request = once(relay, 'request', { signal })
  const writer = fetch('http://127.0.0.1:' + relay.address().port + '/messages', {
    method: 'POST',
    signal,
    headers: { 'Content-Type': 'application/json' },
    body: saved,
  }).catch((e) => e)
  const [incoming, outgoing] = await request
  const body = await text(incoming)
  assert.equal(body, saved)
  const receipt = await post(body, 201)
  assert(Number.isSafeInteger(receipt.at))
  assert.deepEqual(receipt, { ...walk, at: receipt.at })
  assert.deepEqual((await next()).messages, [receipt])
  assert.equal(outgoing.headersSent, false)
  outgoing.destroy()
  assert(await writer instanceof TypeError, 'the writer must lose the receipt')

  // Two callers resume the saved request. A third has silently swapped
  // the steps. Only the first two may recover the original receipt.
  const changed = JSON.stringify({ ...walk, walk: walk.walk.toReversed() })
  assert.deepEqual(await Promise.all([post(saved, 200), post(changed, 409), post(saved, 200)]), [
    receipt,
    { error: 'Message ID already used' },
    receipt,
  ])
  assert.deepEqual(await state(), [receipt])

  // A numeric setting that would silently become null in the archive is
  // not a replayable request. Reject it without publishing anything.
  const overflow = {
    ...walk,
    id: randomUUID(),
    targets: [{ ...mark, state: { zoom: 42 } }, mark],
  }
  await post(JSON.stringify(overflow).replace('"zoom":42', '"zoom":1e999'), 400)

  // A positive publication boundary catches duplicate notifications too.
  // JSON -0 names step zero. Replaying exactly those bytes must work even
  // though the stored JSON spelling of that index is 0.
  const reply = {
    id: randomUUID(),
    author: 'Reader',
    text: 'Because',
    parent: walk.id,
    targets: [],
    answer: 0,
  }
  const answer = JSON.stringify(reply).replace('"answer":0', '"answer":-0')
  assert(answer.includes('"answer":-0'))
  const answered = await post(answer, 201)
  assert(Number.isSafeInteger(answered.at))
  assert.deepEqual(answered, { ...reply, at: answered.at })
  const committed = [receipt, answered]
  assert.deepEqual((await next()).messages, committed)
  await events.cancel()
  assert.deepEqual(await post(answer, 200), answered)
  assert.deepEqual(await post(JSON.stringify(reply), 200), answered)
  await post(JSON.stringify({ ...reply, answer: 1 }), 409)
  await stop()

  await start()
  assert.deepEqual(await state(), committed)
  assert.deepEqual(await post(saved, 200), receipt)
  assert.deepEqual(await post(answer, 200), answered)
  await post(changed, 409)
  assert.deepEqual(await state(), committed)
  await stop()
  console.log('Lost receipt, concurrent retries, conflicting steps and restart passed.')
} finally {
  relay.close()
  relay.closeAllConnections()
  await stop(false)
  rmSync(dir, { recursive: true, force: true })
}
