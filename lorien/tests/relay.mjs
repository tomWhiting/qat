import assert from 'node:assert/strict'
import { camera, connection, contents, position, run, wire } from '../web/relay.mjs'
import { readFileSync } from 'node:fs'
import { recorder } from '../web/ink.mjs'

const lab = run()
const cold = lab.values(0)
const close = (v, expected) => assert.ok(Math.abs(v - expected) < 1e-9, v + ' vs ' + expected)
function checkBudget() {
  const total = lab.values(0)
  for (let i = 0; i < 6; i++) {
    lab.values(i).forEach((reading, j) => {
      const sample = lab.sample(i, j)
      close(sample.reading, reading)
      close(sample.total, lab.values(i === 5 ? 5 : 0)[j])
      close(sample.parts.reduce((a, b) => a + b, 0), sample.total)
      if (i >= 1 && i <= 3) close(sample.parts[i - 1], reading)
    })
  }
  const rows = [1, 2, 3].map((id) => lab.values(id))
  total.forEach((v, j) => close(v, rows.reduce((s, row) => s + row[j], 0)))
}
checkBudget()
close(cold[3], 13.6)
assert.match(lab.test(), /late on 4/)
lab.send(1, 'block 4')
assert.match(lab.logs[1].at(-1), /9.2 ms · total 13.6 ms/)
lab.send(5, 'block 4')
assert.match(lab.logs[5].at(-1), /6.2 ms · total 6.2 ms/)
lab.send(1, 'block 0')
assert.match(lab.logs[1].at(-1), /1 to 7/)
lab.send(4, '16 ms')
lab.act(4, 11)
lab.act(5, 'true')
lab.act(0, true)
assert.deepEqual(lab.state, { buffer: 10, choice: false, reviewed: false, prefetch: false })
lab.act(4, 16)
assert.match(lab.test(), /13.6 ms peak · all seven fit/)
lab.act(4, 10)
lab.act(5, true)
checkBudget()
close(lab.values(0)[3], 6.2)
assert.deepEqual(lab.values(0), lab.values(5))
// Drawing even an interrupted comparison must never write into the fixture.
lab.values(1).fill(-1)
lab.act(5, false)
checkBudget()
assert.deepEqual(lab.values(0), cold)
lab.act(5, true)
close(lab.values(1)[3], 1.8)
lab.act(5, false)
for (let j = 0; j < 101; j++) {
  lab.send(2, 'x'.repeat(500))
  lab.act(4, j % 2 ? 16 : 10)
}
for (const id of [0, 2, 4]) assert.equal(lab.logs[id].length, 40)
assert.equal(lab.logs[2].at(-2).length, 482)
lab.send(2, 'clear')
assert.deepEqual(lab.logs[2], [])
assert.equal(lab.logs[0].length, 40)

