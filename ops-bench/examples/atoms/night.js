// Five entrances, one set of records. Only the private rehearsal is mutable.
const sea = 0x65dfc3, sky = 0x89bdff, iris = 0xb6a4ff, peach = 0xffac84, gold = 0xf2d370
const frost = 0xb9d9f6, snow = 0xf0f6ff, shade = 0x465873, base = 0x10141d
const roots = ['route', 'chart', 'people', 'messages', 'work']
const palette = [sea, sky, iris, peach, gold]
const stops = ['Harbour', 'Market', 'Central', 'Gardens', 'Hilltop']
const minutes = [1368, 1398, 1428, 1458]
const clock = (m) =>
  [Math.floor(m / 60) % 24, m % 60].map((n) => String(n).padStart(2, '0')).join(':')
const train = (n, s = 0) => clock(minutes[n] + [0, 4, 9, 13, 17][s])
const crew = ['Mira', 'Sol', 'Kit']
const jobs = ['Timetable', 'Departures API', 'Night operations']
const tasks = ['Check the last departure', 'Trace the missing row', 'Verify the new cutoff']
const messages = [
  [
    '22:51',
    2,
    'Last train',
    'The 00:18 is on the platform board. Why is the app telling me the last train leaves at 23:48?',
    'stop0',
  ],
  [
    '22:55',
    0,
    'Four in the feed',
    'The night service has four trips. All four are still in the feed, including the 00:18 from Harbour.',
    'trip3',
  ],
  [
    '23:02',
    1,
    'The drop',
    'The published count fell from four to three in build 43. The service day ends at 03:00, but the filter stops at midnight.',
    'build6',
  ],
  [
    '23:06',
    2,
    'Before we publish',
    'Can we check the last train at Hilltop too? It should get in at 00:35.',
    'stop4',
  ],
]
const owners = [2, 0, 1]
const builds = [
  ['21:20', 2, 0, 'Start with the first two trips'],
  ['21:35', 3, 0, 'Add the 23:48 departure'],
  ['21:48', 3, 2, 'Verify the platform board'],
  ['22:04', 4, 0, 'Add the after-midnight train'],
  ['22:17', 4, 2, 'Check arrivals at Hilltop'],
  ['22:31', 4, 1, 'Use the service day'],
  ['22:44', 3, 1, 'Use the calendar day'],
]
const done = [true, true, false], drafts = messages.map(() => ''), queries = crew.map(() => '')
let preview = false, kept = null
const cutoff = () => preview ? 1620 : 1440
const visible = (i) => minutes[i] < cutoff()
const count = () => minutes.filter((_, i) => visible(i)).length
const progress = () => done.filter(Boolean).length
const name = (id) => {
  const i = Number(id.at(-1))
  if (id.startsWith('stop')) return stops[i]
  if (id.startsWith('trip')) return train(i) + ' service'
  if (id.startsWith('person')) return crew[i]
  if (id.startsWith('msg')) return messages[i][2]
  if (id.startsWith('task')) return 'Check ' + (i + 1)
  if (id.startsWith('build')) return 'Build ' + (i + 37)
  if (id.startsWith('rows')) return 'Readings'
  return {
    dot: 'Origin',
    home: 'Night line',
    route: 'Departures',
    chart: 'Trip count',
    people: 'People',
    messages: 'Messages',
    work: 'Checks',
  }[id]
}
function colour(id) {
  const i = roots.indexOf(id)
  if (i !== -1) return palette[i]
  if (id.startsWith('person')) return palette[Number(id.at(-1)) + 1]
  if (id.startsWith('msg')) return peach
  if (id.startsWith('task')) return gold
  if (/^(stop|trip)/.test(id)) return sea
  if (/^(build|rows)/.test(id)) return sky
  return frost
}

const $ = (q) => document.querySelector(q)
const main = $('main'), nav = $('nav'), quiet = matchMedia('(prefers-reduced-motion: reduce)')
const clamp = (k, a = 0, b = 1) => Math.max(a, Math.min(b, k))
const mix = (a, b, k) => a + (b - a) * k
const smooth = (t) => clamp(t) ** 2 * (3 - 2 * clamp(t))
const css = (c) => '#' + c.toString(16).padStart(6, '0')
const tint = (a, b, t) =>
  [16, 8, 0].reduce((v, s) => v + (Math.round(mix(a >> s & 255, b >> s & 255, t)) << s), 0)
let W, H, dpr, X, Y, S, L, T, B, mobile
let surface = $('canvas'), paint = paper(surface)
const path = [{ id: 'dot', aim: 'home' }]
const here = () => path.at(-1)
let scene, flight, frame = 0, hot, track, wheelEnd = -Infinity
const TAU = Math.PI * 2
function arc(x, y, r, a, b, n = 32) {
  return Array.from(
    { length: n + 1 },
    (_, i) => [x + r * Math.cos(mix(a, b, i / n)), y + r * Math.sin(mix(a, b, i / n))],
  )
}
const circle = (x, y, r) => arc(x, y, r, 0, TAU)
const point = (x, y) => [[x, y], [x, y]]

