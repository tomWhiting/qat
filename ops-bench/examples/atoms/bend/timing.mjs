import { readFileSync } from 'node:fs'
import * as wasm from './bridge.mjs'
import * as ts from './path.ts'
const [engine, value] = process.argv.slice(2)
const n = Number(value)
if (!['ts', 'wasm'].includes(engine) || ![1000, 10000].includes(n)) {
  throw Error('ts|wasm 1000|10000')
}
const crossing = engine === 'wasm'
if (crossing) {
  await wasm.init(
    readFileSync(
      new URL('./core/target/wasm32-unknown-unknown/release/one_path.wasm', import.meta.url),
    ),
  )
}
const impl = crossing ? wasm : ts
const pairs = Array.from({ length: n }, (_, i) => {
  const x = i % 100, y = Math.floor(i / 100)
  return [impl.circle([x, y], 30 + i % 21, 90), impl.line([x - 100, y], [x + 100, y])]
})
const keep = wasm.mark()
function frame() {
  let sum = 0
  for (let i = 0; i < n; i++) {
    if (crossing && i % 1000 === 0) wasm.reset(keep)
    const p = impl.between(pairs[i][0], pairs[i][1], .5)
    if (crossing) {
      const v = wasm.samples(p)
      sum += v[3] + v[2]
    } else {
      const v = ts.flatten(p)[0]
      sum += v[0][0] + v.length
    }
  }
  return sum
}
const samples = []
let sum
for (let i = 0; i < 35; i++) {
  const start = performance.now()
  sum = frame()
  if (i >= 5) samples.push(performance.now() - start)
}
samples.sort((a, b) => a - b)
console.log(
  engine,
  n,
  'median',
  samples[14],
  'ms p90',
  samples[26],
  'ms checksum',
  sum,
  'linear bytes',
  crossing ? wasm.reserved() : 0,
)
