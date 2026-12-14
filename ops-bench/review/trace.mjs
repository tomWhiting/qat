// Offline replay. The input is a bounded public record, never a module name,
// a path to a resource, or code to include in the page.
import { createHash } from 'node:crypto'
import { closeSync, openSync, readFileSync, readSync, writeFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { pathToFileURL } from 'node:url'
import { openRecording } from '../ui/trace.ts'

const asset = (path) => readFileSync(new URL(path, import.meta.url), 'utf8')
const hash = (content) => "'sha256-" + createHash('sha256').update(content).digest('base64') + "'"
function once(source, token, value) {
  const parts = source.split(token)
  if (parts.length !== 2) throw Error('Trace template drift at ' + token)
  return parts.join(value)
}

export function render(record) {
  const trace = openRecording(record)
  if (!trace) throw Error('Invalid recording')
  const data = JSON.stringify(trace).replaceAll('<', '\\u003c')
  if (!openRecording(data)) throw Error('Escaped recording too large')
  const module = (name) => stripTypeScriptTypes(asset('../ui/' + name + '.ts'))
  // The review sandbox accepts only inline modules. Bundle exactly this
  // import, isolating the glyph module's private constants in a closure.
  const names = '{ glyphVariant, iconButton, setIconAction, setIconState }'
  const glyphs = module('glyph').replaceAll(/^export function /gm, 'function ')
  const code = once(
    module('trace'),
    'import ' + names + " from './glyph.ts'",
    'const ' + names + ' = (() => {\n' + glyphs + '\nreturn ' + names + '\n})()',
  )
  const styles = asset('../ui/glyph.css') + '\n' + asset('../ui/trace.css')
  if (/<\/script|<!--/i.test(code) || /<\/style/i.test(styles)) throw Error('Unsafe template')
  let html = once(
    asset('trace.html'),
    "script-src 'self'; style-src 'self'; connect-src 'self'",
    'script-src ' + hash(code) + '; style-src ' + hash(styles) + "; connect-src 'none'",
  )
  html = once(html, '<link rel="stylesheet" href="/ui/glyph.css">', '<style>' + styles + '</style>')
  html = once(html, '<link rel="stylesheet" href="/ui/trace.css">', '')
  html = once(html, '<script type="module" src="/ui/trace.ts"></script>',
    '<script type="module">' + code + '</script>')
  return once(
    html,
    '</head>',
    '<script type="application/json" id="traceData">' + data + '</script></head>',
  )
}

function read(path) {
  const fd = openSync(path, 'r')
  try {
    const bytes = Buffer.alloc(4 * 1024 * 1024 + 1)
    let at = 0
    while (at < bytes.length) {
      const n = readSync(fd, bytes, at, bytes.length - at, null)
      if (!n) return new TextDecoder('utf-8', { fatal: true }).decode(bytes.subarray(0, at))
      at += n
    }
    throw Error('Recording too large')
  } finally {
    closeSync(fd)
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  if (process.argv.length !== 4) throw Error('Usage: node trace.mjs RECORDING.json OUTPUT.html')
  writeFileSync(process.argv[3], render(read(process.argv[2])), { flag: 'wx', mode: 0o600 })
}