const poly = (p, w, c) => ({ p, w, c })
const dot = (x, y, r, c) => poly(point(x, y), r * 2, c)
function line(a, b) {
  const [x, y] = a, [u, v] = b
  const d = Math.min(Math.abs(x - u), Math.abs(y - v))
  return [a, [x + Math.sign(u - x) * d, y + Math.sign(v - y) * d], b]
}
function shape(id, x, y, r) {
  const c = colour(id), p = (dx, dy) => [x + dx * r, y + dy * r]
  const curve = (pts, w = 2, col = c) => poly(pts.map(([a, b]) => p(a, b)), w, col)
  if (id === 'route') {
    const q = [[-1, .42], [-.55, .42], [.33, -.46], [.66, -.46], [1, -.46]]
    return [curve(q, 2.5), ...q.map((v, j) => dot(...p(...v), j === 0 || j === 4 ? 3.2 : 1.45, c))]
  }
  if (id === 'chart') {
    const q = builds.map((b, i) => [i / 3 - 1, .66 - (b[1] - 2) * .67])
    return [curve(q, 2.6), dot(...p(...q[6]), 4, peach)]
  }
  if (id === 'people') {
    return [
      curve([[-.82, .48], [0, -.68], [.82, .48], [-.82, .48]], 1.65),
      ...[[0, -.68], [-.82, .48], [.82, .48]].map((q, i) =>
        dot(...p(...q), r * .25, colour('person' + i))
      ),
    ]
  }
  if (id === 'messages') {
    return messages.map((m, i) =>
      curve(
        [[-.85, .45 * i - .7], [-.85 + m[3].length / 63, .45 * i - .7]],
        3.1,
        colour('person' + m[1]),
      )
    )
  }
  if (id === 'work') {
    return done.map((ok, i) =>
      poly(
        arc(x, y, r * .86, TAU * (i / 3 - .25) + .08, TAU * ((i + 1) / 3 - .25) - .08, 32),
        ok ? 4.6 : 2,
        ok ? sea : gold,
      )
    )
  }
  if (id.startsWith('person')) {
    return [
      poly(circle(x, y, r), 2, c),
      curve([[-.46, -.32], [-.12, 0], [-.46, .32]], 2.3),
      curve([[.02, .32], [.46, .32]], 2.3),
    ]
  }
  return [dot(x, y, r, c), dot(x, y, r * .52, base)]
}

