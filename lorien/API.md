# Draw something and put something there

A point gives a position. A line adds a way along. A region adds an inside. Any of the three can be drawn, provide a place for something else, or do both.

## A first particle and atom

Imagine a meter. A tick is a particle made from two points and a line. The meter is an atom with a value, a track and ticks. Its track can be invisible and still place the ticks and handle input. These roles need no registration.

```rust
use lorien::{Area, Error, Line, Point, Trace};

fn tick(track: Line<'_>, value: f64) -> Result<Trace<2>, Error> {
    let at = track.at(value)?;
    let p = at.point;
    let d = at.direction;
    let tip = Point::new(p.x + 6. * d.y, p.y - 6. * d.x);
    Trace::through(&[p, tip])
}

let meter = Area::rect(Point::default(), 200., 60.)?;
let rail = Trace::<2>::through(&[meter.at(0.1, 0.5)?, meter.at(0.9, 0.5)?])?;
let track = rail.line();
let pointer = Point::new(60., 32.);
let value = track.nearest(pointer)?.fraction;
let needle = tick(track, value)?;
assert_eq!(value, 0.25);
assert_eq!(needle.line().at(0.)?.point, Point::new(60., 30.));
# Ok::<(), Error>(())
```

Keep the value with the meter. When its region changes, measure the rail again and place the same value on it. A keyboard adjustment changes that same value. The host decides how close a pointer must be to start a drag. Capture the subject at pickup so a later rearrangement cannot redirect the edit.

