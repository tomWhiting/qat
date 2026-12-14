// A stale tab may reconnect to a reused port. It must never see or post
// into another recording, even when the local page and message IDs agree.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import { once } from 'node:events'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createInterface } from 'node:readline'
import { specimen } from './trace-fixture.mjs'
import { render } from '../review/trace.mjs'

const root = mkdtempSync(join(tmpdir(), 'recording-room-'))
const server = fileURLToPath(new URL('../review/server.mjs', import.meta.url))
const file = join(root, 'record.json')
const hash = text => createHash('sha256').update(text).digest('hex')
const a = specimen()
const b = a.replace('"step-2"', '"other-step"') + '\n'
const id = randomUUID()
let port = '0'

async function room(record, other, text, existing) {
  writeFileSync(file, record)
  const child = spawn(process.execPath, [server, '--port', port, '--data', root, '--recording', file],
    {stdio: ['ignore','pipe','inherit']})
  const exit = once(child, 'exit')
  const lines = createInterface({ input: child.stdout })
  const timeout = AbortSignal.timeout(8000)
  try {
    const [address] = await Promise.race([
      once(lines, 'line', { signal: timeout }),
      exit.then(([code]) => { throw Error('server exited ' + code) }),
    ])
    const url = new URL(address)
    assert.equal(url.pathname, '/r/' + hash(record) + '/')
    if (port !== '0') assert.equal(url.port, port)
    port = url.port
    const get = (path, init) => fetch(new URL(path, url), { signal: timeout, ...init })
    assert.equal((await get('.')).status, 200)
    assert.equal((await get('/room.ts')).status, 200)
    const read = async () => (await get('state')).json()
    const before = await read()
    const version = hash(render(record))
    assert.deepEqual(before.revisions.map(r => [r.key, r.version]), [['E', version]])
    assert.deepEqual(before.messages.map(m => m.text), existing ? [text] : [])
    const send = {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Origin: url.origin },
      body: JSON.stringify({ id, text, parent: null, author: 'Reviewer',
        targets: [{key:'E', version, label:'Entire page'}] }),
    }
    for (const prefix of ['/', '/r/'+hash(other)+'/']) {
      for (const path of ['', 'state', 'events', 'design/E/'+version, 'voice-models']) {
        assert.equal((await get(prefix + path)).status, 404, prefix + path)
      }
      assert.equal((await get(prefix+'messages', send)).status, 404)
    }
    assert.deepEqual(await read(), before)
    const sent = await get('messages', send)
    assert.equal(sent.status, existing ? 200 : 201, await sent.text())
    assert.deepEqual((await read()).messages.map(m => m.text), [text])
    // Replacing the input cannot change the active room.
    writeFileSync(file, other)
    assert.equal(hash(await (await get('design/E/'+version)).text()), version)
  } finally {
    lines.close()
    if (child.exitCode === null) child.kill()
    await exit
  }
}

try {
  await room(a, b, 'Original', false)
  await room(b, a, 'Independent', false)
  await room(a, b, 'Original', true)
  console.log('Same port, file path, data directory and message ID kept two recordings apart.')
} finally {
  rmSync(root, {recursive:true,force:true})
}
