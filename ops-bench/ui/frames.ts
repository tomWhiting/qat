// The caller owns the chooser, the ten-minute take and the stream. Start
// only after the chosen tab plays. Times are receipts on the take's clock,
// in milliseconds. They do not establish when a pixel reached the viewer.
const interval = 250
const capacity = 6
const maxUrl = 256 * 1024
type Sample = { at: number; canvas: HTMLCanvasElement }

export function frames(video: HTMLVideoElement, now: () => number, failed: () => void) {
  const source = video.srcObject
  const stream = source && 'getVideoTracks' in source ? source : undefined
  const track = stream?.getVideoTracks()[0]
  const ring: Sample[] = []
  let next = 0, since = now(), last = -Infinity
  let closed = false, generation = 0, pending: number | undefined
  let waiting = track?.muted ?? false

  function clear() {
    generation++
    waiting = true
    video.removeEventListener('timeupdate', advanced)
    if (pending !== undefined) video.cancelVideoFrameCallback(pending)
    pending = undefined
    for (const cell of ring) cell.canvas.width = 0
    ring.length = next = 0
    last = -Infinity
  }
  function stop() {
    if (closed) return
    closed = true
    clear()
    track?.removeEventListener('ended', stop)
    track?.removeEventListener('mute', clear)
    track?.removeEventListener('unmute', resume)
    video.removeEventListener('emptied', stop)
    video.removeEventListener('pause', stop)
  }
  function allowed() {
    if (closed) return false
    if (
      !track || video.srcObject !== stream || stream?.getVideoTracks()[0] !== track ||
      track.readyState !== 'live' || !track.enabled ||
      track.getSettings().displaySurface !== 'browser'
    ) {
      stop()
      return false
    }
    return !track.muted
  }

  // At most 6 × 720 × 480 pixels (7.91 MiB of RGBA). Recycle the same
  // surfaces during movement. Only a requested mark pays for JPEG encoding.
  function sample(at: number): Sample | undefined {
    const { videoWidth: w, videoHeight: h } = video
    if (video.paused || video.readyState < 2 || !w || !h) return
    const scale = Math.min(1, 720 / w, 480 / h)
    const width = Math.max(1, Math.round(w * scale)), height = Math.max(1, Math.round(h * scale))
    const canvas = ring[next]?.canvas ?? video.ownerDocument.createElement('canvas')
    if (canvas.width !== width) canvas.width = width
    if (canvas.height !== height) canvas.height = height
    const context = canvas.getContext('2d')
    if (!context) throw Error('No drawing context')
    context.drawImage(video, 0, 0, width, height)
    const cell = { at, canvas }
    ring[next] = cell
    waiting = false
    next = (next + 1) % capacity
    last = at
    return cell
  }

  // No timer or animation loop. Older engines sample only on a mark.
  function listen() {
    if (closed || pending !== undefined || !video.requestVideoFrameCallback) return
    const token = generation
    pending = video.requestVideoFrameCallback(() => {
      if (token !== generation) return
      pending = undefined
      const at = now()
      if (at - last >= interval) {
        if (!allowed()) return
        try {
          sample(at)
        } catch {
          stop()
          failed()
          return
        }
      }
      listen()
    })
  }
  function advanced() {
    waiting = false
  }
  function resume() {
    since = now()
    if (!allowed()) return
    // Until playback advances the video element can still hold pre-mute
    // pixels. On older engines wait for a playback event before fallback.
    if (typeof video.requestVideoFrameCallback !== 'function') {
      video.addEventListener('timeupdate', advanced, { once: true })
    } else listen()
  }

  function snapshot(at: number): string | undefined {
    const current = now()
    if (!allowed() || !Number.isFinite(at) || at < since || at > current) return
    let best: Sample | undefined
    let distance = interval
    for (const cell of ring) {
      const delta = Math.abs(cell.at - at)
      if (delta < distance || (delta === distance && best && cell.at < best.at)) {
        best = cell
        distance = delta
      }
    }
    // A quiet tab may not deliver another frame. Never substitute a
    // current image for an old mark or sample across a mute or stop.
    try {
      if (!best && !waiting && current - at < interval) best = sample(current)
      if (best) {
        const url = best.canvas.toDataURL('image/jpeg', 0.72)
        if (url.startsWith('data:image/jpeg;base64,') && url.length <= maxUrl) return url
      }
    } catch {
      // The marked step remains usable without an image.
    }
    failed()
    return undefined
  }

  track?.addEventListener('ended', stop)
  track?.addEventListener('mute', clear)
  track?.addEventListener('unmute', resume)
  video.addEventListener('emptied', stop)
  video.addEventListener('pause', stop)
  if (allowed()) listen()
  return { snapshot, stop }
}
