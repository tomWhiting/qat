import {
  along,
  between,
  circle,
  ellipse,
  group,
  ink,
  line,
  type Node,
  path,
  point,
  trim,
} from './path.ts'

export const name = 'Night music'
export const description =
  'A melody takes wing. The notes fly across a rising moon as the staff settles into waves.'

function ease(t: number) {
  const x = Math.max(0, Math.min(1, t))
  return x * x * (3 - 2 * x)
}

export function guest(width: number, height: number, t: number): Node {
  const h = Math.min(height * .9, width * 1.45)
  const w = Math.min(width * .9, h * 3)
  const unit = Math.min(w, h)
  const space = Math.min(.056 * w, .064 * h)
  const tide = ease((t - .22) / .78)
  const sky = '#102037', gold = '#ffce88', blue = '#87d8ed'
  // The augmentation dot just above and to the right of the seventh note rises.
  const rise = ease(t)
  const moonX = (.71 * w + .49 * space) * (1 - rise) + .72 * w * rise
  const moonY = (.55 * h - .5 * space) * (1 - rise) + .3 * h * rise
  const radius = .16 * space * (1 - rise) + .2 * unit * rise
  const moon = path(circle([moonX, moonY], radius), { id: 'moon' })
  const scene: Node[] = []

  for (let i = 1; i <= 31; i++) {
    const x = (i * .618 % 1) * w, y = (i * .413 % .64) * h
    const star = path(point([x, y], unit * (i % 4 ? .003 : .006)), { id: `star-${i}` })
    scene.push(ink(star, {
      stroke: blue,
      fill: blue,
      opacity: .48 + .32 * Math.cos(i + t * 9),
    }))
  }
  for (const scale of [1.45, 1.25, 1.1]) {
    const halo = path(circle([moonX, moonY], radius * scale), { id: `halo-${scale}` })
    scene.push(ink(halo, {
      fill: gold,
      stroke: null,
      opacity: .06,
    }))
  }
  scene.push(ink(moon, { fill: gold, stroke: null }))

  // The original staff doubles as the launch positions for the notes.
  const score = line([0, .55 * h], [w, .55 * h])
  for (let i = 0; i < 5; i++) {
    const y = (.73 + .044 * i) * h
    const wave = path(
      Array.from(
        { length: 17 },
        (_, j): [number, number] => [w * j / 16, y + .016 * h * Math.sin(j + i * .85 - 6 * t)],
      ),
      { smooth: true },
    )
    const strand = path(between(score, wave, tide, 'straight'), { id: `staff-${i}` })
    const glint = .105 - .017 * i
    scene.push(group([
      ink(strand, { stroke: blue, width: space * .076, opacity: .56 - i * .045 }),
      ink(path(trim(strand, .72 - glint, .72 + glint), { id: `glint-${i}` }), {
        stroke: gold,
        width: space * .14,
        opacity: tide,
      }),
    ], { translate: [0, (i - 2) * space * (1 - tide)] }))
  }

  const flight = path([
    [.07 * w, .65 * h],
    [.29 * w, .3 * h],
    [.56 * w, .44 * h],
    [.76 * w, .29 * h],
    [.94 * w, .12 * h],
  ], { smooth: true })
  const melody = [1, .5, -.5, 0, 1.5, .5, 0, -1, -2]
  const flock = (colour: string) =>
    melody.map((pitch, i) => {
      const id = `note-${i}-${colour === sky ? 'shadow' : 'light'}`
      const lift = ease((t - .039 * (8 - i)) / .66)
      const [x, y] = along(score, .08 + .105 * i).point
      const air = along(flight, i / 8)
      const flap = Math.sin(14 * t + i * 1.7)
      const span = Math.min(.042 * w, space * 1.5)
      const stem = line([0, 0], [0, -space * 2.8])
      const wings = [-1, 1].map((side) => {
        const tip = side * span
        const wing = path([[0, 0], [tip * .44, -span * (.4 + .2 * flap)], [
          tip,
          span * (.48 * flap - .24),
        ]], { smooth: true })
        const shape = path(between(stem, wing, lift, 'straight'), { id: `${id}-wing-${side}` })
        return ink(shape, {
          stroke: colour,
          width: .115 * space,
        })
      })
      const head = ellipse([-.47 * space * (1 - lift), 0], [
        space * (.58 - .44 * lift),
        space * (.395 - .28 * lift),
      ])
      return group([...wings, ink(path(head, { id }), { fill: colour, stroke: null })], {
        translate: [
          x + (air.point[0] - x) * lift,
          (y + pitch * space) * (1 - lift) + air.point[1] * lift,
        ],
        rotate: (air.angle > 180 ? air.angle - 360 : air.angle) * lift * .42,
      })
    })
  scene.push(...flock('#fff5da'), group(flock(sky), { clip: moon }))
  return group(scene, { translate: [(width - w) / 2, (height - h) / 2] })
}
