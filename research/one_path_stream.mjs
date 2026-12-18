// From repository root, node research/one_path_stream.mjs. Peak RSS uses macOS time.
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
import * as w from '../ops-bench/examples/atoms/bend/bridge.mjs'

const [task, mode] = process.argv.slice(2)
const median = (v) => [...v].sort((a, b) => a - b)[Math.floor((v.length - 1) / 2)]
if (!task) {
  for (const name of ['positions', 'bends', 'native']) {
    const results = { scalar: [], batch: [] }
    if (name === 'native') results.small = []
    const order = name === 'native'
      ? ['scalar', 'batch', 'small', 'small', 'scalar', 'batch', 'batch', 'small', 'scalar']
      : ['scalar', 'batch', 'batch', 'scalar', 'scalar', 'batch']
    let expected
    for (const m of order) {
      const command = name === 'native'
        ? ['ops-bench/examples/atoms/bend/core/target/release/timing', '10000', m]
        : [process.execPath, fileURLToPath(import.meta.url), name, m]
      const r = spawnSync('/usr/bin/time', ['-l', ...command], { encoding: 'utf8', timeout: 60000 })
      if (r.status !== 0) throw Error(r.stderr || r.error)
      const words = r.stdout.trim().split(/\s+/)
      const record = name === 'native'
        ? { ms: +words[3], p90: +words[6], sum: +words[9] }
        : JSON.parse(r.stdout)
      assert.ok([record.ms, record.p90, record.sum].every(Number.isFinite))
      record.peakMiB = Number(r.stderr.match(/(\d+)\s+maximum resident set size/)[1]) / 2 ** 20
      expected ??= record.sum
      assert.equal(record.sum, expected)
      console.log(name, m, JSON.stringify(record))
      results[m].push(record)
    }
    for (const [kind, records] of Object.entries(results)) {
      const times = records.map((r) => r.ms)
      console.log(
        name,
        kind,
        'median, low, high, p90, peak MiB',
        median(times),
        Math.min(...times),
        Math.max(...times),
        median(records.map((r) => r.p90)),
        median(records.map((r) => r.peakMiB)),
      )
    }
  }
} else {
  assert.ok(['positions', 'bends'].includes(task) && ['batch', 'scalar'].includes(mode))
  await w.init(
    readFileSync(
      new URL(
        '../ops-bench/examples/atoms/bend/core/target/wasm32-unknown-unknown/release/one_path.wasm',
        import.meta.url,
      ),
    ),
  )
  const n = 10000, size = 1000
  const batch = mode === 'batch'
  const positions = () => {
    const p = w.path(Array.from({ length: 65 }, (_, i) => [20 * i, 70 * Math.sin(i * .29)]), {
      smooth: true,
    })
    const fractions = Float64Array.from({ length: n }, (_, i) => i / (n - 1))
    const out = new Float64Array(n * 4)
    return () => {
      if (batch) w.alongMany(p, fractions, 1, out)
      else {for (let i = 0; i < n; i++) {
          const { point, direction } = w.along(p, fractions[i])
          out[4 * i] = point[0]
          out[4 * i + 1] = point[1]
          out[4 * i + 2] = direction[0]
          out[4 * i + 3] = direction[1]
        }}
      let sum = 0
      for (let i = 0; i < out.length; i++) sum += out[i]
      return sum
    }
  }
  const bends = () => {
    const chunks = Array.from(
      { length: n / size },
      (_, j) =>
        Array.from({ length: size }, (_, k) => {
          const i = j * size + k, x = i % 100, y = Math.floor(i / 100)
          return [w.circle([x, y], 30 + i % 21, 90), w.line([x - 100, y], [x + 100, y]), .5]
        }),
    )
    const keep = w.mark(), out = batch ? new Float64Array(81920) : null
    return () => {
      let sum = 0
      for (const chunk of chunks) {
        if (batch) {
          const data = w.sampleBetween(chunk, 1, out)
          for (let i = 0; i < data.length; i += 2 + 2 * data[i + 1]) {
            sum += data[i + 2] + data[i + 1]
          }
        } else {
          w.reset(keep)
          for (const [a, b, t] of chunk) {
            const data = w.samples(w.between(a, b, t))
            sum += data[3] + data[2]
          }
        }
      }
      return sum
    }
  }
  const evalFrame = task === 'positions' ? positions() : bends()
  const times = []
  let sum
  for (let i = 0; i < 35; i++) {
    const start = performance.now()
    sum = evalFrame()
    const elapsed = performance.now() - start
    assert.ok(Number.isFinite(sum))
    if (i >= 5) times.push(elapsed)
  }
  times.sort((a, b) => a - b)
  console.log(JSON.stringify({ ms: median(times), p90: times[26], sum, bytes: w.reserved() }))
}
