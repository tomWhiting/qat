import { frames } from '../ui/frames.ts'

function equal(actual: unknown, expected: unknown) {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) {
    throw Error(JSON.stringify({ actual, expected }))
  }
}

// Drive the public sampler with a synthetic tab. Each draw records the
// source pixel at that instant. Encoding later must not read the video.
const jpeg = 'data:image/jpeg;base64,'
function tab(callbacks = true, displaySurface = 'browser') {
  const track = Object.assign(new EventTarget(), {
    enabled: true,
    muted: false,
    readyState: 'live',
    getSettings: () => ({ displaySurface }),
  })
  const stream = { getVideoTracks: () => [track] }
  const cells: { width: number; height: number }[] = []
  const pending = new Map<number, () => void>()
  let id = 0
  const log = { at: 0, draws: 0, encoded: 0, errors: 0, pixel: 'first' }
  const video = Object.assign(new EventTarget(), {
    srcObject: stream,
    videoWidth: 1920,
    videoHeight: 1080,
    readyState: 4,
    paused: false,
    ownerDocument: {
      createElement(name: string) {
        equal(name, 'canvas')
        let pixel = ''
        const cell = {
          width: 0,
          height: 0,
          getContext: () => ({
            drawImage() {
              pixel = log.pixel
              log.draws++
            },
          }),
          toDataURL() {
            log.encoded++
            return jpeg + pixel
          },
        }
        cells.push(cell)
        return cell
      },
    },
    requestVideoFrameCallback: callbacks
      ? (next: () => void) => {
        pending.set(id, next)
        return id++
      }
      : undefined,
    cancelVideoFrameCallback: (key: number) => pending.delete(key),
  })
  const ring = frames(video as unknown as HTMLVideoElement, () => log.at, () => log.errors++)
  function deliver(at: number, pixel: string) {
    equal(pending.size, 1)
    const [key, callback] = [...pending][0]!
    pending.delete(key)
    log.at = at
    log.pixel = pixel
    callback()
  }
  return { ring, deliver, cells, track, video, pending, log }
}

const live = tab()
equal(live.log.draws, 0)
live.deliver(0, 'a')
live.deliver(249, 'skipped')
live.deliver(250, 'b')
equal([live.log.draws, live.log.encoded], [2, 0])
equal([live.cells[0]?.width, live.cells[0]?.height], [720, 405])
equal(live.ring.snapshot(125), jpeg + 'a')
equal(live.ring.snapshot(126), jpeg + 'b')
for (let i = 2; i <= 8; i++) live.deliver(i * 250, String(i))
equal(live.cells.length, 6)
equal(live.ring.snapshot(0), undefined) // Never replace evicted evidence with today's pixels.
equal(live.ring.snapshot(1125), jpeg + '4')
live.log.at = 3000
live.log.pixel = 'quiet'
equal(live.ring.snapshot(3000), jpeg + 'quiet')
const late = [...live.pending.values()][0]!
live.ring.stop()
live.ring.stop()
late()
equal([live.ring.snapshot(3000), live.pending.size, live.log.draws], [undefined, 0, 10])
equal(live.cells.every((c) => c.width === 0), true)

const quiet = tab(false)
equal(quiet.pending.size, 0)
quiet.video.videoWidth = 0
equal(quiet.ring.snapshot(0), undefined)
quiet.video.videoWidth = 200
quiet.video.videoHeight = 400
equal(quiet.ring.snapshot(0), jpeg + 'first')
equal([quiet.cells[0]?.width, quiet.cells[0]?.height], [200, 400])
quiet.track.dispatchEvent(new Event('mute'))
quiet.track.dispatchEvent(new Event('unmute'))
equal(quiet.ring.snapshot(0), undefined)
quiet.log.pixel = 'resumed'
quiet.video.dispatchEvent(new Event('timeupdate'))
equal(quiet.ring.snapshot(0), jpeg + 'resumed')
quiet.track.dispatchEvent(new Event('ended'))
equal(quiet.ring.snapshot(0), undefined)

const refused = tab(true, 'monitor')
equal([refused.pending.size, refused.ring.snapshot(0), refused.log.draws], [0, undefined, 0])
const changed = tab()
changed.deliver(0, 'allowed')
changed.video.srcObject = { getVideoTracks: () => [changed.track] }
equal([changed.ring.snapshot(0), changed.pending.size], [undefined, 0])
const muted = tab()
muted.deliver(0, 'before')
const stale = [...muted.pending.values()][0]!
muted.track.muted = true
muted.track.dispatchEvent(new Event('mute'))
equal([muted.ring.snapshot(0), muted.pending.size], [undefined, 0])
muted.track.muted = false
muted.log.at = 80
muted.track.dispatchEvent(new Event('unmute'))
stale()
equal([muted.ring.snapshot(80), muted.pending.size, muted.log.draws], [undefined, 1, 1])
muted.deliver(100, 'after')
equal(muted.ring.snapshot(0), undefined)
equal(muted.ring.snapshot(100), jpeg + 'after')
muted.ring.stop()

const paused = tab()
paused.ring.stop()
equal(paused.pending.size, 0) // Callback ID zero is a real handle.
const ended = tab()
ended.deliver(0, 'old')
ended.video.dispatchEvent(new Event('pause'))
equal([ended.ring.snapshot(0), ended.pending.size], [undefined, 0])

const large = tab()
large.deliver(0, 'x'.repeat(256 * 1024))
equal([large.ring.snapshot(0), large.log.errors], [undefined, 1])
large.ring.stop()
