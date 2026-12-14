import { validAnswer, validWalk } from '../ui/steps.ts'
// One local review room. The browser owns private drafts. This service keeps
// only submitted messages and the complete page bytes they may refer to.
import { stripTypeScriptTypes } from 'node:module'
import { createHash } from 'node:crypto'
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
import { createServer } from 'node:http'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { isDeepStrictEqual, parseArgs } from 'node:util'

const { values } = parseArgs({
  options: {
    port: { type: 'string', default: '4317' },
    'voicecore-port': { type: 'string' },
    designs: { type: 'string', default: join(import.meta.dirname, 'designs') },
    data: { type: 'string', default: join(homedir(), '.local', 'share', 'qat', 'review') },
  },
})
const port = Number(values.port)
if (!Number.isInteger(port) || port < 0 || port > 65535) throw Error('Invalid port')
const ears = values['voicecore-port']
if (ears !== undefined && (!/^[1-9][0-9]{0,4}$/.test(ears) || Number(ears) > 65535)) {
  throw Error('Invalid Voicecore port')
}
process.umask(0o077)
mkdirSync(values.data, { recursive: true })
const db = new DatabaseSync(join(values.data, 'review.sqlite'))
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
const MiB = 1024 * 1024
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
function readPage(file) {
  const fd = openSync(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
  try {
    const info = fstatSync(fd)
    demand(info.isFile() && info.size <= MiB, 'Expected a regular file up to 1 MiB.')
    const bytes = Buffer.alloc(info.size)
    const n = readSync(fd, bytes)
    const after = fstatSync(fd)
    demand(n === info.size && n === after.size && info.ctimeMs === after.ctimeMs, 'Save in progress.')
    return bytes
  } finally {
    closeSync(fd)
  }
}
function record(key, file, added) {
  const bytes = readPage(file)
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
      const file = join(values.designs, key.toLowerCase() + '.html')
      files.get(key)?.close()
      files.delete(key)
      if (lstatSync(file).isFile()) files.set(key, watch(file, changedOnDisk))
      added += record(key, file, added)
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
watch(values.designs, changedOnDisk)
scan()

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
async function message(req) {
  demand(
    req.headers['content-type']?.split(';')[0].trim().toLowerCase() === 'application/json',
    'Expected JSON',
    415,
  )
  const max = 640 * 1024
  demand(!(Number(req.headers['content-length']) > max), 'Message too large', 413)
  let size = 0
  const parts = []
  for await (const part of req) {
    size += part.length
    demand(size <= max, 'Message too large', 413)
    parts.push(part)
  }
  try {
    return JSON.parse(new TextDecoder('utf8', { fatal: true }).decode(Buffer.concat(parts)))
  } catch {
    throw Object.assign(Error('Invalid JSON'), { status: 400 })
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
    const path = req.url.split('?')[0]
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
  console.log('http://127.0.0.1:' + server.address().port + '/')
})
