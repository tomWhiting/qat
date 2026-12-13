'use strict'
const $ = (s, root = document) => root.querySelector(s)
const $$ = (s, root = document) => Array.from(root.querySelectorAll(s))
const escapeText = (s) =>
  String(s).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll(
    '"',
    '&quot;',
  )
const rev = $('#evidence').dataset.rev
const rows = $$('[data-probe]').map((el, id) => {
  const [baseline, paired] = JSON.parse(el.dataset.elapsed)
  const [baseCpu, cpu] = JSON.parse(el.dataset.cpu)
  const shared = JSON.parse(el.dataset.probe)[1]
  return {
    id,
    label: el.textContent,
    baseline,
    paired,
    shared,
    baseCpu,
    cpu,
    d: shared - paired,
    line: 54 + id,
  }
})
const views = ['atlas', 'library', 'plan', 'analysis', 'chronicle']
const names = ['Map', 'Content', 'Project', 'Analytics', 'Chronicle']
const sources = {
  r52: 'Membership',
  d42: 'Decision',
  r51: 'Compiler',
  code: 'Reader',
  test: 'PTY test',
  f5: 'Plan',
}
const price = (n) => (n / 100).toFixed(2)
const sign = (n) => (n > 0 ? '+' : n < 0 ? '−' : '') + price(Math.abs(n))
const direction = (n) => n > 0 ? 'slower' : n < 0 ? 'faster' : 'unchanged'
const glyph = {
  expand: 'M4 5h16M4 12h16M4 19h16',
  search: 'M16 16l5 5M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0',
  left: 'M20 12H4m6-6-6 6 6 6',
  right: 'M4 12h16m-6-6 6 6-6 6',
  close: 'M6 6l12 12M18 6 6 18',
  detach: 'M17 10V5H3v15h8M9 11h12v10H9z',
  dock: 'M3 4h18v16H3zM13 4v16M16 8h2m-2 4h2m-2 4h2',
  plus: 'M4 12h16M12 4v16',
  minus: 'M4 12h16',
  swap: 'M3 8h17l-4-4m5 12H4l4 4',
  theme: 'M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18Zm0 0v18M15 6v12M18 8v8',
  help: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM9 9a3 3 0 1 1 5 2.3q-2 1-2 2.7m0 3v.1',
  hide: 'M4 4h16v16H4zM9 4v16m7-11-3 3 3 3',
  show: 'M9 5l7 7-7 7',
  out: 'M6 18 18 6M8 6h10v10',
  link: 'M9 15l6-6M8 11 6 13a4 4 0 0 0 5 6l3-3M10 8l3-3a4 4 0 0 1 6 5l-3 3',
  stop: 'M6 6h12v12H6z',
  order: 'M4 6h11M4 11h8M4 16h5m9-7v11l-3-3m3 3 3-3',
  accent: 'M12 2C10 6 5 10 5 14a7 7 0 0 0 14 0c0-4-5-8-7-12ZM8 14q0 3 3 4',
  fit: 'M4 10V4h6m4 0h6v6m0 4v6h-6m-4 0H4v-6',
}
function icon(id) {
  const mark = glyph[id]
    ? '<path d="' + glyph[id] +
      '" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"/>'
    : '<use href="#' + id + '"/>'
  return '<svg aria-hidden="true" viewBox="0 0 24 24">' + mark + '</svg>'
}
function tool(id, label, act, tag = '') {
  return '<button class="ico" title="' + label + '" aria-label="' + label + '" data-do="' + act + '" ' +
    tag + '>' + icon(id) + '</button>'
}
const cmd = (act, label, style = '', tag = '') =>
  '<button class="' + style + '" data-do="' + act + '" ' + tag + '>' + label + '</button>'
const state = (value) => 'aria-pressed="' + value + '"'
const mark = (r) => '<span class="mark ' + direction(r.d) + '"></span>'
const group = (items) => '<div class="switch">' + items.join('') + '</div>'
const sourceLink = (key, first, last = first) => {
  const el = $('#' + key)
  return '<a target="_blank" rel="noopener" href="https://github.com/tomWhiting/qat/blob/' + rev + '/' +
    el.dataset.path + '#L' + (first || el.dataset.first) + '-L' + (last || el.dataset.last) +
    '" title="Open pinned source on GitHub">' + rev.slice(0, 7) + icon('out') + '</a>'
}
const rowName = (r) => escapeText(r.label)
const sourceButton = (key, text) =>
  cmd('file:' + key, text + icon('split'), 'inline', 'title="Open source beside"')
