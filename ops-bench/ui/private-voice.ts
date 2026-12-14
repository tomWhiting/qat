// Local Voicecore ears. Each attempt is bound to one field and one socket.
// No retry on shared routes, and no recognition via the browser on failure.
export function privateVoice(
  port: string,
  text: (words: string) => void,
  started: () => void,
  ended: (message?: string) => void,
): { abort(): void; stop(): void } {
  if (!/^[1-9][0-9]{0,4}$/.test(port) || Number(port) > 65535) throw Error('Invalid ears port')
  const socket = new WebSocket('ws://127.0.0.1:' + port + '/v1/private/stream')
  let phase: 'hello' | 'opening' | 'live' | 'flushing' | 'finishing' | 'closed' = 'hello'
  let media: MediaStream | undefined
  let context: AudioContext | undefined
  let capture: AudioWorkletNode | undefined
  let timer: number | undefined

  function release() {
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
    node.onprocessorerror = fail
    node.port.onmessage = ({ data }) => {
      if (phase !== 'live' && phase !== 'flushing') return
      if (data instanceof ArrayBuffer) {
        if (send(data)) node.port.postMessage('sent')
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
  socket.onmessage = ({ data }) => {
    if (phase === 'closed') return
    if (typeof data !== 'string' || data.length > 65536) return fail()
    try {
      const msg = JSON.parse(data)
      if (phase === 'hello') {
        if (msg.type !== 'status' || msg.private !== true) return fail()
        void open().catch(fail)
        return
      }
      if (msg.type === 'done' && phase === 'finishing') return close()
      if (phase === 'opening') return fail()
      if (msg.type === 'vad' || msg.type === 'partial') return
      if (msg.type !== 'final' || typeof msg.text !== 'string') return fail()
      if (msg.text.trim()) text(msg.text.trim())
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
      deadline(15000)
      capture?.port.postMessage('finish')
    },
  }
}
