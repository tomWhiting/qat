// Task IDs are stable across the board, schedule and outline. Their placement is local.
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
const storage = 'ops.bench.scratch.' + rev
const horizon = 14
const ids = tasks.map((_, i) => i)
const taskId = (i) => 'F5.' + (i + 1)
const layouts = ['List', 'Board', 'Gantt']
const work = {
  stages: [1, 0, 0, 0, 0],
  notes: ids.map(() => ''),
  order: [0, 1, 2, 3, 4],
  start: [1, 4, 9, 2, 7],
  span: [3, 5, 3, 4, 4],
  after: [-1, 0, 1, -1, 3],
  evidence: [1, 2, -1, -1, -1],
}
let durability = 'Local plan'
let storedDraft
function cycle(after) {
  return ids.some((id) => {
    const seen = new Set()
    while (id !== -1) {
      if (seen.has(id)) return true
      seen.add(id)
      id = after[id]
    }
    return false
  })
}
// Migrate the earlier five-note draft without inferring any state from the task order.
try {
  storedDraft = localStorage.getItem(storage)
  const data = JSON.parse(storedDraft)
  if (data) {
    const candidate = { ...work }
    for (const field of Object.keys(work)) {
      if (!Object.hasOwn(data, field)) continue
      const a = data[field]
      if (
        !Array.isArray(a) || a.length !== ids.length ||
        !a.every((v) => field === 'notes' ? typeof v === 'string' : Number.isInteger(v))
      ) throw Error()
      candidate[field] = a
    }
    const { stages: status, notes, order, start, span, after, evidence } = candidate
    if (
      !ids.every((i) =>
        order.includes(i) && stages[status[i]] && notes[i].length <= 6000 &&
        start[i] >= 1 && span[i] > 0 && start[i] + span[i] <= horizon + 1 && after[i] >= -1 &&
        after[i] < ids.length &&
        evidence[i] >= -1 && evidence[i] < rows.length
      ) || cycle(after)
    ) throw Error()
    Object.assign(work, candidate)
    durability = 'Saved locally'
  }
} catch {
  durability = 'Unreadable local plan · session only'
}
function save() {
  if (!durability.startsWith('Unreadable')) {
    try {
      if (localStorage.getItem(storage) !== storedDraft) {
        durability = 'Changed in another tab · session only'
        message(durability)
      } else {
        const draft = JSON.stringify(work)
        localStorage.setItem(storage, draft)
        storedDraft = draft
        durability = 'Saved locally'
      }
    } catch {
      durability = 'Session only'
    }
  }
  $$('.durability').forEach((n) => n.textContent = durability)
}
const conflict = (i) =>
  work.after[i] !== -1 && work.start[i] < work.start[work.after[i]] + work.span[work.after[i]]
const dot = (i) => '<span class="state' + work.stages[i] + '"></span>'
const taskBtn = (i, p, label, cls, opts = '') =>
  cmd('task:' + i, label, cls, state(p.task === i) + ' data-task="' + i + '" ' + opts)
