# One path

Open `target/atoms/path.html` after [packing](../README.md#run-locally).
Play once or drag across the drawing. The rail reaches any instant.
Left and Right take one step, Shift with either arrow moves a little,
and Escape stops. Reduced motion takes one step per press.

[The score](score.ts) is the whole construction. A circle divides into
eight. They straighten and curl into two rings. Follow the heavier gold
stroke over the gap. It becomes three. Everything meets in one dot with
the original circle's identity. The eight original strokes unfold from it.
The final frame returns the starting objects.

## One measured contour

```ts
const rim = circle([0, 0], 80, 90)
const pieces = split(rim, 8)
const track = split(line([-240, 0], [240, 0]), 8)
const frame = pieces.map((piece, i) => between(piece, track[i]!, t))
const anchor = along(frame[4]!, .5)
const restored = join(pieces) // restored === rim
```

[Geometry](path.ts) has no clock, event handling or renderer. A point
is a zero-length line. Coordinates are pairs. Zero degrees points right
and positive angles run clockwise. Arc arguments are start and end angles.
A round rectangle has a corner radius. An ellipse takes a pair of radii.

- `path` and `polyline` take vertices. `polygon` closes them. `circle`,
  `arc`, `ellipse` and rounded `rect` sample chords to 0.02 local units
  of sagitta before scaling. All measurements refer to those chords.
- `along` returns position, unit direction and angle. At a corner it
  takes the outgoing edge, at the last end the incoming one. A point has
  zero direction. An external label can use the same position.
- `trim` takes ordered fractions of length. `split` takes a count or
  increasing interior fractions. Each child has its own identity, source
  and range. `join` expects touching ends. Unchanged siblings in order
  restore their original. A fresh join takes the first piece's style.
- `between` retains the first identity and samples both paths at the
  union of their length fractions. Even a corner present on only one side
  survives. Unrelated paths can still cross. The score passes through
  intermediate arcs to keep neighbouring caps apart as they straighten.
- `ink` changes appearance. The default pen is one unit in current colour,
  solid and round, with no fill. Numeric styles interpolate. Discrete
  choices such as cap type switch midway. Treat returned data as immutable.
- `group` takes children and optional scale, rotation in degrees, translation,
  opacity and a clipping path. The parent acts last. `bounds(node)` gives
  geometry in world coordinates. `bounds(node, true)` includes stroke.
  These are pre-clip envelopes. Dashes and nonround caps or joins can
  leave empty space inside them.

The working limit is 16,384 vertices per path, including merged knots.
Invalid fractions, non-finite coordinates and over-budget paths throw.
The [SVG adapter](svg.ts) takes an SVG with a unique id, reuses elements
by identity across parent changes and uses native group clipping. The
[player](player.js) supplies gestures, keyboard controls and timing.

Run `node ops-bench/examples/atoms/path/check.mjs` for geometry, joins,
bounds, order, intermediate clearances and exact return. Run
`node ops-bench/examples/atoms/path/browser.mjs "/path/to/Chrome"` after
packing for actions, resizing, both motion settings, nested clip hit
tests and SVG element identity. The sampled gaps cover the three moves
before the intentional split. They do not prove arbitrary morphs safe.
