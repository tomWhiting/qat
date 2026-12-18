// Each atom keeps its data. A scene only describes where to meet it.
// Sampling the same fractions along each stroke lets a bend unroll into
// a line or gather at a point. No renderer, clock or application types.
export type Point = readonly [number, number]
export type Stroke = { points: Point[]; width: number; colour: number }
export type Atom<T> = { id: string; data: T }
export type Scene = Map<string, Stroke>

const steps = 32
export function stroke(at: (fraction: number) => Point, width: number, colour: number): Stroke {
  return { points: Array.from({ length: steps + 1 }, (_, i) => at(i / steps)), width, colour }
}

export function arrange<T>(atoms: Atom<T>[], place: (data: T) => Stroke): Scene {
  const scene: Scene = new Map()
  for (const { id, data } of atoms) {
    if (scene.has(id)) throw Error('Duplicate atom ' + id)
    scene.set(id, place(data))
  }
  return scene
}

// A stroke has no arrowhead. Pair ends by travel distance so a change of
// orientation doesn't turn a perfectly good line inside out.
export function passage(from: Scene, to: Scene) {
  if (from.size !== to.size) throw Error('Different sets of atoms')
  const distance = (a: Point, b: Point) => Math.hypot(a[0] - b[0], a[1] - b[1])
  const pairs = Array.from(to, ([id, end]) => {
    const start = from.get(id)
    if (!start) throw Error('Missing atom ' + id)
    const a = start.points, b = end.points
    const cost = (i: number) => distance(a[0]!, b[i]!) + distance(a[steps]!, b[steps - i]!)
    const points = cost(steps) < cost(0) ? a.slice().reverse() : a
    return { id, start, points, end }
  })
  return (t: number): Scene => {
    if (t <= 0) return from
    if (t >= 1) return to
    const mix = (a: number, b: number) => a + t * (b - a)
    return new Map(pairs.map(({ id, start, points, end }) => [id, {
      points: points.map(([x, y], i): Point => {
        const [u, v] = end.points[i]!
        return [mix(x, u), mix(y, v)]
      }),
      width: mix(start.width, end.width),
      colour: mix(start.colour, end.colour),
    }]))
  }
}
