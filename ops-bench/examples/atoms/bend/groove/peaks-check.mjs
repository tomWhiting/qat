import assert from 'node:assert/strict'
import { lens, peaks } from './peaks.mjs'
import { render, score } from '../../field/sounds.ts'
function reference(pcm, a, b) {
  let high = 0
  for (let i = a; i < b; i++) high = Math.max(high, Math.abs(pcm[i]))
  return high
}
let most = 0, deep = 0
function check(clips) {
  const { left, right } = render(clips)
  let start = 0
  const sources = []
  for (const clip of clips) {
    const end = start + (clip.end - clip.start) * clip.repeats
    const visit = peaks(left, right, start, end)
    const count = end - start
    // At each power of two, group leaves back into their original
    // windows and compare against an independent scan of the audio.
    for (let n = 1; n <= 1024; n *= 2) {
      const split = []
      visit(n, (i) => (i - start) / count, (x, l, r, a, b) => split.push([a, b, l, r, x]))
      let cursor = start
      for (const [a, b] of split) {
        assert.equal(cursor, a)
        assert.ok(b > a)
        cursor = b
      }
      assert.equal(cursor, end)
      for (const j of [2, 3]) {
        const pcm = j === 2 ? left : right
        assert.equal(Math.max(...split.map((p) => p[j])), reference(pcm, start, end))
      }
    }
    sources.push(visit)
    start = end
  }
  assert.equal(start, left.length)
  for (const focal of [-1, 0, 1, 2, 3]) {
    const starts = [0], xs = [0]
    for (const c of clips) {
      const n = (c.end - c.start) * c.repeats
      starts.push(starts.at(-1) + n)
      const f = clips[focal]
      const width = !f
        ? n / left.length
        : c === f
        ? .78
        : .22 * n / (left.length - (f.end - f.start) * f.repeats)
      xs.push(xs.at(-1) + width)
    }
    const fraction = (i) => {
      let j = 0
      while (j < 3 && i >= starts[j + 1]) j++
      return Math.min(
        1,
        xs[j] + (xs[j + 1] - xs[j]) * (i - starts[j]) / (starts[j + 1] - starts[j]),
      )
    }
    for (
      const i of [
        ...starts,
        ...starts.slice(1).map((s) => s - 1),
        ...Array.from({ length: 12 }, (_, j) => Math.floor(left.length * (j + .5) / 12)),
      ]
    ) {
      for (const power of [0, 1, 63, 511, 4095]) {
        const project = (k) => lens(fraction(k), fraction(i), power)
        assert.equal(project(i), fraction(i))
        for (const room of [192, 383, 510]) {
          let bars = 0, cursor = 0, prev = -1, seen = false
          for (const visit of sources) {
            visit(room, project, (x, l, r, a, b) => {
              assert.equal(cursor, a)
              assert.ok(b > a && x >= prev - 1e-10 && x <= 1 + 1e-10)
              prev = x
              cursor = b
              bars++
              if (i >= a && i < b && b - a === 1) {
                seen = true
                if (Math.abs(x - project(i)) < 1e-12) {
                  assert.ok(
                    Math.abs(l - Math.abs(left[i])) < 1e-10 &&
                      Math.abs(r - Math.abs(right[i])) < 1e-10,
                  )
                  deep++
                }
              }
            })
          }
          assert.equal(cursor, left.length)
          most = Math.max(most, bars)
          assert.ok(bars * 4 <= 4096)
          if (power === 4095 && room === 510 && i < left.length && focal === -1) {
            assert.ok(seen, 'sample ' + i)
          }
        }
      }
    }
  }
}
check(score(1))
check(score(0).reverse())
const values = Float32Array.from({ length: 4096 }, (_, i) => Math.sin(i * .2))
const visit = peaks(values, values, 0, 4096)
function layout(room) {
  const row = []
  visit(room, (i) => i / 4096, (x, l, r, a, b) => row.push([x, l, r, a, b]))
  return row
}
for (let n = 1; n <= 512; n *= 2) {
  const parent = layout(n), children = layout(n + 1e-7)
  assert.equal(children.length, 2 * parent.length)
  for (let i = 0; i < children.length; i++) {
    const p = parent[i >> 1], child = children[i]
    assert.equal(p[1], reference(values, p[3], p[4]))
    for (let j = 0; j < 3; j++) assert.ok(Math.abs(child[j] - p[j]) < 1e-10)
  }
}
for (const invalid of [0, -1, NaN, 1025, Infinity]) assert.throws(() => layout(invalid), RangeError)
assert.throws(() => peaks([], [], 1, 0), RangeError)
assert.ok(deep >= 100)
console.log(
  'Two scores, eight clips, eleven levels per channel. Largest visible count',
  most,
  'checked sample values',
  deep,
)
