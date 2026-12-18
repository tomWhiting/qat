import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { chromium } from '../../../tests/browser.mjs'
const url = (name) =>
  'data:text/javascript;base64,' +
  Buffer.from(
    stripTypeScriptTypes(readFileSync(new URL(name, import.meta.url), 'utf8')).replace(
      './path.ts',
      () => url('path.ts'),
    ),
  ).toString('base64')
async function exercise(pathURL, svgURL) {
  const { split, line, group, ink } = await import(pathURL)
  const { draw } = await import(svgURL)
  const svg = document.querySelector('svg')
  const p = ink(line([5, 25], [105, 25]), { width: 6 })
  function render(t) {
    const a = .1 + .2 * t, b = .9 - .2 * t
    const ps = split(p, [a, b]).flatMap((v) => split(v, [a, b]))
    draw(svg, group(ps))
    return ps.map((v) => v.id)
  }
  const ids = render(0).join('|')
  const first = [...svg.querySelectorAll('path')]
  const create = document.createElementNS
  let created = 0, changed = 0
  document.createElementNS = function (...args) {
    created++
    return create.apply(this, args)
  }
  try {
    for (let frame = 1; frame <= 500; frame++) if (render(frame / 500).join('|') !== ids) changed++
  } finally {
    document.createElementNS = create
  }
  const kept = first.every((p, i) => svg.querySelectorAll('path')[i] === p)
  draw(svg, split(p, [.5, .5])[1])
  const dot = svg.querySelector('path').isPointInStroke(new DOMPoint(55, 25))
  return { created, changed, kept, dot }
}
const { open, navigate, stop, errors, read } = chromium(process.argv[2])
try {
  await open()
  await navigate('Page.navigate', { url: 'data:text/html,<svg></svg>' })
  const stats = await read('(' + exercise + ')("' + url('path.ts') + '","' + url('svg.ts') + '")')
  console.log(stats)
  assert.deepEqual(stats, { created: 0, changed: 0, kept: true, dot: true })
  assert.deepEqual(errors, [])
} finally {
  stop()
}
