// Authored reading of a single Git cut. A record in the intersection has
// one identity, one mark and two routes back to its context.
const places = [
  ['r51', 1, 171, 205, 'Kernel trial'],
  ['r52', 3, 484, 165, 'Membership'],
  ['d42', 3, 484, 341, 'Paired walk'],
  ['code', 2, 752, 340, 'Reader'],
  ['test', 2, 836, 218, 'PTY assertions'],
  ['f5', 2, 706, 107, 'Filtering'],
]
const edges = [
  ['r51', 'tested in', 'r52', 313, 165],
  ['r52', 'informs', 'd42', 484, 254],
  ['d42', 'selects', 'code', 617, 340],
  ['test', 'covers', 'code', 800, 284],
  ['f5', 'checked by', 'test', 794, 148],
]
const scopes = ['All', 'Compiler', 'Filtering', 'Intersection']
const place = (key) => places.find(([id]) => id === key)
const contains = (mask, scope) => !scope || (mask & scope) === scope
const related = (key) =>
  ids.filter((j) => tasks[j][2] === key || key === 'r52' && work.evidence[j] === selection)
function backlinks(key) {
  return related(key).map((j) =>
    cmd('openTask:' + j, taskId(j) + icon('split'), 'inline', 'title="' + tasks[j][0] + '"')
  ).join('')
}
function connections(key) {
  return '<div class="relations">' + cmd('mapto:' + key, icon('region') + ' Map', 'inline') +
    (key === 'r52'
      ? cmd('measure:' + selection, icon('analysis') + ' L' + rows[selection].line, 'inline')
      : '') +
    backlinks(key) + '</div>'
}
function regionFigure(p, visible) {
  const has = (key) => visible.some(([id]) => id === key)
  const boundary = (mask, cx, label, x) =>
    '<g class="region' + mask + ' ' + ((p.scope === 0 || p.scope & mask) ? '' : 'dim') +
    '"><ellipse cx="' + cx + '" cy="244" rx="311" ry="220"/><text x="' + x + '" y="93">' + label +
    '</text></g>'
  const drawEdge = ([a, label, b, x, y]) => {
    const [, , ax, ay] = place(a), [, , bx, by] = place(b)
    return '<g class="relation ' + ([a, b].includes(p.node) ? 'traced' : '') + '"><path d="M' + ax +
      ' ' + ay + ' Q' + (2 * x - (ax + bx) / 2) + ' ' + (2 * y - (ay + by) / 2) + ' ' + bx + ' ' + by +
      '"/><text x="' + x + '" y="' + (y + 4) + '">' + label + (by - ay > 65 ? ' ↓' : ' →') +
      '</text></g>'
  }
  const point = ([key, mask, x, y, title]) => {
    const selected = key === p.node
    const offset = key === 'r52' ? -36 : key === 'test' ? -34 : key === 'f5' ? 41 : 44
    const dx = key === 'f5' ? -26 : key === 'test' ? 23 : 0
    return '<g class="vertex" transform="translate(' + x + ' ' + y + ')" data-do="node:' + key +
      '" role="button" tabindex="0" aria-label="' + key.toUpperCase() + ' ' + title +
      '" aria-pressed="' + selected + '">' +
      '<rect x="-68" y="-28" width="136" height="78" fill="transparent"/>' +
      (selected ? '<circle class="orbit" r="23"/>' : '') +
      (key.startsWith('r')
        ? '<circle class="stone" r="13"/>'
        : '<path class="stone" d="M0 -14 14 0 0 14 -14 0Z"/>') +
      '<text y="4" class="ref">' + key.toUpperCase() + '</text><text x="' + dx + '" y="' + offset +
      '">' + title + '</text></g>'
  }
  return '<svg class="regions" viewBox="0 0 970 485" role="group" aria-label="Compiler research and JSONL filtering">' +
    boundary(1, 335, 'Compiler research', 261) + boundary(2, 635, 'Filtering', 607) +
    edges.filter(([a, , b]) => has(a) && has(b)).map(drawEdge).join('') +
    visible.map(point).join('') + '</svg>' +
    '<div class="regionlist">' +
    visible.map(([key, mask, , , title]) =>
      cmd(
        'node:' + key,
        '<small>' + key.toUpperCase() + '</small>' + title + '<small>' + scopes[mask] + '</small>',
        'node',
        state(key === p.node),
      )
    ).join('') + '</div>'
}
function neighbors(p) {
  const key = p.node
  const [, mask, , , title] = place(key)
  if (!contains(mask, p.scope)) {
    return '<div class="outside">' + key.toUpperCase() + ' · ' + title + ' is outside this region. ' +
      cmd('scope:0', 'Show all', 'inline') + '</div>'
  }
  const adjacent = edges.filter(([a, , b]) => a === key || b === key).map(([a, label, b]) => {
    const to = a === key ? b : a
    return cmd(
      'node:' + to,
      a === key
        ? label + ' → ' + b.toUpperCase()
        : a.toUpperCase() + ' ' + label + ' → ' + key.toUpperCase(),
      'inline',
    )
  })
  return '<div class="neighbors"><div class="relations">' +
    sourceButton(key, key.toUpperCase() + ' · ' + title) +
    adjacent.join('') + '</div><div class="relations">' +
    (key === 'r52'
      ? cmd('zoom:1', '8 workloads', 'inline') +
        cmd('measure:' + selection, icon('analysis') + ' L' + rows[selection].line, 'inline')
      : '') +
    cmd('history:' + key, icon('chronicle') + ' Chronicle', 'inline') + backlinks(key) + '</div></div>'
}
function workPlane(p, visible) {
  const sourceList = visible.map(([key, , , , title]) => {
    const links = related(key)
    return '<div class="thread">' +
      cmd(
        'node:' + key,
        '<small>' + key.toUpperCase() + '</small>' + title,
        'endpoint',
        state(p.node === key),
      ) +
      '<div class="ends">' + (links.length
        ? links.map((j) =>
          cmd(
            'openTask:' + j,
            dot(j) + '<small>' + taskId(j) + '</small>' + tasks[j][0] + '<small>' +
              stages[work.stages[j]] + '</small>',
            'endpoint',
          )
        ).join('')
        : '<span class="absent">No linked task</span>') +
      '</div></div>'
  }).join('')
  const unique = new Set(visible.flatMap(([key]) => related(key)))
  return '<div class="workplane"><div class="foot"><strong>Linked work</strong><small>' + unique.size +
    ' distinct tasks</small></div>' + sourceList + '</div>'
}
function regions(p) {
  const visible = places.filter(([, mask]) => contains(mask, p.scope))
  return '<div class="atlas regional"><div class="maptools">' +
    group(['Regions', 'Study', 'Row'].map((s, i) => cmd('zoom:' + i, s, '', state(i === 0)))) +
    group(scopes.map((s, i) => cmd('scope:' + i, s, '', state(p.scope === i)))) +
    tool(
      'planes',
      p.plane ? 'Show evidence relationships' : 'Show linked tasks',
      'turn',
      state(p.plane),
    ) +
    '<span>' + visible.length + ' / ' + places.length + ' records</span></div>' +
    '<div class="scene">' + (p.plane ? workPlane(p, visible) : regionFigure(p, visible)) + '</div>' +
    neighbors(p) + '</div>'
}
// Following a relationship keeps the originating pane in place.
function follow(i, view, props) {
  const opposite = i ? saved : side
  const dest = opposite[views.indexOf(view)]
  Object.assign(dest, { scroll: 0 }, props)
  go(1 - i, view)
  if (view === 'plan') focusOn(1 - i, 'task:' + dest.task)
  if (view === 'chronicle') focusOn(1 - i, 'event:' + dest.event)
  if (view === 'atlas') focusOn(1 - i, 'node:' + dest.node)
}
// An ordinary click follows alongside. The link itself is a standalone
// destination, so Copy Link and opening in a fresh tab do not copy a layout.
function linkTargets(el) {
  for (const b of $$('button.inline[data-do]', el)) {
    const [act, arg] = b.dataset.do.split(':')
    const query = new URLSearchParams({ row: selection + 1 })
    switch (act) {
      case 'openTask':
      case 'task':
        query.set('view', 'plan')
        query.set('0task', arg)
        break
      case 'history':
        query.set('view', 'chronicle')
        query.set('0event', eventFor(arg))
        break
      case 'file':
        query.set('view', 'library')
        query.set('0file', arg)
        break
      case 'measure':
        query.set('view', 'analysis')
        query.set('row', +arg + 1)
        break
      case 'mapto':
      case 'node':
        query.set('view', 'atlas')
        query.set('0node', arg)
        break
      case 'zoom':
        query.set('view', 'atlas')
        query.set('0zoom', arg)
        break
      default:
        continue
    }
    const a = document.createElement('a')
    a.className = b.className
    a.dataset.do = b.dataset.do
    a.href = '#' + query
    if (b.title) a.title = b.title
    a.append(...b.childNodes)
    b.replaceWith(a)
  }
}
const eventFor = (key) => events.findIndex((e) => e[4] === ({ code: 'd42', test: 'f5' }[key] || key))