const readout = (r) =>
  '<div class="readout">' + mark(r) + '<strong>' + rowName(r) + '</strong><span class="num">' +
  price(r.paired) + ' → ' + price(r.shared) + ' ms</span>' +
  cmd('file:r52', 'L' + r.line + icon('cite'), 'inline') + '</div>'

// Branches group outcomes by the sign of Shared minus Paired. Only the
// selected branch continues in full contrast from its study to its decision.
function diagram(ordered, compact) {
  const root = compact ? 52 : 123, join = compact ? 483 : 875, end = compact ? 571 : 1027
  const x = compact ? 141 : 379, right = compact ? 432 : 710
  const fast = ordered.filter((r) => r.d < 0).length
  const y = (i) => 63 + 59 * i + (i >= fast ? 24 : 0)
  const centers = [(y(0) + y(fast - 1)) / 2, (y(fast) + y(7)) / 2]
  const line = (d, cls = '') => '<path d="' + d + '" pathLength="1" class="edge ' + cls + '"/>'
  const path = (x, y, x2, y2) =>
    'M' + x + ' ' + y + 'C' + (x + (x2 - x) * .49) + ' ' + y + ' ' + (x + (x2 - x) * .51) + ' ' + y2 +
    ' ' + x2 + ' ' + y2
  let edges = '', nodes = ''
  for (let i = 0; i < 2; i++) {
    const cy = centers[i], n = i ? 8 - fast : fast
    const cls = i ? 'slower' : 'faster'
    edges += line(path(join, cy, end, 282), cls + (direction(rows[selection].d) === cls ? ' hot' : ''))
    nodes += '<g class="' + cls + '"><circle cx="' + join + '" cy="' + cy +
      '" r="6" class="dot"/><text x="' + (join + (compact ? 27 : 12)) + '" y="' +
      (cy + (i ? 33 : -26)) +
      '" text-anchor="middle" class="small">' + n + ' ' + cls + '</text></g>'
  }
  ordered.forEach((r, i) => {
    const cy = y(i), g = Number(r.d > 0), sel = r.id === selection, cls = direction(r.d)
    edges += line(path(root, 282, x - 14, cy) + 'H' + x, cls + (sel ? ' hot' : '')) +
      line(path(right, cy, join, centers[g]), cls + (sel ? ' hot' : ''))
    nodes += '<g transform="translate(' + x + ' ' + cy + ')" data-do="pick:' + r.id +
      '" role="button" tabindex="0" aria-pressed="' + sel + '" aria-label="' + rowName(r) + ', ' +
      price(Math.abs(r.d)) + ' milliseconds ' + cls + '" class="branch ' + cls + '">' +
      '<rect class="hit" x="-14" y="-24" width="' + (right - x + 21) + '" height="48" rx="6"/>' +
      (g ? '<path class="dot" d="M0 -5L5 0 0 5 -5 0Z"/>' : '<circle class="dot" r="4.3"/>') +
      '<text x="17" y="5">' + rowName(r) + '</text><text x="' + (right - x - 6) +
      '" y="5" text-anchor="end" class="number">' + sign(r.d) + '</text>' +
      (sel ? '<path class="halo" d="M-9 0a9 9 0 1 0 18 0 9 9 0 1 0-18 0"/>' : '') + '</g>'
  })
  function node(x, id, label, shape) {
    return '<g role="button" tabindex="0" data-do="file:' + id.toLowerCase() +
      '" class="origin" transform="translate(' + x + ' 282)"><rect class="hit" x="' +
      (compact ? -48 : -76) + '" y="-40" width="' + (compact ? 96 : 152) + '" height="136" rx="8"/>' +
      shape +
      '<text y="58" class="small">' + id + '</text><text y="81">' + label + '</text></g>'
  }
  const ring = ordered.map((r, i) =>
    '<circle r="31" class="segment ' + direction(r.d) +
    '" pathLength="80" stroke-dasharray="9 71" transform="rotate(' + (i * 45 - 90) + ')"/>'
  ).join('')
  return '<svg role="group" class="tree ' + (compact ? 'medium' : 'large') +
    '" aria-label="Eight R52 workloads grouped by effect on settled page time" viewBox="0 0 ' +
    (compact ? 624 : 1140) + ' 560">' +
    '<text x="' + (x + 17) + '" y="21" class="small">Workload</text><text x="' + (right - 6) +
    '" y="21" class="small" text-anchor="end">Δ ms</text>' +
    edges +
    node(
      root,
      'R52',
      compact ? 'Study' : 'Membership',
      ring + '<circle class="core" r="23"/><text y="6">8</text>',
    ) +
    nodes +
    node(
      end,
      'D42',
      compact ? 'Paired' : 'Keep Paired',
      '<path class="core" d="M0 -26 26 0 0 26 -26 0Z"/><path class="tick" d="M-9 0l6 6L10 -7"/>',
    ) + '</svg>'
}
function network(p) {
  const ordered = [...rows].sort((a, b) =>
    p.sorted ? a.d - b.d : Math.sign(a.d) - Math.sign(b.d) || a.id - b.id
  )
  return diagram(ordered, false) + diagram(ordered, true) +
    '<div class="mini">' + sourceButton('r52', 'R52 · Membership') +
    ordered.map((r) =>
      cmd(
        'pick:' + r.id,
        mark(r) + rowName(r) + '<span>' + sign(r.d) + '</span>',
        'item ' + direction(r.d),
        state(r.id === selection),
      )
    ).join('') +
    sourceButton('d42', 'D42 · Keep Paired') + '</div>'
}
function atlas(p) {
  const r = rows[selection]
  const node = (action, ref, title, info) =>
    cmd(action, '<small>' + ref + '</small><b>' + title + '</b><span>' + info + '</span>', 'station')
  let body
  if (p.zoom === 0) {
    body = node('file:r51', 'R51', 'Compiler trial', 'Kernel cost') +
      node('zoom:1', 'R52', 'Membership', '8 workloads') +
      node('file:d42', 'D42', 'Keep Paired', 'Reader decision') +
      node('go:plan', 'F5', 'Filtering', 'Open work')
  }
  if (p.zoom === 2) {
    body = node('go:analysis', 'Paired', price(r.paired) + ' ms', 'Shared walk') +
      node('file:r52', 'L' + r.line, sign(r.d) + ' ms', direction(r.d)) +
      node('go:analysis', 'Shared', price(r.shared) + ' ms', 'ARM64 probe')
  }
  return '<div class="atlas"><div class="maptools">' +
    group(['Project', 'Study', 'Row'].map((s, i) => cmd('zoom:' + i, s, '', state(i === p.zoom)))) +
    (p.zoom === 1 ? tool('order', 'Order by change', 'sort', state(p.sorted)) : '') +
    '<span>' + (p.zoom === 0 ? 'JSONL filtering' : p.zoom === 1 ? 'Shared − Paired · ms' : rowName(r)) +
    '</span></div>' +
    '<div class="scene">' + (body ? '<div class="chain">' + body + '</div>' : network(p)) + '</div>' +
    (p.zoom ? readout(r) : '') + '</div>'
}
function analysis(p) {
  const items = rows.map((r) => {
    const [a, b] = p.pair
      ? (p.cpu ? [r.baseCpu, r.cpu] : [r.baseline, r.paired])
      : [r.paired, p.cpu ? null : r.shared]
    return { r, a, b, d: b === null ? null : p.percent ? Math.round((b - a) * 10000 / a) : b - a }
  })
  const unit = p.percent ? '%' : ' ms'
  const max = Math.max(...items.map((x) => Math.abs(x.d)))
  if (p.sorted) items.sort((x, y) => x.d - y.d)
  const missing = p.cpu && !p.pair
  return '<div class="analysis page"><div class="options">' +
    group(
      ['Paired → Shared', 'Baseline → Paired'].map((s, i) =>
        cmd('pair:' + i, s, '', state(+p.pair === i))
      ),
    ) +
    group(['Elapsed', 'CPU'].map((s, i) => cmd('cpu:' + i, s, '', state(+p.cpu === i)))) +
    cmd(
      'unit',
      p.percent ? 'Δ %' : 'Δ ms',
      'toggle',
      'title="Switch between milliseconds and percent"',
    ) + tool('order', 'Sort by change', 'sort', state(p.sorted)) + '</div>' +
    '<div class="gridrow keys"><span>Workload</span><span>Faster　 /　 Slower</span><span>' +
    (p.pair ? 'Baseline' : 'Paired') + '</span><span>' + (p.pair ? 'Paired' : 'Shared') +
    '</span><span>Change</span></div>' +
    items.map(({ r, a, b, d }) =>
      cmd(
        'pick:' + r.id,
        '<span>' + rowName(r) + '</span><span class="axis">' +
          (d === null ? '' : '<i style="width:' + Math.abs(d) * 46 / max + '%"></i>') +
          '</span><span>' + price(a) + '</span><span>' + (b === null ? '—' : price(b)) +
          '</span><span>' + (d === null ? '—' : sign(d) + unit) + '</span>',
        'gridrow ' + direction(d),
        state(r.id === selection),
      )
    ).join('') +
    '<div class="foot">' +
    (missing
      ? 'No CPU measurement for Shared. ' + cmd('pair:1', 'Compare Baseline and Paired', 'inline')
      : (p.cpu ? 'Summed owner and renderer CPU' : 'Enter to settled page') +
        ' · median ms · 6 rounds') +
    sourceButton('r52', 'R52 · L' + rows[selection].line) + '</div></div>'
}
const files = ['r52', 'd42', 'r51', 'code', 'test', 'f5']
function library(p) {
  const file = p.file, el = $('#' + file), r = rows[selection]
  const lines = el.textContent.trimEnd().split('\n')
  const at = (i) => lines[i - Number(el.dataset.first)]
  const citation = file === 'r52' ? sourceLink(file, r.line) : sourceLink(file)
  const para = (a, b) =>
    '<p>' + escapeText(
      Array.from({ length: b - a + 1 }, (_, i) => at(a + i)).join(' ').replace(
        /\[([^\]]+)\]\([^)]+\)/g,
        '$1',
      ).replaceAll('**', ''),
    ) + '</p>'
  const raw = () =>
    '<pre tabindex="0">' + lines.map((s, i) => {
      const n = i + Number(el.dataset.first)
      return '<span data-line="' + n + '" ' +
        (file === 'r52' && n === r.line ? 'class="selected"' : '') + '><i>' + n + '</i>' +
        escapeText(s) + '</span>'
    }).join('') + '</pre>'
  const path = el.dataset.path.split('/').pop()
  let body
  if (p.raw || file === 'code' || file === 'test') body = raw()
  else if (file === 'r52') {
    body = '<h2>Selection through the reader</h2>' + para(5, 9) +
      '<div class="passage">' + para(11, 14) + '</div><h3>Terminal comparison</h3>' +
      '<p>Median milliseconds from Enter to settled page. Paired and Shared columns from the terminal comparison.</p>' +
      '<div class="excerpt"><div class="entry keys"><span></span><span>Rejected prefix</span><span>Paired</span><span>Shared</span></div>' +
      rows.map((x) =>
        cmd(
          'pick:' + x.id,
          '<i>' + x.line + '</i><span>' + rowName(x) + '</span><span>' + price(x.paired) +
            '</span><span>' + price(x.shared) + '</span>',
          'entry',
          state(x.id === selection),
        )
      ).join('') + '</div>' + para(63, 66)
  } else if (file === 'd42') {
    body = '<h2>Paired selection for membership</h2>' + para(633, 642) +
      sourceButton('r52', 'R52 · ' + rowName(r))
  } else if (file === 'f5') {
    body = '<h2>Filtering</h2><p>' + escapeText(at(54).split('|')[4]) + '</p>' +
      cmd('go:plan', 'Open project', 'inline')
  } else {body = '<h2>Compiler trial</h2><h3>Warm µs per record</h3><pre>' +
      escapeText(lines.slice(38, 47).join('\n')) + '</pre>' + para(290, 294) +
      sourceButton('r52', 'Follow to the reader')}
  return '<div class="library page"><div class="files">' +
    files.map((f) => cmd('doc:' + f, sources[f], '', state(f === file))).join('') +
    '</div><article><div class="filemeta"><span>' + path + ' · ' + el.dataset.first + '–' +
    el.dataset.last + '</span>' + citation +
    (['code', 'test'].includes(file) ? '' : cmd('raw', p.raw ? 'Read' : 'Source', 'toggle')) +
    '</div>' + body + '</article></div>'
}
const tasks = [
  [
    'Reproduce the terminal comparison',
    'Use six rounds and keep the full range for each workload.',
    'r52',
  ],
  [
    'Check mixed workloads',
    'Compare the portable walk with the probe on a mixture of input shapes.',
    'd42',
  ],
  [
    'Include cancellation and refusal costs',
    'Keep the first error, logical charges and source position observable.',
    'code',
  ],
  [
    'Preserve selection across filter replacement',
    'Check multiline records before extending beyond JSON Lines.',
    'f5',
  ],
  ['Reject stale publication', 'Change the filter after the last cancellation check.', 'test'],
]
const stages = ['Open', 'Active', 'Done']
let work = { stages: [0, 0, 0, 0, 0], notes: ['', '', '', '', ''] }
const storage = 'ops.bench.scratch.' + rev
let durability = 'Local draft'
try {
  const saved = JSON.parse(localStorage.getItem(storage))
  if (
    saved &&
    tasks.every((_, i) => [0, 1, 2].includes(saved.stages[i]) && typeof saved.notes[i] === 'string')
  ) work = saved
} catch {
  durability = 'Session only'
}
function save() {
  try {
    localStorage.setItem(storage, JSON.stringify(work))
    durability = 'Saved locally'
  } catch {
    durability = 'Session only'
  }
  $$('.durability').forEach((n) => n.textContent = durability)
}
function plan(p) {
  const task = tasks[p.task]
  return '<div class="page plan"><div class="foot"><strong>F5　 Filtering</strong><span>Local plan · ' +
    work.stages.filter((x) => x === 2).length + ' / 5 done</span></div>' +
    tasks.map(([title, , key], i) =>
      cmd(
        'task:' + i,
        '<span class="state' + work.stages[i] + '"></span><span>' + title + '</span><small>' +
          key.toUpperCase() + '</small><span>' + stages[work.stages[i]] + '</span>',
        'task',
        state(p.task === i),
      )
    ).join('') +
    '<article><div class="foot">' +
    group(stages.map((s, i) => cmd('stage:' + i, s, '', state(i === work.stages[p.task])))) +
    sourceButton(task[2], sources[task[2]]) + '</div>' +
    '<h3>' + task[0] + '</h3><p>' + task[1] + '</p><label>Notes <small class="durability">' +
    durability + '</small><textarea maxlength="6000" data-note="' + p.task + '" rows="4">' +
    escapeText(work.notes[p.task]) + '</textarea></label></article></div>'
}
const events = [
  [
    'd25c744780d0a67554465450e1157b628b103216',
    'R51',
    'Measure the kernel',
    'Static ARM64 took 5.71 µs on 128 hits against 6.73 µs in flat Rust. The terminal was outside this measurement.',
    'r51',
  ],
  [
    'd961d9c427236c66fa5205e6e59e38431658ff73',
    'R52',
    'Measure the reader',
    'The comparison now includes the time from Enter to a settled page.',
    'r52',
  ],
  [
    'd961d9c427236c66fa5205e6e59e38431658ff73',
    'D42',
    'Keep the paired walk',
    'The same revision records the decision. Reopen for a mixed workload win that includes cancellation and refusal costs.',
    'd42',
  ],
  [
    rev,
    'F5',
    'Record the next open work',
    'The checkpoint names selection across multiline records and stale results during background execution.',
    'f5',
  ],
]
function chronicle(p) {
  const r = rows[selection]
  return '<div class="page timeline"><div class="foot"><strong>13 December 2026</strong>' +
    cmd('reverse', p.reverse ? 'Latest first' : 'Earliest first', 'toggle') + '</div>' +
    (p.reverse ? [3, 2, 1, 0] : [0, 1, 2, 3]).map((i) => {
      const [hash, id, name, description, key] = events[i]
      return '<div class="event ' + (p.event === i ? 'current' : '') + '">' +
        cmd(
          'event:' + i,
          '<small>' + id + '</small><strong>' + name + '</strong><small>' + hash.slice(0, 7) +
            '</small>',
          'eventhead',
          state(p.event === i),
        ) +
        '<p>' + description + '</p>' + (i === 1 ? readout(r) : '') +
        (p.event === i
          ? '<div class="links">' + sourceButton(key, 'Read ' + id + ' at ' + rev.slice(0, 7)) +
            '<a target="_blank" rel="noopener" href="https://github.com/tomWhiting/qat/commit/' + hash +
            '">Revision ' + icon('out') + '</a></div>'
          : '') +
        '</div>'
    }).join('') + '</div>'
}