// A room has ink, a few places to enter, and sometimes a working DOM surface.
function layout(view) {
  const id = view.id, i = Number(id.at(-1)), c = colour(id)
  const ink = [], places = [], texts = []
  let body = null, hint = 'Scroll into a mark or select it', heading = name(id)
  const write = (text, x, y, cls = 'caption', key = '') => texts.push({ text, x, y, cls, key })
  const wire = (points, col = shade, w = 2) => ink.push(poly(points, w, col))
  function add(key, x, y, parts, sub = '', opt = {}) {
    const { title = name(key), dx = 0, dy = 0, w = 100, h = 54, cls = '', to = key } = opt
    places.push({
      key,
      x,
      y,
      parts,
      sub,
      title,
      tx: x + dx,
      ty: y + dy,
      w,
      h,
      cls,
      to,
      c: opt.color ?? colour(to),
    })
  }
  const title = (sub = '') => {
    write(heading, X, T, 'title')
    if (sub) write(sub, X, T + (H < 550 ? 26 : 38))
  }
  const gap = B - T
  const corridor = Math.min(S, 610)

  function links(arr) {
    const width = Math.min(S, 620), slot = width / arr.length
    const vertical = mobile && H >= 660
    if (vertical) {
      arr.forEach(([key, text, sub], j) => {
        const y = B - (arr.length - 1 - j) * 49
        add(key, L + 12, y, shape(key, L + 12, y, 6), sub, {
          title: text,
          dx: S / 2 - 12,
          w: S,
          h: 46,
          cls: 'item choice',
        })
      })
      wire([[L + 12, B - (arr.length - 1) * 49], [L + 12, B]], shade, 1.6)
    } else {
      arr.forEach(([key, text, sub], j) => {
        const x = X + slot * (j - (arr.length - 1) / 2)
        add(key, x, B - 33, shape(key, x, B - 33, 7), sub, {
          title: text,
          dy: 38,
          w: slot - 6,
          h: 48,
          cls: 'choice',
        })
      })
      wire([[X - width / 2 + slot / 2, B - 33], [X + width / 2 - slot / 2, B - 33]], shade, 1.6)
    }
    const top = T + 42, bottom = B - (vertical ? (arr.length - 1) * 49 + 38 : 66)
    body = { id, x: X, y: (top + bottom) / 2, w: Math.min(S, 520), h: bottom - top }
  }
  if (id === 'dot') {
    heading = ''
    add('home', X, Y, [dot(X, Y, 8, frost)], '', { title: '', w: 76, h: 76 })
    hint = 'Scroll in'
  } else if (id === 'home') {
    heading = 'Where did the 00:18 go?'
    title()
    const pts = mobile
      ? [[.2, .21], [.78, .21], [.48, .515], [.2, .83], [.78, .83]]
      : [[.08, .62], [.285, .36], [.50, .61], [.715, .36], [.92, .62]]
    const xy = pts.map(([a, b]) => [L + S * a, T + gap * b])
    const summaries = [
      count() + ' of 4 listed',
      'Build 43  ·  4 → 3',
      '3 on shift',
      drafts.some(Boolean)
        ? drafts.filter(Boolean).length +
          (drafts.filter(Boolean).length === 1 ? ' draft' : ' drafts')
        : '4 messages',
      progress() + ' of 3 done',
    ]
    const r = mobile ? 17 : 22
    const links = [
      [0, 1, 'build6', 'Build 43 dropped the 00:18'],
      [1, 2, 'person1', 'Sol worked on build 43'],
      [2, 3, 'msg0', 'Kit reported the missing train'],
      [3, 4, 'task2', 'The last message asks for a check at Hilltop'],
      [0, 2, 'msg1', 'Mira counted four trips at Harbour'],
      [2, 4, 'task1', 'Mira traced the missing row'],
    ]
    for (const [a, b, to, reason] of links) {
      const u = xy[a], v = xy[b]
      if (!mobile && b - a === 2) {
        const h = T + gap * .92, d = Math.min(38, (v[0] - u[0]) / 5)
        wire([u, [u[0], h - d], [u[0] + d, h], [v[0] - d, h], [v[0], h - d], v], 0x354458, 1.8)
      } else if (mobile && b - a === 2) continue
      else if (mobile && a === 1) {
        wire([u, [W - 16, u[1]], [W - 16, v[1] - 20], [W - 36, v[1]], v], 0x526881, 2.4)
      } else wire(line(u, v), 0x526881, 2.4)
      ink.at(-1).connection = { a, b, to, reason }
    }
    xy.forEach(([x, y], j) => {
      const above = !mobile && j % 2 === 0
      add(
        roots[j],
        x,
        y,
        [
          dot(x, y, r + 14, base),
          poly(circle(x, y, r + 14), 1.75, palette[j]),
          ...shape(roots[j], x, y, r),
        ],
        summaries[j],
        {
          dy: (above ? -1 : 1) * (r + (mobile ? 42 : 51)),
          w: Math.min(mobile ? 140 : 165, S * (mobile ? .48 : .19)),
          h: 56,
          cls: 'knot',
        },
      )
    })

    hint = 'Scroll into a station or choose it'
  } else if (id === 'route') {
    title(preview ? 'Preview · service day' : 'Published · build 43')
    const pts = stops.map((_, j) =>
      mobile
        ? [L + 12, T + gap * (.26 + j * .17)]
        : [L + S * (.07 + j * .215), Y + (j < 2 ? 44 : -44)]
    )
    wire(mobile ? pts : [pts[0], pts[1], [pts[1][0] + 88, pts[2][1]], ...pts.slice(2)], sea, 4)
    pts.forEach(([x, y], j) => {
      const end = train(count() - 1, j)
      add(
        'stop' + j,
        x,
        y,
        shape('stop' + j, x, y, j === 0 || j === 4 ? 12 : 9),
        'Last ' + end,
        mobile
          ? { dx: S / 2 - 12, w: S, cls: 'item knot' }
          : { dy: j % 2 ? -58 : 58, cls: 'knot', w: S * .19 },
      )
    })
  } else if (id.startsWith('stop')) {
    title((i === 4 ? 'Arrivals' : 'Departures') + (preview ? ' · preview' : ' · published'))
    const left = X - corridor / 2 + 9
    minutes.forEach((_, j) => {
      const y = T + gap * (.27 + j * .16)
      const col = visible(j) ? sea : peach
      add(
        'trip' + j,
        left,
        y,
        [dot(left, y, 7, col), dot(left, y, visible(j) ? 2 : 5, base)],
        visible(j) ? 'Listed' : 'Missing',
        { title: train(j, i), dx: X - left, cls: 'row', w: corridor, h: 46, color: col },
      )
    })
    wire([[left, T + gap * .27], [left, T + gap * .75]], shade)
    add('build6', X, B - 25, shape('build6', X, B - 25, 6), '', {
      dy: 27,
      title: 'Inspect build 43',
      w: 180,
    })
  } else if (id.startsWith('trip')) {
    title()
    links([['build6', 'Build 43'], ['msg0', 'Report'], ['person2', 'Kit']])
  } else if (id === 'chart' || id.startsWith('rows')) {
    const table = id !== 'chart'
    heading = 'Published trips'
    title(table ? 'Build     ·     time     ·     trips' : 'Trips from Harbour by build')
    const pts = builds.map((b, j) =>
      table
        ? [X - corridor / 2 + 8, T + gap * (.22 + j * .12)]
        : [L + S * (.05 + j * .15), T + gap * (.78 - (b[1] - 2) * .208)]
    )
    builds.forEach(([time, n], j) => {
      const [x, y] = pts[j], col = j === 6 ? peach : sky
      const first = pts[Math.max(0, j - 1)]
      const a = table ? [x + corridor * .41, y] : first,
        b = table ? [x + corridor * (.41 + .054 * n), y] : [x, y]
      const parts = [
        poly([a, b], table ? 5 : 2.6, col),
        dot(x, y, table ? 5 : 7, col),
        dot(x, y, 3, base),
      ]
      add(
        'b' + j,
        x,
        y,
        parts,
        table ? n + ' trips' : (mobile ? '' : 'Build ') + (37 + j),
        table
          ? {
            title: 37 + j + '    ' + time,
            dx: X - x,
            w: corridor,
            h: Math.min(48, gap * .119),
            cls: 'row value',
            to: 'build' + j,
            color: col,
          }
          : {
            title: String(n),
            dy: j % 2 === 0 ? 48 : -48,
            w: S * .14,
            h: 48,
            cls: 'value',
            to: 'rows' + j,
            color: col,
          },
      )
    })
    hint = table
      ? 'Choose a reading to inspect its source'
      : 'Zoom into a point to follow its source'
  } else if (id.startsWith('build')) {
    title()
    links([['person' + builds[i][2], crew[builds[i][2]]], ['route', 'Departures'], [
      i === 6 ? 'task2' : 'chart',
      i === 6 ? 'Verify' : 'Trip count',
    ]])
  } else if (id === 'people') {
    title('Night shift')
    const pts = [[X, T + gap * .36], [X - S * .30, T + gap * .76], [X + S * .30, T + gap * .76]]
    pts.forEach((p, j) => {
      wire(line(p, pts[(j + 1) % 3]), tint(shade, colour('person' + j), .36), 2.2)
      const [x, y] = p
      add('person' + j, x, y, [dot(x, y, 32, base), ...shape('person' + j, x, y, 31)], jobs[j], {
        dy: j ? 69 : -68,
        cls: 'knot',
        w: mobile ? 127 : 180,
      })
    })
  } else if (id.startsWith('person')) {
    title()
    const j = owners.indexOf(i)
    links([['task' + j, 'Check ' + (j + 1)], ['msg' + [1, 2, 0][i], 'Message'], [
      'person' + (i + 1) % 3,
      crew[(i + 1) % 3],
    ]])
  } else if (id === 'messages') {
    title('Last service · 4 messages')
    const left = X - corridor / 2 + 12
    wire([[left, T + gap * .26], [left, T + gap * .86]], shade)
    messages.forEach(([t, k, topic], j) => {
      const y = T + gap * (.26 + j * .20), col = colour('person' + k)
      add(
        'msg' + j,
        left,
        y,
        [
          poly(
            [[left + 24, y + 32], [
              left + 24 + messages[j][3].length * (corridor - 64) / 130,
              y + 32,
            ]],
            2,
            tint(base, col, .60),
          ),
          dot(left, y, 9, col),
          dot(left, y, 4, base),
        ],
        t + '   ' + crew[k] + (drafts[j] ? '   ·   Draft' : ''),
        { title: topic, dx: X - left, w: corridor, h: 60, cls: 'item knot', color: col },
      )
    })
  } else if (id.startsWith('msg')) {
    const [, who, , , ref] = messages[i]
    title()
    links([[ref, name(ref)], ['person' + who, crew[who]], [
      'msg' + (i + 1) % 4,
      i === 3 ? 'First message' : 'Next message',
    ]])
  } else if (id === 'work') {
    title()
    const r = Math.min(gap * .21, 98, S * .19),
      x = mobile ? X : X - S * .26,
      y = mobile ? T + gap * .35 : Y + 10
    done.forEach((ok, j) => {
      const a = TAU * (j / 3 - .25), m = a + Math.PI / 3
      const px = x + r * Math.cos(m), py = y + r * Math.sin(m), col = ok ? sea : gold
      const tx = mobile ? X : X + S * .20,
        ty = mobile ? T + gap * (.64 + j * .15) : Y + 10 + (j - 1) * 90
      add(
        'task' + j,
        px,
        py,
        [poly(arc(x, y, r, a + .055, a + TAU / 3 - .055), ok ? 9 : 4, col)],
        crew[owners[j]] + (ok ? '  ·  Done' : '  ·  Open'),
        {
          title: tasks[j],
          dx: tx - px,
          dy: ty - py,
          w: mobile ? S : 300,
          h: 60,
          cls: 'item',
          color: col,
        },
      )
      wire(
        [[tx - (mobile ? S : 300) / 2 + 8, ty - 8], [tx - (mobile ? S : 300) / 2 + 18, ty - 8]],
        col,
        4,
      )
    })
    write(progress() + ' / 3', x, y, 'value')
  } else if (id.startsWith('task')) {
    heading = tasks[i]
    title()
    const ref = ['stop0', 'msg2', 'build6'][i]
    links([[ref, name(ref)], ['person' + owners[i], crew[owners[i]]], ['work', 'All checks']])
  }
  return { id, ink, places, texts, body, hint, c }
}

