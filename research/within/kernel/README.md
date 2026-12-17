# One changed mark

How much work does a caret owe the rest of the page?

[The kernel](lib.rs) takes device-space geometry. A square is a rectangle,
a circle is a short rounded bar, and lines and triangles use horizontal
slices. A word is a run of placed glyphs. [All of them](ink.rs) deposit
fractional coverage on the same surface. The caller decides where a word
starts, how to pick it and where it goes. The kernel has no clock.

Two reusable lists hold visible commands. Skip their common prefix, align
the tails and enclose both sides of each mismatch in one rectangle.
Erase it and replay the intersecting marks in order. Equal frames transfer
nothing. Distant changes can cost a whole frame. The scan costs time
proportional to visible commands.

The standalone crate and both browser studies share source with zero Cargo
dependencies. V uses the immediate ink operations. [Page](../page/README.md)
uses the retained kernel in Wasm. The browser supplies font masks, input
and presentation.

```rust
use within_kernel::{Kernel, Shape, ink::BLUE};
let mut k = Kernel::default();
let s = k.begin(480, 320);
s.circle([30., 50.], 8., BLUE);
s.push(Shape::Triangle([[50., 40.], [60., 60.], [70., 40.]]), BLUE);
k.finish(&[]);
let [left, top, right, bottom] = k.damage();
let rgba = k.pixels();
```

Supply finite geometry, valid glyph indices and a stable atlas through
finish. Call invalidate before replacing the atlas or losing a destination.
The caller bounds dimensions and mark count. Page limits the backing
plane to 3000 × 2000 and input to 65,536 UTF-16 units. Lists and atlas
storage are additional. This is a trusted drawing API.

## Reproduce

Run `./check.sh /absolute/path/to/chrome` here with Rust including
`wasm32-unknown-unknown`, Node and Chrome. Add `gpu` as the second
argument for the optional WebGPU comparison. That comparison requires
an adapter and fails if the presenter misses budget. The offline page
is `../page/target/within.html`. Append `?gpu` to try WebGPU.

To compare an earlier packed page, keep it as
`../page/target/baseline-80c2e83.html`. From [page](../page/), run
the following for N equal to 1 and 10, using the same Chrome binary.

```sh
for mode in baseline-80c2e83 within gpu gpu within baseline-80c2e83
do
  node cadence.mjs "$CHROME" 1440 900 2 "$N" "$mode"
done
```

Add `hash` after the mode to compare screen captures separately. Compare
output arrays with `cmp`. The GPU test also destroys the device and
compares the recovered screen. The driver samples the browser compositor
because drawing the presented WebGPU canvas into a 2D context returned
identical empty images and shared-image errors here.

## Rejection cases

- Require correct text and caret in the first available callback, no
  repeated paint on unchanged release, and matching captured screens.
- At 1440 × 900, scale 2, the horizontal move gets 8 KiB of dirty pixels,
  the edit gets 1.5 MiB and Wasm linear memory gets 22 MiB with no growth
  after warmup. These budgets apply to this workload.
- A 120 Hz interval is 8.33 ms. Allow 4 ms at p95 for editing work and
  1 ms for the arrow. The [driver](../page/cadence.mjs) times the record
  function plus first paint through submission. It reports wait and
  elapsed time separately. GPU completion, scanout, physical memory and
  total CPU are outside that measurement.
- [Pressure](examples/pressure.rs) rebuilds 10,000 shapes on a 1600 × 1600
  plane. Give one moving triangle 1 KiB of damage. Compare every frame
  to a forced full redraw. Track the all-moving cost against 8.33 ms
  separately. [Tests](tests/retained.rs) also insert and remove marks,
  overlap text, resize and replace the atlas.

## 18 December 2026

M5 Pro, macOS 26.6.2, Rust 1.100.1 release, Node 26.13.1, headless
Chrome 159.0.8154.108 on Metal. One-minute load average was 3.21 at
start and 3.05 at end. Display links were unavailable.

The surface was 2880 × 1634. Use the 500-word ferry passage once and
repeated ten times. Warm masks, start at offset 20, alternate insertion
of a and backspace, then left and right. Hold for three callbacks and
release for two. A continuous callback counter runs during measurement.
Discard four edits and two arrows per run. Each pair below gives p95
in milliseconds from two runs, 36 edits and 12 arrows per run.

| Words | Presenter | Edit work | Arrow work | Wasm bytes |
| ---: | --- | ---: | ---: | ---: |
| 500 | 80c2e83 | 3.5 / 3.0 | 3.5 / 2.7 | 20,250,624 |
| 500 | Canvas | 3.0 / 2.6 | 0.6 / 0.4 | 20,774,912 |
| 500 | WebGPU | 4.4 / 4.6 | 1.3 / 1.2 | 20,774,912 |
| 5,000 | 80c2e83 | 4.0 / 4.7 | 2.7 / 3.4 | 21,561,344 |
| 5,000 | Canvas | 1.2 / 3.2 | 0.3 / 0.5 | 21,692,416 |
| 5,000 | WebGPU | 1.8 / 5.0 | 1.0 / 1.2 | 21,889,024 |

All 48 measured Canvas arrows reached the first callback. Previously all
48 reached the second. All 144 edits reached the first callback in both
versions. Duplicate paints on unchanged releases fell from 192 to zero.
All 16 captured screens agreed across all three paths. Page asked for
5,200 bytes on a move and 1,305,696 on an edit, previously 18,823,680
each. These are logical rectangles. A strided source, browser copies
and the GPU's full-screen presentation pass can cost more.

Native pressure over 100 frames after four warmups took 73 / 79 µs at
median / p95 with one mark moving and 5,136 / 5,686 µs with all moving.
Peak damage was 896 and 10,233,600 bytes respectively. Comparison and
reference drawing were outside timing.

Keep Canvas as default. [WebGPU](../page/gpu.js) missed timing limits
in three of four runs. It retains a texture, updates the changed region
and presents it with a WGSL triangle. Rust still rasterises the shapes.
The next comparison should move coverage to the GPU and send compact
geometry, especially for whole-view motion. Measure on a physical display
before claiming input-to-screen latency.

Packed HTML SHA-256 for 80c2e83 and the candidate in this revision

```text
d1d7ff24f24fbcf39fa65d56bff19538b6b08f5770e916d18480dca5a2507b6e
a6c78b376edff7e1650a67fd96ee37c080e4cd6e7c14dc4aa8ee0e70b79f7076
```
