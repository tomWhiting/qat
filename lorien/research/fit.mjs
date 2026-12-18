// Conservative reach of the highest pitch arm and its round tip. Estimate
// clearance at each vertex in a fully open pair with a 90 by 20 name.
// The same area may be stacked or side by side after a panel opens.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
const { instance: { exports: api } } = await WebAssembly.instantiate(
  readFileSync(
    new URL('../target/wasm32-unknown-unknown/release/lorien_web.wasm', import.meta.url),
  ),
)
const N = api.lorien_count()
for (
  const [w, h] of [
    [320, 449],
    [390, 710],
    [1040, 554],
    [320, 242],
    [844, 290],
    [1920, 925],
    [1280, 662],
    [800, 520],
    [480, 685],
    [640, 375],
    [740, 635],
    [640, 810],
    [932, 308],
    [320, 368],
    [390, 362],
  ]
) {
  const tall = w < h + 120
  let witness
  let collisions = 0, worst = 1e9, contact = 1e9
  for (const middle of [.3, .54, .7]) {
    for (const ends of [.3, .385, .7]) {
      for (let i = 0; i <= 20; i++) {
        const addr = api.lorien_pose(w, h, middle, ends, 1, 0, i / 20, i / 20, Number(tall), 0, 0)
        if (!addr) throw Error('rejected')
        const a = new Float64Array(api.memory.buffer, addr, N * 6)
        for (let s = 0; s < 2; s++) {
          const x = a[2 * Math.min(N - 1, Math.round(24 * (N - 1) / h))]
          const cx = tall ? w / 2 : (x + w * s) / 2,
            cy = tall
              ? s * middle * h + Math.min((s ? 1 - middle : middle) * h * .165, 28)
              : Math.min(h * .1, 28)
          let min = 1e9, dist = 0
          for (let j = 0; j < N; j++) {
            const k = ((s + 1) * N + j) * 2, x = a[k], y = a[k + 1]
            if (j) {
              dist += Math.hypot(x - a[k - 2], y - a[k - 1])
            }
            const idx = 2 * Math.round((N - 1) * (tall ? x / w : y / h))
            const d = (tall ? y - a[idx + 1] : x - a[idx]) * (s ? 1 : -1)
            const gap = Math.min(
              d,
              x,
              y,
              w - x,
              h - y,
              Math.hypot(Math.max(Math.abs(cx - x) - 45, 0), Math.max(Math.abs(cy - y) - 10, 0)),
            )
            min = Math.min(min, gap)
          }
          contact = Math.min(contact, min)
          const lee =
            Math.min(68, Math.min(w, h) * .15) * Math.min(1.45, Math.max(.12, dist / 900)) * .88 +
            10
          if (min < lee) collisions++
          if (min - lee < worst) witness = [s, middle, ends, i, Math.floor(dist)]
          worst = Math.min(worst, min - lee)
        }
      }
    }
  }
  assert.equal(collisions, 0, 'crowding at ' + w + ' by ' + h + ' ' + witness + ' gap ' + worst)
  console.log(
    w,
    h,
    'potential contacts',
    collisions,
    'worst px',
    Math.round(worst),
    'bare minimum',
    Math.round(contact),
    witness,
  )
}
