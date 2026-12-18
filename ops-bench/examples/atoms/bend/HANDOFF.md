# One path · round 3

Both parts exercised. The [build and checks](core/README.md) recreate
`target/atoms/compare.html`. Play Orbit or Handoff and switch TypeScript /
Rust during the move. V15 remains a separate player. No installs, shared
suite, commits or edits to the external scene.

- Split now names pieces by typed parent and ordinal. Chrome went from
  4,500 replacement SVG elements to zero over 500 frames. Empty cuts,
  nested JSON joins, specific errors, the [equal-gap example](API.md#equal-gaps-between-unequal-pieces)
  and 2,501 handoff positions without the epsilon passed.
- Orbit's slider can round to zero one frame early. After waiting for the
  actual stop, the same exact SVG assertion passed twice with WebGPU
  available and once with it disabled. TypeScript, Deno, release builds,
  both Clippy targets and three Rust limit tests passed.
- The Rust crate, native and Wasm, read and returned 198 reference
  records. The tests include 22 independent native constructions,
  15 invalid records and 17 common invalid operations. Largest measured
  contour difference under 0.001 px. Chrome sampled 17 points on each
  path at 242 positions across both scores. No measurable shift on switch.
- [Timing and memory](../../../../docs/research/one-path.md) include the
  Wasm crossing. Both Rust variants ran faster here. Wasm had higher
  peak process RSS than TypeScript. These first measurements end before drawing.
- [The heading flip](API.md#opposite-headings) is real. Retarget from the
  current pose or hold a consistent turning side. No change to that law.

The browser adapter exposes the two scores' subset. Use the native API
for the full vocabulary. Bounds and test limits are in the build notes.
No open decision blocks this study. Native GPU drawing and text remain
outside this round.

## Harbour · measuring and drawing

Open `target/atoms/groove.html`. [Build and gestures](groove/README.md)
and [timings](../../../../docs/research/one-path.md#reuse-the-measurement--18-december-2026).
The existing bend, compare, path, field and index HTML files still
match their pre-experiment SHA-256 values. In a separately packed copy
using the current library, the original comparison driver measured zero
change on Orbit and Handoff while switching engines.

- The [adapter](bridge.mjs) adds two optional batch calls. No new shape,
  time, interaction or sound policy entered the geometry library.
  Scalar comparisons, eight Rust tests, both Clippy targets, reference
  parity, strict TypeScript checks and Deno lint passed.
- A second drawing jumped 225 pixels in one frame. Retaining the pose
  fixed that but reversing an entire line then collapsed it to 19 pixels.
  Bending from the old route now keeps the drawing's observed bounding
  diagonal above 493 pixels in [the reversal](groove/reverse.mjs).
- End in Oars reached the first sample of Gull. [The caller test](groove/check.mjs)
  now requires sample 177599. It passed in Chrome with WebGPU and
  Canvas, including interruption, saved route, local zoom, keyboard,
  reduced motion, playback clock and two idle animation frames.
  [Emulated touch](groove/touch.mjs) kept the same instant and marker
  through loss of the test device and fallback to Canvas.
- The audio sink was disconnected. Physical playback synchronisation,
  real touch, screen readers, unusual GPU drivers and native drawing
  remain unverified. At an exact self-crossing two times can occupy the
  same pixel. Try the keys or switch to Line.
