# Lorien measurements · 18 December 2026

## Question

Can a line carry input and placement while it bends, without forcing a redraw when everything has settled? The example budget is 1 ms for the layout and sample queries on this host. Drawing, presentation, synthesising sound and assistive technology have separate costs.

Tested from the uncommitted Lorien tree on parent `129b6e2d6c98`, arm64 Apple M5 Pro, 48 GiB, macOS 26.6.2, rustc 1.100.1 and Node 26.13.1. Release uses one codegen unit, fat LTO and abort on panic. The Wasm module is 140,129 bytes, SHA-256 `c51839c496f07e9fddfc7e568fe0e00b16155cb616cdaafcb6cf714265106487`. Raw traces live in the ignored `target/evidence/` directory.

## Native queries

Run `just bench` from this directory. [Follow](../research/follow.rs) measures a sinusoidal divider once, then uses 8,192 identical addresses per pass from a seeded generator (11). A direct segment walk interpolates from a reference array of lengths. Each indexed answer must be within 10⁻¹² of that walk. Each point in the child must map back within 10⁻¹². Timings exclude setup. Seven trials alternate reader order, with 48, 12 and 2 passes respectively. Median nanoseconds per query follow.

| Vertices | Direct | Indexed | Child position |
|---:|---:|---:|---:|
| 17 | 2.49 | 9.61 | 6.54 |
| 257 | 45.76 | 15.24 | 22.28 |
| 4,097 | 504.41 | 22.06 | 32.23 |

The direct walk wins on a tiny input. A trial of a short-line special case took 13.56 ns on 17 vertices and was dropped. The reference returns just the point. The public query also defines direction and verifies the input. The compiler may elide unused work.

[Batch](../research/batch.rs) places either three marks or 193 samples along a cosine trace. Each trial compares exact output on the same span and output size. Nine trials alternate order and reverse the line in pairs. Median nanoseconds per placement follow.

| Vertices | 193 scalar | 193 batch | 3 scalar | 3 batch |
|---:|---:|---:|---:|---:|
| 17 | 10.19 | 2.71 | 9.43 | 8.21 |
| 193 | 14.00 | 2.79 | 14.49 | 13.69 |
| 257 | 15.61 | 3.10 | 14.76 | 14.72 |
| 4,097 | 22.46 | 10.73 | 21.85 | 21.96 |

An unconditional walk across 4,097 vertices took 359.19 ns per placement for just three marks. Sparse batches now use indexed lookup. The factor of 32 is a measured policy choice on these inputs. A new workload may move the crossover.

Each knot occupies 24 bytes here. A line view takes 32 bytes, an area 64, a division 136. The same 4,097-knot buffer costs 98,328 bytes whichever lookup reads it. There is no per-query heap allocation in Lorien. On separate runs of the two executables printed by Cargo, `/usr/bin/time -l` gave maximum resident sizes of 1,785,856 bytes for Follow and 1,622,016 for Batch. Each process includes both readers, the runtime, test inputs and scratch. The measured RSS cannot isolate either reader.

## Moving geometry

[Frame](../research/frame.mjs) recompiles the packed module in Node, warms 1,000 frames and times 5,000. A cycle of 257 controls alternates 1,440 × 800 and 390 × 740, changes both bends and travels into either side. Each frame publishes three traces of 193 samples, reads nine attachments and projects one query. The 160 ms waveform is a separate browser case. The timing covers Wasm evaluation, the JS crossing and the assertions in the timed loop.

| Compile and instantiate | Median | p95 | p99 | Maximum |
|---:|---:|---:|---:|---:|
| 0.53 ms | 124.50 µs | 136.08 µs | 177.37 µs | 397.88 µs |

Wasm linear memory stayed at 1,179,648 bytes with the same buffer after warm-up. A separate `/usr/bin/time -l node research/frame.mjs` run used 68,993,024 bytes maximum RSS including Node. These are local observations without a guarantee on another device.

## Visible failures and the checks they led to

