import { validAnswer, validWalk } from '../ui/steps.ts'
// One local review room. The browser owns private drafts. This service keeps
// only submitted messages and the complete page bytes they may refer to.
import { stripTypeScriptTypes } from 'node:module'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import {
  closeSync,
  constants,
  fstatSync,
  lstatSync,
  mkdirSync,
  openSync,
  readFileSync,
  readSync,
  watch,
} from 'node:fs'
import { createServer, request as httpRequest } from 'node:http'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { isDeepStrictEqual, parseArgs } from 'node:util'

const { values } = parseArgs({
  options: {
    port: { type: 'string' },
    recording: { type: 'string' },
    'voicecore-port': { type: 'string' },
    'allow-model-switch': { type: 'boolean' },
    designs: { type: 'string' },
    data: { type: 'string', default: join(homedir(), '.local', 'share', 'qat', 'review') },
  },
})
const single = values.recording !== undefined
if (single && values.designs !== undefined) throw Error('Choose a recording or a design directory.')
const designs = values.designs ?? join(import.meta.dirname, 'designs')
const port = Number(values.port ?? (single ? '0' : '4317'))
if (!Number.isInteger(port) || port < 0 || port > 65535) throw Error('Invalid port')
const ears = values['voicecore-port']
if (ears !== undefined && (!/^[1-9][0-9]{0,4}$/.test(ears) || Number(ears) > 65535)) {
  throw Error('Invalid Voicecore port')
}
process.umask(0o077)
const MiB = 1024 * 1024
// Read once. Identify the recording by its input bytes, separate from
// the generated HTML revision (which changes with the viewer).
const input = single ? readPage(values.recording, 4) : null
const identity = single ? createHash('sha256').update(input).digest('hex') : ''
const prefix = single ? '/r/' + identity : ''
const report = single
  ? Buffer.from((await import('./trace.mjs')).render(new TextDecoder('utf8', { fatal: true }).decode(input)))
  : null
