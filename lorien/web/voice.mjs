// The same four seconds of samples feed the drawing and the speakers.
// Only a deliberate Play creates an audio context.
export const period = 4
export const steps = [0, 2, 4, 7, 9, 12, 14, 16, 19, 21, 24, 26, 28]
const names = ['C', 'D', 'E', 'G', 'A']
export const pitchName = (step, part) => names[step % 5] + (Math.floor(step / 5) + 3 + part)
const rate = 24000
const samples = period * rate

function tone(data, part, step) {
  const hz = 130.81278265 * 2 ** (part + steps[step] / 12)
  const r = 2 * Math.PI * hz / rate
  for (let i = 0; i < data.length; i++) {
    const t = i / rate
    const attack = 1 - Math.exp(-t * (part ? 320 : 105))
    const decay = Math.exp(-t * (part ? 4 : 2.9)) * (1 - t / 2)
    data[i] = .29 * attack * decay *
      (Math.sin(i * r) + .24 * Math.sin(i * r * (part ? 3.01 : 2)) +
        .11 * Math.exp(-t * 8) * Math.sin(i * r * (part ? 5.03 : 3.003)))
  }
}

// Three reusable tone buffers. A drag moves the onset without recalculating pitch.
export function track(bins) {
  const cache = Array.from({ length: 3 }, () => ({ data: new Float32Array(rate * 2) }))
  // Each four-second source spans 600 peak bins, 160 samples apiece.
  const sources = cache.map(() => new Float32Array(600))
  const wave = new Float32Array(samples)
  const peaks = new Float32Array(bins)
  function change(part, notes) {
    if (
      notes.every((note, i) =>
        cache[i].step === note.step && cache[i].time === note.time &&
        cache[i].level === (note.level ?? 1)
      )
    ) {
      return false
    }
    wave.fill(0)
    for (const [i, note] of notes.entries()) {
      const c = cache[i]
      if (c.step !== note.step) tone(c.data, part, note.step)
      c.step = note.step
      c.time = note.time
      c.level = note.level ?? 1
      const row = sources[i]
      row.fill(0)
      let j = Math.round(note.time * samples) % samples
      for (let k = 0; k < c.data.length; k++) {
        const sample = Math.fround(c.data[k] * c.level)
        wave[j] += sample
        const at = Math.floor(j / 160)
        row[at] = Math.max(row[at], Math.abs(sample))
        if (++j === samples) j = 0
      }
    }
    let from = 0
    for (let i = 0; i < bins; i++) {
      const end = Math.round((i + 1) * samples / bins)
      let peak = 0
      for (; from < end; from++) peak = Math.max(peak, Math.abs(wave[from]))
      peaks[i] = peak
    }
    return true
  }
  // The same sample, before addition, at a position in the loop.
  function source(index, frame) {
    const c = cache[index]
    const at = (frame - Math.round(c.time * samples) + samples) % samples
    return at < c.data.length ? Math.fround(c.data[at] * c.level) : 0
  }
  return { wave, peaks, change, sources, source }
}

// The line is sampled on the time axis. Linear interpolation uses exactly
// the same segments as the divider, including the final return to the start.
export function combine(output, left, right, profile) {
  let peak = 0
  for (let i = 0; i < output.length; i++) {
    const address = i * (profile.length - 1) / output.length
    const j = Math.floor(address)
    const weight = profile[j] + (profile[j + 1] - profile[j]) * (address - j)
    output[i] = left[i] * Math.sqrt(weight) + right[i] * Math.sqrt(1 - weight)
    peak = Math.max(peak, Math.abs(output[i]))
  }
  // Coincident notes can exceed full scale. Use one gain for the phrase
  // to preserve the shape of the waveform and the relative mix.
  if (peak > .98) {
    const gain = .98 / peak
    for (let i = 0; i < output.length; i++) output[i] *= gain
  }
}

export function instrument(bins) {
  const tracks = [track(bins), track(bins)]
  const profile = new Float64Array(bins + 1)
  let context, voice, origin = 0, at = 0, running = false, suspend
  function now() {
    return running ? Math.max(0, (context.currentTime - origin) / period) % 1 : at
  }
  function retire() {
    if (!voice) return
    const { node, gain } = voice
    const t = context.currentTime
    gain.gain.cancelScheduledValues(t)
    gain.gain.setTargetAtTime(0, t, .005)
    node.stop(t + .035)
    voice = null
  }
  function refresh() {
    if (!running) return
    const buffer = context.createBuffer(1, samples, rate)
    combine(buffer.getChannelData(0), tracks[0].wave, tracks[1].wave, profile)
    const node = context.createBufferSource(), gain = context.createGain()
    node.buffer = buffer
    node.loop = true
    gain.gain.value = 0
    node.connect(gain).connect(context.destination)
    const start = Math.max(context.currentTime + .003, origin)
    node.start(start, ((start - origin) % period + period) % period)
    gain.gain.setTargetAtTime(1, start, .005)
    retire()
    voice = { node, gain }
  }
  function sync(notes, widths) {
    let changed = false
    for (const [i, part] of tracks.entries()) if (part.change(i, notes[i])) changed = true
    if (widths.some((v, i) => Math.abs(v - profile[i]) > 1e-12)) {
      profile.set(widths)
      changed = true
    }
    if (changed) refresh()
  }
  function pause() {
    at = now()
    running = false
    retire()
    if (context) {
      suspend = setTimeout(() => {
        if (!running) context.suspend().catch(() => {})
      }, 65)
    }
  }
  async function play() {
    clearTimeout(suspend)
    context ??= new AudioContext()
    await context.resume()
    if (document.hidden) {
      pause()
      return false
    }
    origin = context.currentTime + .025 - at * period
    running = true
    refresh()
    return true
  }
  return { now, pause, play, sync, tracks }
}