const { instance: { exports: core } } = await WebAssembly.instantiate(
  readFileSync('target/wasm32-unknown-unknown/release/lorien_web.wasm'),
)
for (const [w, h] of [[320, 554], [390, 610], [1280, 666]]) {
  const centres = (n, y, height) =>
    new Float64Array(core.memory.buffer, core.lorien_rows(y, height, n), n)
  const root = { kind: 'root' }
  const agents = contents(root, w, lab, centres).filter((k) => !k.via)
  assert.equal(agents.length, 6)
  const neighbours = (s) => contents(s, w, lab, centres).filter((k) => k.via)
  const exits = (s) => neighbours(s).map((k) => k.id).sort()
  const nova = agents[0], iris = agents[1]
  assert.deepEqual(
    exits(nova),
    ['iris', 'sol', 'vale'],
    'the local frame must exclude unrelated endpoints',
  )
  assert.deepEqual(exits(iris), ['disk', 'kite', 'nova'])
  const disk = neighbours(iris).find((k) => k.id === 'disk')
  assert.deepEqual(exits(disk), ['iris', 'kite'])
  assert.equal(disk.kind, 'trace')
  assert.equal(lab.values(disk.i)[3], 9.2)
  const output = neighbours(agents[3]).find((k) => k.id === 'output')
  assert.deepEqual(exits(output), ['echo', 'vale'])
  assert.deepEqual(lab.values(output.i), lab.values(0))
  const r = 3 +
    Math.min(20, w * (.045 - .023 * Math.min(1, Math.max(0, (w - 390) / 390))), h * .032)
  const hub = [w * .5, h * .735, r]
  const beyond = (k) => [(k.u ? 1.12 : -.12) * w, k.v * h, r]
  for (const subject of [...agents, disk, output]) {
    for (const dest of neighbours(subject)) {
      assert.ok(dest.u === 0 || dest.u === 1)
      const back = neighbours(dest).find((k) => k.id === subject.id)
      assert.equal(back.u, 1 - dest.u)
      for (let frame = 0; frame <= 100; frame++) {
        const t = frame / 100
        const from = hub.map((v, i) => v + (beyond(back)[i] - v) * t)
        const to = beyond(dest).map((v, i) => v + (hub[i] - v) * t)
        const route = wire(core, [from, to], [from, to], 1, t)
        const distance = ([x, y], c) => Math.hypot(x - c[0], y - c[1])
        close(distance(route[0], from), r)
        close(distance(route.at(-1), to), r)
        for (const p of route) {
          assert.ok(distance(p, from) >= r - 1e-8 && distance(p, to) >= r - 1e-8)
        }
        if (frame === 0) {
          const last = route.at(-1)
          assert.ok(dest.u ? last[0] > w : last[0] < 0)
          close(last[1], dest.v * h)
          close(route.at(-2)[1], last[1])
        }
      }
    }
  }
  const first = agents.flatMap((agent) => contents(agent, w, lab, centres))
  const second = first.filter((k) => k.kind === 'trace' && !k.via).flatMap((trace) =>
    contents(trace, w, lab, centres)
  )
  for (const agent of agents) {
    const trace = contents(agent, w, lab, centres).find((k) => k.id === 'signal')
    assert.deepEqual(exits(trace), exits(agent))
  }
  assert.equal(second.filter((k) => k.kind === 'block').length, 42)
  const rows = contents(second[3], w, lab, centres)
  rows.forEach((k, i) => close(k.v, .297 + i * .228))
  for (const child of [...agents, ...first, ...second, ...rows]) {
    const { u, v, z } = child
    const positions = []
    for (const t of [0, .25, .583, 1, .583, .25, 0]) {
      const b = camera(core, w, h, child, t)
      const q = t * t * (3 - 2 * t)
      const [x, y] = position(core, b, u, v)
      close(x, w * (u * (1 - q) + .5 * q))
      close(y, h * (v * (1 - q) + .5 * q))
      const displaced = camera(core, w, h, child, t, { x: u + (u === 1 ? -.01 : .01), y: v - .01 })
      close(displaced.x - b.x, (u === 1 ? -.01 : .01) * (w - b.w) * (1 - q))
      close(displaced.y - b.y, -.01 * (h - b.h) * (1 - q))
      close(b.w, w * z ** (-t))
      positions.push(b)
    }
    assert.deepEqual(positions, [...positions].reverse())
  }
}
const boundary = core.lorien_perimeter(160, 200, 300, 320, .5)
assert.ok(boundary)
const count = new Float64Array(core.memory.buffer, boundary, 1)[0]
assert.ok(count > 5 && count <= 261)
const before = new Float64Array(core.memory.buffer, boundary + 8, count * 2)
const copy = before.slice()
assert.equal(core.lorien_perimeter(160, 200, -1, 320, 1), 0)
assert.deepEqual(before, copy)
assert.deepEqual(copy.slice(0, 2), copy.slice(-2))
assert.throws(() => camera(core, 320, 200, { u: .2, v: .3, z: 0 }, 0))
const full = core.lorien_perimeter(640, 360, 1280, 720, 1)
const frame = new Float64Array(core.memory.buffer, full, 11)
assert.equal(frame[0], 5)
for (let n = 1; n < 9; n += 2) {
  assert.ok([0, 1280].includes(frame[n]) && [0, 720].includes(frame[n + 1]))
  assert.ok([frame[n + 2] === frame[n], frame[n + 3] === frame[n + 1]].filter(Boolean).length === 1)
}
close(position(core, { x: 0, y: 0, w: 2, h: 2, open: 0 }, 1, .1)[0], .6)
for (const end of [[708, 44], [200, 550], [-84, -201], [100, 100], [0, -270]]) {
  const pts = connection([0, 0], end, 40, 35)
  close(Math.hypot(...pts[0]), 40)
  close(Math.hypot(pts.at(-1)[0] - end[0], pts.at(-1)[1] - end[1]), 35)
  assert.deepEqual(wire(core, [[0, 0, 40], [...end, 35]], [[0, 0, 40], [...end, 35]], 0), pts)
  const back = connection(end, [0, 0], 35, 40).reverse()
  assert.equal(pts.length, back.length)
  pts.forEach(([x, y], j) => {
    close(x, back[j][0])
    close(y, back[j][1])
  })
}
assert.deepEqual(connection([0, 0], [3, 4], 3, 4), [])

