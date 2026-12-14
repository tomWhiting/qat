// node ops-bench/tests/review-server.mjs
// Two listeners, a missed change, a revert and a fresh process. All writes
// including design saves and SQLite files stay in the disposable directory.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import { once } from 'node:events'
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'

const dir = mkdtempSync(join(tmpdir(), 'ops-review-'))
const designs = join(dir, 'designs')
mkdirSync(designs)
const bench = fileURLToPath(new URL('../', import.meta.url))
mkdirSync(join(dir, 'review'))
mkdirSync(join(dir, 'ui'))
const executable = join(dir, 'review/server.mjs')
const manifest = join(dir, 'review/assets.txt')
for (
  const file of [
    'review/server.mjs',
    'review/room.html',
    'review/assets.txt',
    'ui/steps.ts',
    'ui/walkthrough.ts',
  ]
) {
  copyFileSync(join(bench, file), join(dir, file))
}
const deadline = AbortSignal.timeout(12000)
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
  const output = createInterface({ input: server.stdout })
  const line = await Promise.race([
    once(output, 'line', { signal: deadline }),
    once(output, 'close').then(() => {
      throw Error('Missing server address')
    }),
  ])
  origin = new URL(line[0]).origin
  assert.match(origin, /^http:\/\/127\.0\.0\.1:\d+$/)
}
async function stop() {
  if (!server || server.exitCode !== null || server.signalCode !== null) return
  const closed = once(server, 'close')
  server.kill()
  await closed
}
function save(key, name) {
  const html = '<html><title>' + name + '</title><body>test</body></html>'
  const temp = join(designs, '.save')
  writeFileSync(temp, html)
  renameSync(temp, join(designs, key + '.html'))
  return { html, version: createHash('sha256').update(html).digest('hex') }
}
function get(path, options) {
  return fetch(origin + path, { signal: deadline, ...options })
}
async function listen() {
  const connection = await get('/events')
  assert.equal(connection.status, 200)
  const stream = connection.body.pipeThrough(new TextDecoderStream()).getReader()
  let pending = ''
  return async () => {
    while (!pending.includes('\n\n')) {
      const { value, done } = await stream.read()
      assert(!done, 'Event stream ended')
      pending += value
    }
    const end = pending.indexOf('\n\n')
    const event = pending.slice(0, end)
    pending = pending.slice(end + 2)
    assert.match(event, /^data:/)
    return JSON.parse(event.slice(5))
  }
}
async function post(message, status, headers = {}) {
  const response = await get('/messages', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Origin: origin, ...headers },
    body: JSON.stringify(message),
  })
  const result = await response.json()
  assert.equal(response.status, status, JSON.stringify(result).slice(0, 200))
  if (status >= 400) assert(result.error)
  return result
}

