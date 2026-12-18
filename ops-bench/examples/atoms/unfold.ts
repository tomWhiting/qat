import type { Point } from './scene.ts'

// Three pieces of a soundcheck. Their minute budgets always sum to the cue.
const parts = [
  ['Patch the inputs', 'Check each channel', 'Label the sends'],
  ['Quiet the stage', 'Record the room', 'Check the noise floor'],
  ['Kick and snare', 'Toms and cymbals', 'Full kit'],
  ['Direct signal', 'Cabinet mic', 'Blend with kick'],
  ['Left and right', 'Patch levels', 'Monitor send'],
  ['Clean tone', 'Drive levels', 'Solo boost'],
  ['Mic position', 'Quiet verse', 'Full chorus'],
  ['Individual mics', 'Blend voices', 'Foldback'],
  ['Stage left', 'Stage right', 'In-ear check'],
  ['Cue the track', 'Check sync', 'Test the stop'],
  ['Opening', 'Transitions', 'Encore'],
  ['Balance', 'Walk the room', 'Save the desk'],
]
export function breakdown(index: number, start: number, minutes: number) {
  const edge = (i: number) => start + Math.round(i * minutes / 3)
  return parts[index]!.map((text, i) => ({ text, done: false, start: edge(i), end: edge(i + 1) }))
}

// The stroke and its three editable baselines share the same samples.
// Neighbouring pieces share one endpoint until the split opens.
const cuts = [0, 11, 21, 32] as const
export function divide(points: Point[], open: number, gap: number) {
  return cuts.slice(0, -1).map((start, i) => {
    const end = cuts[i + 1]!
    return points.slice(start, end + 1).map(([x, y], j): Point => {
      const along = start + j
      return [
        x + open * (points[Math.round(32 * j / (end - start))]![0] - points[along]![0]),
        y + open * gap * (i - 1),
      ]
    })
  })
}
