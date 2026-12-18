// Original miniature sound scores. The export and the preview consume the same stereo samples.
export type Clip = {
  key: string
  name: string
  raw: Float32Array
  start: number
  end: number
  gain: number
  pan: number
  repeats: number
  group: number
  partner: string
  revisions: string[]
  draft: string
}

export const rate = 24000
const turn = Math.PI * 2
export function score(variant: number): Clip[] {
  const parts = variant === 0
    ? [
      ['Glass', 1.6, 523.25, 'A clear chime opens the room.'],
      ['Rain', 1.9, 783.99, 'Soft rain falls on the roof.'],
      ['Steps', 1.2, 196, 'Two low steps on stone.'],
      ['Leaf', 2.4, 659.26, 'A soft rising whistle in the leaves.'],
    ] as const
    : [
      ['Buoy', 2.2, 329.63, 'A bell drifts over the water.'],
      ['Wake', 2.4, 392, 'Water breaks under the pier.'],
      ['Oars', 1.4, 146.83, 'Two taps against the hull.'],
      ['Gull', 1.8, 587.33, 'A high call over the bell.'],
    ] as const
  return parts.map(([name, seconds, hz, draft], i) => {
    let seed = 1971, smooth = 0
    const raw = Float32Array.from({ length: Math.round(seconds * rate) }, (_, j) => {
      const t = j / rate, a = turn * hz * t, u = t / seconds
      const envelope = Math.min(1, t * 70, (seconds - t) * 12)
      if (i === 0) {
        return envelope * .37 *
          (Math.sin(a) + .42 * Math.sin(a * 2.003) + .14 * Math.sin(a * 3.96)) * Math.exp(-3.9 * u)
      }
      if (i === 1) {
        seed = (Math.imul(1664525, seed) + 1013904223) >>> 0
        smooth = .91 * smooth + .09 * (seed / 2147483648 - 1)
        return smooth * .95 * Math.sin(u * Math.PI) * (.85 + .15 * Math.cos(t * 22))
      }
      if (i === 2) {
        const b = t % (seconds / 2)
        return Math.min(1, b * 120) * envelope * .5 *
          Math.sin(turn * hz * (b * .65 + .004 * (1 - Math.exp(-80 * b)))) * Math.exp(-13 * b)
      }
      return .32 * Math.sin(a * (.65 + .35 * u) + 1.7 * Math.sin(t * 18)) *
        Math.sin(Math.PI * u) ** 3
    })
    return {
      key: variant + '-' + i,
      name,
      raw,
      start: 0,
      end: raw.length,
      gain: 1,
      pan: [-.45, .28, 0, .72][i]!,
      repeats: i === 2 ? 2 : 1,
      group: [0, 1, 2, 0][i]!,
      partner: variant + '-' + ((i + 1) % parts.length),
      revisions: [name, draft],
      draft,
    }
  })
}
export const duration = (c: Clip) => (c.end - c.start) / rate
export function peaks(c: Clip) {
  return Array.from({ length: 16 }, (_, i) => {
    const at = (j: number) => c.start + Math.floor((c.end - c.start) * j / 16)
    let high = 0
    const end = at(i + 1)
    for (let j = at(i); j < end; j++) high = Math.max(high, Math.abs(c.raw[j]!))
    return Math.min(1, high * c.gain)
  })
}
export function render(clips: readonly Clip[]) {
  const length = clips.reduce((n, c) => n + (c.end - c.start) * c.repeats, 0)
  const left = new Float32Array(length), right = new Float32Array(length)
  let index = 0
  for (const c of clips) {
    const angle = (1 + c.pan) * Math.PI / 4
    const l = Math.cos(angle), r = Math.sin(angle)
    for (let n = 0; n < c.repeats; n++) {
      for (let j = c.start; j < c.end; j++) {
        const v = Math.min(1, Math.max(-1, c.raw[j]! * c.gain)) *
          Math.min(1, (j - c.start) / 120, (c.end - j - 1) / 120)
        left[index] = v * l
        right[index++] = v * r
      }
    }
  }
  return { left, right }
}
export function wav(clips: readonly Clip[]) {
  const { left, right } = render(clips)
  const data = new DataView(new ArrayBuffer(44 + 4 * left.length))
  const tag = (i: number, t: string) =>
    [...t].forEach((c, k) => data.setUint8(i + k, c.charCodeAt(0)))
  const word = (i: number, n: number) => data.setUint32(i, n, true)
  const short = (i: number, n: number) => data.setInt16(i, n, true)
  tag(0, 'RIFF')
  word(4, data.byteLength - 8)
  tag(8, 'WAVE')
  tag(12, 'fmt ')
  word(16, 16)
  short(20, 1)
  short(22, 2)
  word(24, rate)
  word(28, rate * 4)
  short(32, 4)
  short(34, 16)
  tag(36, 'data')
  word(40, data.byteLength - 44)
  for (let i = 0; i < left.length; i++) {
    short(44 + 4 * i, Math.round(left[i]! * 32767))
    short(46 + 4 * i, Math.round(right[i]! * 32767))
  }
  return data.buffer
}
