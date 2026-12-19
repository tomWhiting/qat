import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { combine, track } from '../web/voice.mjs'
import test from 'node:test'
import { approach, division, landings, scrollIntent, travel } from '../web/travel.mjs'
const { instance: { exports: viewport } } = await WebAssembly.instantiate(
  readFileSync(
    new URL('../target/wasm32-unknown-unknown/release/lorien_web.wasm', import.meta.url),
  ),
)
const wheelLanding = landings(viewport)

test('reversal starts with the current position and velocity and respects the bounds', () => {
  const t = travel([0, 1, 0], [0, 0, -1])
  t.to([1, 1, -1], 0, 1000)
  t.advance(499.99)
  const from = t.values.slice()
  t.advance(500)
  const mid = t.values.slice()
  assert.deepEqual(mid, [.5, 1, -.5])
  const forward = mid[0] - from[0]
  t.to([0, 1, 0], 500, 1000)
  t.advance(500)
  assert.deepEqual(t.values, mid)
  t.advance(500.01)
  const after = t.values[0] - mid[0]
  assert(Math.abs(after - forward) < 1e-9 && after > 0)
  for (let when = 501; when <= 1300; when++) {
    t.advance(when)
    assert(t.values[0] >= 0 && t.values[0] <= 1)
    assert.equal(t.values[1], 1)
    assert(t.values[2] >= -1 && t.values[2] <= 0)
  }
  assert.deepEqual(t.values, [0, 1, 0])
  assert.equal(t.moving, false)
  assert.equal(t.advance(1500), false)
  t.to([1, 1, 1], 1600, 0)
  assert.deepEqual(t.values, [1, 1, 1])
})

test('a roll can advance a little, reverse at the limit and stop at the origin', () => {
  const scroll = scrollIntent()
  assert.deepEqual([6, 18, -16, 2000, -10, -250, -12].map(scroll), [.03, .12, .04, 1, .95, 0, -.06])
})

test('a landing spends no input from the flight, and a tiny recoil stays put', () => {
  const take = wheelLanding(1, 0, 20)
  for (let t = 10; t <= 400; t += 10) assert.equal(take(20, t, true), 0)
  for (let t = 410; t <= 440; t += 10) assert.equal(take(20, t, false), 0)
  assert.equal(take(20, 450, false), 20)
  const back = wheelLanding(-1, 0, 50)
  assert.equal(back(1, 7, true), 0)
  assert.equal(back(-40, 14, true), 0)
  assert.equal(back(60, 21, true), 60)
})

test('a fresh swipe works after a pause, a dying tail or an explicit cancellation', () => {
  const more = wheelLanding(1, 0, 90)
  for (let t = 10; t <= 450; t += 10) assert.equal(more(Math.max(1, 90 - t * .3), t, t < 220), 0)
  assert.equal(more(120, 500, false), 120)
  const rest = wheelLanding(-1, 0, 90)
  assert.equal(rest(-24, 250, false), -24)
  const cancelled = wheelLanding(-1, 0, 64, true)
  assert.equal(cancelled(-32, 16, false), 0)
  assert.equal(cancelled(-120, 40, false), -120)
})

test('the approach releases the aimed point gently on either axis', () => {
  const w = 800, h = 610
  for (const stacked of [true, false]) {
    for (const shift of [-.27, .23]) {
      const aim = { x: .5 - (stacked ? 0 : shift), y: .5 - (stacked ? shift : 0), shift }
      const span = stacked ? h : w
      const start = span * (.5 - shift)
      const centre = (t) => {
        const p = approach(t, aim, w, h, stacked)
        assert(p.scale >= 1 && p.scale <= 1.241)
        return (start + shift * span * t) * p.scale + (stacked ? p.dy : p.dx)
      }
      assert.equal(approach(0, aim, w, h, stacked), null)
      assert.equal(approach(1, aim, w, h, stacked), null)
      assert(Math.abs(centre(.1) - start) < .02 * span * Math.abs(shift))
      let previous = start
      for (let k = 1; k < 100; k++) {
        const next = centre(k / 100)
        assert((next - previous) * shift > 0 && (span / 2 - next) * shift > 0)
        previous = next
      }
    }
  }
})

test('the onset stays on one curve while its line bends beneath it', () => {
  const aim = { x: .71, y: .42, ax: .71, ay: .42 }
  for (const point of [[700, 400], [330, 120], [-400, 300]]) {
    const { dx, dy, scale } = approach(.5, aim, 1000, 600, false, point)
    assert(Math.abs(scale * point[0] + dx - 515) < 1e-8)
    assert(Math.abs(scale * point[1] + dy - 276) < 1e-8)
  }
})

const notes = [{ step: 0, time: .2 }, { step: 2, time: .5 }, { step: 5, time: .8 }]
test('each mark measures the same PCM that plays', () => {
  const a = track(192)
  assert(a.change(0, notes))
  const pcm = a.wave.slice()
  assert(!a.change(0, notes))
  for (let i = 0; i < 192; i++) {
    const peak = Math.max(...pcm.subarray(i * 500, i * 500 + 500).map(Math.abs))
    assert.equal(a.peaks[i], peak)
  }
  assert(a.change(0, [{ step: 0, time: .3 }, ...notes.slice(1)]))
  assert.notDeepEqual(a.wave, pcm)
  assert(a.change(0, notes))
  assert.deepEqual(a.wave, pcm)
})

