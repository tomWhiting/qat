// One observation per walkthrough microphone attempt. Only elapsed times leave
// this object. Event creation and rAF callback entry are browser observations,
// not a service timestamp, an acoustic boundary or a display measurement.
export type Sample = Readonly<{
  state: 'waiting' | 'scheduled' | 'frame' | 'interrupted' | 'empty'
  stream?: number | undefined
  notice?: number | undefined
  dispatch?: number | undefined
  accept?: number | undefined
  present?: number | undefined
  frame?: number | undefined
  toFrame?: number | undefined
}>
type Clock = {
  now(): number
  request(callback: () => void): number
  cancel(id: number): void
}
const browser: Clock = {
  now: () => performance.now(),
  request: (callback) => requestAnimationFrame(callback),
  cancel: (id) => cancelAnimationFrame(id),
}

function elapsed(start: number | undefined, end: number) {
  return start !== undefined && start >= 0 && start <= end && Number.isFinite(end)
    ? end - start
    : undefined
}

export function firstPartial(report: (sample: Sample) => void, clock = browser) {
  let sent: number | undefined, notice: number | undefined, ticket: number | undefined
  let sample: Sample = { state: 'waiting' }
  function publish(next: Sample) {
    sample = next
    report(next)
  }
  publish(sample)
  function replace() {
    if (ticket === undefined) return
    clock.cancel(ticket)
    ticket = undefined
    publish({ ...sample, state: 'interrupted' })
  }
  return {
    sent() {
      sent ??= clock.now()
    },
    voice(timestamp: number | undefined) {
      notice = timestamp
    },
    // The caption owner calls accepted only when the preview actually
    // changes. A rejected duplicate leaves the original callback intact.
    offer(
      received: number,
      handled: number,
      preview: (accepted: (words: boolean) => void) => void,
    ) {
      let accepted: number | undefined
      preview((words) => {
        replace()
        if (words && sample.state === 'waiting') accepted = clock.now()
      })
      if (accepted === undefined) return
      const presented = clock.now()
      const dispatch = elapsed(received, handled)
      const observed = dispatch !== undefined
      const start = accepted
      ticket = clock.request(() => {
        if (ticket === undefined) return
        ticket = undefined
        const at = clock.now()
        publish({
          ...sample,
          state: 'frame',
          frame: elapsed(presented, at),
          toFrame: elapsed(start, at),
        })
      })
      publish({
        state: 'scheduled',
        stream: observed ? elapsed(sent, received) : undefined,
        notice: observed ? elapsed(notice, received) : undefined,
        dispatch,
        accept: elapsed(handled, start),
        present: elapsed(start, presented),
      })
    },
    replace,
    end() {
      replace()
      if (sample.state === 'waiting') publish({ state: 'empty' })
    },
  }
}