function outline(p) {
  return work.order.map((i) =>
    taskBtn(
      i,
      p,
      dot(i) + '<span>' + tasks[i][0] + '</span><small>' + tasks[i][2].toUpperCase() +
        '</small><span>' + stages[work.stages[i]] + '</span>',
      'task',
    )
  ).join('')
}
function board(p) {
  return '<div class="board">' + stages.map((stage, lane) => {
    const cards = work.order.filter((i) => work.stages[i] === lane)
    return '<div class="lane" data-lane="' + lane + '"><div class="laneTitle"><span class="state' +
      lane + '"></span>' + stage + '<small>' + cards.length + '</small></div>' +
      cards.map((i) =>
        taskBtn(
          i,
          p,
          '<span class="ident"><small>' + taskId(i) +
            '</small><span class="handle" aria-hidden="true">⠿</span></span><span>' + tasks[i][0] +
            '</span><span class="cardmeta">' +
            tasks[i][2].toUpperCase() + '<span>D' + work.start[i] + '–' +
            (work.start[i] + work.span[i] - 1) + '</span></span>',
          'card',
          'data-move="card" title="Drag or use arrow keys to move"',
        )
      ).join('') +
      '</div>'
  }).join('') + '</div>'
}
function schedule(p) {
  const days = Array.from({ length: horizon }, (_, i) => '<span>' + (i + 1) + '</span>').join('')
  // Relative days keep proposed work separate from recorded dates.
  const lines = ids.map((i) => {
    const j = work.after[i]
    if (j < 0) return ''
    const a = work.start[j] - 1 + work.span[j], b = work.start[i] - 1
    const mid = b > a ? (a + b) / 2 : a + .18
    const path = b > a
      ? 'H' + mid + 'V' + (i + .5)
      : 'H' + mid + 'V' + (j < i ? j + 1 : j) + 'H' + (b - .17) + 'V' + (i + .5)
    return '<path class="' + (conflict(i) ? 'late' : '') + '" d="M' + a + ' ' + (j + .5) + path + 'H' +
      b + '"/>'
  }).join('')
  return '<div class="schedule" tabindex="0"><div class="calendar"><div class="calhead"><small>Plan day</small><div>' +
    days + '</div></div><div class="tracks">' +
    '<svg aria-hidden="true" preserveAspectRatio="none" viewBox="0 0 14 5">' + lines + '</svg>' +
    ids.map((i) => {
      const end = work.start[i] + work.span[i] - 1
      const label = tasks[i][0] + ', days ' + work.start[i] + ' to ' + end +
        (conflict(i) ? ', overlaps predecessor' : '')
      return '<div class="trackrow">' +
        taskBtn(i, p, dot(i) + '<span>' + tasks[i][0] + '</span>', 'trackname') +
        '<div class="runway">' +
        taskBtn(
          i,
          p,
          '<span>D' + work.start[i] + '</span><i class="resize" aria-hidden="true"></i>',
          'spanbar ' + (conflict(i) ? 'late' : ''),
          'aria-label="' + label + '" title="' + label + '" data-move="bar" style="--start:' +
            (work.start[i] - 1) + ';--length:' + work.span[i] + '"',
        ) + '</div></div>'
    }).join('') + '</div></div></div>'
}
function choice(field, label, values, current) {
  return '<label>' + label + '<select data-field="' + field + '">' +
    values.map(([n, s]) =>
      '<option value="' + n + '" ' + (current === n ? 'selected' : '') + '>' + s + '</option>'
    ).join('') + '</select></label>'
}
function details(p) {
  const i = p.task, [title, description, key] = tasks[i]
  const prev = work.after[i], e = work.evidence[i]
  const days = Array.from({ length: horizon }, (_, j) => [j + 1, 'D' + (j + 1)])
  const blockers = ids.filter((j) => j !== i).map((j) => [j, taskId(j)])
  return '<article class="details"><div class="foot"><small>' + taskId(i) + '</small>' +
    group(stages.map((s, j) => cmd('stage:' + j, s, '', state(work.stages[i] === j)))) + '</div>' +
    '<h3>' + title + '</h3><p>' + description + '</p>' +
    '<div class="fields">' +
    choice('start', 'Start', days.slice(0, horizon - work.span[i] + 1), work.start[i]) +
    choice(
      'span',
      'Length',
      days.slice(0, horizon + 1 - work.start[i]).map(([n]) => [n, n + (n === 1 ? ' day' : ' days')]),
      work.span[i],
    ) +
    choice('after', 'After', [[-1, 'None'], ...blockers], prev) +
    choice('evidence', 'Evidence', [
      [-1, 'None'],
      ...rows.map((r) => [r.id, 'L' + r.line + ' · ' + rowName(r)]),
    ], e) + '</div>' +
    (conflict(i) ? '<div class="warning">Starts before ' + taskId(prev) + ' finishes.</div>' : '') +
    '<div class="relations">' + sourceButton(key, key.toUpperCase() + ' · ' + sources[key]) +
    cmd('mapto:' + key, icon('region') + ' Map', 'inline') +
    (e >= 0 ? cmd('measure:' + e, icon('analysis') + ' L' + rows[e].line, 'inline') : '') +
    cmd('history:' + key, icon('chronicle') + ' Chronicle', 'inline') +
    (prev >= 0 ? cmd('task:' + prev, 'After ' + taskId(prev), 'inline') : '') +
    ids.filter((j) => work.after[j] === i).map((j) => cmd('task:' + j, 'Before ' + taskId(j), 'inline'))
      .join('') +
    '</div>' +
    '<label>Notes <small class="durability">' + durability +
    '</small><textarea maxlength="6000" data-note="' + i + '" rows="3">' +
    '</textarea></label></article>'
}
function plan(p) {
  return '<div class="page plan"><div class="planhead"><strong>F5　Filtering</strong>' +
    group(layouts.map((s, j) => cmd('layout:' + j, s, '', state(j === p.layout)))) +
    '<span>Local plan · ' + work.stages.filter((x) => x === 2).length + ' / ' + tasks.length +
    ' done</span></div>' +
    [outline, board, schedule][p.layout](p) + details(p) + '</div>'
}
function updatePlan(i, id, focus) {
  page(i).task = id
  save()
  for (let j = 0; j <= (mode === 'one' ? 0 : 1); j++) {
    const view = page(j).view
    if (
      view === 'plan' || view === 'chronicle' || view === 'library' ||
      view === 'atlas' && page(j).zoom === 0
    ) paint(j)
  }
  if (focus?.startsWith('field:')) {
    $('[data-field="' + focus.slice(6) + '"]', panes[i]).focus({ preventScroll: true })
  } else focusOn(i, focus || 'task:' + id)
  sync()
}
function boardMove(i, id, lane, before) {
  const order = work.order.filter((j) => j !== id)
  let at = order.indexOf(before)
  if (at < 0) at = order.length
  order.splice(at, 0, id)
  work.order = order
  work.stages[id] = lane
  updatePlan(i, id)
}
function planField(i, field, n) {
  const id = page(i).task
  if (field === 'after') {
    const after = [...work.after]
    after[id] = n
    if (cycle(after)) {
      message('That dependency would create a loop')
      $('[data-field="after"]', panes[i]).value = work.after[id]
      return
    }
  }
  work[field][id] = n
  updatePlan(i, id, 'field:' + field)
}
function dayChange(id, field, value) {
  const max = horizon + 1 - (field === 'start' ? work.span[id] : work.start[id])
  return Math.max(1, Math.min(max, value))
}
function planKey(e, el, i) {
  const id = +el.dataset.task
  const dx = (e.key === 'ArrowRight') - (e.key === 'ArrowLeft')
  const dy = (e.key === 'ArrowDown') - (e.key === 'ArrowUp')
  if (el.dataset.move === 'bar' && dx) {
    e.preventDefault()
    const field = e.shiftKey ? 'span' : 'start'
    work[field][id] = dayChange(id, field, work[field][id] + dx)
    updatePlan(i, id)
    $('.spanbar[data-task="' + id + '"]', panes[i]).focus()
  } else if (el.dataset.move === 'card' && (dx || dy)) {
    e.preventDefault()
    const lane = work.stages[id]
    const peers = work.order.filter((j) => work.stages[j] === lane)
    const pos = peers.indexOf(id)
    if (dx && stages[lane + dx]) boardMove(i, id, lane + dx)
    if (dy && peers[pos + dy] !== undefined) boardMove(i, id, lane, peers[pos + (dy > 0 ? 2 : -1)])
    $('.card[data-task="' + id + '"]', panes[i]).focus()
  }
}
// Commit on a valid release only. A cancelled gesture never changes the stored plan.
function planDrag(e, el, i) {
  const id = +el.dataset.task, board = el.dataset.move === 'card'
  const field = e.target.closest('.resize') ? 'span' : 'start'
  const width = el.parentElement.getBoundingClientRect().width
  let active = false, target, before, value, ghost
  el.setPointerCapture(e.pointerId)
  const clear = () => {
    target?.classList.remove('over')
    before?.classList.remove('insert')
  }
  function move(m) {
    const dx = m.clientX - e.clientX, dy = m.clientY - e.clientY
    if (!active && Math.hypot(dx, dy) < 5) return
    if (!active) {
      active = true
      if (board) {
        ghost = el.cloneNode(true)
        ghost.removeAttribute('data-do')
        ghost.inert = true
        ghost.classList.add('ghost')
        ghost.style.width = el.offsetWidth + 'px'
        document.body.append(ghost)
      }
    }
    if (board) {
      clear()
      ghost.style.transform = 'translate(' + (m.clientX - 24) + 'px,' + (m.clientY - 18) + 'px)'
      target = document.elementFromPoint(m.clientX, m.clientY)?.closest('.lane')
      if (!panes[i].contains(target)) target = null
      if (!target) return
      target.classList.add('over')
      before = $$('.card', target).find((card) => {
        const r = card.getBoundingClientRect()
        return card !== el && m.clientY < r.y + r.height / 2
      })
      before?.classList.add('insert')
    } else {
      value = dayChange(id, field, work[field][id] + Math.round(dx * horizon / width))
      el.style.setProperty(
        field === 'start' ? '--start' : '--length',
        value - (field === 'start' ? 1 : 0),
      )
      $('span', el).textContent = field === 'start' ? 'D' + value : value + 'd'
    }
  }
  function finish(m) {
    clear()
    ghost?.remove()
    el.onpointermove =
      el.onpointerup =
      el.onpointercancel =
      el.onlostpointercapture =
        null
    document.removeEventListener('keydown', cancel, true)
    if (!active) return
    if (m?.type === 'pointerup' && board && target) {
      boardMove(i, id, +target.dataset.lane, Number(before?.dataset.task))
    } else if (m?.type === 'pointerup' && !board) {
      work[field][id] = value
      updatePlan(i, id)
    } else paint(i)
  }
  function cancel(k) {
    if (k.key !== 'Escape') return
    k.stopImmediatePropagation()
    finish()
  }
  document.addEventListener('keydown', cancel, true)
  el.onpointermove = move
  el.onpointerup = el.onpointercancel = el.onlostpointercapture = finish
}
