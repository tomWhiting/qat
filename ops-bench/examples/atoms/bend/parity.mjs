// TypeScript is the oracle. The native binary also builds the first cases
// independently so an echo of input JSON cannot pass this check.
import * as wasm from './bridge.mjs'
import { readFileSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
import {
  along,
  arc,
  between,
  bounds,
  circle,
  ellipse,
  flatten,
  group,
  ink,
  join,
  length,
  line,
  path,
  point,
  polygon,
  polyline,
  rect,
  split,
  trim,
} from './path.ts'
const rim = path(circle([0, 0], 40, 90), { id: 7 })
const track = line([-100, 0], [100, 0])
const free = path([[0, 0], [15, -7], [22, 7], [28, 1], [0, 0]], { smooth: true })
const nested = split(rim, [0, .5, .5, 1])
nested[1] = join(split(nested[1], 3))
const styled = ink(rim, {
  width: 3,
  offset: 1,
  dash: [4, 2],
  fill: '#fff',
  stroke: '#ff0100',
  scaleStroke: true,
})
const oval = ellipse([1, 2], [7, 4])
const cases = [
  point([7, 3], 8),
  track,
  polyline([[0, 0], [1, 0], [1, 5]]),
  polygon([[1, 1], [3, 1], [3, 2]]),
  rim,
  oval,
  arc([1, 2], 5, 190, -90),
  rect([0, 0], 40, 20, 4),
  free,
  path(rim, { holes: [circle([0, 0], 5)] }),
  styled,
  trim(rim, .1, .8),
  nested[2],
  join(nested),
  join([line([0, 0], [1, 0]), line([1, 0], [1, 5])]),
  between(rim, track, .49),
  between(rim, track, .49, 'straight'),
  between(between(free, oval, .37), free, .24, 'straight'),
  circle([0, 0], 1e-11, 90),
  line([0, 0], [1e12, 1e13]),
  between(styled, ink(rim, { stroke: '#0001ff' }), .5),
  split(split(rim, [0, .5, .5, 1])[1], 3)[2],
]
const native = cases.length
cases.push(
  path(styled, { id: '𝄞 "α" \n' }),
  ...split(free, [0, .3, .3, 1]),
  ...split(cases[9], [0, .5, .5, 1]),
  rect([-1, 3], 8, 6),
  between(oval, free, .7),
  trim(oval, 1, 1),
)
for (const p of cases.slice(0, 9)) {
  for (const q of cases.slice(0, 9)) {
    for (const mode of ['straight', 'bend']) cases.push(between(p, q, .33, mode))
  }
}
const bad = [
  '{}',
  'null',
  '{"id":2',
  '[]',
  ...[
    { id: 1e20 },
    { id: {} },
    { style: { ...rim.style, width: -1 } },
    { style: { ...rim.style, opacity: 2 } },
    { curve: { kind: 'unexpected' } },
    { curve: { kind: 'knots', vertices: [], smooth: true } },
    { curve: { kind: 'slice', base: rim.curve, range: [.8, .1] } },
    { curve: { ...rim.curve, turn: 1e16 } },
    { curve: { kind: 'many', parts: [], connect: true } },
    { source: { id: 5, range: [2, 3] } },
  ].map((o) => JSON.stringify({ ...rim, ...o })),
  JSON.stringify(rim).replace('"id":7', '"id":5,"id":7'),
]
const input = cases.map((p) => JSON.stringify(p)).concat(bad).join('\n') + '\n'
const result = spawnSync(
  fileURLToPath(new URL('./core/target/release/reference', import.meta.url)),
  [],
  { input, encoding: 'utf8', timeout: 20000, maxBuffer: 32 * 1024 * 1024 },
)
assert.equal(result.status, 0, result.stderr || String(result.error))
const rows = result.stdout.trim().split('\n')
assert.equal(rows.length, native + cases.length + bad.length)
await wasm.init(
  readFileSync(
    new URL('./core/target/wasm32-unknown-unknown/release/one_path.wasm', import.meta.url),
  ),
)
for (const invalid of bad) assert.throws(() => wasm.load(invalid), RangeError)
let max = 0, ulp = 0, meshError = 0
function compare(a, b, key) {
  if (typeof b === 'number') {
    const diff = Math.abs(a - b)
    if (key.endsWith('.angle') && Math.abs(diff - 360) < 1e-9) return
    assert.ok(diff <= ulp + 1e-10 * Math.max(1, Math.abs(b)), key + ' ' + a + ' vs ' + b)
    max = Math.max(max, diff / Math.max(1, Math.abs(b), ulp / Number.EPSILON))
  } else if (Array.isArray(b)) {
    assert.equal(a.length, b.length, key)
    b.forEach((v, i) => compare(a[i], v, key + '.' + i))
  } else if (b && typeof b === 'object') {
    assert.deepEqual(Object.keys(a).sort(), Object.keys(b).sort(), key)
    for (const k of Object.keys(b)) compare(a[k], b[k], key + '.' + k)
  } else assert.equal(a, b, key)
}
for (let i = 0; i < rows.length; i++) {
  if (i >= native + cases.length) {
    assert.match(rows[i], /^error /)
    continue
  }
  const got = JSON.parse(rows[i])
  const p = cases[i < native ? i : i - native]
  ulp = length(p) * Number.EPSILON * 8
  const tag = 'case ' + i
  if (i >= native) assert.deepEqual(got.path, JSON.parse(JSON.stringify(p)), tag)
  else {
    // Automatically generated IDs hash floating point bytes. Explicit IDs
    // and all loaded IDs must match, even on a different math library.
    compare(
      { ...got.path, id: typeof p.id === 'string' && p.id.startsWith('p') ? p.id : got.path.id },
      p,
      tag,
    )
  }
  compare(flatten(got.path), flatten(p), tag + '.reload')
  wasm.reset()
  const loaded = wasm.load(JSON.stringify(p))
  assert.deepEqual(JSON.parse(wasm.save(loaded)), JSON.parse(JSON.stringify(p)), tag)
  const mesh = wasm.samples(loaded)
  const w = []
  for (let i = 2; i < mesh.length;) {
    const n = mesh[i++]
    const row = []
    for (let j = 0; j < n; j++) row.push([mesh[i++], mesh[i++]])
    w.push(row)
  }
  const ref = flatten(p)
  for (const result of [got.mesh, w]) {
    assert.equal(result.length, ref.length, tag)
    for (const [j, v] of ref.entries()) {
      // Intersect length partitions. Distance is convex on each resulting
      // straight interval, so checking both sets of ends bounds the interior.
      const strips = [v, result[j]].map((points) => {
        const steps = [0]
        for (let k = 1; k < points.length; k++) {
          steps.push(steps.at(-1) + Math.hypot(...points[k].map((x, d) => x - points[k - 1][d])))
        }
        const total = steps.at(-1) || 1
        let cursor = 1
        const stops = steps.map((x) => x / total)
        return {
          stops,
          at(t) {
            while (cursor < stops.length - 1 && stops[cursor] < t) cursor++
            const a = stops[cursor - 1], b = stops[cursor], u = (t - a) / (b - a || 1)
            return points[cursor - 1].map((x, d) => x * (1 - u) + u * points[cursor][d])
          },
        }
      })
      for (const t of strips.flatMap((s) => s.stops).sort((a, b) => a - b)) {
        const [a, b] = strips.map((s) => s.at(t))
        const gap = Math.hypot(a[0] - b[0], a[1] - b[1])
        meshError = Math.max(meshError, gap)
        assert.ok(gap <= .08, tag + ' mesh error ' + gap)
      }
    }
  }
  compare(got.length, length(p), tag + '.length')
  compare(
    got.bounds,
    Object.values(bounds(group([p], { scale: 2, translate: [7, 5], rotate: 35 }), true)),
    tag + '.bounds',
  )
  for (const [j, t] of [0, .125, .53, 1].entries()) {
    const hit = along(p, t)
    compare(got.along[j].slice(0, 4), [...hit.point, ...hit.direction], tag + '.along' + j)
    compare(got.along[j][4], hit.angle, tag + '.angle')
  }
}
console.log({ native, loaded: cases.length, rejected: bad.length, meshError, maxScaledError: max })
wasm.reset()
const saved = wasm.path(wasm.circle([0, 0], 40, 90), { id: '7' })
const parts = wasm.split(saved, [0, 0, .5, .5, 1])
const restored = wasm.join(parts.map((p) => wasm.join(wasm.split(p, [.5, .5]))))
assert.deepEqual(JSON.parse(wasm.save(restored)), JSON.parse(wasm.save(saved)))
assert.equal(JSON.parse(wasm.save(restored)).id, '7')
const byNumber = wasm.path(saved, { id: 7 })
assert.equal(JSON.parse(wasm.save(byNumber)).id, 7)
const errors = [
  (api) => api.split(api.circle([0, 0], 5), [.5, .49]),
  (api) => api.split(api.circle([0, 0], 5), [1.1]),
  (api) => api.split(api.circle([0, 0], 5), 0),
  (api) => api.split(api.circle([0, 0], 5), 65537),
  (api) => api.trim(api.point([0, 0]), .4, .1),
  (api) => api.between(api.point([0, 0]), api.point([1, 1]), NaN),
  (api) => api.join([]),
  (api) => api.join([api.point([0, 0]), api.point([1, 1])]),
  (api) => api.point([0, 0], -1),
  (api) => api.arc([0, 0], 3, 0, 1e10),
  (api) => api.circle([1, 1], -1),
  (api) => api.path(api.point([0, 0]), { id: Number.MAX_SAFE_INTEGER + 1 }),
  (api) => api.line([0, 0], [NaN, 1]),
  (api) => api.along(api.point([0, 0]), 2),
  (api) => api.ink(api.point([0, 0]), { width: -2, stroke: '#112233' }),
  (api) => api.samples(api.circle([0, 0], 2), 0),
  (api) => api.samples(api.circle([0, 0], 2), 1e20),
]
for (
  const api of [wasm, {
    split,
    circle,
    trim,
    point,
    between,
    join,
    arc,
    path,
    line,
    along,
    ink,
    samples: flatten,
  }]
) {
  for (const bad of errors) assert.throws(() => bad(api), RangeError)
}
console.log('Nested Wasm join and ' + errors.length + ' common failure cases passed')