for (const scene of [{ kind: 'root' }, { kind: 'agent', i: 0 }]) {
  let prior
  for (let w = 390; w <= 780; w++) {
    const points = contents(scene, w, lab, () => []).map((k) => [k.u * w, k.v * 610])
    if (prior) {
      for (const [i, [x, y]] of points.entries()) {
        const d = Math.hypot(x - prior[i][0], y - prior[i][1])
        assert.ok(d < 3, scene.kind + ' ' + i + ' at ' + w + ' jumped ' + d + 'px')
      }
    }
    prior = points
  }
}
// A continuously moving centre still jumps at the rim if a turn
// switches abruptly. Sample both ends of every overview connection.
for (const [l, r] of [[0, 1], [0, 2], [2, 3], [0, 4], [1, 5]]) {
  let prior
  for (let w = 390; w <= 780; w++) {
    const a = contents({ kind: 'root' }, w)
    const point = (j) => [a[j].u * w, a[j].v * 610]
    const rad = (j) => 3 + Math.min(36, w * .077, 610 * .059) * (j ? .88 : 1.22)
    const line = connection(point(l), point(r), rad(l), rad(r))
    if (prior) {
      for (const i of [0, -1]) {
        const step = Math.hypot(...line.at(i).map((v, j) => v - prior.at(i)[j]))
        assert.ok(step < 2, 'rim ' + l + '/' + r + ' at ' + w + ' jumped ' + step + 'px')
      }
    }
    prior = line
  }
}
// Both connections meet Sol. Their approaches must remain distinct
// all the way to the rim, including when Nova is below Sol.
for (const h of [450, 610, 666, 960]) {
  for (let w = 320; w <= 1920; w += 4) {
    const a = contents({ kind: 'root' }, w)
    const point = (j) => [a[j].u * w, a[j].v * h]
    const rad = (j) => 3 + Math.min(36, w * .077, h * .059) * (j ? .88 : 1.22)
    const ends = [0, 3].map((j) => connection(point(2), point(j), rad(2), rad(j))[0])
    const [x, y] = point(2)
    const [[u, v], [r, s]] = ends
    // Angular order at the rim must agree with the order of destinations.
    assert.ok(
      (u - x) * (s - y) - (v - y) * (r - x) < -2 * rad(2),
      'Sol approaches merge at ' + w + 'x' + h,
    )
  }
}
console.log('Relay · geometry and simulator passed')

// Exercise the actual Wasm entry used for captions and graph guides.
// Invalid frames must leave the previous sample usable.
const split = core.lorien_branch(10, 20, 30, 0, .25)
assert.ok(split)
const branch = new Float64Array(core.memory.buffer, split, 3)
assert.deepEqual([...branch], [15, 15, .25])
assert.equal(core.lorien_branch(NaN, 20, 30, 0, .5), 0)
assert.equal(core.lorien_branch(10, 20, 30, 0, 1.01), 0)
assert.deepEqual([...branch], [15, 15, .25])