- [Clearance](../research/fit.mjs) sweeps 15 sizes, three middle settings, three pairs of ends, 21 bend values and two parts. An earlier 1,040 × 554 layout had ten potential contacts with the longest pitch stem. A smaller radius and less forced height for short traces removed them. The 5,670 estimates compare sampled vertices to a model of the divider, viewport and a 90 × 20 label. Reach is estimated in every direction. This cannot establish touch accuracy or pixel contrast.
- [Input](../tests/browser.mjs) caught an interrupted zoom taking focus from Help, an Undo receipt still visible at the point, and a silent refusal to persist score edits. A closed loop also moved the first mark from 0.035 to 0.395 of the phrase when pulled backwards across its seam. The original control was a long drag to the open line’s 0.395 spacing limit. [Direct editing](#editing-both-parts--18-december-2026) removes that limit. The revised control lands on the same beat as the third note. Entering on the third mark used to focus the first. All have caller checks.
- [Browser cost](../research/browser.mjs) counts only the example's drawing callbacks. The first version scheduled one extra callback after tucking because resizing requested a second frame while drawing. Keeping the current frame reserved through layout and focus fixed this. Reject a renderer mismatch, a motion without interior frames, a page exception, or any further drawing in 15 display opportunities after tuck.
- Switching a pushed panel to float once ended at 1,139.984375 px instead of 1,140 px. The deterministic `precision` case drives 409.5 ms and 410 ms of the transition. Both frames serialise the CSS width as `1140px`. Comparing the actual coordinates preserves the final write. The case keeps strict equality.
- `just recovery "$CHROME"` destroys only the test page's own WebGPU device after editing a note. The Canvas fallback must draw nonempty pixels, preserve focus and marker position, and respond to a second edit. This exercises the device-loss handler under a requested destruction. A hardware reset may have other effects.

## Reproduce

Run from `lorien/` in this checkout. The packer reads the existing glyph and stroke sources without modifying either. The benchmark code is in [research](../research/). Chrome runs use temporary isolated profiles. The application reads only its own per-tab state.

```sh
just check
cargo test --offline --locked --workspace --release
RUSTDOCFLAGS="-D warnings" cargo doc --locked --offline --workspace --no-deps
just legacy
just bench
LORIEN_FRAMES=1 just browser "$CHROME"
just recovery "$CHROME"
node research/browser.mjs "$CHROME" canvas
node research/browser.mjs "$CHROME" webgpu
shasum -a 256 target/index.html target/wasm32-unknown-unknown/release/lorien_web.wasm
```

The earlier browser studies remain separately runnable. The original Rust and Wasm callers agreed on 10,000 scalar positions and tangents. In the stream comparison the largest difference across 179,962 projected coordinates was 2.681 × 10⁻¹⁰ px. Both the old and new Cargo workspaces compile the native curve source now in Lorien.

## Original browser run

Chrome 159.0.8154.108 headless, 1,440 × 900 at device scale 1. One measured pass per renderer. Each row is median / p95 in milliseconds for the page's own drawing callback over 25–57 frames. The host clock has limited precision. The measurements cover scripting and submission, excluding display latency and GPU completion. There is no frame-rate claim.

| Movement | Canvas | WebGPU |
|---|---:|---:|
| Enter Tide | 0.50 / 0.90 | 0.40 / 0.60 |
| Unroll | 0.60 / 0.90 | 0.60 / 0.80 |
| Roll | 0.60 / 0.80 | 0.50 / 0.60 |
| Inspect note | 0.60 / 0.80 | 0.40 / 0.60 |
| Back | 0.50 / 0.80 | 0.30 / 0.40 |
| Open feedback | 0.40 / 0.80 | 0.30 / 0.60 |
| Push | 0.70 / 1.10 | 0.60 / 0.90 |
| Tuck | 0.70 / 1.00 | 0.60 / 0.80 |

Both paths stopped drawing for all 15 subsequent display opportunities. The functional suite exercised 19 journeys on Chromium headless shell 1248 with Canvas and all 19 again on Chrome with WebGPU. The separate device-loss case moved from WebGPU to Canvas and kept the next edit working. Each journey checked for uncaught page exceptions. Chromium logged display-link and process-policy diagnostics on this host. Audio checks used zero output gain. Touch was emulated.

The self-contained file tested was 285,103 bytes, SHA-256 `4fc36f6ba0d14dd897ebe4be9d44d42b0b22c0692a5f9af7a233ab5e22f53e24`. A fresh pack produced the same hash. This file includes the glyphs, both painters and the WebAssembly module.

## Editing both parts · 18 December 2026

The initial packed file above left the note buttons inert in the overview. A pitch pull with three pixels of sideways drift moved the time from 2.000 to 2.028 seconds on a straight line at 1,140 × 740. Dragging a clear patch could not move the camera before release. These three rejections were reproduced with the [browser driver](../tests/browser.mjs) before changing the controls.

The original 140 ms end margins hid a sample-index bug. An onset exactly at four seconds wrote beyond the buffer, and the same happened just before the seam if rounding selected that sample. [The audio tests](../tests/host.mjs) now require identical playback data at the return and at zero. Stacking the six notes on one beat also exceeded full scale. A common gain now bounds the output and the ordinary mix is compared against an independent calculation.

### Crowding

Run `node research/grips.mjs` after `just pack`. The [driver](../research/grips.mjs) places six notes on the actual Wasm curves at five stage sizes, with both parts sharing the same three time addresses. It varies two mix controls, four amounts of bend, 51 starting positions and five separations including zero. It models the title and mix controls geometrically.

Across 45,900 layouts, spreading the grips along their normals alone left 9,391 layouts with less than 22 px between a centre and another centre or an obstacle axis. A first collision pass still left two failures at 320 × 449 and 52 at 320 × 242. The collinear case could squeeze three handles between a title and the middle control. Allowing lateral movement under continued pressure gave zero such failures, with a minimum clearance of about 29 px. The 44 px hit discs can overlap. This is a centre test on sampled configurations. The separate browser case at 320 × 568 checks the actual hit targets with three notes on the seam, both before and after reload.

### Direct editing in the browser

The revised [packed page](../target/index.html) is 300,472 bytes, SHA-256 `dc3341a7c6b06f0c0255a312f0b70e59c93707df0ce5e4bacf7ca3f57b08edcf`. Use the same commands and host as above. All 23 journeys passed on each renderer. The separate WebGPU loss check passed. At 320, 390, 844 and 1,140 px the tested guide labels were within the viewport and clear of each other. Leader lines can cross on a narrow screen. Touch remains emulated and audio was muted.

In the repeat of `just bench`, 5,000 geometry samples gave a median 124.08 µs, p95 135.87 µs and maximum 361.33 µs, without Wasm buffer growth. Drawing costs are separate. Across the eight browser movements above, callback medians ranged from 0.60 to 1.30 ms for Canvas and 0.50 to 0.80 ms for WebGPU. The highest p95 was 2.10 ms for Canvas and 1.70 ms for WebGPU. These are higher than the original single run. The runs do not isolate the cause. Both renderers recorded zero idle callbacks over 15 opportunities. These measurements exclude display latency, the open guide and continuous live note editing.

## Dividing the point · 18 December 2026

The earlier page returned `zoom-in` over the work and the two quarter-open centres could be on the same side of the original dot. Both rejections ran before the change. The revised [score case](../web/tests/score.rs) checks both orientations and two pairs of final curves. At a quarter open the two voice paths must already be small closed neighbours on opposite sides, with the central divider still shorter than one pixel. The other geometry cases retain their movement limits and check the fully opened state.

Run `LORIEN_FRAMES=1 node tests/browser.mjs "$CHROME" division` after packing. The [journey](../tests/browser.mjs) checks computed cursors, opens and reverses the two voices with real pointer events, and cancels and repeats an upward drag from the point at 390 × 844. Inspect `target/division-step18.png`, `division-step31.png`, `division-step42.png` and `division-step60.png` to follow the pinch, the divider, the opening rims and the note stems. The first attempt left a dotted connection at the narrowest point. Fitting the waist to the circles and drawing each half back into its own rim fixed that in the sampled frames. These pictures can show a break in origin. They cannot decide how the speed feels.

This pack is 304,960 bytes, SHA-256 `56bd78f2fe1275d85519be0c6a40a4d3ced64b2117e70709abd2015985c8bb28`. Its Wasm module is 141,021 bytes, SHA-256 `e7736224aa2888ac25611b6448f3da1f338a1bebe4ba295097a4fb59a4c5cd53`. Same checkout and host as the original run.

Both browsers passed 24 journeys. All 24 shell journeys reported Canvas. On Chrome, 23 reported WebGPU and the reduced-motion reload settled on Canvas before the adapter was ready. The strengthened reload case checked the first settled drawing and rechecked the subject, note address and draft after WebGPU took over. It passed on Chrome. Requested WebGPU device loss also retained the next edit on Canvas.

In the [browser measurement](../research/browser.mjs), Gather and Divide each took 82 drawing callbacks. At 1,440 × 900, median / p95 milliseconds for Divide were 0.90 / 1.50 on Canvas and 0.60 / 0.80 on WebGPU. Gather gave 1.10 / 2.40 and 0.60 / 0.90 respectively. Both stopped drawing for all 15 idle opportunities. One pass each, with the same scripting and submission limits as above. The separate 5,000-frame Wasm benchmark measured 113.29 µs median and 118.33 µs p95 with no memory growth. That workload measures the open geometry, excluding the early split.

## Entering under the pointer

Same host and parent as above. Run `just check`, then `node tests/browser.mjs "$CHROME" approach`, `smallWheel`, `continuousWheel` and `wheel` in turn, or run `just browser "$CHROME"` for the full set. The [browser cases](../tests/browser.mjs) enter the same score at 1,140 × 740. The packed page is 309,326 bytes, SHA-256 `f1c8acdfebe114d1714640af2b3009f0d4cb0538202a9d153699031a38f5a577`. The three reusable projection buffers hold 9,264 bytes total.

- Two 105 px pulls from different heights in Tide formerly put the same note at y = 224.60 both times. The horizontal displacement after 55 px was 64.76 px. The revised WebGPU frame places the note at y = 217.15 and 175.36 respectively. The earlier horizontal displacement is now 12.34 px. Reversing each pull through 55 px repeats its position within 0.1 px. Escape returns the original coordinates.
- A 24 px wheel movement previews and returns. Escape cancels a longer movement. A 120 px turn enters the note's part. Reversing while settling into detail returns focus to the original note with its value and position intact.
- A first implementation passed those checks yet travelled zero pixels when a 6 px wheel event preceded each of 18 consecutive paints. The [driver](../tests/browser.mjs) schedules that ordering with synthetic wheel events. Accounting for elapsed time before changing the target gave 48.19 px of horizontal travel before the last input settled on one Chrome pass. This tests progress, not device inertia or the subjective feel of the curve.

The final pack passed `just check` (35 Rust and 9 host tests, plus the layout sweeps) and 27 browser journeys each with Canvas in the headless shell and WebGPU in Chrome. In `just bench`, 5,000 Wasm geometry samples gave median 113.63 µs, p95 118.54 µs and maximum 220.21 µs. This excludes the host projection.

Using the browser timing commands above, p95 callback times at 1,440 × 900 for Enter / Inspect / Back were 0.70 / 1.30 / 1.40 ms on Canvas and 1.50 / 1.40 / 1.30 ms on WebGPU. Each renderer made zero drawing callbacks over the next 15 idle display opportunities. One headless pass apiece measures script and submission, excluding display latency and physical input.

## Through the waveform

Same parent, host and offline builds as above. The pack is 317,647 bytes, SHA-256 `ec7b5e28dbb2f566de7494e24d0dc08121505a49ac25d01374e21ad289b49939`. Commands from Lorien are `just check`, `just browser "$CHROME"` and `just bench`. Run individual [journeys](../tests/browser.mjs) with `node tests/browser.mjs "$CHROME" through`, substituting the name below. Set `LORIEN_FRAMES=1` for stills.

- **through** sends 14 normalised pixels per frame at fixed coordinates. Before the change the only reported mode in 140 inputs was the pair. Now both directions cross pair, part, waveform and source rows. The first test incorrectly expected the original note to remain closest. It now measures all three distances after a separate entry. **wheel** sends 800 pixels then 50 more. That stops at the part.
- **sources** interrupted separation with Escape. The view returned, but the next Enter stayed at the waveform. Preserving the previously focused control through cancellation fixed it. The case also checks level, return focus, Undo and a 32 px time drag at 390 px. Stills were checked in the transition, at rest and at phone width.
- **balance** uses real Web Audio nodes through a zero-gain output, with reduced motion. Navigation creates no audio source. Muting the selected note changes the mixed buffer. Full restores every sample. Reload remembers a muted note and stays silent. The [host case](../tests/host.mjs) recombines independently isolated sources and checks each peak, including a wrapped tail and a silent source.
- The two parts reuse the six tone buffers. The six peak arrays add 14,400 bytes. Three rows of 600 peak bins use 3,600 strokes in the 4,096-stroke painter, leaving room for the handles and playhead. Their mirrored heights show absolute peaks over 160 samples. The close waveform remains signed.

The final pack passed 35 Rust and 10 host tests. All 30 journeys passed on both renderers (29 in each suite plus balance separately). A first timing attempt sent a DOM click to a slider and triggered no movement. The [timing driver](../research/browser.mjs) now uses the same Enter key for Inspect and Separate. Over 43 callbacks each at 1,440 × 900, p95 Separate / Rejoin was 1.70 / 1.50 ms on Canvas and 1.80 / 1.30 ms on WebGPU. Zero callbacks in 15 idle opportunities on both. In 5,000 geometry samples the Wasm p95 was 120.46 µs, excluding host work. No physical trackpad, touch hardware, listening comparison or input-to-display timing was exercised.

### Landing resistance

Same host and parent. On the previous pack the strengthened [wheel case](../tests/browser.mjs) sent 800 pixels then 76 and 34 more, reaching detail instead of stopping on the part. With 80 pixels of landing resistance, the same sequence stays on the part. The pack `1303d1609b58832e342e8fb62b7cb8628c188716ac9d0d4d742b5bb221598021` passed `just check` and `node tests/browser.mjs "$CHROME" wheel` plus through, smallWheel and continuousWheel on Canvas and WebGPU. Continuous turns crossed all three boundaries in both directions at fixed coordinates. Physical inertia remains unmeasured.

## Coasting at a landing

Same development host and parent. The earlier pack `1303d1609b58832e342e8fb62b7cb8628c188716ac9d0d4d742b5bb221598021` stopped after 110 trailing pixels but failed the longer [browser case](../tests/browser.mjs). Send a rise then a decreasing tail over 86 frames from `#dot`. At x = 230 it went through the pair and the part to the waveform. At x = 900 with reduced motion it went all the way to the three rows. No pointer movement was needed. The trace is synthetic, not a recording from a physical trackpad.

The first filter admitted some movement in 377 of 1,500 synthetic flicks, especially when input was still rising at the crossing. It also swallowed a fresh 120 px turn after Escape cancelled a 64 px preview. Timing from the last substantial rise and allowing a distinct push after cancellation fixed these cases.

Run `just check` in Lorien. The [sweep](../research/coast.mjs) includes 30–240 deliveries per second, 0–120 ms of further acceleration, 80–900 ms exponential decay constants, variable event sizes and 0–440 ms of travel before landing. No next movement was admitted in 1,500 flick cases. All 180 sustained cases admitted a further turn within 1.5 seconds. A further 800 schedules with irregular intervals and paired deliveries distinguished decaying from sustained input. This measures admission at the boundary. The browser cases exercise the whole trip.

Use `node tests/browser.mjs "$CHROME" coast` and `coastQuiet` for the actual page. Both require the pair to stay settled, a second push at the same coordinates to enter the correct part, and a reverse flick to stop on the pair. The `through` case sends a continuous roll to the original event target after it has moved. The next note must match a separate measurement of the new layout. `smallWheel` checks preview, cancellation, re-entry and reversal. `wheel` retains the shorter tail.

Final pack 320,225 bytes, SHA-256 `52b69ac7c76550735fecd47b3fda8f59a15e0c66539e6b975c6bf0d84d836611`. The 35 Rust and 12 host tests passed. All 32 journeys passed with each renderer. The [browser driver](../research/browser.mjs) measured p95 Divide / Enter callback times of 1.60 / 1.00 ms for Canvas and 1.00 / 0.60 ms for WebGPU. Both stopped drawing for all 15 idle opportunities. The first `just bench` geometry sample set had p95 175.46 µs and maximum 1,179.04 µs, beyond the 1 ms aim. Two subsequent isolated `node research/frame.mjs` runs had p95 119.00 and 119.08 µs and maxima 199.71 and 189.17 µs. Each comprised 5,000 samples. The cause of the outlier is unknown. Geometry sampling excludes browser input.

19 December 2026, working tree on `41a6290162f8`, arm64 macOS. The sweep above now runs through [Rust compiled to Wasm](../web/src/abi.rs). All 1,500 fading, 180 sustained and 800 irregular cases passed. After `just check`, run `node tests/studies.mjs "$CHROME" webgpu 390 sound` and repeat for `pulse`, then both at 1200. Both widths passed the same fixed-pointer sequence through two levels and back. Duet passed `wheel`, `through`, `continuousWheel`, `coast`, `coastQuiet` and `smallWheel` on WebGPU. Relay passed at 390. The isolated headless profiles used the build directory. Display-link warnings preclude conclusions about physical cadence. The [500-module case](../web/tests/bank.rs) checks the public Rust score and dock choices without running 500 audio engines or measuring GPU throughput.

A 16 ms input stream with 320 ms of flight exposed a stuck landing. The first implementation required 92% of the peak forever. After 40 → 36 or 60 → 40 pixels per event, nothing passed in 4.8 seconds. Resetting the reference every 260 ms leaked 36 of 1,500 flicks and blocked 6 of 180 sustained rolls. A 280 ms falling reference leaked two flicks. With a 400 ms falling reference the [compiled sweep](../research/coast.mjs) admitted 40 → 40 at 352 ms, 40 → 36 at 352 ms and 60 → 40 at 736 ms. All previous schedules passed. These are synthetic event timestamps.

## Do the same margin landmarks survive extraction?

On the host and parent revision above, preserved the packed page and release Wasm before extracting the margin. The reference Wasm SHA-256 was `e7736224aa2888ac25611b6448f3da1f338a1bebe4ba295097a4fb59a4c5cd53`. The new release Wasm was `61f5d4d6e29dda68310d304284d9361c7ab390fb5b0ec32f62de8ff4159b8264`.

Run `just check` for the [native caller](../research/margin.rs) against the [Wasm entry point](../tests/portable.mjs). The optional `node tests/portable.mjs target/evidence/duet-before-foundation.wasm` required exact equality at extraction. The [later tuck correction](#returning-to-the-intended-mark) intentionally changes intermediate positions. Seven viewport sizes cover both limits and the 740 px width and 580 px height decisions. Each has 33 positions on six paths including simultaneous changes. All 18 fields matched the earlier Wasm exactly in 1,386 layouts. Native debug vs release Wasm gave identical flags and a maximum coordinate difference of 2.85 × 10⁻¹⁴ logical pixels rounded up. Seven malformed inputs were refused. As a negative control, swapping the returned x coordinates of Mark and Write before the comparison failed at width 280, height 320, with 158 in place of 202.

Ran `node tests/browser.mjs "$CHROME" "$journey"` for margin, phone, selection, reload and blocked on Canvas and WebGPU. All ten passed. A separate 320 × 320 still showed the expected ticks and hand position. That check covered drawing alone. The static example was retired on 19 December. The margin checks exercise native positions and browser interaction. They leave desktop input, focus and drawing open.

## Precision at the public boundary

Run `cargo test --offline --locked -p lorien --test follow` from Lorien. The [caller](../tests/follow.rs) uses the public API. Before the changes an interior cut on the last representable length step after 1,024 succeeded with an empty piece. Translating a strip to x = 9 × 10¹¹ admitted a hit a full strip width outside it. The sloping version also failed. On a route from 1 to 0 and back to 1, input at 0.1 returned fraction 0.55 and a rightward direction. The first pass is at 0.45 heading left.

A first correction to containment could lose a corner when the radius increased from zero to 10⁻⁶. The current calculation uses the same uncertainty box at the ends and along the segment. All 15 follow tests pass, including the nearby parallel return and round-corner controls. The precision estimate remains conservative. This checks exact retraces, and makes no claim about mathematically equal distances computed via different subdivisions.

On the host and parent revision above, `just bench` rebuilt release Wasm SHA-256 `92490fc53b570073fddf4d69eb47aaf8d78abda03baabf1ba5af8a4e45d06e31` (141,455 bytes). The [frame workload](../research/frame.mjs) measured 5,000 poses after 1,000 warmups, with nine placements and one nearest query per pose. Median 113.13 µs, p95 121.96 µs, maximum 230.84 µs rounded up. The linear memory buffer stayed at 1,179,648 bytes. This excludes drawing and input delivery. The native knot, line, area and division stayed at 24, 32, 64 and 136 bytes. No new storage or dependencies were added to the core.

For each renderer, ran `node tests/browser.mjs "$CHROME" "$journey"` for navigate, touch, reverse, seam, crowded, overview, pitch, glide, follow and detail. All 20 cases passed, using headless Chromium 156 for Canvas and headless Chrome 159 for WebGPU. `node research/browser.mjs "$CHROME" "$renderer"` observed zero further drawing callbacks in 15 display opportunities after tuck on each. The browser versions differ, so these runs check behaviour only. Touch was emulated. The [layout comparison](../tests/portable.mjs) retained all 1,386 saved browser outcomes and seven refusals.

## One return in two hosts

From Lorien on the same macOS host, run `just native` and then `just pack` and `node tests/browser.mjs "$CHROME" resume`. [AppKit](../tests/macos/return.m) links the [same Rust bridge](../bridge/margin.rs) as [the browser](../web/margin.mjs). The native caller drives an offscreen NSWindow with buttons and an NSTextView. The browser uses the packed page, controlled animation frames and Chromium input events. The two hosts supply progress separately.

At 1,140 × 740, interrupt halfway. The sheet stayed at x = 969.30 in the browser and 969.5 in AppKit at reversal. The latter rounds to the backing grid. Initially AppKit rounded the editor at first edit and returned it to the unrounded x = 786.6 instead of 786.5. Aligning every native pose to the same grid restored exact frame equality. Both callers checked the same words and focus. Shift+Right or the corresponding AppKit selector shortened the backward selection from 5…9 to 6…9. On a second return, inserting an exclamation mark at offset zero kept the caret at 1 after landing.

The saved pre-change browser module (SHA-256 `92490fc53b570073fddf4d69eb47aaf8d78abda03baabf1ba5af8a4e45d06e31`) restored the old 6…9 selection after that edit. A native control built without the text-change notification failed the fresh-caret assertion. The revised module (`a4da5f6ff950a42930d9ebc4fd302b8bc76f5d52346da07111db67a071cac0d4`) grew by 1,421 bytes to 142,876 bytes. All 1,386 reference layouts matched exactly. The [comparison](../tests/portable.mjs) also checks duplicate reveal, one-shot landing, close, interruptions and malformed bookmarks.

Scope is a single live editor. Native motion is stepped, with no manual pointer or screen reader trial. AppKit retains its own moving end. Restoring a destroyed view, synchronising external edits, long native scrollback, IME and the full instrument on desktop remain unproven.

The final browser pass ran resume, precision, margin, phone, selection, reload and blocked on both Canvas and WebGPU. All 14 passed. The native and Wasm layout comparison and the 47 debug and release Rust tests are separate checks. Run the native window test separately on macOS, as `just check` remains portable.

## Local geometry checks · 18 December 2026

The five new [line and outline](../tests/follow.rs) and [division](../tests/divide.rs) cases failed on the earlier implementation. Run `cargo test --locked --offline -p lorien --test follow --test divide` from Lorien.

- Two measured corners at x = 8 × 10¹¹, one floating-point step apart in y, shared a public fraction. The second recovered the first. A corner-only correction still lost an interior projection on the shortest segment. With eight steps the midpoint recovered three steps. These unrepresentable requests now return `Precision`. Sixteen steps preserve the midpoint in this fixture. The full walk keeps the vertices.
- A parallel return 2⁻⁵⁶ away beat the edge containing the query at x = 0.1. The revised comparison picks the containing edge in either direction. A separate endpoint case distinguishes distances whose squares both underflow.
- The first child of a 0.0384 split refused a point assigned to it exactly at the ownership limit. Check both orientations and the immediately neighbouring representable inputs.
- A diagonal strip 0.001 high acquired a false hit after a horizontal shift of 9 × 10¹¹. Sweep both axes, signs and directions. Check 998 samples per traversal and radii either side of the true distance. A flat triangle formerly returned signed area −0.5 in both directions. Its one-unit neighbour still has opposite signed areas.
- The nested test measures 65 vertices of a projected seam through 175 poses, including a partial reversal and an edit. Every vertex matches the analytic parabola exactly on these dyadic inputs. At each chord midpoint the nearest drawing lies within 1/64 logical pixel of the true seam. The sample count belongs to this caller. An arbitrary nested map can require a different resolution.

Working tree above parent `129b6e2d6c98`, Darwin arm64, rustc 1.100.1, Node 26.13.1, release Wasm. Run `just bench` then `node research/nearest.mjs`. Optional earlier Wasm files precede the current build as arguments. The local comparison used `target/lorien-before-geometry-a4da5f6f.wasm` and `target/lorien-precise-4b18d812.wasm`. The [driver](../research/nearest.mjs) checks 300 queries per trace against an independent exhaustive segment walk. Worst distance difference was 1.14 × 10⁻¹³ logical pixels. This comparison measures distance. Rust tests separately check which pass won.

Median microseconds per query, seven trials of 15,000 calls each after one warm-up trial, reversing build order between trials.

| Wasm | Overview | Entering | Detail | Module bytes |
|---|---:|---:|---:|---:|
| Original a4da5f6f | 3.86 | 4.02 | 2.73 | 142876 |
| First accuracy fix 4b18d812 | 7.97 | 7.75 | 5.95 | 142806 |
| Bounded distance and edge rejection bbc8e43e | 1.78 | 1.97 | 1.66 | 141858 |

An edge outside the best distance on either axis cannot improve the result. Squared endpoint distances fit the coordinate budget. Scaled hypot still handles underflow. Worst-case projection remains linear. All three linear memory buffers stayed at 1,179,648 bytes after the first pose. Native knot, line, area and division stayed at 24, 32, 64 and 136 bytes.

The final [moving geometry workload](../research/frame.mjs) measured 111.46 µs median, 116.92 µs p95 and 245.50 µs maximum across 5,000 frames after 1,000 warm-ups. This excludes painting and event delivery. `node tests/portable.mjs target/lorien-before-geometry-a4da5f6f.wasm` matched all 1,386 saved margin poses and seven refusals, with maximum native/Wasm error 2.85 × 10⁻¹⁴ logical pixels rounded up. This sampled comparison leaves the [interrupted tuck and native caret](design.md) open.

## Weave

Can an edited division move with two ancestors without disturbing its own route? Run `cargo test --locked --offline --example weave`, `just weave`, `node research/weave.mjs` and `just weave-browser "$CHROME"`. Same parent, host and release settings as above. The separate Weave Wasm file is 45,708 bytes, SHA-256 `2068dbaaaf46e979f87d685f057525acb2a50665ec561517f860b7c599458f2f`.

- The first [drawing](../examples/weave/main.rs) sampled the branch on either side of the fork. The [unchanged route check](../examples/weave/tests.rs) failed with `fork edit moved stroke 1`. Fixed samples leave the two outer routes and both unrelated fields identical. An independent interpolation of the parent equation checks both junctions through a bend and return. Invalid frames publish no buffer.
- A pointer rounded beside the middle vertex gave `Precision` at 272 × 216. On the [six-size sweep](../research/weave.mjs), 87 of 19,584 placements were refused, all at the midpoint. With the caller's coincident vertex rule, all returned within one pixel in normalised horizontal address multiplied by width. The largest sampled horizontal difference between the true junction and its drawn chord was 0.313 logical pixels at 3,840 × 1,600. The closest sampled branch and fork centres were 29.18 pixels apart. The 44-pixel targets can overlap. Actual touch remains open.
- After one warm-up batch, ten batches of 300 complete layouts at 1,920 × 1,080 took 0.330–0.338 ms per frame across batch means, median 0.332 ms. Each layout reconstructs three divisions and samples 75 strokes of 65 points into 78,000 bytes. Wasm linear memory stayed at 1,179,648 bytes. This excludes projection, canvas paint, input latency and presentation. There is no geometry cache.
- [Headless Chromium 1248](../tests/weave.mjs) at 1,080 × 680 with motion and 390 × 740 and 320 × 320 with reduced motion exercised all three mouse drags, focus, Escape, Reset and a keyboard edit. A second off-centre drag and cancellation returned to the edited canvas byte for byte. The controls stayed still over two further frames. Chromium reported display-link warnings. No claim about physical refresh, screen readers, a native window or graphics acceleration follows.

## Ribbon

Can the same local drawing inherit position, orientation or deformation, stay smooth in motion and render on web and desktop?

Uncommitted Lorien on parent `2b87b90c4c7e`, Apple M5 Pro, macOS arm64, rustc 1.100.1 and Node 26.13.1. Release settings as above. The Wasm example is 33,123 bytes, SHA-256 `3be5195bbedad3d506dde1609c2e57039d846f85b318362df23be862cab4002a`. The offline page is 60,797 bytes.

### Where the drawing ends

Inspected the Iridium checkout at `22d9d4a`, under `crates/iridium-editor/src/render/`. Its `compositor/frame.rs` keeps viewport work and shaping together. The target in `compositor/target.rs` supplies the view, device, queue and dimensions. Its `quad.rs` submits buffered geometry. Ribbon has no text shaping or retained document. It borrows the separation of composition from target and reuses the [existing web painter](../../ops-bench/examples/atoms/strokes.js). No editor code or dependency was imported.

The [Rust example](../components/examples/ribbon/main.rs) emits 2,422 ordered strokes. Each row contains two endpoints, a radius and three colour channels as eight f32 values. Matching endpoints draw a dot. The last dot is the centre of the browser slider. The bridge lends 77,504 active bytes from an 81,920-byte per-thread buffer until the next draw attempt. The web host copies that prefix to the existing painter. The [Mac host](../components/examples/ribbon/macos.m) gives Metal an immutable copy per submitted frame. Each GPU draws one instanced strip per segment in a single draw call. This small format has no text, clip stack or general fill representation.

### Failures that distinguish the choices

- With a sampled corner at the exact centre, rounding put the two builds on opposite sides at 1,000 × 600 and bend 0.95. The maximum discrepancy was 0.5251465 logical pixels. Using 512 samples hid that corner and matched both builds, but moved the centre off its intended position in the [size sweep](../components/examples/ribbon/tests.rs).
- Run `just ribbon` and `node research/ribbon.mjs`. The [driver](../research/ribbon.mjs) checks the three centre strands at flat and opposite bends, then takes 1,001 equal steps from zero to full bend at 1,440 × 900. The largest absolute change between consecutive endpoint displacements on either axis must stay below 0.01 logical pixels on this trace. This measures geometric jumps independently of frame timing.
- After that sweep, measure ten batch means of 250 full drawings each over the same input range from −1 to 1. All variants used the same visible output count. The final caller projects the two ends of each straight cross-section using the original cosine's tangent, then interpolates the other ribs. Both the direction calculation and the repeated work changed, so these timings do not isolate either change.

| Source for direction | Samples | Knot scratch | Largest step change (px) | Median ms per drawing |
|---|---:|---:|---:|---:|
| Measured segments | 512 | 12,288 B | 0.53021 | 0.316 |
| Measured segments | 4,096 | 98,304 B | 0.06854 | 0.539 |
| Curve tangent | 513 | 12,312 B | 0.00037 | 0.143 |

Final batch means ranged from 0.142 to 0.144 ms. Wasm linear memory stayed at 1,179,648 bytes. These costs exclude the host copy, paint, GPU completion and presentation.

### Host checks

- `just ribbon-compare` on macOS runs the [native and Wasm comparison](../tests/ribbon-parity.mjs) and [offscreen Metal check](../components/examples/ribbon/check.inc). Five sizes × 41 bends, 3,972,080 scalar comparisons, maximum difference zero and four matching refusals. The native check exercised drag, cancellation, 0, an accessibility increment, rest and GPU pixel readback at three grip positions on the M5 Pro. The sandbox exposed no Metal device. The offscreen run with device access passed.
- `just ribbon-browser "$CHROME" canvas` used Chromium headless shell 1248 with WebGPU withheld. `just ribbon-browser "$CHROME" webgpu` used Chrome 159.0.8154.108 with WebGPU required. The [journeys](../tests/ribbon.mjs) exercised off-centre pickup, Escape, keyboard motion, reversal, straightening, emulated touch in portrait with reduced motion, cancellation and settled controls. Destroying the test page's own WebGPU device returned to Canvas with the same focused grip and allowed a further edit. Browser logs included display-link warnings and Chrome's allocator diagnostic. There were no uncaught page exceptions.
- Equal drawing commands do not establish identical rasterisation, motion timing or display latency. The web and native hosts own their timing. Physical touch, VoiceOver, the interactive native window on a display, continuous resize through square and the cost of a large network remain unverified.

### Ribbon interaction

19 December 2026, working tree on the same parent and host as the drawing check. Before the change the browser reversal check reported 72 instead of 67. With the [shared edit](../components/examples/ribbon/bend.rs), the caller keeps two doubles per view. The bridge lends one 16-byte result per thread until the next successful edit query or initialisation. The release Wasm grew from 33,123 to 34,264 bytes. Linear memory stayed at 1,179,648 bytes on the drawing sweep.

- `just check` includes [a caller without pixels](../tests/bend.mjs). It interleaves two edits, reads help, previews Restore, rejects invalid input and a stale Restore on a newer bend, and submits zero strokes.
- The browser journeys above recovered 67% on reversal and the precise touched position after a round trip. The [gallery](../tests/gallery.mjs) left Ribbon straight, changed Weave, played Duet, selected draft text backwards, returned and restored 67%. The draft selection survived. Chrome required WebGPU in both GPU examples.
- The offscreen Mac check invoked the native button, keyboard and accessibility actions, reversed during travel when motion was enabled and read back three grip positions. The 205-pose drawing comparison remained exact. Direct method calls do not verify physical input, native window appearance or actual VoiceOver announcements.

## Returning to the intended mark

19 December 2026. Uncommitted Lorien on parent `2b87b90c4c7e`, Apple M5 Pro, macOS 26.6.2, Rust 1.100.1, Node 26.13.1. Run from Lorien. Browsers were headless Chromium 156.0.8078.4 for Canvas and Chrome 159.0.8154.108 for WebGPU with isolated profiles.

### What broke

- [Follow and retrace](../tests/browser.mjs) entered the third note but Escape went to the voice name. The old test checked only the next re-entry. Enter through note three, inspect two and edit one. Turn to 390 × 844 and return through two to three. A new entry by name must return to the name. The through journey separately checks a wheel held at the original position.
- In sourceCancel a 10 ms nudge moved the onset from x = 364.80 to 436.05 in a 1,140 px view. Cancelling a source edit returned the right time at the wrong x = 364.80. Undo reproduced the fault independently. Now compare the projected onset and a 500 × 240 crop of actual waveform ink. A committed timing edit follows the onset. Pitch leaves the window alone. On a fresh visit, undoing a 20 ms edit retains the newer window. Undoing 100 ms puts the old onset back in reach.
- At 1,920 × 740, a frame 409.975 ms into a 410 ms tuck returned `Precision`. That stopped the browser from scheduling the next frame. Halfway through, gaps were 6 px on desktop and 52.5 px on the phone. [The sweep](../research/margin-edge.mjs) checks 4,310 poses over ten sizes against direct arithmetic. Run `node research/margin-edge.mjs`. Supplying the pre-change Wasm (SHA-256 prefix `bbc8e43e549c`) failed on five refused poses and 4,258 gaps exceeding 10⁻⁹ px. The revised maximum gap and travel error were both 1.82 × 10⁻¹² px or less. No refusals.
- [AppKit](../tests/macos/return.m) and the browser both restored a stale selection after a newer caret move without typing. A separate focus change to another editor or to Help was also lost. Run `just native` and the browser cases resume and multiline. Both kept the new caret at 2 and respected a later focus choice. With no intervention, the backwards range 5…19 across lines became 6…19 on Shift+Right. AppKit preserves direction in the live text view. This leaves recreation and input methods open.

### One page, two callers

[Rows](../components/src/rows.rs) uses the constant-boundary error estimate of a region. A direct product rounded the representable number just below 9/22 into row 9. Giving each row its start then chose a different owner from an ordinary division at the halfway line. [The checks](../components/tests/rows.rs) cover both sides of the final tie band, the maximum count, a rotated page and two children of a bent division.

Run `cargo bench --locked --offline -p lorien-components --bench rows`. The [driver](../research/rows.rs) uses the same 1,024 deterministic world positions in a bent region and checks every result against a scan. Seven alternating trials, median nanoseconds per pick. Both borrow the same region, with no per-row array. The rows handle occupied 16 bytes on this host.

| Rows | Scan | Pick |
|---:|---:|---:|
| 3 | 9.14 | 9.78 |
| 256 | 55.50 | 14.49 |
| 4,096 | 553.53 | 25.49 |
| 65,535 | 8,379.43 | 39.27 |

Three repeat runs put the 65,535-row pick between 38.74 and 39.55 ns. The scan won at three on every run, by less than a nanosecond. Kept one algorithm. This measures identifying a row only. The [revision caller](../components/tests/revision.rs) shows the separate cost and responsibility of resolving an identity. Inserting a change made both a stored ordinal and a repeated hit select file A instead of B. The file and revision still resolved to B at the third position. A hidden relationship gave the same list and count as an absent one. Revocation, disappearance and an ambiguous key refused a write. This is a local fixture over three records. Live permissions, independent sessions, paging and speech are untested.

### Geometry and hosts

`just check` compares [native and Wasm callers](../tests/portable.mjs). The 1,386 margin layouts were within 2.85 × 10⁻¹⁴ px. The earlier exact Wasm comparison above describes a historical extraction. A full tuck now intentionally travels less. In the same inputs, all 441 changes over 10⁻⁹ px from the pre-change module are explained by removing the extra inset times expansion times tuck. The remaining difference was at most 2.28 × 10⁻¹³ px. Keep the optional exact comparison for builds expected to be identical.

For [the three contributors](../web/src/sources.rs), 1,725 layouts differed by at most 2.92 × 10⁻¹¹ px between native Rust and release Wasm and 5.83 × 10⁻¹¹ px from the earlier browser formula. Six invalid calls left the prior result intact. The Duet module grew from 141,858 to 147,336 bytes. `just bench` measured 110.67 µs median, 116.59 µs p95 and 213.25 µs maximum over 5,000 warmed geometry frames. Wasm memory stayed at 1,179,648 bytes. That workload excludes source separation and painting.

`just browser "$CHROME"` passed 37 journeys per renderer. Repeated through and sourceCancel with the extra return assertions on both. Ran `node research/browser.mjs "$CHROME" "$renderer"` at 1,440 × 900. Across 43 source separation frames per renderer, the median and p95 drawing callback were 0.90 and 1.00 ms for Canvas, 1.00 and 1.50 ms for WebGPU. Both scheduled zero drawing callbacks over the next 15 idle display opportunities. These are script and submission times. Headless display-link diagnostics preclude a claim about presentation cadence.

The gallery, Ribbon and Weave checks ran in both browsers. In the 320 px gallery with reduced motion, enter on the third note, inspect the second, move the first by 100 ms and visit Ribbon. On return, reselect that source and press Escape three times. The position, inspected note and original entry survived. Simulated GPU loss in Duet kept focus and the next edit on Canvas. `just ribbon-compare` matched 3,972,080 scalars in 205 poses with four refusals and exercised offscreen Metal. The complete instrument has no native UI here. Physical trackpad, touch, screen reader and subjective motion remain unmeasured.

## Five journeys

19 December 2026. Can the same host move between five kinds of work without changing the geometry vocabulary? Build with `just gallery`. Run `just studies "$CHROME" webgpu`, then `node tests/gallery.mjs "$CHROME" webgpu` for the independent builds. The [driver](../tests/studies.mjs) accepts width and group after the renderer. Set `LORIEN_FRAMES=1` to keep selected frames under target.

The first narrow run left focus in the parent during pointer capture. Escape reached the wrong document and the cancelled cell read 54 instead of 47. The study now focuses its own surface at pickup. The first desktop run with screenshots reached the shared 18 second deadline on the last return. The data and sound journeys now each have their own bounded browser. The deadline is unchanged.

The final journeys passed in headless Chrome with WebGPU required at 390 and 1200 pixels and in a Chromium shell without an adapter at 320 and 1200. The small runs requested reduced motion. The caller dragged and cancelled a point, edited the cell, pulled the margin, visited another revision and recovered the original backward selection. It pressed the last frame, moved across the graph and checked the released frame ID. It edited a harmonic, started muted audio, switched away, verified suspension, followed the drawn route and queried the sample console. The older gallery journeys passed on both hosts. The [projection test](../tests/portable.mjs) checked every page size through 64, seven refusals and retention of the previous output.

The sample history has one local reader. The station performs no service calls. Pulse records elapsed callback intervals, including time outside the measured work. No claim about GPU execution, memory use, physical input, display cadence, assistive output, sound quality or native operation follows from these runs.

### Following marks between stops

19 December 2026. The earlier endpoint checks missed detached labels. Run `node tests/continuity.mjs` after changing a study. Run `just studies "$CHROME" webgpu` after changing a control or its host. The browser journeys run in three independent groups, data, pulse and sound, under the unchanged deadline.

| Journey | Break observed or found in the score | Change to check on the way back |
|---|---|---|
| Plot | The guide shrank to a tick while a new bar grew beside it. Three rings then grew from one point. | Follow the endpoints of one guide through the quarter turn. The reading divides the scale at the same fraction throughout. Follow each lake’s share of the filled and empty intervals into its ring, edit and return. |
| Pulse | Duration labels, shares and the frame callout formed at their destinations. The live trace could advance under an entry. | Sample between journeys. Follow the two ends of each section to the operation and duration. Hold the newest column, release elsewhere and verify its identity. |
| History | The grip depended on the direction of travel. Text and draft scaled in place. | The margin anchors split into the question and editor. Follow them to the two banks. Return with a backward selection while 18 is available. |
| Mixer | One slot changed names as the rows met. Gain labels started in empty space. | The selected voice and note retain their own names above their children. Follow a gain back to its waveform. |
| Station | Route reasons and command controls lacked an origin. Choosing a collaborator substituted names immediately. | Trace the name along the chosen rail, then the console from the root. Verify the command destination. |

The [score check](../tests/continuity.mjs) exercises 13 legs at two sizes with fixed data. It compares forward and inverse coordinates, checks small labels near drawn ink and probes for sudden geometric excursions near the endpoints and the middle. It uses a simple row reference and a recording host. Proximity alone passed the earlier Plot. The first of 31 interior samples failed when the test instead followed each day’s scale through its reading. The second leg checks coverage at division and samples 100 positions for the shares, reach of each branch, stroke bounds and budget. The first day lost its label at 294 × 316. At 940 × 450 the lower arc left the viewport at 80% even though the ring fit. The fold now moves toward the centre and the bend accounts for its open bounds. The compact case exercises all seven days.

The same check rejected riverbanks growing from points and a timeline with no source. Restoring the disconnected branches, starting the Pulse connector at zero length and switching colours at the Mixer split each failed its own check in isolation. The [browser check](../tests/studies.mjs) adds real form fields, reversals during both Plot moves, a route pickup and both new spaces. An intermediate frame exposed overlapping old and new headings. They now share one grid cell sized for both lines.

Lorien's check passed. The gallery and all three groups passed in headless WebGPU at 390 and 1200 pixels and the Canvas fallback at 320 and 1200. Narrow runs used reduced motion. These are samples. The score check does not cover live audio, every frame of a changing feed, platform input or the subjective feel of a transition.

## Agent workstation

Can someone run a check while following a second job and return to a half-written command? Build with `just gallery`. Run `node tests/agents.mjs` for the six WebAssembly probes, command errors and retention limits. Run `node tests/workstation.mjs "$CHROME" webgpu 390` for the [browser journey](../tests/workstation.mjs). Substitute `canvas` for fallback drawing.

Replacing the whole reference transcript cleared a selected `#1` at the next result. Appending rows preserved it. With reduced motion, Escape could leave focus inside the departing terminal. The return now recognises an inert descendant. The browser journey passed in WebGPU at 320, 390, 760 and 1200 pixels and Canvas at 320, 390 and 1200. It also checks a 32-step run while paused, a backward selection across switches, unpinning and keyboard return. Output is bounded to 80 rows per session. Clearing the log or retiring a selected row ends that guarantee. These local jobs exercise no remote authority, transport or operating system terminal.

At 1200 pixels the opening terminal printed across two names on their way into the lower strip. An animation-frame check of the output rectangle against the moving names failed on that transition. The rule now opens into the transcript after the names have cleared. The check covers the first paired entry into the workstation.

## Desk · withdrawn

The two-pane experiment passed its endpoint checks but failed the journey. An entire document scaled from a sidebar initial. No part of the activity became its working surface, and the reading and question were substitutions. The study and its tests were removed. Keep the separate gallery loader. Test the next passage on the marks themselves, including the first quarter and reversal.

## Relay · 19 December 2026

Can someone follow a late sample into the work that produced it, keep that reading nearby, and return to the exact place they stopped typing? The first attempt used separate widgets and passed its endpoint tests. The reference journey exposed the gap. In the revision the camera moves into a station and its centre becomes a working region. A second entry follows the seven points into their individual measurements. A third follows one measurement into its contributors.

The first browser check caught the kept trace reporting the maximum instead of the selected sample. A later run exposed a stale variable in the glyph pass despite passing the build. Intermediate captures exposed crossing labels, strokes running into the footer and a border travelling over the terminal. The current checks include a reversal, a retained backward selection, device loss and a comparison of the displayed pixels with and without native controls.

The previous opening failed the [four-corner test](../components/tests/passage.rs). With the new contour, both sides agreed with the width used for placement to within 0.25 logical pixels at 129 sampled rows and five opening positions for each of 390 × 580, 1280 × 666 and 3840 × 2160. The [Wasm caller](../tests/relay.mjs) checks the pointer projection in both directions, the returned count, the preserved buffer on failure and all 42 readings before and after prefetch. The browser journey checks the outer samples and the terminal margins against the actual working view.

Returning to Kite put an underline through the second line of its label. A wheel over the transcript stopped at the station. The [browser journey](../tests/relay-browser.mjs) reproduced both. It now compares the caption pixels before and after blur, sends a decaying flick, makes a fresh push at the same coordinates and follows the line to Vale. [Line checks](../tests/relay.mjs) compare the original turns and the moving endpoint’s distance from its station. Real trackpad momentum remains an open check.

The first station view dropped two outer relationships and Playback dropped all five. Keeping every station on screen passed the previous checks but left no way out. The [line test](../tests/relay.mjs) now checks local destinations and both moving rims in both directions along nine relationships at 101 fractions on three viewport sizes. The browser follows block 2 four pixels from the edge to the read comparison and the output deadline, checks the sample on arrival and retraces both routes. The first output capture showed the limit through three readings at 320. Nearby values now sit clear of the rule.

The [frame driver](../research/relay-frames.mjs) ran the same four moves into the playback station, into the trace and back twice. Run `node research/relay-frames.mjs "$CHROME"` on the [release gallery and host](rendering-review.md#repeat-the-checks) at 1280 × 830 and device scale 2. Each pack ran four trips without captures. The first trip warmed the renderer. The previous pack (`567ad0692978996e`) took 1,967 ms from the first to the last draw timestamp, with median callback time 0.8 ms and 95th percentile 0.9–1.0 ms across the three warm trips. The revised pack (`051bbe279a8ce592`) took 1,433 ms with median 0.7 ms and 95th percentile 0.9 ms. The movement duration changed from 470 to 355 ms. Captions now reuse their projected positions, the three layouts are cached by viewport and glyphs write directly to the bounded buffer. The measurements cover those changes together.

Both packs got one callback every 33.3 ms, also observed in the idle control on the revised pack. Callback time includes command submission and excludes GPU completion and presentation. The shorter journey establishes no improvement in display cadence. A physical display and trackpad remain necessary to investigate the reported stutter.

On the same four-move driver with the outward routes packaged (`925450afbabbe5ba`), the three warm trips each took 1,450 ms across 88 callbacks. Median callback time was 0.6 ms and the 95th percentile was 0.8 ms. The idle interval here was 16.7 ms. The different baseline prevents a display-rate comparison. This driver does not time lateral crossings.

See the [rendering review](rendering-review.md) for the abstract, outcomes by study, repeatable commands, negative cases and remaining limits. This supersedes the earlier Relay result with a Canvas fallback.

## Returning to the same place

An interrupted Back could restore an obsolete selection on retry. The [route check](../components/tests/navigation_trial.rs) reproduced it. A deliberate edit or focus change now retires the stale bookmark for that visit. Cancelling a preview leaves it intact.

At a fixed height of 610, the [Relay sweep](../tests/relay.mjs) follows both ends of five lines for every width from 390 through 780. The old layout switched sides of a breakpoint in one pixel. Interpolating the station centres alone still left a jump at the rim when the bend changed. With both moving continuously the largest measured endpoint step was 0.961 px or less. A separate approach check failed at 500 × 450 before the elbow moved. It checks the ordering of two lines entering the same station every four pixels from 320 through 1920 at four heights. Run `just check` here. These bounds cover the sampled geometry only.

[Lines](../research/rendering-trial/README.md#lines) exercises all five trials on a timetable. Its packaged [gallery journey](../tests/gallery.mjs) opens the local, advances a stop, leaves the study and returns before retracing the entry. Run `node tests/gallery.mjs "$CHROME" webgpu` after building the gallery.

## Spatial exit and direct movement

The [Relay browser check](../tests/relay-browser.mjs) originally entered Vale on a wheel tick aimed at a line. After the change it stays at the current station. Click to cross, roll out to the map and check focus on Vale. Repeat the crossing and use Escape to retrace it. The 1280 case also reverses a short outward preview. See [drawing checks](rendering-review.md) for commands and limits.

The [Lines driver](../research/rendering-trial/browser.mjs) failed on an unchanged frame during a drag. With pointer capture a crop centred on the stop travels exactly 37 × 31 pixels. The first cancellation comparison caught a keyboard focus colour change, so compare the same focus state on both sides. A separate 53 × 68 move commits without opening a stop. A fresh press there opens the expected timetable. [Native and browser evidence](../research/rendering-trial/README.md#lines).

## Following the same branch · 19 December 2026

On the [release configuration](rendering-review.md#repeat-the-checks), the first browser run at 390 entered the investigation after pressing the buffer line and releasing over the read line. At 320 a cancelled press still took focus from the editor. [The repeated journey](../tests/relay-browser.mjs) kept focus, the backward selection and the station at all three widths. A fresh press still crossed. Four runs of `node research/relay-frames.mjs "$CHROME"` at 1280 × 830 and scale 2 gave 88 callbacks each. Median draw time was 0.70 ms and the largest callback took 6.40 ms. No observed interval exceeded 20 ms. This headless measurement cannot establish physical display smoothness.

The [two-host test](../research/rendering-trial/ink.rs) initially accepted a fresh point placed exactly on the tip of the previous stroke. Both builds now refuse that point and accept the real tip. [Repeat parity and drawing](../research/rendering-trial/README.md) for each. Native and Wasm agreed on all 574 poses, 4,018 picks and ten refusals per build. The 10,000-call runs averaged 5.49 µs for Playback and 11.15 µs for Lines in Node, excluding GPU work. Both reported 1,114,112 bytes of Wasm memory. These figures describe one fixed workload.

## Redirecting a split · 19 December 2026

On the [same checkout and host](rendering-review.md#repeat-the-checks), run `cargo test --locked --offline -p lorien --test motion` and `cargo test --locked --offline -p lorien --doc`. At a quarter turn the next leg used (4, 16) at full extent instead of (1, 4) at one quarter. Refusing the first draw also promoted its unseen destination. A third case lost a visible extent to underflow. Each failed before correction. The [bounded sweep](../tests/motion.rs) uses three slots, two coordinates and 38 direct arrangements. All 940 legal ordered pairs continued and reversed at five fractions, checking start, midpoint and end. The [foreign placement](../API.md#move-divide-and-gather) fails to compile with E0521.

Repeat the [two host checks](../research/rendering-trial/README.md) for Playback and Lines. Each agreed on 574 poses, 4,018 picks and ten refusals. Offscreen Metal and headless WebGPU exercised 390 × 640 and 1280 × 720. Both were idle after settling. The Node runs averaged 5.38 and 11.24 µs per drawing respectively, excluding rendering. Both used 1,114,112 bytes of Wasm linear memory. Packing the empty frame beside the optional root raised Lines to 445,321 bytes. Separating their storage brought the same gallery build to 423,817 bytes. Before retention it measured 418,777 bytes. These results cover one root per trial thread. They cannot establish subject identity, human perception of motion or the continuity of arbitrary host drawing.

## One Relay submission

19 December 2026, [release build and host](rendering-review.md#repeat-the-checks). Run `just check`, then `node tests/relay-browser.mjs "$CHROME" 320 webgpu`. The [packet check](../tests/relay.mjs) changes one field at a time, replays a submission and exhausts the site, stroke, triangle, glyph and input budgets. The previous packet survives. In Chrome a stale caption prevented all draw and submission counters from advancing. A click during the refusal left the route unchanged. Restoring measurement resumed submission. The 390 and 1280 runs exercised normal motion.

`node research/relay-frames.mjs "$CHROME"` sampled four trips from the overview through the station and Playback and back at 1280 × 830, device scale 2. Each had 88 callbacks. Median draw time ranged from 0.8 to 1.2 ms and the 95th percentile from 1.4 to 2.3 ms. No measured interval within a trip exceeded 20 ms. This includes browser work through submission and excludes GPU completion. The headless callback interval at rest was 16.67 ms. These timings cannot establish physical display cadence. The separate drawing module adds 28,602 Wasm bytes. Its linear memory stayed at 3,276,800 bytes. The composition still chooses the parent of each mark and how far to move it.

## Retained overview and projection · 19 December 2026

Working tree on `2b87b90`, arm64 macOS, rustc 1.100.1 and Node 26.13.1. Run `just check`, `just bench` and `node research/nearest.mjs`. On three poses, 300 queries each, the largest difference from the exhaustive distance was 1.14 × 10⁻¹³ logical pixels. The 5,000 warmed geometry frames used a fixed 1,179,648 byte Wasm buffer. Median was 114 µs, p95 127 µs, maximum 336 µs. This measures the instrument geometry only.

The [packet test](../tests/relay.mjs) refuses a fresh child at 290 after 30, accepts 32.6 at 1% and rejects a misplaced centre while retaining the prior motion. It reorders the strokes and reverses a redirected leg. The Relay instance held 3,276,800 bytes without growth. Run `node tests/relay-browser.mjs "$CHROME" 390 webgpu` and repeat at 320 and 1280. All three passed in isolated headless Chrome. A profile under the build directory was used. The sandboxed launch stalled before context creation. The isolated retry emitted display-link warnings, so these journeys establish interaction and WebGPU submission only. Physical gesture feel, refresh rate and continuity across separate layouts remain unverified.

## Dock and destination checks

19 December 2026. On the same working tree, [a child dock](../components/tests/dock.rs) reported 40 × 150 instead of 220 × 150 before clipping the parent edge to the occupied interval. [Decimal zoom ratios](../components/tests/navigation.rs) previously returned `Fraction` at arrival. All four corners now enter a strict child dock across eight ratios and three attraction curves.

To challenge the [bank test](../web/tests/bank.rs), change the sign of entry in the visit, then separately substitute 0.75 for the camera address. The previous round trip accepted both. The original pick must reach (256, 225) in the inspection view. The wrong track landed near (−339, 175), the wrong time near (−7244, 225). Both altered callers now fail.

## Journey storage

19 December 2026. Working tree on `41a6290162f8`, arm64 macOS 26.6.2, rustc 1.100.1. Run `cargo run --release --locked --offline -p lorien-components --example journey-size`. The [driver](../research/journey-size.rs) uses `size_of` with one-byte subject IDs. Release executable SHA-256 `e0c155a4e82fcdc35cce56303260e9716a7e14e0479bab74be2044e215db0679`.

| Slots | Reserved legs | Journey bytes | Composition bytes including journey | Candidate leg array bytes |
|---:|---:|---:|---:|---:|
| 7 | 2 | 888 | 1,088 | 848 |
| 10 | 2 | 1,224 | 1,504 | 1,184 |
| 10 | 8 | 4,776 | 5,056 | 4,736 |
| 100 | 2 | 11,304 | 13,832 | 11,264 |

Protecting a pair while open adds 24 bytes per journey on this host. Adding the three rail endpoints to Station costs 416 bytes per native composition. The candidate array grows by 336 bytes. It lets a refused plan preserve the old route. Reserve only the legs needed for the reversible journey. Revisit storage if callers need many mostly empty routes. These are inline type sizes. They exclude packets and say nothing about peak stack, WebAssembly layout or process memory.
