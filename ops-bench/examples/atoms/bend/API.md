# One path

Import from `./path.ts`. XY means a pair [x,y], with y down. Angles are
clockwise degrees from right. Operations return new values. The drawing
adapter takes a Node (a Path or group). Import the types `Node`, `Path`,
`XY` and `ID` from the same module. The host supplies time and space.

- `point(xy,size=1)`, `line(a,b)`, `polyline(points)`, `polygon(points)`,
  `circle(centre,radius,start=0)`, `ellipse(centre,[rx,ry],start=0)`,
  `arc(centre,radius,start,end)`, `rect(topLeft,width,height,radius=0)`.
- `path(points,{smooth:true})` runs a freehand curve through samples.
  Repeat the first at the end for a closed curve. `path(outer,{holes:[inner]})`
  makes a compound path with even-odd fill. `path(p,{id:'sample'})` sets an
  explicit string or safe integer ID. Otherwise initial IDs derive from geometry.
- `ink(p,{stroke:'#82caff',width:4,fill:null,opacity:1})` sets just the
  properties supplied. Also cap, join, dash, offset, rule, miterLimit,
  scaleStroke. Default stroke is currentColor, one unit, round ends.
- `group(children,{translate:[x,y],scale:1,rotate:0,opacity:1,clip:p})`
  takes any subset of these options. Scale, rotate, translate, parent.
- `along(p,t)` returns point, direction (unit vector) and angle
  in [0,360). A point has zero direction.
  `length(p)`, `bounds(node,includeStroke=false)` giving left/top/right/bottom
  or null for an empty group. Optional last zoom argument on along and length.
- `trim(p,start,end)`, `split(p,count)` or `split(p,[.2,.7])` by length,
  `join(pieces)` for contiguous pieces. Split children keep their source.
- `between(p,q,t)` bends by direction and length. For direct interpolation
  use `between(p,q,t,'straight')`. All fractions between 0 and 1 inclusive.
- Treat a Path as opaque. Use the host for animation, input and text.

## Opening a circle

```ts
const rim = path(circle([0, 0], r, 90), { id: 'orbit' })
const timeline = line([-Math.PI * r, 0], [Math.PI * r, 0])
const pieces = split(between(rim, timeline, t), 8)
const gold = split(pieces[4]!, 3)
const wholeAgain = join(gold)
```

The bend keeps the average position of the ink moving between its two
centres. A line is an arc with zero turn. Interpolating length, midpoint
heading and signed turn makes the half-open circle a semicircle. For
other curves the evaluator unwraps relative directions along the two
paths, then integrates their blended tangents at shared length fractions.
The straight option mixes positions at those fractions instead.

The [score](score.ts) translates complete pieces apart. Length means
distance along the painted centreline. Splitting a round stroke exposes
extra caps, so the number of covered pixels can change. The two target
rings share the original circumference. The intentional gather to a
point starts only after the join.

Keep stable IDs on distinct objects with identical geometry. Automatic
IDs are geometry hashes and can collide. A blend retains the starting
ID. Ordered unchanged siblings rejoin to the parent ID and curve even
after JSON round trips, including nested splits. Joining other touching
paths uses the first pen. Compound contours keep their own boundaries,
with holes determined by parity. Overlapping cutouts can fill back in.

## Drawing and checking

The [evaluator](path.ts) keeps analytic arcs, ellipse parameters, freehand
knots and deferred operations. Drawing and measuring sample at the requested
zoom. The target chord error for a circular arc is 0.08 device pixels.
Noncircular measurements and bounds use samples. The evaluation limit is
65,536 vertices per path and 64 levels of nested evaluation.

[Orbit on WebGPU](gpu.js) uses the shared [stroke painter](../strokes.js).
The CPU evaluates the curves and submits up to 4,096 visible segments to
one instanced draw. Unsupported paint, fills, clips, loss of the device
or lack of an adapter leave the [SVG renderer](svg.ts) in charge. Ink and
Flight use SVG. The study makes no throughput comparison.

