# One path on desktop and in the browser

The [reference API](../API.md) still defines the drawing vocabulary.
The [geometry source](../../../../../lorien/one-path/) now lives in Lorien.
This workspace keeps the original study commands and builds that same source
with the score bridge enabled. It uses only the standard library and the
repository's JSON reader. Drawing and time stay in the player.

From `ops-bench/examples/atoms/bend`, using Node with type stripping,
Rust with the wasm32-unknown-unknown standard library and a Chromium
executable in `CHROME`, run the following.

```sh
(cd core && cargo test --offline && cargo build --offline --release --bins && cargo build --offline --release --lib --target wasm32-unknown-unknown)
node check.mjs
node split.mjs
node reuse.mjs "$CHROME"
node parity.mjs
node pack-core.mjs
node compare-check.mjs "$CHROME"
```

Open `target/atoms/compare.html` under the repository root. Play Orbit
or Handoff and switch engines while moving. Drag to revisit an instant.
The scores are identical TypeScript modules [bound at packing time](../pack-core.mjs)
to different implementations. Both draw through the same SVG adapter.
[Handoff](../handoff.ts) is the supplied scene with its minimum opening
removed. It uses a freehand line joined to two arcs.

## Native use

```rust
use one_path::{Id, Mode, Path, Result};

fn frame(t: f64) -> Result<Path> {
    let ring = Path::circle([0., 0.], 40., 90.)?.named(Id::Number(7))?;
    let line = Path::line([-100., 0.], [100., 0.])?;
    let bent = ring.between(&line, t, Mode::Bend)?;
    let pieces = bent.cuts(&[0., 0.5, 0.5, 1.])?;
    let whole = Path::join(&pieces)?;
    Path::load(whole.save()?.as_bytes())
}
```

[Path](../../../../../lorien/one-path/src/lib.rs) has point, line, polyline, polygon, circle, ellipse,
arc (two radii), rect and path (samples and smoothing flag). Use holes
for extra contours, named for IDs and ink with a Style for paint. Use
split for a count, cuts for ordered fractions and trim for a slice.
[Measurement](../../../../../lorien/one-path/src/sample.rs) takes explicit zoom. Along returns position,
unit direction and clockwise degrees. Node::group accepts a Transform
with an optional clip. Bounds are before clipping. Keep explicit IDs on
objects that must match across independent construction. Automatic IDs
hash geometry, which can differ by a floating point rounding unit.
Existing IDs and source records survive [save/load](../../../../../lorien/one-path/src/saved.rs).

[WebAssembly](../../../../../lorien/one-path/src/web.rs) builds the same crate. The [JS bridge](../bridge.mjs)
exposes the operations used by the two scores and a persistence boundary.
It is a demonstration adapter. It handles single-contour round solid
strokes in the player. The full native vocabulary can also be evaluated
from saved records. The host keeps groups and display keys, resets temporary
handles each frame and copies sampled Float64 values before the next call.
Frame evaluation uses no JSON. A handle is invalid after its slot is reset.

## Checks and limits

[Parity](../parity.mjs) constructs 22 cases independently on both sides
and reads 198 reference records in native and Wasm, including all pairs
of the nine shortcuts in both modes. It checks reloaded geometry, style,
source, identity, length, direction and transformed bounds. Where meshes
differ, it compares positions at the union of normalised length stops.
One nested blend yielded 112 vertices versus 113. The maximum separation
across cases was below 0.001 pixels at zoom 1. The analytic tests permit
eight path-length ULPs for cancellation near zero plus 1e-10 relative
to the measured quantity or one. The tests include 15 rejected records,
17 shared invalid operations and [native limit tests](tests/limits.rs).

Native safety limits include 8 MiB per saved record, 4,096 bytes per ID,
safe integer IDs, 64 curve levels, 131,072 expanded nodes or knots,
65,536 output vertices, a traversal budget of 1,048,576 samples, and
finite coordinate magnitudes through 1e140. The score adapter allows
32,768 live handles, 196,616 numeric entries per exchange and 1 MiB
cumulative imports before a full reset. A record crossing that buffer
uses one entry per byte. These are explicit study bounds. They do not
prove safety against every possible input or host memory exhaustion.

[Timing and memory evidence](../../../../../docs/research/one-path.md)
covers the bend and sampling kernel only.

## Bulk geometry

`p.along_into(&fractions, zoom, &mut out)` fills four f64 values per
fraction. A single contour measurement serves all requests. The limit is
65,536 fractions in native Rust, 32,768 in the JS adapter and 1,048,576
contour visits per call. Use smaller batches for many holes. Scalar
subtraction order at contour boundaries is retained.

`one_path::sample_between(&[(&a, &b, 0.5, Mode::Bend)], zoom, &mut out)`
returns the count of f64 values in the [packed geometry](../API.md#many-bends-one-transfer).
Read only that prefix on success. Rust may leave partial scratch data
on failure. The JS adapter copies on success only. Ordinary flattening
limits still apply, with a shared 1,048,576-vertex work budget. Batches
are limited to 65,536 pairs natively and 4,096 in the adapter. The
existing Wasm exchange area has 196,616 f64 slots. Reduce a batch when
its output is too large. One highly detailed path may need its own call.

Run `cargo test --offline --test stream` in this directory and
`node stream-check.mjs` in its parent after rebuilding Wasm. The tests
cover exhausted output, invalid inputs, contour seams, mixed modes,
direction, zoom, handle counts and caller storage after reset.
