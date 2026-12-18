// Compare closest points with an exhaustive walk, then time the same lookups.
// Optional arguments are earlier Wasm builds to measure alongside the current one.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

function direct(row, x, y) {
  let best = Infinity
  for (let i = 2; i < row.length; i += 2) {
    const u = x - row[i - 2], v = y - row[i - 1]
    const dx = row[i] - row[i - 2], dy = row[i + 1] - row[i - 1]
    const d = dx * dx + dy * dy
    const t = d ? Math.max(0, Math.min(1, (u * dx + v * dy) / d)) : 0
    best = Math.min(best, Math.hypot(u - t * dx, v - t * dy))
  }
  return best
}

const builds = []
for (
  const file of [...process.argv.slice(2), 'target/wasm32-unknown-unknown/release/lorien_web.wasm']
) {
  const bytes = readFileSync(file)
  const { instance: { exports: g } } = await WebAssembly.instantiate(bytes)
  builds.push({ g, file, bytes: bytes.length })
}

const poses = [
  [1440, 800, 0, 1, 0],
  [390, 740, -.5, .5, 0],
  [1440, 800, -1, 0, 1],
]
for (const [width, height, entry, curl, detail] of poses) {
  const queries = Array.from({ length: 300 }, (_, i) => [i * 73 % width, i * 47 % height])
  for (const build of builds) {
    const { g } = build
    const base = g.lorien_pose(
      width,
      height,
      .54,
      .385,
      1,
      entry,
      curl,
      0,
      Number(width < height),
      detail,
      .5,
    )
    assert(base)
    build.memory ??= g.memory.buffer
    const { memory } = build
    const n = g.lorien_count()
    const row = new Float64Array(memory, base + 16 * n, 2 * n)
    let worst = 0
    for (const [x, y] of queries) {
      const address = g.lorien_nearest(1, x, y)
      const anchor = g.lorien_anchor(1, address)
      assert(anchor)
      const [u, v] = new Float64Array(memory, anchor, 2)
      worst = Math.max(worst, Math.abs(Math.hypot(u - x, v - y) - direct(row, x, y)))
    }
    assert(worst < 1e-9)
    build.worst = worst
    build.times = []
  }
  for (let trial = 0; trial <= 7; trial++) {
    for (const { g, times, memory } of builds) {
      let sum = 0
      const start = performance.now()
      for (let j = 0; j < 50; j++) for (const [x, y] of queries) sum += g.lorien_nearest(1, x, y)
      const elapsed = performance.now() - start
      assert(Number.isFinite(sum))
      assert.equal(memory, g.memory.buffer)
      if (trial) times.push(elapsed * 1000 / (50 * queries.length))
    }
    builds.reverse()
  }
  for (const { file, bytes, memory, worst, times } of builds) {
    console.log({
      width,
      entry,
      file,
      bytes,
      memory: memory.byteLength,
      worst,
      medianUs: times.sort((a, b) => a - b)[3],
    })
  }
}
