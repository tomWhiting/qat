// Exercise the actual processor with a synchronous message sink. The
// browser caller separately drives the module on Chrome's audio thread.

export const packets: (ArrayBuffer | string)[] = []
export const port = {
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
await import('../../ui/voice-frames.ts')

export function processor() {
  packets.length = 0
  return new Frames()
}

export function feed(processor: Processor, block: Float32Array) {
  return processor.process([[block]])
}