// These are local tools. No shell, network, publishing or microphone.
const notes = new Map()
function saveFocus() {
  const a = document.activeElement
  if (!a?.matches('input,textarea')) return
  notes.set(here().id, [a.selectionStart, a.selectionEnd, a.selectionDirection, a.scrollTop])
  here().editing = true
}
main.addEventListener('focusout', (e) => {
  const a = e.target
  if (a.matches('textarea,input') && a.isConnected) {
    notes.set(here().id, [a.selectionStart, a.selectionEnd, a.selectionDirection, a.scrollTop])
    here().editing = true
  }
})
function bodyFor(id) {
  const i = Number(id.at(-1))
  const el = document.createElement('article')
  el.style.setProperty('--ink', css(colour(id)))
  const put = (tag, value, cls = '') => {
    const node = document.createElement(tag)
    node.textContent = value
    node.className = cls
    el.append(node)
    return node
  }
  function action(text, handler) {
    const b = put('button', text)
    b.onclick = () => {
      handler()
      refresh(true)
    }
  }
  function test() {
    put(
      'code',
      '23:48   ' + (visible(2) ? 'listed' : 'missing') + '\n00:18   ' +
        (visible(3) ? 'listed' : 'missing'),
      'status',
    ).style.whiteSpace = 'pre'
    action(preview ? 'Restore midnight cutoff' : 'Try a 03:00 cutoff', () => preview = !preview)
  }
  if (id.startsWith('trip')) {
    put('h2', preview ? 'Preview' : 'Published · build 43')
    put('pre', stops.map((s, j) => train(i, j) + '    ' + s).join('\n'))
    put('p', visible(i) ? 'Listed at all five stops.' : 'In the feed. Missing from the board.')
    if (i === 3) {
      action(preview ? 'Restore midnight cutoff' : 'Try a 03:00 cutoff', () => preview = !preview)
    }
  } else if (id.startsWith('build')) {
    const [t, n, k, why] = builds[i]
    put('h2', t + '   ·   ' + crew[k] + '   ·   ' + n + ' published')
    put('p', why)
    if (i === 6) {
      put('pre', '42   before 03:00 next day\n43   before 00:00 next day')
      put('small', preview ? 'Rehearsal · 03:00 cutoff' : 'Published result · midnight cutoff')
      test()
    } else {
      put(
        'pre',
        minutes.slice(0, n).map((_, j) => train(j) + '  →  ' + train(j, 4) + '   Hilltop').join(
          '\n',
        ),
      )
      put('small', 'Archived timetable · Harbour to Hilltop')
    }
  } else if (id.startsWith('person')) {
    const logs = [
      [
        'feed      Harbour → Hilltop',
        '22:48     service N1',
        '23:18     service N2',
        '23:48     service N3',
        '00:18     service N4',
      ],
      [
        'build 42  day ends 03:00',
        'build 43  day ends 00:00',
        '23:48     kept',
        '00:18     excluded',
        'result    3 of 4 trips',
      ],
      [
        '22:51     report received',
        'Harbour   00:18 on platform',
        'Hilltop   00:35 arrival',
        'app       last train 23:48',
        '23:06     verification requested',
      ],
    ][i]
    put('h2', jobs[i] + '   /   local console')
    const log = put('pre', '')
    log.style.minHeight = '9em'
    const line = put('label', '›')
    const input = document.createElement('input')
    input.placeholder = 'Find a train or build'
    input.ariaLabel = 'Filter ' + crew[i] + '’s log'
    input.value = queries[i]
    line.append(input)
    const result = put('button', '')
    result.className = 'match'
    const records = [
      ...minutes.map((_, j) => [train(j), 'trip' + j]),
      ...builds.map((_, j) => ['build ' + (37 + j), 'build' + j]),
    ]
    let target
    const visit = () => {
      if (target) {
        enter({
          key: 'query',
          to: target,
          x: X,
          y: result.getBoundingClientRect().y + 16,
          c: iris,
          parts: [dot(X, result.getBoundingClientRect().y + 16, 5, iris)],
        })
      }
    }
    result.onclick = visit
    input.onkeydown = (e) => {
      if (e.key === 'Enter' && !e.isComposing) {
        e.preventDefault()
        visit()
      }
    }
    input.oninput = () => {
      queries[i] = input.value
      const q = input.value.trim().toLowerCase()
      log.textContent = logs.filter((s) => s.toLowerCase().includes(q)).join('\n') ||
        'No matching log lines'
      target = records.find(([key]) => key === q || key === 'build ' + q)?.[1]
      result.textContent = target ? '↳ Open ' + name(target) : 'Try 00:18 or build 43'
      result.disabled = !target
    }
    input.oninput()
  } else if (id.startsWith('msg')) {
    const [t, k, , msg] = messages[i]
    put('h2', crew[k] + '   ·   ' + t)
    put('p', msg)
    const field = put('textarea', '')
    field.rows = 2
    field.value = drafts[i]
    field.placeholder = 'Draft a reply to ' + crew[k]
    field.ariaLabel = field.placeholder
    field.oninput = () => drafts[i] = field.value
    put('small', 'Private draft · kept in this tab until reload')
  } else if (id.startsWith('task')) {
    put('h2', crew[owners[i]] + (done[i] ? '   ·   Done' : '   ·   Open'))
    put(
      'p',
      [
        'Compare the last train on the board with the four trips in the feed.',
        'Find the first build that left out the 00:18.',
        'Check that the 00:18 reaches Hilltop at 00:35 after changing the cutoff.',
      ][i],
    )
    if (i === 2) put('code', preview ? 'Preview   00:18  →  00:35' : 'Published   00:18 missing')
    action(done[i] ? 'Reopen check' : 'Mark done', () => done[i] = !done[i])
  }
  return el
}
function layer(view) {
  const s = layout(view)
  const append = (tag, cls) => {
    const el = document.createElement(tag)
    el.className = cls
    main.append(el)
    return el
  }
  s.texts.forEach((t) => {
    t.el = append('span', t.cls)
    t.el.textContent = t.text
  })
  for (const p of s.places) {
    const b = p.el = append('button', p.cls)
    b.style.width = p.w + 'px'
    b.style.height = p.h + 'px'
    b.style.setProperty('--accent', css(p.c))
    b.dataset.key = p.key
    b.ariaLabel = [p.title || name(p.to), p.sub].filter(Boolean).join(', ')
    const title = document.createElement('b')
    title.textContent = p.title
    b.append(title)
    if (p.sub) {
      const sub = document.createElement('small')
      sub.textContent = p.sub
      b.append(sub)
    }
    b.onpointerenter = () => aim(p)
    b.onfocus = () => aim(p)
    b.onclick = () => enter(p)
  }
  if (s.body) {
    const a = s.body.el = bodyFor(s.id)
    a.style.width = s.body.w + 'px'
    a.style.maxHeight = Math.max(60, s.body.h) + 'px'
    a.style.overflow = 'auto'
    main.append(a)
  }
  s.nodes = [...s.texts, ...s.places, ...(s.body ? [s.body] : [])]
  s.remove = () => s.nodes.forEach((p) => p.el.remove())
  return s
}
function place(el, x, y, z) {
  el.style.transform = 'translate(' + x + 'px,' + y + 'px) translate(-50%,-50%) scale(' + z + ')'
}
function drawPath({ p, w, c }, f = ([x, y]) => [x, y], scale = 1, ink = c) {
  const width = w * scale
  if (width <= 0) return
  let a = f(p[0])
  for (let j = 1; j < p.length; j++) {
    const b = f(p[j])
    stroke(...a, ...b, width, ink)
    a = b
  }
}
function paintRoom(s) {
  for (const l of s.ink) {
    drawPath(l, undefined, l === track?.rail ? 1.35 : 1, l === track?.rail ? frost : l.c)
  }
  if (track) drawPath(dot(track.x, track.y, 4, snow))
  for (const p of s.places) {
    for (const l of p.parts) drawPath(l)
    const on = p === hot || Boolean(track && [track.a, track.b].includes(s.places.indexOf(p)))
    p.el.dataset.active = String(on)
    if (on) {
      if (p.key.startsWith('task') && s.id === 'work') drawPath(p.parts[0], undefined, 1.15, snow)
      else {drawPath(
          poly(
            circle(p.x, p.y, s.id === 'home' ? (mobile ? 36 : 42) : s.id === 'people' ? 38 : 14),
            1.5,
            p.c,
          ),
        )}
    }
    place(p.el, p.tx, p.ty, 1)
  }
  for (const t of s.texts) place(t.el, t.x, t.y, 1)
  if (s.body) place(s.body.el, s.body.x, s.body.y, 1)
}
const between = ([x, y], [u, v], t) => [mix(x, u, t), mix(y, v, t)]
// Match a stroke to a point on the sign. The sign spreads out, the
// connecting stroke takes its shape, then its stops separate into places.
function unfold(a, b, p, k) {
  const e = smooth(k)
  const [cx, cy] = between([p.x, p.y], [X, Y], e)
  const fan = smooth((k - .15) / .85), detail = smooth((k - .40) / .60)
  const retreat = smooth(k / .58), zoom = 1 + retreat * (a.id === 'home' ? 7 : 2.4)
  const shrink = 1 - smooth((k - .13) / .45)
  const outside = ([x, y]) => [cx + (x - p.x) * zoom, cy + (y - p.y) * zoom]
  const center = [cx, cy]
  const seeds = p.parts.flatMap((l) => l.p)
  const seed = (j, n) => seeds[Math.floor((seeds.length - 1) * (j + .5) / n)] ?? [p.x, p.y]
  const spread = 1 + 1.55 * smooth(k / .52)
  const project = ([x, y]) => [cx + (x - p.x) * spread, cy + (y - p.y) * spread]
  if (shrink > 0) {
    for (const l of a.ink) drawPath(l, outside, shrink)
    for (const other of a.places) {
      if (other === p) continue
      for (const l of other.parts) drawPath(l, outside, shrink)
    }
  }
  for (const t of a.nodes) {
    const q = outside([t.tx ?? t.x, t.ty ?? t.y])
    if (t === p) {
      const fold = 1 - smooth(k / .32)
      place(t.el, cx + (p.tx - p.x) * fold, cy + (p.ty - p.y) * fold, fold)
    } else place(t.el, ...q, shrink)
  }
  const door = a.id === 'home' && roots.includes(b.id) && p.key !== 'saved'
  const glyph = door ? p.parts.slice(2) : p.parts
  const origin = (j, n) => project(seed(j, n))
  const children = b.places
  const open = smooth((k - .08) / .92)
  if (door) {
    // Travel through the station rim. The cropped rim is still there on return.
    const rr = mix(p.parts[0].w / 2, Math.hypot(W, H) * .57, open)
    // Keep the outside wires behind the growing rim.
    drawPath(dot(cx, cy, rr, base))
    drawPath(poly(arc(cx, cy, rr, 0, TAU, Math.max(40, Math.ceil(Math.sqrt(rr) * 8))), 1.75, p.c))
  }
  const travel = (from, to) => {
    const start = project(from)
    return between(start, to, fan)
  }
  function join(src, l) {
    const q = l.p.map((v, j) => travel(src.p[j], v))
    drawPath(poly(q, mix(src.w, l.w, fan), tint(src.c, l.c, fan)))
  }
  function split(q, l) {
    drawPath(l, (v) => travel(q, v), fan)
  }
  // Each landing uses the positions of the very same samples, stops,
  // people, messages or checks in the small drawing.
  const items = children.map((_, j) => {
    if (!door) return seed(j, children.length)
    if (b.id === 'route' || b.id === 'chart') return glyph[0].p[j]
    if (b.id === 'people') return glyph[j + 1].p[0]
    if (b.id === 'messages') return glyph[j].p[0]
    return glyph[j].p[16]
  })
  if (!door) {
    const collapse = smooth((k - .18) / .46)
    for (const l of glyph) {
      const pivot = project(l.p[Math.floor(l.p.length / 2)])
      drawPath(l, (q) => between(project(q), pivot, collapse), 1 - collapse)
    }
    for (const [j, l] of b.ink.entries()) {
      const start = origin(j, b.ink.length)
      drawPath(l, (q) => between(start, q, fan), fan)
    }
  } else if (b.id === 'route') {
    const src = glyph[0], dest = b.ink[0]
    const srcPts = mobile ? src.p : [...src.p.slice(0, 2), src.p[2], ...src.p.slice(2)]
    join({ ...src, p: srcPts }, dest)
  } else if (b.id === 'people') {
    b.ink.forEach((l, j) => {
      const u = items[j], v = items[(j + 1) % 3]
      join(poly([u, between(u, v, .5), v], glyph[0].w, glyph[0].c), l)
    })
  } else if (b.id === 'messages') {
    join(poly([items[0], items.at(-1)], 0, shade), b.ink[0])
  } else if (b.id === 'work') {
    b.ink.forEach((l, j) => split(items[j], l))
  }
  for (const [j, m] of children.entries()) {
    const q = items[j]
    const [first, ...rest] = m.parts
    if (!door) split(q, first)
    else if (b.id === 'chart') join(poly([items[Math.max(0, j - 1)], q], glyph[0].w, p.c), first)
    else if (b.id === 'route' || b.id === 'people') join(glyph[j + 1], first)
    else join(glyph[j], first)
    for (const [index, l] of rest.entries()) {
      if (door && b.id === 'chart' && j === 6 && index === 0) join(glyph[1], l)
      else split(q, l)
    }
    const pos = travel(q, [m.x, m.y])
    place(m.el, ...between(pos, [m.tx, m.ty], detail), detail)
  }
  for (const t of b.texts) place(t.el, ...between(center, [t.x, t.y], fan), detail)
  if (b.body) place(b.body.el, ...between(center, [b.body.x, b.body.y], fan), detail)
}
// Graph points and table rows are identical records. Each incoming
// section of the graph straightens into the bar for that reading.
function table(a, b, t) {
  const e = smooth(t)
  a.places.forEach((p, j) => {
    const q = b.places[j]
    p.parts.forEach((l, n) => {
      const m = q.parts[n]
      drawPath(poly(l.p.map((v, k) => between(v, m.p[k], e)), mix(l.w, m.w, e), l.c))
    })
    const xy = between([p.x, p.y], [q.x, q.y], e)
    const down = 1 - smooth(t / .55), up = smooth((t - .40) / .60)
    place(p.el, ...between(xy, [p.tx, p.ty], down), down)
    place(q.el, ...between(xy, [q.tx, q.ty], up), up)
  })
  a.texts.forEach((s, j) => {
    const d = b.texts[j]
    place(s.el, s.x, s.y, j ? 1 - smooth(t / .5) : 1)
    place(d.el, d.x, d.y, j ? smooth((t - .5) / .5) : 0)
  })
}

