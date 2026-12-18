# Draw something and put something there

A point has a position. A line adds a way along. An area adds an inside. The caller decides which positions carry an action, a sound, a name or ink. No callbacks, clocks or global tables live in the geometry.

```rust
use lorien::{Area, Error, Knot, Line, Point};

let page = Area::rect(Point::new(16., 16.), 1200., 720.)?;
let mut scratch = [Knot::default(); 65];
let seam = Line::sample(&mut scratch, |t| {
    let offset = 2. * t - 1.;
    Point::new(0.55 - 0.15 * offset * offset, t)
})?;

let split = page.divide(seam)?;
let [plot, notes] = split.parts();
let handle = split.edge(0.5)?;
assert_eq!(plot.at(1., 0.5)?, handle);
assert_eq!(notes.at(0., 0.5)?, handle);

// The other direction is input. Read a pointer in the notes' coordinates.
let world = notes.at(0.3, 0.8)?;
assert_eq!(split.pick(world)?, 1);
assert!(notes.local(world)?.distance(Point::new(0.3, 0.8)) < 1e-12);
# Ok::<(), Error>(())
```

Move the boundary by changing the input and evaluating again. A division borrows the trace. Neither neighbour can silently edit its own copy. A child can be subdivided in its own unit square.

## One line for drawing, attachment and input

The [dial](examples/dial.rs) is a complete public caller. In this smaller example the measured rim is angular. A mark a quarter of the way around is also the place nearest the pointer.

```rust
use lorien::{Error, Point, Trace};

let rim = Trace::<5>::through(&[
    [0., -1.], [1., 0.], [0., 1.], [-1., 0.], [0., -1.]
])?;
let face = rim.line().enclose()?;
let edge = face.boundary();
let mark = edge.at(0.25)?.point;
assert_eq!(edge.nearest(Point::new(2., 0.))?.point, mark);
assert!(face.contains(Point::default(), 0.)?);
assert!(!face.contains(Point::new(2., 0.), 0.)?);
# Ok::<(), Error>(())
```

## Three placements

```rust
use lorien::{Error, Point, Trace};

let route = Trace::<3>::through(&[
    Point::new(10., 10.), Point::new(110., 10.), Point::new(110., 60.)
])?;
let line = route.line();
let buttons = [0.2, 0.5, 0.8].map(|address| line.at(address));
assert_eq!(buttons[2]?.point, Point::new(110., 30.));
let playhead = line.nearest(Point::new(103., 30.))?;
assert!((playhead.fraction - 0.8).abs() < 1e-12);

let [head, tail] = line.split(playhead.fraction)?;
let whole = head.join(tail)?;
let mut samples = [Point::default(); 101];
whole.distribute(&mut samples)?;
assert_eq!(samples[80], playhead.point);
# Ok::<(), Error>(())
```

- To place a named mark, keep its ID and fraction in the caller. A slot in the vertex array is never an ID. A line's direction follows traversal. At a corner use the outgoing segment, at the far end the incoming one. A point has zero direction.
- `Line::through` measures vertices. `Line::sample` takes evenly spaced values of a parameter. `line.at` and `line.distribute` use fractions of **length**. Use `walk` for every measured corner. Sparse samples alone can miss a corner.
- A cut keeps the shared knot slice, direction and absolute offsets. Endpoint cuts may leave a point. A point may divide into points. An interior cut of a nonzero span returns `Error::Precision` if the measured address rounds onto either end. Keep the original span in that case. `join` accepts adjacent spans on that very slice. Reverse the order and the spans to travel backwards. Independent saved curves use One Path's own join and ID rules.
- `line.nearest(p)` chooses the first pass on an exact tie, including an edge followed by its exact retrace. It returns a fraction in traversal order. Reversing a line changes the order. Nearby edges compete by perpendicular distance along their interiors and by distance to their ends. No snapping threshold applies. A public fraction has finite resolution. If it sends a selected vertex to a different point, collapses a distinct interior projection onto an end, or misses the projected point by more than one millionth of that edge’s length, the query returns `Error::Precision`. The line remains available. Use `walk` for its original vertices, or measure a shorter local route for finer input.
- `line.enclose()` uses even-odd containment on a closed trace. It keeps the boundary usable separately. The optional hit radius uses the line's units and round corners. Even at radius zero, containment allows numerical uncertainty on each axis separately, estimated as eight times machine epsilon times the local edge extent plus half the spacing of representable numbers at the query coordinate. This can still affect very small features at large offsets. Measure in a nearby frame when possible. The signed area counts winding. At a self-intersection it can differ from the visible area. The [curve library](one-path/src/lib.rs) retains true arcs and holes. Select a measurement resolution for the current view. Keep the curve as the source.
- An `Area` has a two-way coordinate map. A root can be any well-conditioned affine `Frame`, including a reflected or skewed one. The divider is expressed in its parent's **local** coordinates. It must cross opposite edges exactly once along each row or each column, with strictly increasing or decreasing progress on that axis. A loop still works as a line or outline.
- `division.edge(t)` measures progress along the **crossing axis**. `division.line().at(t)` measures the local seam's **length**. For a [nested division](tests/divide.rs), a straight local seam can project to a curve. Sample `division.edge(t)` at the resolution needed for the drawing. To place a handle by distance on screen, measure that projected trace. A stretched frame generally changes the answer.
- Both children include the seam. `pick` gives ties to the left or upper child, including the calculated round-off band. Both selection and child admission compare in the parent’s coordinates. The chosen child accepts the point. Querying outside returns `Error::Outside`.

## Bounds

Each coordinate entering a measured line or frame is finite with magnitude at most 10¹². A line accepts 1–65,535 samples and coalesces coincident neighbours. A nonzero segment shorter than 10⁻¹⁴⁰ or too small to advance accumulated length is refused. A zero-length line remains a valid address. The fixed owner `Trace<N>` uses inline storage. For long traces use `Line` over caller-provided storage. Failed measurement may leave scratch partly written. Use a spare buffer to keep a previous frame available.

Up to 24 divisions can be nested. Frames reject singular and poorly conditioned bases. Input uncertainty is estimated per axis through each transform, including the steepest crossing and narrowest part. A division that would exceed one part per million of either child's local coordinates is refused. This is a conservative numerical check, not a formal error proof.

A measured line takes one pass. Arbitrary placement costs a binary search, a dense batch one directed walk plus its output. Sparse placement switches back to indexed queries. Projection to the nearest segment and containment scan the span. Crossing a divided area takes one binary search per level. All results borrow or use caller storage.