try {
  const a = save('a', 'First')
  const b = save('b', 'Second')
  await start()
  const linked = await get('/?voicecore-port=43219')
  assert.equal(linked.status, 200)
  assert.doesNotMatch(await linked.text(), /data-voicecore-port/)
  // Refresh a running room after adding UI files. The same process must
  // pick up the new list, respect removals and serve browser MIME types.
  const original = readFileSync(manifest, 'utf8')
  writeFileSync(join(dir, 'ui/new.css'), 'body {}')
  writeFileSync(join(dir, 'ui/new.ts'), 'export const n: number = 1')
  assert.equal((await get('/ui/new.ts')).status, 404)
  writeFileSync(manifest, original + '/ui/new.ts\n/ui/new.css\n')
  assert.equal((await get('/')).status, 200)
  for (const [path, mime] of [['/ui/new.ts', 'text/javascript'], ['/ui/new.css', 'text/css']]) {
    const asset = await get(path)
    assert.equal(asset.status, 200, path)
    assert.equal(asset.headers.get('content-type').split(';')[0], mime)
    assert.doesNotMatch(await asset.text(), /: number/)
  }
  writeFileSync(manifest, original)
  assert.equal((await get('/')).status, 200)
  assert.equal((await get('/ui/new.ts')).status, 404)
  const first = await listen(), second = await listen()
  const opened = await first()
  assert.deepEqual(opened, await second())
  assert.deepEqual(opened.revisions.map((r) => r.version), [a.version, b.version])
  const root = {
    id: randomUUID(),
    author: 'One',
    parent: null,
    text: '\nKeep these together',
    walk: [{ text: 'Look at this' }, { text: 'Then this', question: 'Same?' }],
    targets: [
      { key: 'A', version: a.version, id: '@1.0', label: 'Stroke', state: { view: 'plot' } },
      { key: 'B', version: b.version, label: 'Entire page' },
    ],
  }
  await post(root, 403, { Origin: 'https://example.invalid' })
  await post(root, 415, { 'Content-Type': 'text/plain' })
  await post({ ...root, text: 'x'.repeat(12001) }, 400)
  await post({ ...root, text: 'x'.repeat(640 * 1024) }, 413)
  assert.equal((await get('/review.sqlite')).status, 404)
  await post({ ...root, targets: Array(33).fill(root.targets[0]) }, 400)
  await post({ ...root, targets: [{ ...root.targets[0], version: b.version }] }, 409)
  await post({ ...root, targets: [{ ...root.targets[0], state: { draft: 'private' } }] }, 400)
  await post({ ...root, walk: root.walk.slice(1) }, 400)
  await post({ ...root, walk: [root.walk[0], { text: 'Step', action: 'run' }] }, 400)
  for (
    const extra of [
      { group: ' ' },
      { group: 'g'.repeat(81) },
      { group: 'Fixture', timings: [] },
      { group: 'Fixture', screenshot: 'private' },
      { readings: [{ start: 0, end: 4, tone: 'wry', attribution: 'automatic' }] },
      { readings: [{ start: 0, end: 12, speaker: 'A' }] },
    ]
  ) {
    await post({ ...root, walk: [root.walk[0], { ...root.walk[1], ...extra }] }, 400)
  }
  await post({ ...root, answer: 1 }, 400)
  const written = await post(root, 201)
  const posted = await first()
  assert.deepEqual(posted, await second())
  assert.deepEqual(posted.messages, [written])
  assert.deepEqual(await post(root, 200), written)
  await post({ ...root, text: 'Changed' }, 409)
  const edited = save('a', 'Edit')
  const changed = await first()
  assert.deepEqual(await second(), changed)
  assert.equal(changed.revisions.at(-1).version, edited.version)
  assert.deepEqual(changed.messages[0].targets, root.targets)
  assert.equal(await (await get('/design/A/' + a.version)).text(), a.html)
  assert.equal((await get('/design/B/' + a.version)).status, 404)
  // A private draft may be submitted after the selected page has changed.
  const late = await post(
    { ...root, id: randomUUID(), text: 'Still reviewing the first revision' },
    201,
  )
  assert.deepEqual((await first()).messages, [written, late])
  assert.deepEqual(late.targets, root.targets)
  save('a', 'Edit')
  save('a', 'First')
  const restored = await first()
  assert.deepEqual(restored.revisions.filter((r) => r.key === 'A').map((r) => r.version), [
    a.version,
    edited.version,
    a.version,
  ])
  assert.deepEqual(await (await listen())(), restored)
  const reply = {
    id: randomUUID(),
    parent: root.id,
    answer: 1,
    author: 'Two',
    text: 'Agreed',
    targets: [],
  }
  await post({ ...reply, answer: 0 }, 400)
  await post({ ...reply, answer: 2 }, 400)
  await post({ ...reply, walk: [] }, 400)
  const response = {
    ...root,
    id: randomUUID(),
    responds: { thread: root.id, step: 1 },
    walk: root.walk.map((cue) => ({
      ...cue,
      group: 'Exceptions',
      readings: [{ start: 0, end: 4, speaker: 'A' }, {
        start: 5,
        end: 9,
        speaker: 'B',
        tone: 'wry',
      }],
    })),
  }
  await post({ ...response, responds: { thread: root.id, step: 0 } }, 409)
  await post({ ...response, responds: { thread: randomUUID(), step: 1 } }, 409)
  await post({ ...response, walk: undefined }, 400)
  await post({ ...reply, responds: response.responds }, 400)
  await post(response, 201)
  const exchange = await first()
  assert.deepEqual(exchange.messages.at(-1).responds, response.responds)
  assert.deepEqual(exchange.messages.at(-1).walk, response.walk)
  await post({ ...response, walk: root.walk }, 409)
  await post(reply, 201)
  await post({ ...reply, id: randomUUID(), parent: reply.id }, 409)
  const final = await first()
  assert.equal(final.messages.at(-1).parent, root.id)
  assert.equal(final.messages.at(-1).answer, 1)
  assert.deepEqual(await (await get('/state')).json(), final)
  await stop()
  await start()
  assert.deepEqual(await (await listen())(), final)
  assert.equal(await (await get('/design/A/' + edited.version)).text(), edited.html)
  assert.deepEqual(await post(root, 200), written)
  assert.deepEqual((await post(response, 200)).walk, response.walk)
  console.log(
    'Review service passed live delivery, pins, reverts, retry, replies, restart and refusals.',
  )
} finally {
  await stop()
  rmSync(dir, { recursive: true, force: true })
}