// A relation has two owners, even when only one is in the viewport.
// Copy the vertices into the same bounded input used by the gallery.
const offer = (points, t, n = points.length) => {
  new Float64Array(core.memory.buffer, core.lorien_route_input(), 512).set(points.flat())
  return core.lorien_route(n, -2, 0, 2, 4, 6, 2, t)
}
const elbow = [[0, 0], [4, 0], [4, 4]]
const ink = offer(elbow, .75)
assert.ok(ink)
const published = new Float64Array(core.memory.buffer, ink, 7)
assert.deepEqual([...published], [3, 0, 0, 4, 0, 4, 2])
for (
  const bad of [
    [[[1, 0], [4, 0], [4, 4]], 1],
    [[[0, 0], [4, 0], [4, 3]], 1],
    [[[0, 0], [NaN, 0], [4, 4]], 1],
    [elbow, -1],
    [elbow, 1, 0],
    [elbow, 1, 257],
  ]
) {
  assert.equal(offer(...bad), 0)
  assert.deepEqual([...published], [3, 0, 0, 4, 0, 4, 2])
}
assert.ok(offer(elbow, 0))
assert.equal(published[0], 1)
assert.ok(offer(elbow, 1))
assert.deepEqual([...published], [3, 0, 0, 4, 0, 4, 4])

// A closing branch runs backwards over exactly its own bends. Recomputing
// the connector with a nearer destination changes the curve before the tip.
const pair = [[400, 300, 24], [-100, 130, 24]]
const completeRoute = wire(core, pair, pair, 1)
const lengthOf = (pts) =>
  pts.slice(1).reduce((total, [x, y], i) => total + Math.hypot(x - pts[i][0], y - pts[i][1]), 0)
for (let i = 0; i <= 64; i++) {
  const t = i / 64
  const part = wire(core, pair, pair, 1, 0, t)
  assert.deepEqual(part.slice(0, -1), completeRoute.slice(0, part.length - 1))
  close(lengthOf(part), lengthOf(completeRoute) * t)
}

// The actual build must get all three GPU batches from one accepted pose.
const drawing = await WebAssembly.instantiate(
  readFileSync('target/wasm32-unknown-unknown/release/examples/relay_ink.wasm'),
)
assert.equal(typeof drawing.instance.exports.present, 'function')
const painter = drawing.instance.exports
const draw = recorder(painter)
const receipt = draw.begin(320, 640, 20)
assert.throws(() => draw.marks.dot(receipt, 30, 40, 8, 0xff0000), /owner/)
const buffer = painter.memory.buffer
const words = new Float64Array(buffer, painter.commands(), 131072)
const build = (base, content) => {
  words.set(content)
  return painter.present(base, content.length, 320, 640, 20)
}
const packet = (base) =>
  [
    [1, base, 10, 20, 1], // station
    [2, base + 1, 4, 0xff0000, 3, 10, 20, 30, 20, 30, 50], // bent track
    [5], // first two strokes behind the fill
    [3, base + 1, 0, 0x00ff00, 4, 0, 0, 20, 0, 10, 40, 0, 0], // closed contour
    [1, base + 1, 30, 40, .5], // half-open caption
    [4, base + 2, 2, 3, 8, 14, 0x0000ff, 65, 0, 0, 320, 640],
  ].flat()
