# One path · halfway through a bend

Can the same path move between two engines during playback, and what does
it cost to produce the next set of points? This is a study of
[geometry](../../ops-bench/examples/atoms/bend/core/), independent of the
terminal reader. Revisit the choice of engine after measuring a real
renderer with its own drawing, layout, event and transfer costs.

## Measurement on 18 December 2026

| Paths | Engine | Median ms per frame | Run medians, ms | p90 ms | Peak process MiB |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1,000 | TypeScript | 2.245 | 2.173–2.285 | 2.283 | 99.109 |
| 1,000 | Wasm | 1.016 | 1.009–1.018 | 1.156 | 105.797 |
| 1,000 | Native | 0.359 | 0.357–0.365 | 0.377 | 2.734 |
| 10,000 | TypeScript | 20.830 | 20.822–21.308 | 21.192 | 116.859 |
| 10,000 | Wasm | 9.895 | 9.868–9.925 | 9.984 | 121.469 |
| 10,000 | Native | 3.461 | 3.460–3.486 | 3.545 | 10.234 |

Both Rust builds took less time on this workload. Wasm cost 6.69 and
4.61 MiB more in peak resident memory than the corresponding Node
reference. Wasm linear memory reserved at the end was 3.50 and 9.19 MiB.
The peak includes the runtime, input setup and all warmup. It cannot
isolate allocations by a single frame. No claim about display frame rate.

After the [study build and checks](../../ops-bench/examples/atoms/bend/core/README.md),
run from the repository root on macOS.

```sh
python3 -IB research/one_path.py
```

The [driver](../../research/one_path.py) launches three fresh processes per
engine and size, varying order. In each process the two endpoints for
each path are constructed once. Centres occupy a 100-column grid.
Circle radii cycle from 30 through 50, starting at 90 degrees. Each line
is centred on the circle and 200 units long. Each frame evaluates every
bend at 0.5 and emits all vertices at zoom 1. The checksum sums the
first x coordinate and vertex count for each path. All processes agreed
within 1e-12 relative error. The [JS driver](../../ops-bench/examples/atoms/bend/timing.mjs)
includes two Wasm calls per path and a copy of the flat numeric result.
It retires temporary handles every thousand paths. The [native driver](../../ops-bench/examples/atoms/bend/core/src/bin/timing.rs)
consumes the sampled vectors directly. No rendering, parsing or disk I/O
is timed. Each process warms five frames, then measures 30. The median
uses the 15th ordered frame and p90 the 27th. The table gives the median
of each statistic over processes and the median of their macOS time -l
peak RSS values. Other machine load was uncontrolled. No cache flush.

Darwin arm64, Node 26.13.1, rustc 1.100.1, native aarch64-apple-darwin
and wasm32-unknown-unknown. Release LTO, one codegen unit, panic abort.
Base 129b6e2d6c98beec21ac7a95b0d09555b9698e4d plus uncommitted study.
SHA-256 prefixes for the measured files are c11332583188d0c3 (native),
add3d323cf0c6db6 (Wasm), da20699991339da5 (path.ts),
ce7720d1c5a23fd6 (bridge.mjs) and f14a0331a42d9b24 (timing.mjs).

## Reuse the measurement · 18 December 2026

[Harbour](../../ops-bench/examples/atoms/bend/groove/) asks where to put a
recording along an arbitrary stroke. The drawing needs many positions
at once. A second workload bends many unrelated paths in one frame.
Can a caller pay for the curve once, choose the amount of detail and
reuse its own memory?

### Geometry

Run `node research/one_path_stream.mjs` at the repository root on macOS
after the [release builds](../../ops-bench/examples/atoms/bend/core/README.md).
Each row processes 10,000 requests per frame.

| Work | Call pattern | Median ms | Run medians, ms | p90 ms | Peak RSS MiB |
| --- | --- | ---: | ---: | ---: | ---: |
| Wasm positions | Individual | 147.461 | 146.839–148.072 | 148.557 | 69.750 |
| Wasm positions | Together | 0.553 | 0.551–0.557 | 0.580 | 65.656 |
| Wasm bends | Individual | 9.759 | 9.740–9.764 | 9.848 | 93.469 |
| Wasm bends | 1,000 per call | 2.455 | 2.451–2.474 | 2.496 | 84.391 |
| Native bends | Individual | 3.502 | 3.494–3.502 | 3.689 | 10.219 |
| Native bends | 1,000 per call | 1.356 | 1.340–1.362 | 1.389 | 10.813 |
| Native bends | 125 per call | 1.338 | 1.318–1.359 | 1.360 | 10.250 |

The [driver](../../research/one_path_stream.mjs) uses three fresh processes
per row, changing order, with the same five warmups and 30 timed frames
and summary convention as above. Host and release profile as above on
an Apple M5 Pro, Darwin 25.6.0. Other work continued. One-minute load
was 2.79 at start and 2.91 at end. Each pair of checksums matched.
Peak RSS includes runtime setup. Small differences can reflect paging.

