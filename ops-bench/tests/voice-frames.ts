import { feed, packets, port, processor } from './fixtures/worklet.ts'

function check(ok: boolean, why: string) {
  if (!ok) throw Error(why)
}
const capture = processor()
const turn = new Float32Array(128)
turn.set([2, -3, NaN, 0.25])
for (let i = 0; i < 3; i++) check(feed(capture, turn), 'stopped before flush')
const first = packets[0]
if (!(first instanceof ArrayBuffer) || first.byteLength !== 1280) throw Error('wrong block size')
const samples = new DataView(first)
for (const offset of [0, 128, 256]) {
  for (const [i, expected] of [1, -1, 0, 0.25].entries()) {
    check(samples.getFloat32((offset + i) * 4, true) === expected, 'wrong f32le sample')
  }
}
port.onmessage({ data: 'finish' })
const tail = packets[1]
check(tail instanceof ArrayBuffer && tail.byteLength === 64 * 4, 'lost or padded tail')
check(packets.length === 3 && packets[2] === 'finished', 'finish out of order')
check(!feed(capture, turn), 'captured after finish')

const pressure = processor()
const block = new Float32Array(320)
for (let i = 0; i < 16; i++) check(feed(pressure, block), 'overflow before capacity')
port.onmessage({ data: 'sent' })
check(feed(pressure, block), 'credit was lost')
check(!feed(pressure, block), 'unbounded capture')
port.onmessage({ data: 'finish' })
check(packets.length === 18 && packets.at(-1) === 'overflow', 'overflow treated as success')