After [packing](../README.md#run-locally), run from this directory:

```sh
node check.mjs
node browser.mjs "$CHROME"
node browser.mjs "$CHROME" --gpu
```

[Geometry checks](check.mjs) sample 501 frames through Join at three
sizes. They exclude the contact of gold's own thirds while separating
and rejoining. The original left ring ended at a 45° seam and adjacent
caps touched during the transfer. Moving the seam to 0° clears that case.
At radius 145 a fixed 1× mesh misses the 1,000× rim by 77.6 pixels.
Adaptive chords miss by less than 0.08. These are geometric measurements.

[Browser checks](browser.mjs) run with WebGPU hidden or require its
activation before switching to SVG. They exercise playback, interruption,
selection of steps, freehand input, a hit inside a hole and exact return.
The independent [Flight score](guest.ts) used the public API alone.
It exposed two documentation gaps, the angle range and the Node export.

## Equal gaps between unequal pieces

For shares of 20%, 50% and 30%, put half the gap on either side of each
boundary, including the seam. Here the centreline gap grows to 12 units.
A six-unit round pen reaches three units into each end of that gap.

```ts
const rim = ink(circle([0, 0], 80), { width: 6 })
const half = 6 * open / length(rim) // open runs from 0 to 1
const pieces = split(rim, [
  half, .2 - half, .2 + half, .7 - half, .7 + half, 1 - half,
])
const tasks = [pieces[1]!, pieces[3]!, pieces[5]!]
```

Only draw the tasks. The other four pieces still hold the ink in the
gaps. Keep the full gap smaller than the smallest share. At zero opening
the spare pieces are points. Drawing a zero-length piece with round caps
paints a dot of the pen width. At a break between contours the point is
on the outgoing contour, as for `along`.

Cuts may repeat and include 0 and 1. Each child ID names its ordinal
inside its typed parent, recursively. Moving a boundary changes the
range and leaves the ID alone. Inserting a cut changes later ordinals.
For example, reversed cuts report `split.cuts[1] = 0.49; expected at least 0.5`.
Run `node split.mjs` for the [handoff](handoff.ts) and nested joins,
and `node reuse.mjs "$CHROME"` for the 500-frame SVG check.

## Opposite headings

The shortest turn changes sides at 180°. Halfway from a horizontal
100-unit line to its reverse, moving the target end from y = −0.000001
to +0.000001 sends the moving tip from about −50 to +50. Hold the target
steady for the duration of the bend and retarget from the current path
when layout changes. For a continuously changing target near opposition,
use `'straight'` if shortening is acceptable, or choose a consistent
intermediate heading to keep the intended turn.

## Run the same score on two engines

The [native crate and browser comparison](core/README.md) use the same
saved records. Build the comparison to try Orbit and Handoff with a live
TypeScript / Rust switch. Geometry crosses the WebAssembly boundary in
flat numeric arrays. [Frame measurements](../../../../docs/research/one-path.md)
include the copy into JavaScript.

## Many positions, one measurement

For one position, keep using `along`. For several positions, pass
fractions in any order and reuse the result array as often as useful.
The [Wasm adapter](bridge.mjs) takes existing handles after `init`.
This example gets a perpendicular at the halfway point.

```js
const p = path([[0, 0], [10, -4], [20, 0]], { smooth: true })
const stops = new Float64Array([0.5, 0, 1, 0.5])
const out = new Float64Array(4 * stops.length)
const [x, y, dx, dy] = alongMany(p, stops, 1, out)
const normal = [-dy, dx]
```

Each group of four gives a position and unit tangent. A dot has zero
tangent. Repeated stops give repeated answers. Omit the output argument
to allocate an array. With a larger output, only the first four numbers
per requested stop change. No measurement survives the call.

## Many bends, one transfer

For a drawing that only needs coordinates, pass the usual arguments
of `between` for each pair. Each pair may have its own progress and mode.

```js
const a = circle([0, 0], 20, 90)
const b = line([-60, 0], [60, 0])
const v = sampleBetween([[a, b, .25], [b, a, .6, 'straight']])
let k = 0
while (k < v.length) {
  const contours = v[k++]
  for (let j = 0; j < contours; j++) {
    const count = v[k++]
    const xy = v.subarray(k, k + count * 2)
    k += xy.length
    // Use the interleaved x,y values of this contour.
  }
}
```

Zoom and a reusable Float64Array are optional second and third arguments.
The result is a view of the written prefix if storage was supplied. Reusing
that storage overwrites it. Both operations copy out of Wasm before
returning. No path handles are created. Use ordinary `between` to get
a path with identity, pen and further operations. The geometry shortcut
uses repeated chord rotations with exact endpoints for circular runs.
Expect roundoff on interior vertices. [Native equivalents and limits](core/README.md#bulk-geometry)
apply. See [Harbour](groove/) for a caller that chooses what to measure.