test('Wasm keeps the old view on refusal, including mixed audio profile', async () => {
  const bin = readFileSync(
    new URL('../target/wasm32-unknown-unknown/release/lorien_web.wasm', import.meta.url),
  )
  const { instance: { exports: g } } = await WebAssembly.instantiate(bin)
  assert.equal(g.lorien_anchor(0, 0), 0)
  assert.equal(g.lorien_nearest(1, 0, 0), -1)
  for (const ends of [[-6, 0, 5, 0], [5, 0, -6, 0]]) {
    assert.equal(g.lorien_distance(4.999999999999999, 0, ...ends), 0)
    assert.equal(g.lorien_distance(5, 0, ...ends), 0)
  }
  assert.equal(g.lorien_distance(-1e-15, 0, -100, 0, 0, 0), Infinity)
  assert.equal(g.lorien_distance(2 ** -670, 0, 0, 0, 2 ** -460, 0), 0)
  assert.equal(g.lorien_distance(2 ** -670, 0, 2 ** -460, 0, 0, 0), Infinity)
  const n = g.lorien_count()
  const pose = [1280, 720, .55, .35, 1, 0, 1, .56, 0, 0, 0]
  const address = g.lorien_pose(...pose)
  const row = new Float64Array(g.memory.buffer, address, 6 * n)
  const before = row.slice()
  const widths = new Float64Array(g.memory.buffer, g.lorien_profile(), n)
  for (let i = 0; i < n; i++) assert.equal(widths[i], row[2 * i] / 1280)
  const a = track(n - 1), b = track(n - 1)
  a.change(0, notes)
  b.change(1, notes)
  const stereo = new Float32Array(a.wave.length)
  combine(stereo, a.wave, b.wave, widths)
  for (let i = 0; i < stereo.length; i += 137) {
    const x = i / stereo.length
    const w = .55 + (.35 - .55) * (2 * x - 1) ** 2
    const reference = a.wave[i] * Math.sqrt(w) + b.wave[i] * Math.sqrt(1 - w)
    assert(Math.abs(stereo[i] - reference) < .000004)
  }
  for (let i = 0; i < 8; i++) {
    const bad = pose.slice()
    bad[i] = NaN
    assert.equal(g.lorien_pose(...bad), 0)
    assert.deepEqual(row, before)
  }
  assert.equal(g.lorien_anchor(1, 1.001), 0)
  assert.equal(g.lorien_anchor(-1, 0), 0)
  assert.equal(g.lorien_nearest(1, Infinity, 0), -1)
  assert.equal(g.lorien_margin(320, 640, 0, 0, 0, NaN, 0), 0)
  const profile = widths.slice()
  assert(g.lorien_pose(...pose.slice(0, 5), 1, 1, .56, 0, 0, 0))
  assert.deepEqual(widths, profile)
})

test('the same simultaneous gestures play backwards to the very same vertices', async () => {
  const { instance: { exports: g } } = await WebAssembly.instantiate(
    readFileSync(
      new URL('../target/wasm32-unknown-unknown/release/lorien_web.wasm', import.meta.url),
    ),
  )
  function pose(w, h, t) {
    const p = g.lorien_pose(
      w,
      h,
      .3 + .4 * t,
      .7 - .4 * t,
      Math.min(1, t * 3),
      Math.max(0, (t - 1 / 3) * 1.5),
      t,
      .65,
      Number(w < h),
      Math.max(0, t * 3 - 2),
      .683,
    )
    assert(p)
    const pts = new Float64Array(g.memory.buffer, p, g.lorien_count() * 6)
    assert(pts.every(Number.isFinite))
    return pts.slice()
  }
  for (const [w, h] of [[320, 449], [844, 290], [1140, 610], [1920, 925], [3840, 2160]]) {
    const frames = Array.from({ length: 129 }, (_, i) => pose(w, h, i / 128))
    for (let i = 128; i >= 0; --i) assert.deepEqual(pose(w, h, i / 128), frames[i])
  }
})

test('an onset on the return beat sounds exactly like beat zero', () => {
  const { wave, change } = track(192)
  change(0, [{ step: 4, time: 0 }])
  const expected = wave.slice()
  for (const time of [1, .9999999]) {
    change(0, [{ step: 4, time }])
    assert(wave.every((v, i) => v === expected[i]), 'lost the returning beat at ' + time)
  }
})

test('stacked voices retain headroom with all six notes on one beat', () => {
  const a = track(192), b = track(192)
  const chord = Array(3).fill({ time: 0, step: 4 })
  a.change(0, chord)
  b.change(1, chord)
  const out = new Float32Array(a.wave.length)
  combine(out, a.wave, b.wave, [.5, .5])
  assert(out.every((v) => Math.abs(v) <= 1))
})