function draw() {
  used = 0
  if (flight) {
    const { a, b, p, t } = flight
    if (a.id === 'chart' && b.id.startsWith('rows') && p.key !== 'saved') table(a, b, t)
    else unfold(a, b, p, t)
  } else paintRoom(scene)
  paint()
}
function aim(p) {
  if (flight || hot === p && !track) return
  if (track) {
    track = null
    $('#hint').textContent = scene.hint
  }
  hot = p
  if (p) here().aim = p.key
  draw()
}
function connection(x, y) {
  if (scene.id !== 'home') return
  for (const rail of scene.ink) {
    const pts = rail.p
    for (let i = 1; i < pts.length; i++) {
      const [u, v] = pts[i - 1], dx = pts[i][0] - u, dy = pts[i][1] - v
      const k = clamp(((x - u) * dx + (y - v) * dy) / (dx * dx + dy * dy))
      const a = u + dx * k, b = v + dy * k
      if (
        Math.hypot(a - x, b - y) < 12 &&
        scene.places.every((p) => Math.hypot(a - p.x, b - p.y) > 40)
      ) {
        return {
          ...rail.connection,
          key: 'line' + rail.connection.a + rail.connection.b,
          x: a,
          y: b,
          rail,
          c: frost,
          parts: [dot(a, b, 4, snow)],
        }
      }
    }
  }
}
function nearby(x, y, force = false) {
  let best = null, d = Infinity
  for (const p of scene.places) {
    if (scene.id === 'work') {
      const pts = p.parts[0].p
      const r = Math.min(...pts.map(([u, v]) => Math.hypot(x - u, y - v)))
      if (r < 20) return p
    }
    const dist = Math.min(Math.hypot(p.x - x, p.y - y), Math.hypot(p.tx - x, p.ty - y))
    if (dist < d) {
      d = dist
      best = p
    }
  }
  return force || d < 52 ? best : null
}
function controls() {
  const { id } = here(), out = $('#return'), pin = $('#pin'), saved = $('#kept')
  out.disabled = id === 'dot'
  pin.hidden = id === 'dot' || id === 'home'
  pin.ariaPressed = String(id === kept)
  pin.title = pin.ariaLabel = id === kept ? 'Remove bookmark' : 'Bookmark this place'
  pin.firstChild.querySelector('path').style.fill = id === kept ? 'currentColor' : 'none'
  saved.hidden = !kept || kept === id
  saved.textContent = kept ? '↗ ' + name(kept) : ''
  saved.ariaLabel = kept ? 'Return to bookmark, ' + name(kept) : ''
  nav.replaceChildren()
  path.forEach((entry, i) => {
    if (!i && path.length > 1) return
    const b = document.createElement('button')
    b.textContent = name(entry.id)
    if (i === 1) b.className = 'home'
    b.style.setProperty('--ink', css(colour(entry.id)))
    b.onclick = () => back(i)
    nav.append(b)
  })
  nav.scrollLeft = nav.scrollWidth
  $('#hint').textContent = scene.hint
  $('#sample').textContent = preview ? 'Preview · 03:00' : 'Local example'
  main.dataset.room = id
  main.dataset.settled = 'true'
}
function ready(restore = false) {
  main.inert = false
  track = null
  main.style.cursor = ''
  hot = scene.places.find((p) => p.key === here().aim)
  controls()
  draw()
  if (restore) {
    const editor = scene.body?.el.querySelector('textarea,input')
    const range = notes.get(here().id)
    if (editor && range && here().editing) {
      editor.focus({ preventScroll: true })
      editor.setSelectionRange(...range.slice(0, 3))
      editor.scrollTop = range[3]
    } else (hot?.el ?? main).focus({ preventScroll: true })
  } else main.focus({ preventScroll: true })
}
function refresh(action = false) {
  saveFocus()
  scene.remove()
  scene = layer(here())
  ready(!action)
  if (action) scene.body?.el.querySelector('button')?.focus({ preventScroll: true })
}
function schedule() {
  if (!frame) frame = requestAnimationFrame(tick)
}
function tick(now) {
  frame = 0
  if (!flight) return
  const f = flight
  const duration = f.skip ? 175 : 650
  const dt = Math.max(0, Math.min(now - f.last, 55))
  f.last = now
  f.t = quiet.matches ? Number(f.inward) : clamp(f.t + (f.inward ? 1 : -1) * dt / duration)
  if (f.t !== Number(f.inward)) {
    draw()
    schedule()
    return
  }
  flight = null
  if (f.inward) {
    f.a.remove()
    scene = f.b
    path.push(f.entry)
  } else {
    f.b.remove()
    scene = f.a
    if (here() === f.entry) path.pop()
  }
  if (!f.inward && f.dest != null && path.length - 1 > f.dest) {
    back(f.dest)
    return
  }
  ready(!f.inward || here().editing)
}
function start(a, b, p, entry, inward, dest) {
  main.dataset.settled = 'false'
  main.inert = true
  flight = {
    a,
    b,
    p,
    entry,
    inward,
    dest,
    skip: dest != null && path.length - 1 > dest + 1,
    t: inward ? 0 : 1,
    last: performance.now(),
  }
  schedule()
}
function markFor(s, via, point) {
  if (point && point.width === W && point.height === H) return point
  if (via.startsWith('line')) {
    const rail = s.ink.find((r) => 'line' + r.connection.a + r.connection.b === via)
    if (rail) {
      const [x, y] = rail.p[1]
      return { key: via, x, y, c: frost, parts: [dot(x, y, 4, snow)] }
    }
  }
  const m = s.places.find((p) => p.key === via)
  if (m) return m
  if (via === 'query') {
    const y = s.body.y + Math.min(122, s.body.h / 2 - 20)
    return { key: 'query', x: X, y, c: iris, parts: [dot(X, y, 5, iris)] }
  }
  const r = $('#kept').getBoundingClientRect()
  const x = r.width ? r.x + r.width / 2 : W - 70, y = r.height ? r.y + r.height / 2 : 30
  return { key: 'saved', x, y, c: gold, parts: [dot(x, y, 5, gold)] }
}
function enter(p) {
  if (flight) {
    flight.inward = true
    flight.dest = null
    return
  }
  if (!p) return
  saveFocus()
  here().aim = p.key
  const entry = { id: p.to, via: p.key }
  if (!p.el) {
    entry.origin = { key: p.key, c: p.c, x: p.x, y: p.y, parts: p.parts, width: W, height: H }
  }
  if (p.to.startsWith('rows')) entry.aim = p.key
  start(scene, layer(entry), p, entry, true)
}
function back(dest) {
  if (flight) {
    flight.inward = false
    flight.dest = dest
    return
  }
  if (path.length < 2 || dest >= path.length - 1) return
  saveFocus()
  const a = layer(path.at(-2))
  start(a, scene, markFor(a, here().via, here().origin), here(), false, dest)
}
$('#return').onclick = () => back()
$('#pin').onclick = () => {
  if (flight) return
  kept = kept === here().id ? null : here().id
  controls()
}
$('#kept').onclick = () => {
  if (flight || !kept) return
  enter({ ...markFor(scene, 'saved'), to: kept })
}
function forward() {
  enter(hot ?? scene.places.find((p) => p.key === here().aim) ?? scene.places[0])
}
addEventListener('keydown', (e) => {
  if (e.altKey || e.ctrlKey || e.metaKey || e.isComposing) return
  if (e.key === 'Escape') back()
  else if (e.target.matches('input,textarea')) return
  else if (e.key === 'Home') back(1)
  else if (e.key === '-') back()
  else if (e.key === '+' || e.key === '=' || e.key === 'Enter' && !e.target.closest('button')) {
    forward()
  } else if (e.key.startsWith('Arrow') && !flight) {
    const items = scene.places
    const direction = ['ArrowLeft', 'ArrowUp'].includes(e.key) ? -1 : 1
    items[(items.indexOf(hot) + direction + items.length) % items.length]?.el.focus({
      preventScroll: true,
    })
  } else return
  e.preventDefault()
})
main.addEventListener('wheel', (e) => {
  if (
    e.target.closest('article') &&
    e.target.closest('article').scrollHeight > e.target.closest('article').clientHeight
  ) return
  if (e.target.matches('textarea')) return
  e.preventDefault()
  const now = performance.now(), inward = e.deltaY < 0
  if (Math.abs(e.deltaY) < .1) return
  const again = now - wheelEnd < 155
  wheelEnd = now
  if (flight) {
    if (inward !== flight.inward && Math.abs(e.deltaY) > 2) {
      flight.inward = inward
      flight.dest = null
    }
    return
  }
  if (again) return
  if (!inward) back()
  else {
    const hovered = scene.places.find((m) => m.el.contains(e.target))
    if (scene.body && !hovered && e.target.closest('article')) return
    enter(hovered ?? connection(e.clientX, e.clientY) ?? nearby(e.clientX, e.clientY, true))
  }
}, { passive: false })
main.onpointermove = (e) => {
  if (flight || e.pointerType !== 'mouse') return
  const line = e.target === main && connection(e.clientX, e.clientY)
  if (line) {
    track = line
    hot = null
    main.style.cursor = 'pointer'
    $('#hint').textContent = line.reason
    draw()
    return
  }
  const p = scene.places.find((m) => m.el.contains(e.target)) ?? nearby(e.clientX, e.clientY)
  main.style.cursor = p && !e.target.closest('article') ? 'pointer' : ''
  aim(p)
}
main.onclick = (e) => {
  if (flight || e.target !== main) return
  const m = connection(e.clientX, e.clientY) ?? nearby(e.clientX, e.clientY, scene.id === 'dot')
  if (m) enter(m)
}
function resize() {
  W = innerWidth
  H = innerHeight
  dpr = Math.min(devicePixelRatio, 2)
  X = W / 2
  Y = H * .49
  mobile = W < 690
  S = Math.min(W - (mobile ? 46 : 96), 990)
  L = X - S / 2
  T = H < 660 ? Math.max(64, H * .14) : Math.max(90, Y - Math.min(H * .32, 310))
  B = H - T
  surface.width = Math.round(W * dpr)
  surface.height = Math.round(H * dpr)
  if (flight) {
    const f = flight
    f.a.remove()
    f.b.remove()
    f.a = layer(here() === f.entry ? path.at(-2) : here())
    f.b = layer(f.entry)
    f.p = markFor(f.a, f.entry.via, f.entry.origin)
    draw()
  } else if (scene) refresh()
  else {
    scene = layer(here())
    ready()
    forward()
  }
}
function install(canvas, painter, renderer) {
  surface.replaceWith(canvas)
  surface = canvas
  paint = painter
  document.body.dataset.renderer = renderer
  resize()
}
addEventListener('resize', resize)
install(surface, paint, 'canvas')
if (!location.search.includes('canvas')) accelerate(install).catch((err) => console.warn(err))