const token = painter.begin()
const accepted = build(token, packet(token))
assert.ok(accepted)
const header = new Uint32Array(buffer, accepted, 4)
assert.deepEqual([...header], [2, 3, 1, 2])
const rows = new Float32Array(buffer, accepted + 16, 8 * 4096 + 15 * 783 + 12 * 8192)
assert.deepEqual([...rows.slice(0, 16)], [10, 20, 30, 20, 2, 1, 0, 0, 30, 20, 30, 50, 2, 1, 0, 0])
assert.deepEqual([...rows.slice(8 * 4096, 8 * 4096 + 5)], [10, 40, 0, 1, 0])
const textOffset = 8 * 4096 + 15 * 783
assert.deepEqual([...rows.slice(textOffset, textOffset + 8)], [22, 53, 8, 14, 0, 0, 1, 65])
assert.equal(build(token, packet(token)), 0, 'replay')
const retained = rows.slice()
function reject(label, mutate) {
  const base = painter.begin()
  const batch = packet(base)
  mutate(batch, base)
  assert.equal(build(base, batch), 0, label)
  assert.deepEqual([...header], [2, 3, 1, 2])
  assert.deepEqual(rows, retained, label)
}
reject('stale site, identical coordinates', (b) => b[b.length - 11] = token + 2)
reject('non-finite parent', (b) => b[1] = NaN)
reject('missing parent', (b, t) => b[1] = t + 1)
reject('root cannot directly paint', (b, t) => b[6] = t)
reject('gap at the start', (b) => b[10] += 1)
reject('open boundary', (b) => b[29] += 1)
reject('off the path', (b) => b[4] = 1.01)
reject('truncated clip', (b) => b.pop())
reject('non-finite location', (b) => b[2] = Infinity)
reject('invalid glyph', (b) => b[b.length - 5] = 1024)
reject('anchor budget', (b, t) => {
  for (let j = 0; j < 382; j++) b.push(1, t, 1, 1, 1)
})
reject('stroke budget', (b, t) => {
  for (let i = 0; i < 16; i++) {
    b.push(2, t + 1, 2, 0, 261)
    for (let k = 0; k <= 260; k++) b.push(10 + k, 20)
  }
})
reject('triangle budget', (b) => {
  const contour = b.slice(17, 30)
  for (let i = 0; i < 261; i++) b.push(...contour)
})
reject('glyph budget', (b) => {
  const quad = b.slice(-12)
  for (let j = 0; j < 8192; j++) b.push(...quad)
})
assert.equal(painter.present(painter.begin(), words.length + 1, 320, 640, 20), 0)
const recovered = painter.begin()
assert.ok(build(recovered, packet(recovered)))
assert.equal(painter.memory.buffer, buffer)
console.log(
  'Relay · one checked packet, retained on refusal, recovered without growth',
  buffer.byteLength,
)

// A fresh ticket grants access to local strokes, never a new start for
// a moving station. The same coordinates drive the dot and its hit site.
const pixels = new Float32Array(4096 * 8)
const paintStation = (start, end, progress, centre, reverse = false) => {
  draw.begin(320, 640, 20)
  const points = (x) => Array.from({ length: 6 }, (_, i) => [i ? i * 32 : x, 40])
  const sites = draw.marks.stations(points(start), points(end), progress)
  const dot = (i, x) => draw.marks.dot(sites[i], x, 40, 8, 0x123456)
  if (reverse) dot(1, 32)
  dot(0, centre)
  if (!reverse) dot(1, 32)
  const [lines] = draw.finish(pixels, new Float32Array(783 * 15), new Float32Array(8192 * 12))
  assert.equal(lines, 2)
  assert.equal(pixels[reverse ? 8 : 0], Math.fround(centre))
}
paintStation(30, 30, 1, 30)
assert.throws(() => paintStation(290, 290, .01, 290), /refused/)
paintStation(30, 290, .01, 32.6, true)
assert.throws(() => paintStation(30, 290, .5, 290), /refused/)
assert.throws(() => paintStation(160, 290, .5, 225), /refused/)
paintStation(30, 290, .5, 160)
assert.throws(() => paintStation(30, 90, .5, 60), /refused/)
paintStation(160, 30, .5, 95)
paintStation(160, 30, 0, 160)
assert.equal(painter.memory.buffer, buffer)
console.log('Relay · retained stations, reordered ink, rejection, redirection and reversal')
