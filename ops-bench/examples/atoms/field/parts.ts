// The same polyline at glyph and room sizes. One record may own several lines.
export type Mark = {
  key: string
  points: [number, number][] // 0..1 in both axes, top left origin. Repeat a point for a dot.
  width: number // Full-size pixels. The host scales this down in the glyph.
  muted?: boolean
}
export type Plot = { width: number; height: number; compact: boolean }
export type Signal = {
  key: string
  peaks: readonly number[] // 16 values, 0..1
  seconds: number // trimmed duration, positive
  pan: number // -1..1
  repeats: number // 1..4
}
export type Passage = {
  key: string
  length: number // caption in characters
  group: number // 0..2
  hits: readonly number[] // normalised match positions
  versions: number // 1 or more
  partner: string // comparison target key
}
