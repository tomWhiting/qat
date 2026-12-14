// Exercise the actual processor with a synchronous message sink. The
// browser caller separately drives the module on Chrome's audio thread.
export {}
const packets: (ArrayBuffer | string)[] = []
const port = {
  onmessage: (_event: { data: string }) => {},
  postMessage(value: ArrayBuffer | string) {
    packets.push(value)
  },
}
type Processor = { process(input: Float32Array[][]): boolean }
let Frames: new () => Processor
Object.assign(globalThis, {
  AudioWorkletProcessor: class {
    port = port
  },
  registerProcessor(name: string, ctor: typeof Frames) {
    if (name !== 'voice-frames') throw Error('Unexpected processor')
    Frames = ctor
  },
})
await import('../ui/voice-frames.ts')

function check(ok: boolean, why: string) {
  if (!ok) throw Error(why)
}
function feed(processor: Processor, block: Float32Array) {
  return processor.process([[block]])
}
const capture = new Frames!()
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

packets.length = 0
const pressure = new Frames!()
const block = new Float32Array(320)
for (let i = 0; i < 16; i++) check(feed(pressure, block), 'overflow before capacity')
port.onmessage({ data: 'sent' })
check(feed(pressure, block), 'credit was lost')
check(!feed(pressure, block), 'unbounded capture')
port.onmessage({ data: 'finish' })
check(packets.length === 18 && packets.at(-1) === 'overflow', 'overflow treated as success')