const directory = single ? join(values.data, 'recordings') : values.data
mkdirSync(directory, { recursive: true })
const db = new DatabaseSync(join(directory, (identity || 'review') + '.sqlite'))
// All writes go through this one process so that a commit and its notification
// cannot be interleaved with another writer, even on a different port.
db.exec(`
 PRAGMA locking_mode=EXCLUSIVE;
 BEGIN EXCLUSIVE;
 CREATE TABLE IF NOT EXISTS pages (version TEXT PRIMARY KEY, html BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS revisions (
   seq INTEGER PRIMARY KEY, key TEXT NOT NULL, version TEXT REFERENCES pages(version), name TEXT, at INTEGER
 );
 CREATE INDEX IF NOT EXISTS pin ON revisions(key,version);
 CREATE TABLE IF NOT EXISTS messages (seq INTEGER PRIMARY KEY, id TEXT UNIQUE, body TEXT NOT NULL, at INTEGER);
 COMMIT;
`)
const peers = new Set()
function snapshot() {
  const revisions = db.prepare('SELECT key,version,name,at FROM revisions ORDER BY seq').all()
  const messages = db.prepare('SELECT body,at FROM messages ORDER BY seq').all().map(({ body, at }) => ({
    ...JSON.parse(body),
    at,
  }))
  return JSON.stringify({ revisions, messages })
}
let state = snapshot()
function publish() {
  state = snapshot()
  const frame = 'data: ' + state + '\n\n'
  for (const client of peers) {
    // A lagging client can reconnect to a full snapshot. Never queue a
    // sequence of large snapshots behind a stalled socket.
    if (client.writableNeedDrain) client.destroy()
    else client.write(frame)
  }
}
function demand(ok, message, status = 400) {
  if (!ok) throw Object.assign(Error(message), { status })
}
function capacity(bytes) {
  demand(
    Buffer.byteLength(state) + bytes + 512 <= 8 * MiB,
    'Review archive full. Start a new data directory.',
    507,
  )
}
function readPage(file, limit = 1) {
  const fd = openSync(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
  try {
    const info = fstatSync(fd)
    demand(info.isFile() && info.size <= limit * MiB, 'Expected a regular file up to ' + limit + ' MiB.')
    const bytes = Buffer.alloc(info.size)
    const n = readSync(fd, bytes)
    const after = fstatSync(fd)
    demand(n === info.size && n === after.size && info.ctimeMs === after.ctimeMs, 'Save in progress.')
    return bytes
  } finally {
    closeSync(fd)
  }
}
function record(key, bytes, added) {
  const version = createHash('sha256').update(bytes).digest('hex')
  const head = db.prepare('SELECT version FROM revisions WHERE key=? ORDER BY seq DESC LIMIT 1').get(key)
  if (head?.version === version) return 0
  const html = new TextDecoder('utf8', { fatal: true }).decode(bytes)
  const title = html.match(/<title[^>]*>([^<]+)<\/title>/i)?.[1].trim()
  demand(title && /<\/html>\s*$/i.test(html), 'Expected a titled, complete HTML document.')
  const name = title.replaceAll('&amp;', '&').slice(0, 160)
  const at = Date.now()
  const size = Buffer.byteLength(JSON.stringify({ key, version, name, at })) + 1
  capacity(added + size)
  db.exec('BEGIN')
  try {
    db.prepare('INSERT OR IGNORE INTO pages VALUES(?,?)').run(version, bytes)
    db.prepare('INSERT INTO revisions(key,version,name,at) VALUES(?,?,?,?)').run(
      key,
      version,
      name,
      at,
    )
    db.exec('COMMIT')
  } catch (e) {
    db.exec('ROLLBACK')
    throw e
  }
  return size
}
// On macOS directory events can arrive seconds after the file event.
// Re-arm the five file watches before reading, since an atomic save can
// replace the inode. The directory still catches creation after deletion.
const files = new Map()
function scan() {
  let added = 0
  for (const key of 'ABCDE') {
    try {
      const file = join(designs, key.toLowerCase() + '.html')
      files.get(key)?.close()
      files.delete(key)
      if (lstatSync(file).isFile()) files.set(key, watch(file, changedOnDisk))
      added += record(key, readPage(file), added)
    } catch (error) {
      if (error.code !== 'ENOENT') console.error('Skipped', key, error.message)
    }
  }
  if (added) publish()
}
// Directory notifications survive atomic replacement of individual files.
// Coalesce an editor's write burst, then reconcile all five inputs.
let pending
function changedOnDisk() {
  if (!pending) {
    pending = setTimeout(() => {
      pending = null
      scan()
    }, 40)
  }
}
if (single) {
  if (record('E', report, 0)) publish()
} else {
  watch(designs, changedOnDisk)
  scan()
}

const uuid = /^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/
const object = (x) => x != null && typeof x === 'object' && !Array.isArray(x)
const string = (x, n) => typeof x === 'string' && x.length <= n && x.trim().length > 0
const fields = (x, allowed) => object(x) && Object.keys(x).every((k) => allowed.includes(k))
function submit(body) {
  demand(
    fields(body, ['id', 'author', 'text', 'parent', 'targets', 'walk', 'answer', 'responds']),
    'Invalid message',
  )
  const { id, author, text, parent, targets } = body
  demand(
    string(id, 36) && uuid.test(id) && string(author, 80) && string(text, 12000),
    'Check ID, name and text',
  )
  demand(Array.isArray(targets), 'Targets required')
  const previous = db.prepare('SELECT body,at FROM messages WHERE id=?').get(id)
  if (previous) {
    demand(isDeepStrictEqual(JSON.parse(previous.body), body), 'Message ID already used', 409)
    return [200, { ...body, at: previous.at }]
  }
  if ('responds' in body) {
    const link = body.responds
    demand(
      parent === null && 'walk' in body && fields(link, ['thread', 'step']) && string(link.thread, 36) &&
        uuid.test(link.thread),
      'Expected a return walk',
    )
    const origin = db.prepare('SELECT body FROM messages WHERE id=?').get(link.thread)
    demand(
      origin && validAnswer(link.step, JSON.parse(origin.body).walk),
      'Missing original question',
      409,
    )
  }
  if (parent === null) {
    demand(!('answer' in body), 'Answers require a parent')
    demand(targets.length >= 1 && targets.length <= 32, 'Choose 1–32 targets')
    for (const t of targets) {
      demand(
        fields(t, ['key', 'version', 'label', 'id', 'state']) && string(t.label, 160) &&
          string(t.key, 1) && /^[A-E]$/.test(t.key) && string(t.version, 64) &&
          /^[a-f0-9]{64}$/.test(t.version) &&
          (t.id == null || string(t.id, 1024)),
        'Invalid target',
      )
      if (t.state != null) {
        demand(
          object(t.state) &&
            !['notes', 'draft', 'query', 'caret'].some((k) => Object.hasOwn(t.state, k)),
          'Expected public view settings',
        )
      }
      demand(
        db.prepare('SELECT 1 FROM revisions WHERE key=? AND version=?').get(t.key, t.version),
        'Unknown design revision',
        409,
      )
    }
    demand(!('walk' in body) || validWalk(body.walk, targets.length), 'Expected one step per mark')
  } else {
    demand(
      string(parent, 36) && uuid.test(parent) && !targets.length,
      'Replies inherit their thread targets',
    )
    const thread = db.prepare('SELECT body FROM messages WHERE id=?').get(parent)
    const root = thread && JSON.parse(thread.body)
    demand(root && root.parent === null, 'Unknown thread', 409)
    demand(!('walk' in body), 'Attach walks to a new thread')
    demand(!('answer' in body) || validAnswer(body.answer, root.walk), 'No question at that step')
  }
  const data = JSON.stringify(body), at = Date.now()
  capacity(Buffer.byteLength(data))
  db.prepare('INSERT INTO messages(id,body,at) VALUES(?,?,?)').run(id, data, at)
  publish()
  return [201, { ...body, at }]
}
async function message(req, max = 640 * 1024) {
  demand(
    req.headers['content-type']?.split(';')[0].trim().toLowerCase() === 'application/json',
    'Expected JSON',
    415,
  )
  demand(!(Number(req.headers['content-length']) > max), 'Message too large', 413)
  let size = 0
  const parts = []
  // Keep the connection available for the 413 response on a chunked body.
  for await (const part of req.iterator({ destroyOnReturn: false })) {
    size += part.length
    demand(size <= max, 'Message too large', 413)
    parts.push(part)
  }
  try {
    const json = new TextDecoder('utf8', { fatal: true }).decode(Buffer.concat(parts))
    return JSON.parse(json, (_, value) => {
      // Retrying the same bytes must match the archived JSON. It spells
      // step -0 as 0 and would silently replace an overflow with null.
      if (typeof value === 'number' && !Number.isFinite(value)) throw Error('Number overflow')
      return value === 0 ? 0 : value
    })
  } catch {
    throw Object.assign(Error('Invalid JSON'), { status: 400 })
  }
}
// Forward only the model catalogue and a declared words-reader choice.
// A generated proposal, room URL or saved preference cannot set the peer.
// Use a fresh direct loopback request with no redirects or ambient credentials.
const canSwitch = values['allow-model-switch'] === true
const modelName = (name) => string(name, 160) && name.isWellFormed() && !/\p{Cc}/u.test(name)
function modelStatus(data) {
  demand(
    object(data) && Array.isArray(data.words) && data.words.length <= 128 &&
      data.words.every(modelName) && new Set(data.words).size === data.words.length &&
      data.words.includes(data.live) && modelName(data.runtime) &&
      (data.loading === null || modelName(data.loading)) &&
      (data.refused_model === null || modelName(data.refused_model)),
    'Unexpected model status',
    502,
  )
  const { words, live, loading, refused_model, runtime } = data
  return { words, live, loading, refused_model, runtime, canSwitch }
}

function queryModels(signal, words) {
  return new Promise((resolve, reject) => {
    const request = httpRequest({
      hostname: '127.0.0.1',
      port: Number(ears),
      path: '/v1/models',
      method: words ? 'POST' : 'GET',
      headers: words ? { 'Content-Type': 'application/json' } : {},
      agent: false,
      signal,
    }, async (response) => {
      try {
        const status = response.statusCode
        demand(status !== 501, 'Voicecore uses fixed readers', 501)
        demand(status !== 409, 'Voicecore refused this switch. Check model status.', 409)
        demand(
          status === (words ? 202 : 200) &&
            response.headers['content-type']?.split(';')[0].trim() === 'application/json',
          'Unexpected Voicecore response',
          502,
        )
        const buffer = Buffer.alloc(64 * 1024)
        let size = 0
        for await (const part of response) {
          demand(size + part.length <= buffer.length, 'Voicecore response too large', 502)
          part.copy(buffer, size)
          size += part.length
        }
        const source = new TextDecoder('utf8', { fatal: true }).decode(buffer.subarray(0, size))
        const result = modelStatus(JSON.parse(source))
        demand(!words || (result.loading ?? result.live) === words, 'Unexpected model receipt', 502)
        resolve(result)
      } catch (error) {
        reject(error)
      } finally {
        response.destroy()
      }
    })
    request.on('error', reject)
    request.end(words ? JSON.stringify({ words }) : undefined)
  })
}

// One admission at a time. Require a fresh declaration before each POST.
// An accepted request may still fail while Voicecore loads the model.
let switching = false
let modelRequests = 0
async function voiceModels(req, res, host) {
  demand(ears, 'No local Voicecore configured', 404)
  const write = req.method === 'POST'
  demand(write || req.method === 'GET', 'Method not allowed', 405)
  demand(modelRequests < 4, 'Too many model requests', 503)
  const disconnected = new AbortController()
  res.once('close', () => disconnected.abort())
  const signal = AbortSignal.any([AbortSignal.timeout(3000), disconnected.signal])
  if (write) {
    demand(canSwitch && req.headers.origin === 'http://' + host, 'Model switch disabled', 403)
    demand(!switching, 'A model switch is pending', 409)
    switching = true
  }
  modelRequests++
  try {
    let words
    if (write) {
      const body = await Promise.race([message(req, 1024), once(signal, 'abort')])
      signal.throwIfAborted()
      demand(fields(body, ['words']) && modelName(body.words), 'Expected a words reader')
      words = body.words
    }
    const status = await queryModels(signal)
    if (!write) return status
    demand(status.words.includes(words), 'Undeclared words reader')
    demand(!status.loading, 'A model switch is pending', 409)
    return await queryModels(signal, words)
  } catch (error) {
    demand(!signal.aborted, 'Voicecore timed out. Check model status.', 504)
    demand(error.status, 'Voicecore unavailable. Check model status.', 502)
    throw error
  } finally {
    modelRequests--
    if (!req.complete) res.shouldKeepAlive = false
    if (write) switching = false
  }
}

// Read the small explicit list alongside each UI request. A running
// development room sees new modules at the same time as the HTML that
// imports them. Limit entries to direct children of the shared UI folder.
const assets = new Set(['/', '/room.css', '/room.ts', '/bridge.js'])
function publicAsset(path) {
  if (assets.has(path)) return true
  if (!/^\/ui\/[a-zA-Z0-9_-]+\.(css|ts)$/.test(path)) return false
  return readFileSync(join(import.meta.dirname, 'assets.txt'), 'utf8').split(/\r?\n/).includes(path)
}
const server = createServer(async (req, res) => {
  const send = (status, bytes, type = 'application/json') => {
    res.writeHead(status, { 'Content-Type': type + '; charset=utf-8' })
    res.end(bytes)
  }
  res.setHeader('Cache-Control', 'no-store')
  res.setHeader('X-Content-Type-Options', 'nosniff')
  res.setHeader('Cross-Origin-Resource-Policy', 'same-origin')
  res.setHeader('X-Frame-Options', 'DENY')
  try {
    const host = '127.0.0.1:' + server.address().port
    demand(
      req.headers.host === host && (!req.headers.origin || req.headers.origin === 'http://' + host),
      'Local clients only',
      403,
    )
    let path = req.url.split('?')[0]
    // A previously open tab can reconnect after a port is reused.
    // Only static scripts and styles are shared between room scopes.
    if (single) {
      if (path.startsWith(prefix + '/')) path = path.slice(prefix.length)
      else demand(path !== '/' && publicAsset(path), 'Unknown room', 404)
    }
    if (path === '/voice-models') {
      const status = await voiceModels(req, res, host)
      return send(req.method === 'POST' ? 202 : 200, JSON.stringify(status))
    }
    if (req.method === 'POST' && path === '/messages') {
      const [status, item] = submit(await message(req))
      return send(status, JSON.stringify(item))
    }
    demand(req.method === 'GET', 'Method not allowed', 405)
    if (path === '/state') return send(200, state)
    if (path === '/events') {
      demand(peers.size < 32, 'Too many listeners', 503)
      peers.add(res)
      res.on('close', () => peers.delete(res))
      res.writeHead(200, { 'Content-Type': 'text/event-stream' })
      res.write('data: ' + state + '\n\n')
      return
    }
    const match = path.match(/^\/design\/([A-E])\/([0-9a-f]{64})$/)
    if (match) {
      const row = db.prepare(
        'SELECT html FROM pages JOIN revisions USING(version) WHERE key=? AND version=?',
      ).get(match[1], match[2])
      demand(row, 'Unknown design revision', 404)
      return send(200, row.html, 'text/plain')
    }
    demand(publicAsset(path), 'Unknown route', 404)
    const base = path.startsWith('/ui/') ? join(import.meta.dirname, '..') : import.meta.dirname
    const file = join(base, path === '/' ? 'room.html' : path === '/room.ts' ? 'live.ts' : path)
    // Only a local launch option can select the ears port. Shared links,
    // imported proposals and saved settings cannot change the destination.
    if (path === '/' && ears) {
      const html = readFileSync(file, 'utf8')
      demand(html.includes('<html '), 'Voicecore configuration unavailable', 500)
      return send(200, html.replace('<html ', '<html data-voicecore-port="' + ears + '" '), 'text/html')
    }
    return send(
      200,
      path.endsWith('.ts') ? stripTypeScriptTypes(readFileSync(file, 'utf8')) : readFileSync(file),
      path === '/' ? 'text/html' : path.endsWith('.css') ? 'text/css' : 'text/javascript',
    )
  } catch (e) {
    if (!e.status) console.error(e)
    send(e.status || 500, JSON.stringify({ error: e.status ? e.message : 'Review storage unavailable' }))
  }
})
server.maxConnections = 64
server.listen(port, '127.0.0.1', () => {
  console.log('http://127.0.0.1:' + server.address().port + prefix + '/')
})