test('the three source envelopes measure the sounding notes, including wrap and silence', () => {
  const all = track(192)
  const score = notes.map((note, i) => ({ ...note, level: [.5, 0, 1][i] }))
  all.change(1, score)
  const sum = new Float32Array(all.wave.length)
  for (let j = 0; j < 3; j++) {
    const solo = track(192)
    solo.change(1, score.map((n, k) => k === j ? n : { ...n, level: 0 }))
    if (j === 1) assert(solo.wave.every((x) => x === 0))
    for (let i = 0; i < sum.length; i++) sum[i] += solo.wave[i]
    const row = all.sources[j], bin = sum.length / row.length
    for (let i = 0; i < row.length; i++) {
      const peak = Math.max(...solo.wave.subarray(i * bin, (i + 1) * bin).map(Math.abs))
      assert.equal(row[i], peak)
    }
  }
  assert.deepEqual(sum, all.wave)
  assert(all.sources[2][0] > 0)
  assert(all.change(1, notes))
  assert(!all.change(1, notes))
})

test('the chosen row gathers before dividing, without losing its extent', () => {
  for (let i = 0; i <= 100; i++) {
    const [gather, spread] = division(i / 100)
    assert.ok(gather >= 0 && gather <= 1 && spread >= 0 && spread <= 1)
    assert.ok(spread === 0 || gather === 1)
    const reverse = division(1 - i / 100)
    assert.ok(Math.abs(1 - reverse[1] - gather) < 1e-14)
    assert.ok(Math.abs(1 - reverse[0] - spread) < 1e-14)
  }
  assert.deepEqual(division(.5), [1, 0])
})

test('Station carries activity from the dot to the console and back through the same join', async () => {
  const { instance: { exports: g } } = await WebAssembly.instantiate(
    readFileSync('target/wasm32-unknown-unknown/release/lorien_web.wasm'),
  )
  const sample = (progress) => {
    const ptr = g.lorien_station(progress)
    assert.ok(ptr)
    return [...new Float64Array(g.memory.buffer, ptr, 30)]
  }
  const frames = Array.from({ length: 129 }, (_, i) => sample(i / 128))
  assert.deepEqual(frames[0].slice(0, 6), [.5, .5, 1, .5, .5, 0])
  assert.deepEqual(frames[64].slice(0, 6), [.14, .5, 1, .49, .2, 1])
  assert.deepEqual(frames[64].slice(21), [.83, .2, 1, .83, .5, 1, .83, .8, 1])
  assert.deepEqual(frames[128].slice(21), [.83, .1, 1, .83, .224, 1, .83, .348, 1])
  assert.equal(frames[96][12], .385)
  assert.ok(Math.abs(frames[96][13] - .3525) < Number.EPSILON)
  assert.equal(frames[96][14], .5)
  for (let i = 0; i <= 64; i++) {
    for (let j = 3; j <= 9; j += 3) {
      assert.deepEqual(frames[i].slice(j + 9, j + 12), [...frames[i].slice(j, j + 2), 0])
    }
  }
  const last = g.lorien_station(1)
  assert.equal(g.lorien_station(NaN), 0)
  assert.deepEqual([...new Float64Array(g.memory.buffer, last, 30)], frames[128])
  for (let i = 128; i >= 0; i--) assert.deepEqual(sample(i / 128), frames[i])
})

test('Station captures only visible subjects in its own accepted Wasm frame', async () => {
  const wasm = await WebAssembly.compile(
    readFileSync('target/wasm32-unknown-unknown/release/lorien_web.wasm'),
  )
  const { exports: g } = await WebAssembly.instantiate(wasm)
  const { exports: other } = await WebAssembly.instantiate(wasm)
  const press = g.lorien_station_press, release = g.lorien_station_release
  assert.equal(press(0), 0)
  g.lorien_station(0)
  assert.equal(press(8), 0)
  g.lorien_station(.5)
  assert.equal(press(8), 1)
  assert.equal(other.lorien_station_release(8), 0)
  assert.equal(g.lorien_station(NaN), 0)
  g.lorien_station(1)
  assert.equal(release(8), 1)
  assert.equal(release(8), 0)
  press(8)
  assert.equal(release(9), 0)
  assert.equal(release(8), 0)
  press(8)
  assert.equal(press(256), 0)
  assert.equal(release(8), 0)
  press(8)
  g.lorien_station_cancel()
  assert.equal(release(8), 0)
  press(8)
  g.lorien_station(0)
  g.lorien_station(.5)
  assert.equal(release(8), 0)
})

test('superseded, malformed and firmly held wheel streams stay put', () => {
  const first = wheelLanding(1, 0, 32)
  const next = wheelLanding(1, 10, 32)
  assert.equal(first(-30, 15, false), 0)
  assert.equal(next(NaN, 20, false), 0)
  assert.equal(next(-30, 5, false), 0)
  assert.equal(next(-30, 15, false), -30)
  const held = landings(viewport, 0, 1)(1, 0, 32)
  assert.equal(held(500, 500, false), 0)
  assert.equal(held(-500, 600, false), 0)
})
