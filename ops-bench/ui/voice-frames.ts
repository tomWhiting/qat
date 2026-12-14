// AudioWorklet global scope. No output is written to the speakers.
export {}
declare class AudioWorkletProcessor {
  readonly port: MessagePort
}
declare function registerProcessor(name: string, processor: typeof AudioWorkletProcessor): void

class Frames extends AudioWorkletProcessor {
  #block = new DataView(new ArrayBuffer(320 * 4))
  #used = 0
  #credit = 16
  #done = false

  constructor() {
    super()
    this.port.onmessage = ({ data }) => {
      if (this.#done) return
      if (data === 'sent') this.#credit++
      if (data === 'finish') {
        if (this.#used && !this.#flush()) return
        this.#done = true
        this.port.postMessage('finished')
      }
    }
  }

  // Bound the queue even if the page stops servicing messages.
  #flush(): boolean {
    if (!this.#credit) {
      this.#done = true
      this.port.postMessage('overflow')
      return false
    }
    this.#credit--
    const buffer = this.#block.buffer
    const bytes = this.#used === buffer.byteLength ? buffer : buffer.slice(0, this.#used)
    this.port.postMessage(bytes, [bytes])
    this.#block = new DataView(new ArrayBuffer(320 * 4))
    this.#used = 0
    return true
  }

  process(inputs: Float32Array[][]): boolean {
    if (this.#done) return false
    const samples = inputs[0]?.[0]
    if (!samples) return true
    for (const sample of samples) {
      const clipped = Number.isFinite(sample) ? Math.max(-1, Math.min(1, sample)) : 0
      this.#block.setFloat32(this.#used, clipped, true)
      this.#used += 4
      if (this.#used === this.#block.byteLength && !this.#flush()) return false
    }
    return true
  }
}
registerProcessor('voice-frames', Frames)