| Need | Use |
|---|---|
| A position in a coordinate system | `Point` and `Frame` |
| Travel or pick along a route | `Line::at` and `Line::nearest` |
| Membership inside a closed line | `Line::enclose` and `Outline::contains` |
| Placement and input inside a mapped region | `Area::at` and `Area::local` |
| Two neighbours with one shared edge | `Area::divide` and `Division::pick` |
| Parts with independent movement | [Give each a slot](#move-divide-and-gather) |

## A shared boundary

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

In this example the measured rim is angular. A mark a quarter of the way around is also the place nearest the pointer.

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

## Fit an atom to its dock

Pass the actual child of a division to `lorien_components::detail`. Give it pairs of minimum size and presentation, in preference order. For example, use `(Point::new(320., 200.), "mix")` followed by `(Point::new(64., 64.), "ring")`. The first fit wins. A smaller dock returns `Detail::Particle(centre)`. Draw that point or put your own particle there. The selector chooses a presentation. The author carries the same subject and edit through the change and [connects each form to the previous pose](#move-divide-and-gather). Entry is a separate action.

`Area::spans()` measures the local axes. Rectangular cuts give the actual width and height. For a nested dock, each curved cut contributes its narrowest share over the interval the dock occupies. A pinch elsewhere in the parent has no effect. With successive bends the product of these minima can still be conservative. These scales do not guarantee a rectangular text box will fit a warped shape. For a [timeline label](components/tests/dock.rs), keep the event fraction and change only the normal offset.

The [bank exercise](web/tests/bank.rs) visits 500 point-sized docks and builds one Duet score. Run `cargo test --offline --locked -p lorien-web --test bank`.

## Arrange a page

[`Rows`](components/src/rows.rs) in `lorien-components` borrows an `Area` and a count. A row can carry a waveform or locate a change in a list. `rows.at(index, along)` returns a position on its centre line. `rows.pick(point)` returns the zero-based index in this drawing. Resolve that position to a stable subject while the current ordering still applies. The [revision exercise](components/tests/revision.rs) shows how replaying either the point or the index after an insertion would open the wrong file.

Rows have equal height in the local region. Rotation and bent dividers carry them with it. At each shared boundary the earlier row wins, as in `Division::pick`. For a custom layout using a constant local coordinate, `area.boundary_tolerance(axis)` gives the same rounding allowance. Compare against the local boundary plus that value. Sloped dividers use their own calculation.

A page accepts 0–65,535 rows. Empty pages have no positions. Larger counts return `Capacity`. Missing rows and outside hits return `Outside`. Placement checks that the result picks the same row or returns `Precision`. There is no per-row storage. A pick takes one inverse mapping and at most 16 boundary comparisons. This is a numerical bound. The caller decides how many rows a person can actually use.

## Move, divide and gather

`Motion` connects the same small set of attachment points across a change. A line supplies a point through `line.at(f)?.point`, a region through `area.at(u, v)?`. Here a stop gives its position to two labels.

```rust
use lorien::{Error, Motion, Point, Target::{At, Joined}};

let stop = Point::new(60., 40.);
let closed = Motion::from_point(stop)?;
let open = closed.to([At(stop), At(Point::new(60., 64.)), At(Point::new(60., 82.))])?;
let [_, name, time] = open.at(0.5)?;
assert_eq!(name.point(), Point::new(60., 52.));
let type_size = 14. * time.separation();
assert_eq!(type_size, 7.);
let back = open.to([At(stop), Joined(0), Joined(0)])?;
assert_eq!(back.at(0.5)?, open.at(0.5)?);
# Ok::<(), Error>(())
```

Every slot starts on the first point. When planning ahead, each leg starts at the preceding destinations. An independent point moves. A joined point separates from its parent or stays with it. A gathering point meets its destination before losing its extent. The parent of a separating or gathering part must survive the leg. A missing parent, cycle or direct exchange fails with `Error::Unrelated`. Reverse an unfinished leg by sampling it at decreasing fractions.

For interactive work, call `present` on the retained movement. The first attempt ends planning ahead. Each subsequent `to` starts at the last successful pose, including a partly separated label. Before the first success that means the starting arrangement. A preview with `at` never advances playback. Build into scratch storage and publish only on success. The core cannot roll back writes the caller already made.

```rust
use lorien::{Error, Motion, Point, Target::{At, Joined}};
let stop = Point::default();
let mut opening = Motion::from_point(stop)?.to([At(stop), At(Point::new(0., 40.))])?;
let position = opening.present(0.25, |[_, label]| Ok(label.point()))?;
let back = opening.to([At(stop), Joined(0)])?;
assert_eq!(back.at(0.)?[1].point(), position);
assert_eq!(back.at(0.)?[1].separation(), 0.25);
# Ok::<(), Error>(())
```

### Across several movements

Keep a `Journey<N, LEGS>` for one reversible route. Plan once. Each destination takes an equal share of progress from 0 to 1. For two movements the join is at 0.5. Reverse by decreasing progress, even halfway through the second movement. The host decides how fast to travel.

```rust
use lorien::{Error, Journey, Point, Target::{At, Joined}};
let root = Point::default();
let task = Point::new(40., 20.);
let mut route = Journey::<3, 2>::new(root)?;
route.plan(&[
    [At(root), At(task), Joined(1)],
    [At(root), At(task), At(Point::new(80., 20.))],
])?;
let mut draw = |t| route.present(t, |[_, _, step]| Ok((step.point(), step.separation())));
assert_eq!(draw(0.75)?, (Point::new(60., 20.), 0.5));
assert_eq!(draw(0.5)?, (task, 0.));
assert_eq!(draw(0.)?, (root, 0.));
# Ok::<(), Error>(())
```

Call `plan` again only to redirect from the last accepted pose. This replaces the route, including its earlier stops. If you redirect at the map, reversing to 0 now takes you to the map. Include the original dot as a destination to reach it again. An invalid plan leaves the previous route intact.

Each plan needs 1 to `min(LEGS, 65535)` destinations. Sampling goes straight to the requested movement. Storage is fixed at `N` slots for every reserved leg, including unused legs. Planning builds a second array before accepting a replacement. [Measured sizes](docs/research.md#journey-storage) can help choose a budget.

For input, keep a [`Composition`](components/src/lib.rs) from `lorien-components`. Assign a distinct stable ID to each slot. Move subjects by changing their destinations. Only a fully folded slot can take a replacement ID. `press` tests visible slots in order against the last accepted drawing. `release` returns the original subject once, even if another moved under the pointer. Folding it or calling `cancel` ends the gesture. Even if two frames skip over a fold and reopening, the press ends. While a press is held, `Journey::present_tracking` checks just that slot at the stops crossed in either direction. The host supplies the hit shape and checks the action is still available. See the [station with an arriving task](components/tests/station.rs).

### Enter an independently authored part

The [station](components/tests/unfold.rs) can offer Sound without knowing how Sound opens. Give Sound the same root ID as its mark on the map. Write its journey around its own starting point. When someone chooses Sound, call [`map.unfold(t, &mut sound, build)`](components/src/composition.rs). The map travels from 0 to ½. Sound travels from ½ to 1. If the map is already open, start at ½. Decrease the same value to go back. Timing stays with the caller.

The builder receives both sets of slots in map coordinates. Sound’s first slot and its mark on the map are the same moving point. Draw it once, for example with `map.into_iter().chain(sound.into_iter().skip(1))`. Both sets of hit positions follow the drawing. Return a finished packet or an error from this one builder. Separate calls to `present` commit independently. A later host failure cannot roll back a returned packet.

Keep both instances until you fold back to the map. Above ½, an independent presentation, replan or substitute instance returns `Unrelated`, even with matching IDs. For stop i of n in the child, use the whole address `(n+i)/(2*n)`. Only that exact stop counts as the join. An inner route must begin gathered at its original point. An explicit `plan` still replaces that journey’s earlier stops. The pair needs no extra retained history or heap allocation. Scratch space is linear in the two slot counts. Only held subjects need checks across skipped stops.

### When the host rebuilds each frame

Keep one `Option<Motion<N>>` with the component and use `present_after`. The first accepted plan establishes the view. Repeating that plan can move forward or backward. Changing it requires exactly the last accepted starting positions, extents and parent assignments.

```rust
use lorien::{Error, Motion, Point, Target::At};

let root = Point::default();
let pair = |x| [At(root), At(Point::new(x, 0.))];
let plan = |a, b| Motion::from_point(root)?.to(pair(a))?.to(pair(b));
let mut last = None; // Keep this across frames.
plan(30., 30.)?.present_after(&mut last, 1., |_| Ok(()))?;
let jump = plan(290., 290.)?.present_after(&mut last, 0.01, |_| Ok(()));
assert_eq!(jump, Err(Error::Unrelated));
let x = plan(30., 290.)?.present_after(&mut last, 0.01, |[_, part]| Ok(part.point().x))?;
assert_eq!(x, 32.6);
# Ok::<(), Error>(())
```

To redirect midway, call `to` on the retained movement. It carries partially opened parts into the next plan. Return an error from the drawing callback to keep the previous pose. Publish drawing and hit positions together after success.

### What stays attached

The callback receives a `Slot` for each declared part. Keep the same slot for the same subject when the drawing order changes. Use `slot.ink()` for geometry local to this frame, such as the strokes in a station symbol. That gives a `Placement`, which cannot become a slot. A station that travels independently needs its own slot.

These examples must fail to compile. A fresh branch cannot replace a declared part.

```compile_fail,E0599
use lorien::{Motion, Point};
let mut motion = Motion::from_point(Point::default()).unwrap();
motion.present(0.5, |[root]| {
    let _child = root.branch(Point::new(290., 0.), 1.)?;
    Ok(())
}).unwrap();
```

Even a branch of the right slot is local ink.

```compile_fail,E0308
use lorien::{Motion, Point, Slot};
fn station(_anchor: Slot<'_>) {}
let mut motion = Motion::from_point(Point::default()).unwrap();
motion.present(0.5, |[root]| {
    station(root.ink().branch(Point::new(290., 0.), 1.)?);
    Ok(())
}).unwrap();
```

A second seed at identical coordinates cannot supply ink to this presentation.

```compile_fail,E0521
use lorien::{Motion, Point};
let a = Point::default();
let [other] = Motion::from_point(a).unwrap().at(0.).unwrap();
let mut motion = Motion::from_point(a).unwrap();
motion.present(1., |[root]| {
    root.ink().require_same_origin(other)?;
    Ok(())
}).unwrap();
```

A branch can also follow an existing measured line. The part already covered keeps its bends. Start a second line at the returned tip and it will follow the first one home.

```rust
use lorien::{Error, Motion, Point, Trace};

let a = Point::default();
let route = Trace::<3>::through(&[a, Point::new(4., 0.), Point::new(4., 4.)])?;
let [root] = Motion::from_point(a)?.at(0.)?;
let tip = root.follow(route.line(), 0.75, |_| {})?;
assert_eq!(tip.point(), Point::new(4., 2.));
let label = tip.branch(Point::new(8., 2.), 0.5)?;
assert_eq!(root.require_same_origin(label)?.point(), Point::new(6., 2.));
# Ok::<(), Error>(())
```

- `follow` visits the start, every interior knot of the prefix and its tip. Zero distance emits the start once. It checks the cut and exact start before making any calls. A folded mark must separate before it can travel independently.
- `branch` uses the parent's separation times the requested fraction for both displacement and extent. At zero the child remains on the parent. A fraction outside 0–1 or an invalid destination fails even at zero extent.
- `require_same_origin` admits a placement descended from the same geometric point, including across legs. Between unscoped previews this only checks coordinates. Use `present` for drawing. [The shared drawing code](research/rendering-trial/ink.rs) applies this check before writing ink.

Work and storage are linear in the slot count with no heap allocation. The checks cover declared parts in one retained history. The caller still chooses the subject, progress and local drawing. Starting a fresh history, replacing a subject in place or redrawing unrelated detail inside a slot defeats that continuity.

### Rust and Wasm

The examples above use the Rust crate. Run `cargo test --locked --offline -p lorien --doc` here. The same code compiles to Wasm. The gallery exposes study-specific host calls. In [Relay](web/examples/relay_ink.rs), the six overview stations retain slots for one mounted layout. A resize or leaving the overview starts a fresh layout. [The caller test](tests/relay.mjs) checks the actual Wasm packet, including a reordered drawing and a refused jump. Run `just check` to build and exercise it.

[Station](web/src/abi.rs) keeps one composition per Wasm instance. `lorien_station(progress)` returns ten triples of normalised x, y and separation, valid until the next accepted frame. Zero signals refusal. Slot 0 is the root, 1–3 are readings, 4–6 their captions and 7–9 rail endpoints. The [host](web/scores.mjs) tests the drawn rails and passes the slot to `lorien_station_press` and `lorien_station_release`. Release succeeds once on a matching slot. When a rail changes destination, call `lorien_station_cancel` and retire the old controls. Returning to the same agent starts a fresh visit.

## Enter through a mark

The [passage component](components/src/passage.rs) works with points, lines and regions. `approach(size, anchor, pointer, ratio, progress)` returns the parent frame. Anchor and pointer are fractions of the parent. Keep both from the start of the gesture. For keyboard entry use the anchor for both. Magnification begins around the pointer and settles on the anchor. At progress 1 a ratio of 0.25 puts a quarter of the parent across the view. Retrace the same progress values to return.

`span(v, progress)` gives the fraction of the width available at row `v` in the opening. Centre that span on the horizontal midpoint. `perimeter(centre, size, progress)` gives the matching closed `Trace<261>`. Each quarter ellipse uses up to 64 intervals with a target chord error of 0.25 logical pixels. Exceeding that budget returns `Capacity`. At progress 1 all four corners are exact and the first vertex repeats to close the line. The boundary can locate content without any stroke.

In [Wasm](web/src/abi.rs), `lorien_approach` takes width, height, anchor x and y, ratio, progress, then pointer x and y. It returns a pointer to four doubles holding centre x and y, width and height. `lorien_perimeter` returns a pointer to a double holding the vertex count followed by that many pairs of doubles. Each view lasts until the next successful call of that function. Both return null on error. `lorien_span` returns NaN on error.

### Choose a route and settle

Keep a [Navigation](components/src/navigation.rs) value per view. Set `across`, `depth` and `time` independently. Ask `depth.allows(false)` for free movement or `depth.allows(true)` for a provided link. A guided view admits only links. A disabled direction admits neither. Keep explicit exit available separately. The application supplies accessible destinations and version data.

For continuous navigation, call `check_routes(root, here, way_out, destinations)` with the steps home in order and one optional destination per atom. This checks the declarations only. Each supplied atom needs a destination, depth must allow the link, and a non-root exit must end at the root. The host must supply every atom, verify that each step connects and check access at use. A list ending at home can still contain a broken link. Omit the check for a standalone control.

Capture `passage::Approach` at pickup. Choose `Straight`, `Gentle` or `Late`. For a [nested space](components/tests/navigation.rs), call `frame` with a unit size and pass the visible fractions through the current dock. Reuse the same anchor on resize. End the approach on arrival.

`Stop::new(dead_zone, hold)` takes a distance and a fraction. Pass total displacement from rest to `drag`. A hold of 1 leaves only explicit actions. For a wheel, call `land(signed_peak, time_ms, cancelled)` at a crossing. Pass each signed pixel delta, timestamp and moving flag to `roll`. Zero stays put. Use the first admitted delta once, then retire the landing. A fresh push can bypass the coast buffer. Sustained input is judged against recent speed, so a slower steady roll can continue after a hard first push. The gallery uses 80 pixels and zero additional hold. Its Wasm adapter keeps one active wheel stream per viewport instance.

## Bounds

Each coordinate entering a measured line or frame is finite with magnitude at most 10¹². A line accepts 1–65,535 samples and coalesces coincident neighbours. A nonzero segment shorter than 10⁻¹⁴⁰ or too small to advance accumulated length is refused. A zero-length line remains a valid address. The fixed owner `Trace<N>` uses inline storage. For long traces use `Line` over caller-provided storage. Failed measurement may leave scratch partly written. Use a spare buffer to keep a previous frame available.

Up to 24 divisions can be nested. Frames reject singular and poorly conditioned bases. Input uncertainty is estimated per axis through each transform, including the steepest crossing and narrowest part. A division that would exceed one part per million of either child's local coordinates is refused. This is a conservative numerical check, not a formal error proof.

A measured line takes one pass. Arbitrary placement costs a binary search, a dense batch one directed walk plus its output. Sparse placement switches back to indexed queries. Projection to the nearest segment and containment scan the span. Crossing a divided area takes one binary search per level. Measuring a nested dock uses cached extrema for full edges. For a clipped edge it locates the ends by binary search and visits the knots between them. All results borrow or use caller storage.
