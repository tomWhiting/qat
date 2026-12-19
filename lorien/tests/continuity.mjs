// Run the real scores at exact fractions. No scheduler, layout engine or GPU
// here. The browser journey checks actual controls and drawing separately.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { studies } from '../web/scores.mjs'
import { division, travel } from '../web/travel.mjs'
const { instance: { exports: core } } = await WebAssembly.instantiate(
  readFileSync('target/wasm32-unknown-unknown/release/lorien_web.wasm'),
)
globalThis.document = { activeElement: null }
const errors = new Set()
function separation(point, segments) {
  const [x, y] = point
  let best = Infinity
  for (const [u, v, p, q, width] of segments) {
    if (width < .15) continue
    const dx = p - u, dy = q - v
    const k = Math.max(0, Math.min(1, ((x - u) * dx + (y - v) * dy) / (dx * dx + dy * dy || 1)))
    best = Math.min(best, (x - u - dx * k) ** 2 + (y - v - dy * k) ** 2)
    if (best < .25) break
  }
  return Math.sqrt(best)
}
function excursion(from, to) {
  let worst = 0
  for (const [x, y, u, v, d] of from) {
    if (d < .5) continue
    for (const p of [[x, y], [u, v], [(x + u) / 2, (y + v) / 2]]) {
      worst = Math.max(worst, separation(p, to))
    }
  }
  return worst
}
const setup = (kind, width, height = 450) => {
  let marks, ink, buttons, paths
  const record = (id, tag, label, x, y, w, _cls = '', scale = 1) => {
    const el = { dataset: {}, style: {}, removeAttribute() {}, setSelectionRange() {}, focus() {} }
    marks.set(id, { x, y, label, tag, scale, w })
    return el
  }
  const stage = {
    depth: 0,
    steps: [0, 0, 0],
    width,
    height,
    division,
    travel,
    distance: core.lorien_distance,
    quiet: true,
    mix: (x, y, t) => x + (y - x) * t,
    clamp: (v, l = 0, h = 1) => Math.max(l, Math.min(h, v)),
    ink: [1, 2, 3, 4],
    rule: 4,
    rows: (n, y = 0, h = height) => Array.from({ length: n }, (_, i) => y + (i + .5) * h / n),
    place: record,
    caption: (id, ...args) => record(id, 'span', ...args),
    button: (id, text, x, y, w, act, ...rest) => {
      buttons[id] = act
      return record(id, 'button', text, x, y, w, ...rest)
    },
    line(x, y, u, v, d = 1) {
      ink.push([x, y, u, v, d])
    },
    dot(x, y, d = 8) {
      ink.push([x, y, x, y, d])
    },
    path(n, fn, d, colour) {
      const start = ink.length
      for (let i = 0; i < n; i++) ink.push([...fn(i / n), ...fn((i + 1) / n), d, colour])
      paths.push(ink.slice(start))
    },
    heading(_c, _h, _s, _n, go) {
      buttons.next = go
    },
    enter() {
      stage.depth++
    },
    back() {
      stage.depth--
    },
    invalidate() {},
    retarget() {},
  }
  const score = studies[kind](stage, core)
  if (kind === 'Pulse') {
    for (let i = 0; i <= 36; i++) score.sample(i * 10 + (i === 12 ? 5 : 0), 1, 2)
  }
  function draw() {
    marks = new Map()
    paths = []
    ink = []
    buttons = {}
    score.draw(0)
    return { marks, ink, paths }
  }
  function step(action) {
    const before = draw(), leg = stage.depth
    if (kind === 'Station') {
      const x = width * .35, y = height * .9
      for (const [u, v] of [[-1, y], [width, y], [x, -1], [x, height]]) {
        score.press(x, y).end(u, v)
        assert.equal(stage.depth, leg, 'release outside Station entered the next space')
        assert.equal(score.press(u, v), undefined)
      }
    }
    buttons[action]()
    assert.equal(stage.depth, leg + 1, kind + ' ' + action)
    const pose = (f) => {
      stage.steps[leg] = f
      return draw()
    }
    if (kind === 'Plot' && leg === 0) {
      // The reading must divide ONE rotating scale. Distance to nearby ink
      // alone let a vertical stub and an unrelated horizontal bar pass.
      for (let j = 1; j < 32; j++) {
        const { marks, ink } = pose(j / 32)
        for (let i = 0; i < 7; i++) {
          const { x, y } = marks.get('day-mark-' + i)
          const lower = ink.find(([a, b, u, v]) => u === x && v === y && a < x && b > y)
          const upper = ink.find(([a, b, u, v]) => a === x && b === y && u > x && v < y)
          assert.ok(lower && upper, 'missing turning guide for day ' + i + ' at ' + j + '/32')
          const day = marks.get('day-' + i), number = marks.get('cell-' + i)
          assert.ok(day.x <= lower[0] && day.y >= lower[1])
          assert.ok(number.y <= upper[3] && Math.abs(number.x - upper[2]) < 55)
          const fx = (x - lower[0]) / (upper[2] - lower[0])
          const fy = (y - lower[1]) / (upper[3] - lower[1])
          assert.ok(Math.abs(fx - fy) < 1e-9)
          assert.ok(Math.abs(fx * 100 - [38, 54, 47, 78, 61, 88, 69][i]) < 1e-8)
        }
      }
    }
    if (kind === 'Plot' && leg === 1) {
      // The selected row must divide with neither a gap nor a double
      // allocation. Follow the two intervals of each lake as it curls.
      const day = Number(action.at(-1))
      const shares =
        [[26, 46, 42], [43, 62, 57], [37, 55, 49], [69, 86, 79], [53, 69, 61], [81, 96, 87], [
          63,
          77,
          67,
        ]][day]
      const row = pose(0), mark = row.marks.get(action.replace('day-', 'day-mark-'))
      const scale = row.ink.filter(([x, y, u, v]) => y === mark.y && v === y && x < u)
      const start = scale[0][0], end = scale.at(-1)[2]
      const lake = pose(.001).paths
      assert.equal(lake.length, 6)
      let cursor = start
      for (const [x, y, u, v] of lake.flat().sort(([x], [a]) => x - a)) {
        assert.ok(Math.abs(x - cursor) < 1e-7 && u > x && Math.abs(y - mark.y) < .02 && y === v)
        cursor = u
      }
      assert.ok(Math.abs(cursor - end) < 1e-7)
      for (let j = 1; j <= 100; j++) {
        const { paths, ink, marks } = pose(j / 100)
        for (const id of [action, 'cell-' + day]) {
          const { y } = marks.get(id)
          assert.ok(y > 10 && y < height - 10, id + ' beyond the frame at ' + j)
        }
        assert.ok(ink.length < 300)
        for (const [x, y, u, v, d] of ink) {
          if (d > 0) {
            assert.ok(
              Math.min(x, y, u, v, width - x, height - y, width - u, height - v) >= d / 2,
              'ink outside Plot at ' + j + ' on ' + width + ' by ' + height,
            )
          }
        }
        assert.equal(paths.length, 6)
        const length = (path) => path.reduce((n, [x, y, u, v]) => n + Math.hypot(x - u, y - v), 0)
        for (let i = 0; i < 3; i++) {
          const dry = paths[2 * i], wet = paths[2 * i + 1]
          const full = length(dry) + length(wet)
          assert.ok(full > (end - start) / 4, 'collapsed third')
          assert.ok(Math.abs(length(wet) / full - shares[i] / 100) < .001)
          if (j >= 50) {
            assert.ok(Math.hypot(dry[0][0] - wet.at(-1)[2], dry[0][1] - wet.at(-1)[3]) < 1e-7)
          }
          if (j >= 70) {
            const name = marks.get('basin-' + i)
            const cell = marks.get('store-' + i)
            assert.ok(cell.y - name.y > 12 * name.scale, 'name crossing its branch')
          }
          if (j >= 60) {
            const root = marks.get(action)
            const knee = ink.find(([, , x, y]) => x === wet[0][0] && y === wet[0][1])
            assert.ok(
              knee &&
                ink.some(([x, y, u, v]) =>
                  Math.hypot(x - root.x, y - height / 2) < 1e-7 && u === knee[0] && v === knee[1]
                ),
              'detached branch',
            )
          }
        }
      }
    }
    if (kind === 'Mixer') {
      const cut = leg ? .5 : 0
      const shades = pose(cut).paths.map((path) => path[0][5])
      assert.equal(shades.length, 3)
      assert.equal(new Set(shades).size, 1, 'trace changed colour at the split')
      assert.equal(new Set(pose(1).paths.map((path) => path[0][5])).size, 3)
    }
    if (kind === 'Pulse' && leg === 2) {
      const next = pose(.01).ink
      assert.ok(
        next.some(([x, y, u, v, d]) => d === 1 && v > y && u - x > width * .75),
        'handoff did not come from the time ruler',
      )
    }
    if (kind === 'History' && leg === 2) {
      const banks = pose(.001).paths
      assert.equal(banks.length, 2)
      for (const coast of banks) {
        assert.ok(Math.abs(coast[0][1] - coast.at(-1)[3]) > height * .1, 'bank grows from a point')
      }
    }
    if (kind === 'Station' && leg === 0) {
      const frame = pose(.1)
      assert.ok(
        frame.ink.some(([x, y, u, v, w]) => w < 4 && w > 1 && y === v && u - x > 15),
        'activity track missing its source',
      )
    }
    for (const t of [.13, .2, .8, .87]) {
      const part = pose(t)
      for (const [id, m] of part.marks) {
        if (m.scale < .025 || m.scale > .18) continue
        const gap = Math.min(...part.ink.map(([x, y, u, v, d]) => {
          if (d < .5) return Infinity
          const dx = u - x, dy = v - y
          const k = stage.clamp(((m.x - x) * dx + (m.y - y) * dy) / (dx * dx + dy * dy || 1))
          return Math.hypot(m.x - x - k * dx, m.y - y - k * dy)
        }))
        if (gap > 19) errors.add(kind + ' ' + action + ' detached ' + id)
      }
    }
    const frames = [before, ...[0, .001, .25, .49999, .50001, .75, .999, 1].map(pose)]
    for (let j = 1; j < frames.length; j++) {
      const l = frames[j - 1], r = frames[j]
      if ([1, 2, 5, 8].includes(j)) {
        const gap = Math.max(excursion(l.ink, r.ink), excursion(r.ink, l.ink))
        if (gap > 4) {
          errors.add(kind + ' ' + action + ' jump at ' + j + ' of ' + gap.toFixed(2) + 'px')
        }
      }
      for (const id of new Set([...l.marks.keys(), ...r.marks.keys()])) {
        const a = l.marks.get(id), b = r.marks.get(id)
        for (const m of [a, b]) if (m) assert.ok([m.x, m.y, m.scale].every(Number.isFinite))
        if ([1, 2, 5, 8].includes(j) && Math.abs((a?.scale || 0) - (b?.scale || 0)) > .04) {
          errors.add(kind + ' ' + action + ' sudden ' + id)
        }
        if (a && b && a.scale > .05 && b.scale > .05 && (a.label !== b.label || a.tag !== b.tag)) {
          errors.add(kind + ' ' + action + ' replaced ' + id)
        }
      }
    }
    stage.depth--
    for (const [i, t] of [.999, .75, .50001, .49999, .25, .001, 0].entries()) {
      const frame = pose(t)
      assert.deepEqual(frame.marks, frames[7 - i].marks, kind + ' ' + action + ' reverse at ' + t)
      assert.deepEqual(frame.ink, frames[7 - i].ink, kind + ' ' + action + ' ink at ' + t)
    }
    stage.depth++
    pose(1)
    if (kind === 'Station' && leg === 0) {
      const held = { Console: buttons.terminal, heading: buttons.next }
      for (const route of ['route-0-1', 'route-1-0']) {
        buttons[route]()
        draw()
        for (const [name, activate] of Object.entries(held)) {
          activate()
          assert.equal(stage.depth, 1, 'stale ' + name + ' after ' + route)
        }
      }
    }
    if (kind === 'Station' && leg === 1) {
      const point = (i) => [width * .65, height * (.10 + i * .124)]
      const previous = score.press(...point(1))
      buttons['route-0-2']()
      draw()
      buttons['route-2-0']()
      draw()
      previous.end(...point(1))
      assert.equal(score.travelling, false, 'round trip revived a cancelled press')
      const cancelled = score.press(...point(1))
      cancelled.cancel()
      cancelled.end(...point(1))
      assert.equal(score.travelling, false, 'a cancelled press activated')
      const held = score.press(...point(1))
      held.end(...point(2))
      assert.equal(score.travelling, false, 'a different rail inherited the press')
      const old = score.press(...point(1))
      const route = (name) => [...marks].find(([, m]) => m.tag === 'button' && m.label === name)[0]
      const nova = route('Nova'), pressed = buttons[nova]
      buttons[route('Astra')]()
      draw()
      assert.equal(marks.get('command').label, 'Local command for Astra')
      assert.notEqual(route('Desi'), nova, 'the replacement reused a pressed label')
      pressed()
      assert.equal(score.travelling, false, 'a retired label still activated')
      old.end(...point(1))
      assert.equal(
        score.travelling,
        false,
        'the replacement at the same address inherited the press',
      )
      const fresh = score.press(...point(1))
      old.end(...point(1))
      draw()
      fresh.end(...point(1))
      assert.equal(score.travelling, true)
      draw()
      assert.equal(marks.get('command').label, 'Local command for Desi')
    }
  }
  return step
}
for (const width of [302, 940]) {
  for (
    const [kind, path] of Object.entries({
      Plot: ['day-2', 'day-2'],
      History: ['next', 'rev-17', 'question'],
      Pulse: ['next', 'peak', 'op-1'],
      Mixer: ['next', 'track-1', 'note-2'],
      Station: ['next', 'next'],
    })
  ) {
    const step = setup(kind, width)
    for (const action of path) step(action)
  }
}
for (const height of [316, 560]) {
  const step = setup('Plot', 1004, height)
  step('day-2')
  step('day-2')
}
for (let i = 0; i < 7; i++) {
  const step = setup('Plot', 294, 316)
  step('day-' + i)
  step('day-' + i)
}
assert.deepEqual([...errors], [])
console.log(
  '13 score transitions retrace at both sizes. Plot turns and divides across all seven days.',
)
