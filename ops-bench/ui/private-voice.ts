// Local Voicecore ears. Each attempt is bound to one field and one socket.
// No retry on shared routes, and no recognition via the browser on failure.
// Local diagnostics stay in this document. Never dispatch text or audio.
import { firstPartial } from './speech-timing.ts'

export const speechEvents = new EventTarget()
export type SessionReport = { model: string; runtime: string; latency?: number }
export type VoiceFinal = {
  text: string
  spans?: unknown
  audio_ms?: unknown
  infer_ms?: unknown
}

// A visual envelope, never a voice-activity or speaker decision.
export function inputLevel(data: ArrayBuffer): number {
  const view = new DataView(data)
  let peak = 0
  for (let at = 0; at + 4 <= data.byteLength; at += 4) {
    const n = view.getFloat32(at, true)
    if (Number.isFinite(n)) peak = Math.max(peak, Math.abs(n))
  }
  return Math.min(1, Math.sqrt(peak * 3))
}

export function privateVoice(
  port: string,
  text: (words: string) => void,
  started: () => void,
  ended: (message?: string) => void,
  evidence?: (final: VoiceFinal) => void,
  partial?: (text: string, accepted: (words: boolean) => void) => void,
  level?: (value: number) => void,
): { abort(): void; stop(): void } {
  if (!/^[1-9][0-9]{0,4}$/.test(port) || Number(port) > 65535) throw Error('Invalid ears port')
  const socket = new WebSocket('ws://127.0.0.1:' + port + '/v1/private/stream')
  // The walkthrough is the only caller that presents partial words.
  const timing = partial
    ? firstPartial((detail) => speechEvents.dispatchEvent(new CustomEvent('preview', { detail })))
    : undefined
  let phase: 'hello' | 'opening' | 'live' | 'flushing' | 'finishing' | 'closed' = 'hello'
  let media: MediaStream | undefined
  let context: AudioContext | undefined
  let capture: AudioWorkletNode | undefined
  let timer: number | undefined
  let speechEnd: number | undefined
  let session: SessionReport | undefined
  function report() {
    if (session) speechEvents.dispatchEvent(new CustomEvent('session', { detail: session }))
  }

  function release() {
    level?.(0)
    if (capture) {
      capture.port.close()
      capture.disconnect()
      capture = undefined
    }
    media?.getTracks().forEach((track) => track.stop())
    media = undefined
    if (context) void context.close()
    context = undefined
  }
  function close(message?: string) {
    if (phase === 'closed') return
    phase = 'closed'
    timing?.end()
    clearTimeout(timer)
    release()
    socket.close()
    ended(message)
  }
  function fail() {
    close('Local dictation interrupted · check Voicecore and microphone access')
  }
  function deadline(ms: number) {
    clearTimeout(timer)
    timer = globalThis.setTimeout(fail, ms)
  }
  function send(data: string | ArrayBuffer): boolean {
    if (socket.readyState !== WebSocket.OPEN || socket.bufferedAmount > 65536) {
      fail()
      return false
    }
    try {
      socket.send(data)
      return true
    } catch {
      fail()
      return false
    }
  }
  async function open() {
    phase = 'opening'
    deadline(30000)
    const stream = await navigator.mediaDevices.getUserMedia({
      audio: { channelCount: 1 },
      video: false,
    })
    // Permission may have arrived after a field switch or cancellation.
    if (phase !== 'opening') {
      stream.getTracks().forEach((track) => track.stop())
      return
    }
    media = stream
    for (const track of stream.getAudioTracks()) track.onended = fail
    const audio = new AudioContext({ sampleRate: 16000 })
    context = audio
    if (audio.sampleRate !== 16000) return fail()
    await Promise.all([audio.resume(), audio.audioWorklet.addModule('/ui/voice-frames.ts')])
    if (phase !== 'opening') return
    const node = new AudioWorkletNode(audio, 'voice-frames', {
      channelCount: 1,
      channelCountMode: 'explicit',
    })
    capture = node
    // Meter the same blocks we send. No second microphone, timer or retained PCM.
    let lastLevel = -Infinity
    node.onprocessorerror = fail
    node.port.onmessage = ({ data }) => {
      if (phase !== 'live' && phase !== 'flushing') return
      if (data instanceof ArrayBuffer) {
        if (level && phase === 'live' && performance.now() - lastLevel >= 75) {
          lastLevel = performance.now()
          level(inputLevel(data))
        }
        if (send(data)) {
          timing?.sent()
          node.port.postMessage('sent')
        }
      } else if (phase === 'flushing' && data === 'finished') {
        phase = 'finishing'
        release()
        send(JSON.stringify({ type: 'finish' }))
      } else fail()
    }
    audio.createMediaStreamSource(stream).connect(node).connect(audio.destination)
    clearTimeout(timer)
    phase = 'live'
    started()
  }
  deadline(10000)
  socket.onerror = socket.onclose = fail
  socket.onopen = () => {
    if (phase === 'hello') {
      send(JSON.stringify({
        sample_rate: 16000,
        channels: 1,
        format: 'f32le',
        private: true,
      }))
    }
  }
  socket.onmessage = ({ data, timeStamp }) => {
    if (phase === 'closed') return
    const handled = performance.now()
    if (typeof data !== 'string' || data.length > 65536) return fail()
    try {
      const msg = JSON.parse(data)
      if (phase === 'hello') {
        if (msg.type !== 'status' || msg.private !== true) return fail()
        session = {
          model: typeof msg.model === 'string' ? msg.model.slice(0, 160) : 'Model unreported',
          runtime: typeof msg.gpu === 'string' ? msg.gpu.slice(0, 80) : '',
        }
        report()
        void open().catch(fail)
        return
      }
      if (msg.type === 'done' && phase === 'finishing') return close()
      if (phase === 'opening') return fail()
      if (msg.type === 'vad') {
        if (msg.speaking === true) timing?.voice(timeStamp)
        speechEnd = msg.speaking === false ? handled : undefined
        return
      }
      if (msg.type === 'partial') {
        if (typeof msg.text === 'string' && partial) {
          timing?.offer(timeStamp, handled, (accepted) => partial(msg.text, accepted))
        }
        return
      }
      if (msg.type !== 'final' || typeof msg.text !== 'string') return fail()
      // Only an endpoint final can be paired with the last silence notice.
      // Window cuts and explicit flushes have different clocks.
      if (session) {
        if (msg.cause === 'endpoint' && speechEnd !== undefined && msg.text.trim()) {
          session.latency = Math.round(handled - speechEnd)
        } else delete session.latency
        report()
      }
      speechEnd = undefined
      timing?.voice(undefined)
      if (msg.text.trim()) {
        timing?.replace()
        evidence?.(msg)
        text(msg.text.trim())
      }
    } catch {
      fail()
    }
  }
  return {
    abort: () => close(),
    stop() {
      if (phase === 'hello' || phase === 'opening') return close()
      if (phase !== 'live') return
      phase = 'flushing'
      timing?.end()
      deadline(15000)
      capture?.port.postMessage('finish')
    },
  }
}
