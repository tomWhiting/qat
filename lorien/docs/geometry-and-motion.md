# Lorien implementation reference

[Concepts and terminology](../CONCEPTS.md) · [Rust API examples](../API.md) · [Current coverage](design.md)

The tables below describe the Rust interfaces, what a component supplies and what the host must do. The examples use the current names in the code.

[Geometry](#geometry) · [Appearance](#appearance) · [Layout](#layout) · [Composition](#composition) · [Continuity](#continuity) · [Navigation](#navigation)

| On the timeline | Who decides |
|---|---|
| How long the line is and where its quarter point lies | Geometry measures the route |
| Which event belongs there | The application supplies the time and identity. The composition maps time to distance |
| How thick the line looks | The composition chooses a stroke. The renderer paints it |
| How close a press must be | The host supplies input. The component tests it against the presented geometry |

## Geometry

Lorien has three geometric primitives. Each can be drawn, provide a location, or do both. A **location** can exist without any drawing or interaction.

| Primitive | What it describes | As a visible element | As a place |
|---|---|---|---|
| Point | A position | A dot marking an event | An anchor for its label |
| Line | An ordered route | A timeline | Positions along the timeline |
| Region | An interior and its boundary | A filled interval | Room for the events in that interval |

### Point

[`Point`](../src/point.rs) holds two numbers, `x` and `y`. They can describe a position or a displacement. The caller supplies the coordinate system. Two subjects can occupy exactly the same point.

| Property or operation | Meaning |
|---|---|
| Position | A location relative to an origin |
| Offset | A displacement from another position, such as 12 units above an event |
| `distance` | Straight-line distance to another point |
| `toward` | A position a fraction of the way to another point. Fractions beyond either end extrapolate |

A **frame** supplies an origin and two independent vectors, across and down. `Frame::at` takes a local position into the enclosing coordinates. `local` takes it back. `place` composes two frames. Rotation, reflection and shear are possible. A frame can map positions beyond its unit square.

### Line

A [`Line`](../src/line.rs) is a directed span of a measured sequence of points. Its shape comes from the route. A straight segment, a sampled curve and a closed loop all support the same operations.

| Property or operation | What the line provides |
|---|---|
| Shape | `through` measures supplied points. `sample` evaluates a function at the supplied resolution. The measured line connects samples with straight segments |
| Start and end | `at(0.0)` and `at(1.0)`, in traversal order |
| Length | `length()` sums distance along the span in the coordinates where it was measured |
| Position and direction | `at(f)` returns a `Location` containing a point, a direction and the fraction of measured length |
| Projection | `nearest(p)` finds the nearest location on the span. An exact tie selects the first in traversal order |
| Distribution | `distribute` places evenly spaced points. `walk` visits the endpoints and intervening vertices with distance travelled |
| Reversal | `reverse` traverses the same geometry from the other end |
| Split and join | `split(f)` shares the cut point and underlying storage. `join` accepts adjacent, consistently directed spans of that same measured trace |
| Enclosure | `enclose` gives a closed line an interior that can be tested for membership |

At a corner the direction follows the departing segment. At the end it follows the arriving segment. A zero-length line still supplies a position. Its direction is zero.

**An anchor along a line is an address.** A component can keep several fractions on the same line and resolve each when it draws. The component owns those anchors and decides what each one means.

#### Worked example · an event at 15 seconds

On a linear one-minute timeline, the event belongs at `15 / 60 = 0.25`. Draw the line from `(20, 80)` to `(220, 80)`.

| Decision | Result |
|---|---|
| Measure the line | 200 units long |
| Resolve `line.at(0.25)` | 50 units from the start, at `(70, 80)`, facing right |
| Place the label with offset `(0, -12)` | With y increasing downwards, the label sits at `(70, 68)`. The event stays at `(70, 80)` |
| Increase the stroke from 1 to 4 units | Both positions stay put |
| Bend the timeline | Recompute the position at a quarter of the new measured length |
| Reverse traversal while preserving the physical event position | Use `0.75` on the reversed line. Keep the event time of 15 seconds |

Keep the event's time and identity. If the visible interval changes, derive a fresh fraction from that interval. A fraction alone cannot recover the original time.

### Region

Two interfaces answer different questions about a region.

| Interface | Available properties and operations | Typical use |
|---|---|---|
| [`Outline`](../src/line.rs) | Closed boundary, signed area, even–odd containment including the edge, optional tolerance | Decide whether a pointer is inside an irregular shape |
| [`Area`](../src/area.rs) | A local unit square, mapping in both directions, logical spans, depth and subdivision | Place a control in a dock and map a press back into it |

An outline can enclose a shape without defining how to arrange things inside. A mapped area gives every interior position an address `(u, v)` from 0 to 1 on each axis. `at(u, v)` locates it in the world. `local(p)` recovers its address and rejects outside positions. A rectangular root can have children with curved edges.

## Appearance

The component chooses what to show. The renderer turns it into pixels. Appearance and the size of an input target can vary independently of geometry.

| Visible mark | Drawing choices | Independent interaction choice |
|---|---|---|
| Dot at a point | Size, shape, colour, opacity | How close a press must be |
| Stroke along a line | Thickness, colour, caps, joins, dashes, width scaling | How far from the route a press can land |
| Painted region | Fill, opacity, boundary stroke, clipping | Whether the interior, edge or a particular control responds |

For example, a one-pixel line can accept a press six pixels away. The caller can compare the pointer with `nearest(pointer).point` in screen coordinates. Widening that allowance leaves the stroke unchanged.

The companion [One Path library](../one-path/src/lib.rs) stores source curves and has its own `Style`. Its defaults are a solid unit-width stroke in the current colour, round caps and joins, full opacity, constant stroke width and no fill. It also supports dash offset, fill rule and miter limit. These are One Path settings. Individual Lorien renderers support different subsets. See the [renderer review](rendering-review.md).

## Layout

**Containment** gives something room. **Anchoring** gives it a position to follow. A **dock** is the place an enclosing composition offers another element. It can be a point, a measured position on a line or an area with room for a layout.

### Following a line

[`Attachment`](../components/src/attachment.rs) takes a line, an anchor fraction and a local offset. The choice determines which movement the attached object inherits.

| Mode | What follows the line | Example |
|---|---|---|
| `Carry` | Position. The offset keeps its original axes | An upright label |
| `Turn` | Position and direction. The local x axis follows the tangent | A train turning around a bend |
| `Bend` | Each sample moves x units along the route, then y units perpendicular to it | A band conforming to the track |

On a rightward line in screen coordinates, positive perpendicular offset points down. Turn and Bend need a direction. Bend rejects travel past an endpoint. A caller with a smooth source curve can supply its own tangent through `place_with`.

### Splitting a region

Split the viewport into left and right, then split the right half into upper and lower regions. The result has three usable leaves. The original viewport and the right half remain available as parents.

[`Area::divide`](../src/area.rs) takes a line in the parent's local coordinates. It must cross between opposite edges without folding back or collapsing either child. The resulting `Division` retains the parent, axis, shared line and two children. Both children include the seam. `pick` assigns a seam press to the left or upper child.

Three ways of asking for the middle can yield three different points on a bent seam.

| Wanted position | Measurement |
|---|---|
| Halfway down a vertical split | `division.edge(0.5)` uses the parent's vertical coordinate |
| Halfway along the local seam | `division.line().at(0.5)` uses local distance |
| Halfway along the visible stroke | Project the seam into screen coordinates, measure that trace and use its halfway point |

The current [geometry limits](../API.md#bounds) include 65,535 samples per measured line and 24 nested mapped divisions. The latter limits one layout tree. A navigation route can go further.

## Composition

A **subject** is the thing someone is working with. A **presentation** is how it is expressed here and now. A **composition** brings parts together around a subject, gives them meaning and defines what someone can do with them.

| Term | Current meaning | Example |
|---|---|---|
| Particle | A small composition made from primitives. It can represent an atom at a distance | A point of light in a bank of instruments |
| Atom | One recognisable subject, potentially with several presentations and controls | A signal ring that can grow into an adjustable mixer |
| Space | A place with independently reachable contents and a way to orient among them. Spaces can nest | The mixer opened into individual tracks |

### Choosing detail

[`detail`](../components/src/detail.rs) takes an area and an ordered list of presentations with minimum width and height. The first that fits both logical spans wins. If none fits, the result is `Detail::Particle` at the dock's centre. For nested bends, the spans are conservative measures of local room.

The [500-instrument example](../web/tests/bank.rs) offers a mixer at 320 × 200 and a ring at 64 × 64. In a 40 × 32 cell it gets a point. Those sizes belong to the example. A large screen can contain all three presentations at once.

The selector chooses a form. The author connects the forms through movement. Resizing a dock alone must preserve the edit and leave the person in the same space.

## Continuity

**Design rule.** Each moving part has an origin and destination. A point can open into a region, a boundary can divide into tracks, and the tracks can gather again. The person should be able to interrupt the movement and recognise the way back.

| Rust concept | What it carries |
|---|---|
| [`Motion`](../src/motion.rs) | One movement between arrangements. A slot travels to a point or gathers into another slot |
| `Journey` | Several movements sampled with one progress value. A new plan starts at the last accepted arrangement and replaces the old route |
| `Slot` and `Placement` | A part's position and degree of separation from its source. A placement can carry local drawing along a measured route |
| [`Composition`](../components/src/composition.rs) | Distinct subject IDs in a fixed number of slots, the last accepted pick positions and any held press |

With `Composition`, a visible slot cannot silently take a replacement ID. A press stays with its subject as parts move. Folding that subject away cancels the press. `unfold` joins an outer part to a child composition with the same root ID. Both use the same moving point at the handover.

The caller supplies stable identities, hit shapes, timing and the final drawing. It must keep the accepted state through interruptions, including resize. Starting a fresh composition discards that history. A successful geometry calculation alone cannot establish visual continuity.

New information has its own history. Discovering an existing task, creating one and losing access to one are different events. A notice can report an arrival whose origin is unknown.

## Navigation

[`Navigation`](../components/src/navigation.rs) defines movement **across**, **in depth** and **through time**. Each direction can be free, guided by supplied links or disabled. Explicit exit remains a separate action.

- **Attraction** shapes the approach to a chosen subject. [`Approach`](../components/src/passage.rs) keeps the original anchor and pointer. Its curve can be straight, gentle or late.
- **Settling** brings a subject to rest. A dead zone absorbs initial drag. Hold strength resists further movement. `Landing` filters wheel momentum after arrival.
- **Navigational continuity** is optional. Where required, each atom has a way in and each entered space has a way out to the root. `check_routes` checks the supplied declarations. The application must verify that each link exists, is reachable and is permitted.

### Navigation in practice

- A straight approach moves the selected centre linearly with progress. The scale still changes exponentially. Gentle and late approaches use different curves. The caller chooses the subject and supplies progress.
- For a drag, `Stop::drag` takes total displacement from rest. With a dead zone of 8 units and a displacement of 20, 12 units remain. A hold of 0 passes all 12, a hold of 0.5 passes 6 and a hold of 1 passes none. The caller can choose different values for each view.
- Wheel landing uses a separate history of signed deltas and timestamps. The drag calculation alone cannot predict how a flick will settle.
- [Relay](../web/relay.mjs) chooses how inputs map to actions. It excludes connections from inward wheel travel. Activating one follows it. Zooming out uses containment at the destination. Escape retraces history.

See the [navigation checks](../components/tests/navigation.rs) and [current limits](design.md). The navigation API has no universal gravity calculation or automatic scale modifier.