- Positions use 65 smooth knots at `[20*i, 70*sin(.29*i)]`, fractions
  `i/9999`, zoom 1. Both write and sum all four coordinates in a caller
  buffer. Scalar calls also compute an unused heading. Sharing one
  flatten and measurement replaces 10,000 repetitions. The large
  improvement is particular to this repeated freehand query.
- Bends use the earlier grid, endpoints and checksum. Individual Wasm
  requests calculate a styled path, fetch all samples and reset every
  thousand. Batches write coordinates without materialising transient
  handles or returning style. Both pay transfer and copying costs.
  The fast circular case rotates successive chords, re-evaluating the
  original curve every 32 vertices and at the ends. General pairs still
  take the ordinary path. An initial buffer of 65,536 doubles was too
  short for 71,500 returned values. The driver now reserves 81,920.
- Initially retaining all native requests cost 11.109 MiB against
  10.203 MiB individually. The final [native driver](../../ops-bench/examples/atoms/bend/core/src/bin/timing.rs)
  packs requests inside each timed frame. With 125 at a time it needs
  80 KiB of coordinate scratch instead of 640 KiB, with overlapping
  timing ranges. Chunk size is a caller choice.

[Scalar comparisons](../../ops-bench/examples/atoms/bend/stream-check.mjs)
matched all 10,000 positions and tangents exactly. One thousand mixed
pairs differed by at most 1.43e-13 coordinate units. Another thousand
seeded signed-arc pairs checked 179,962 coordinates at varying zoom,
with a maximum difference below 2.7e-10 projected pixels. These are
observations on the fixtures. They do not establish a general error bound.

### Drawing

Run the [browser driver](../../research/one_path_browser.mjs) from the
repository root after packing Harbour. Provide a Chrome executable in
`CHROME`. Each run opens a disposable headless profile.

```sh
for engine in webgpu canvas canvas webgpu
do
  node research/one_path_browser.mjs "$CHROME" "$engine"
done
```

Chrome 159.0.8154.108, 1280 × 800 at device scale 1. Start 0.75 seconds
in, warm one unroll and return. Time a second round trip, entering Oars
and returning, then entering one stereo sample and returning. Each cell
gives p90 milliseconds for the two runs of that renderer.

| Move | WebGPU callback | WebGPU through queue completion | Canvas callback |
| --- | ---: | ---: | ---: |
| Loop and line | 0.4 / 0.9 | 1.2 / 2.4 | 1.6 / 1.4 |
| Clip focus | 0.2 / 0.6 | 1.0 / 2.1 | 1.6 / 1.6 |
| Sample detail | 0.2 / 0.6 | 0.9 / 2.0 | 1.3 / 1.5 |

89–90 axis callbacks, 64 focus callbacks and 100 detail callbacks per
run. Longest observed interval within a move was 16.8 ms on both
renderers. The callback includes JS, Wasm, drawing commands and DOM
writes. The queue measure runs from callback start until the WebGPU
completion promise resolves. It includes scheduling. Canvas has no
matching completion measure here. Neither captures physical presentation,
input latency or audible sync. The earlier 10,000-position prototype
spent 1.6 ms median in the first GPU focus run. The final version reuses
a 2,049-position route for focus and only splits peaks where they fit.
The workloads differ. Use the geometry rows for matched comparisons.

Base 129b6e2 plus the local study. SHA-256 prefixes for the final runs
are b8237abf92d39b32 (native timing), 472c50c3b86b15d7 (Wasm),
a53c9738108d3ca7 (adapter), 51f365cd51e387ca (geometry driver),
13a451a712c35ad6 (browser driver) and 390fc1b1fec8fb84 (offline page).

### When one call is already enough

An analytic circle has no freehand measurement to share. The single
query was faster on its own. Run `node research/one_path_small.mjs`
three times on the same build. The [driver](../../research/one_path_small.mjs)
rotates method order within each process, warms three rounds and takes
the median of fifteen. Each round sums all four output values for
16,384 positions per method. Within each request the fractions are the
midpoints of equal intervals on a radius 45 circle. Checksums matched.

| Positions requested | Individual | Batch with fresh output | Batch with reused output |
| ---: | ---: | ---: | ---: |
| 1 | 108–109 | 142 | 121 |
| 4 | 134–136 | 94 | 72–74 |
| 16 | 146–150 | 61–62 | 55–56 |
| 64 | 149–151 | 56–57 | 54–55 |
| 256 | 146–150 | 56–58 | 55–56 |

Values are ranges of rounded process medians in nanoseconds per position.
Methods shared the process, so no memory comparison is implied. Driver
SHA-256 prefix eedf6435e1bed07a. These timings support leaving both
calls available. They do not set a threshold for callers on other hosts.
