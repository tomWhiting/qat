// Cluster all three notes on each voice, including opposite sides of a seam.
// Report centre reach separately from the stricter 44px disc clearance.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { fit, separate } from '../web/gesture.mjs'
const { instance: { exports: a } } = await WebAssembly.instantiate(
  readFileSync(
    new URL('../target/wasm32-unknown-unknown/release/lorien_web.wasm', import.meta.url),
  ),
)
const n = a.lorien_count()
function anchor(i, t) {
  const [x, y, dx, dy] = new Float64Array(a.memory.buffer, a.lorien_anchor(i, t), 4)
  return { x, y, dx, dy }
}
for (const [w, h] of [[1140, 615], [390, 710], [320, 449], [844, 290], [320, 242]]) {
  let frames = 0, min = Infinity, overlaps = 0, raw = 0, edge = 0, short = 0
  const tall = w < h + 120
  for (const mid of [.3, .54, .7]) {
    for (const bend of [.3, .385, .7]) {
      for (const c of [0, .5, .95, 1]) {
        const ptr = a.lorien_pose(w, h, mid, bend, 1, 0, c, c, Number(tall), 0, 0)
        assert(ptr)
        const lane = new Float64Array(a.memory.buffer, ptr, 2 * n)
        const hub = anchor(0, .5)
        const fixed = [[hub.x, hub.y, 0, 36]]
        for (const i of [0, 1]) {
          const k = (i ? 11 : 1) * (n - 1) / 6
          const q = lane[tall ? n : Math.round((n - 1) * 24 / h) * 2]
          const extent = i ? (tall ? h : w) - q : q
          fixed.push([lane[k], lane[k + 1], 0, 30], [
            tall ? w * .5 : q * .5 + i * w * .5,
            tall ? i * (h - extent) + Math.min(extent * .165, 28) : Math.min(h * .1, 28),
            39,
            29,
          ])
        }
        for (let j = 0; j <= 50; j++) {
          for (const d of [0, .01, .03, .05, .1]) {
            const pins = []
            for (const i of [1, 2]) {
              const group = [j / 50, (j / 50 + d) % 1, (j / 50 + 2 * d) % 1].map((t) =>
                anchor(i, t)
              )
              separate(group, 1)
              pins.push(...group)
            }
            const nearest = () => {
              let dist = Infinity
              for (const [k, p] of pins.entries()) {
                for (const q of pins.slice(k + 1)) {
                  dist = Math.min(dist, Math.hypot(p.u - q.u, p.v - q.v))
                }
                for (const [x, y, half] of fixed) {
                  dist = Math.min(dist, Math.hypot(Math.max(0, Math.abs(p.u - x) - half), p.v - y))
                }
              }
              return dist
            }
            if (nearest() < 22) {
              raw++
            }
            fit(pins, w, h, fixed)
            const dist = nearest()
            if (dist < 22) overlaps++
            if (dist < 44) {
              short++
            }
            if (pins.some((p) => Math.min(p.u, p.v, w - p.u, h - p.v) < 13.99)) edge++
            min = Math.min(min, dist)
            frames++
          }
        }
      }
    }
  }
  console.log(w, h, { frames, raw, overlaps, edge, min, short })
  assert.equal(edge, 0)
  assert.equal(overlaps, 0)
}
