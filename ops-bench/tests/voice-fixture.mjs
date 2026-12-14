// Runs in every new document. Sandboxed proposals keep their own globals.
export function stub(port) {
  if (self !== top) return
  const voice = { events: [], sockets: [], streams: [], inputs: 0 }
  Object.defineProperty(globalThis, '__voice', { value: voice })
  const note = (kind, detail) => voice.events.push([kind, detail])
  class Socket extends EventTarget {
    CONNECTING = 0
    OPEN = 1
    CLOSING = 2
    CLOSED = 3
    readyState = 0
    binaryType = 'blob'
    onopen = null
    onmessage = null
    onclose = null
    onerror = null
    constructor(url) {
      super()
      this.url = url
      voice.sockets.push(this)
      note('socket', url)
      setTimeout(() => {
        if (this.readyState !== 0) return
        this.readyState = 1
        this.emit(new Event('open'))
      })
    }
    emit(event) {
      this.dispatchEvent(event)
      this['on' + event.type]?.call(this, event)
    }
    send(data) {
      if (this.readyState !== 1) throw new DOMException('Socket is not open', 'InvalidStateError')
      if (typeof data === 'string') note('text', data)
      else note('binary', data.byteLength ?? data.size ?? -1)
    }
    close(code = 1000, reason = '') {
      if (this.readyState > 1) return
      this.readyState = 3
      note('close', code)
      this.emit(new CloseEvent('close', { code, reason, wasClean: true }))
    }
    // The test plays the service. A closed socket delivers nothing.
    serve(message) {
      if (this.readyState === 1) this.emit(new MessageEvent('message', { data: message }))
    }
  }
  globalThis.WebSocket = new Proxy(globalThis.WebSocket, {
    construct(target, args) {
      let address
      try {
        address = new URL(args[0], location.href)
      } catch {
        return Reflect.construct(target, args)
      }
      if (address.port === String(port)) return new Socket(String(args[0]))
      note('other', String(args[0]))
      return Reflect.construct(target, args)
    },
  })
  // An oscillator stands in for the microphone. No device is opened.
  const media = navigator.mediaDevices ??
    Object.defineProperty(navigator, 'mediaDevices', { value: {} }).mediaDevices
  Object.defineProperty(media, 'getUserMedia', {
    configurable: true,
    value: (constraints) => {
      note('media', JSON.stringify(constraints))
      const context = new AudioContext()
      const tone = context.createOscillator(), out = context.createMediaStreamDestination()
      tone.connect(out)
      tone.start()
      voice.streams.push(out.stream)
      return Promise.resolve(out.stream)
    },
  })
  // Browser recognition would be a fallback to a provider. Record any use.
  for (const name of ['SpeechRecognition', 'webkitSpeechRecognition']) {
    globalThis[name] = class {
      constructor() {
        note('recognition', name)
      }
      start() {
        note('recognition', 'start')
        this.onstart?.()
      }
      stop() {
        this.onend?.()
      }
      abort() {
        this.onend?.()
      }
    }
  }
}
