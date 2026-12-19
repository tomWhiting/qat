# One station on two surfaces

Open [Playback in Chrome](target/playback.html) or run `./target/playback` from this directory on a Mac. Click the station, pick a different point and press Escape. Press Enter halfway back. The same block should still be selected. The arrows move one block at a time. Pressing the label or the background inside the station toggles the opening.

## Reproduce

Run from `lorien/research/rendering-trial`. The package has its own workspace and default build directory. The offline build uses the installed Rust toolchain with wasm32-unknown-unknown, Node, Clang and the Mac SDK. The generated HTML embeds Wasm and the atlas. The native executable reads the atlas alongside it.

```sh
sh build.sh
cargo test --offline --locked -p playback
cargo clippy --offline --locked --all-targets -- -D warnings
cargo clippy --offline --locked --target wasm32-unknown-unknown --lib -- -D warnings
cargo fmt -p playback --check
deno lint --no-config *.mjs
deno fmt --no-config --check --no-semicolons --single-quote --line-width 100 *.mjs
node parity.mjs
./target/playback --check
node browser.mjs
```

The last two commands require access to Metal and to a WebGPU-capable Chrome respectively. The browser driver accepts an optional path to Chrome and runs in a disposable profile under target. The sandbox exposed no Metal device and stalled creating the browser context. Both checks ran with GPU access on the host. The interactive desktop window is optional. The Metal check runs offscreen.

## What crossed the boundary

[The Rust caller](scene.rs) uses public Area, Trace and passage operations. It owns seven simulated playback times, the opening contour, the connected samples, the caption and its anchor, selection, picking, offered actions and progression. Its signed block number records both destination and selection. A reversal changes the destination and keeps the phase. Hosts supply elapsed seconds, native input and accessibility bindings.

The packet borrows one thread-local frame until the next successful draw. The [drawing pass](ink.rs) keeps one root movement alongside the last successful packet. A pan moves that root. A refused draw advances neither the movement nor the packet. A second view on that thread would need its own pair. The stroke rows match [Ribbon](../../components/examples/ribbon/main.rs). The build takes Ribbon's Metal stroke shader directly from its source. The web host uses [Relay's layers](../../web/gpu.mjs), the existing stroke painter and the Core Text atlas. The [Mac adapter](native.m) adds the matching convex fill and atlas sampling to Metal. Each host turns the short caption into glyphs. The keyboard focus colour is a browser cue. All study marks and text use the GPU. Adapter failure uses a browser alert. There is no substitute drawing path.

Iridium at `22d9d4a` already separates a frame target from editor composition in `crates/iridium-editor/src/render/compositor/{target,frame}.rs`. Its cached shaping and viewport extraction use editor state, glyphon and wgpu. A single ASCII caption fits the existing atlas. Importing the editor pipeline would add dependencies without addressing a missing glyph here. The build checks coverage and advances for every required character. No missing glyphs were found. Complex shaping remains outside this trial.

## Observations · 19 December 2026

Release builds on the working tree based on `2b87b90`, Apple M5 Pro, macOS 26.6.2, Rust 1.100.1, Node 26.13.1 and Chrome 159.0.8154.108. The two logical sizes used one physical pixel per logical pixel. Counts and arrival times are observations of this run.

| Check | 390 × 640 | 1280 × 720 |
|---|---:|---:|
| Headless Chrome WebGPU submissions | 34 | 34 |
| First settled GPU work observed after navigation, ms | 109.9 | 47.5 |
| Largest measured per-frame WebGPU buffer writes, bytes | 4,704 | 5,424 |
| Offscreen Metal submissions | 7 | 7 |
| Metal target allocation, bytes | 1,163,264 | 3,997,696 |
| Additional idle submissions on either host | 0 | 0 |

- [Parity](parity.mjs) compared the native executable's library with the packed Wasm source binary. All 574 poses, 4,018 point picks, related action results and 10 refusals agreed. Maximum coordinate error was zero at the submitted float precision against a 0.001 logical pixel tolerance. The comparison checks a deliberately displaced value. The 10,000-call Node loop averaged about 4.5 microseconds per composition, excluding GPU work.
- [WebGPU](browser.mjs) observed one context per page and one fill, stroke and glyph draw per submission. No 2D paints or uncaptured GPU errors. It drove real browser input events, used a controlled animation clock for the halfway turn, and compared screenshots at the turn and after the return. Both pairs matched at both sizes. Ten idle animation opportunities added no drawing callbacks. Destroying the device produced the explicit availability message.
- [Metal](verify.inc) checked completed commands and read back the region, seven dots and caption ink. It changed selection with the shared pick and native accessibility actions. The halfway packet survived reversal byte for byte. The view resumed its paused state, with no submissions in a 150 ms run-loop check. This does not establish onscreen presentation or VoiceOver behaviour.
- The first narrow capture clipped the initial P. The old placement now fails the caption bounds check. The first screenshot comparison also caught the focus border that appeared after a keyboard event. The host now colours the reading on keyboard focus and compares like focus states. Forced colours may add a platform focus outline.

## Bounds

One visible station, seven readings, 512 stroke slots, 261 boundary vertices and 64 caption bytes including the terminator. The trial used 16 strokes and at most 65 vertices in the sweep. A 15-stroke offer fails before publication. Rust and Wasm checks preserve the previous pick and accept a later valid frame. The native drawing check also exhausts that budget. No budget fault is required to draw a frame.

One published packet occupies 18,612 bytes plus a candidate during composition. Observed Wasm linear memory was 1,114,112 bytes. The shared browser painters reserve 571,284 GPU buffer bytes even for this small case. The atlas adds a 4 MiB texture and 4 KiB of advances. At steady state only active prefixes enter the render pass. These numbers exclude browser, driver, swapchain and process peaks. No million-record retrieval, live service, mobile hardware, human motion judgement or pixel equality between different GPUs is claimed.

## Lines

[Open in the gallery](../../target/lorien.html#lines). The local and express both go from Harbour to Museum. Drag anywhere to move the map. The stop under the pointer travels with it. Escape during a drag cancels it. Home recentres the map. Enter a stop, move along the line with an arrow and press Escape. The overview remembers where you entered. Selecting the other line takes you through the shared map.

The [Rust composition](lines.rs) reads two relationship addresses, places each stop on a measured line, splits the stroke at the selected fraction and uses the same measurement to pick. The route holds the service and boarding stop. Both hosts consume the resulting packet. The timetable, colours, two bends and choice of actions belong to the example. The imported modules remain under component tests. Both trials use the [same drawing pass](ink.rs). A dot requires a placement with the drawing’s origin. A stroke continues from that placement along a measured line and returns its tip. Both services must reach the same terminal. The packet has the same layout on both hosts. The pass cannot prove that two separately submitted frames refer to the same live subject.

Run here on macOS with a WebGPU-capable Chrome in `CHROME`.

```sh
sh build.sh lines
cargo test --offline --locked --features lines
node parity.mjs --lines
./target/lines --check
node browser.mjs "$CHROME" --lines
```

On the Apple M5 Pro, native and Wasm agreed on 574 poses, 4,018 picks and ten refusals. A cut at an existing vertex initially emitted a duplicate stroke on one host. Coincident points now coalesce at drawing precision. Withdrawing the selected service and reordering the board are separate Rust checks.

The 390 × 640 and 1280 × 720 browser runs used WebGPU alone. Maximum observed stroke upload was 8,304 bytes. Metal completed ten offscreen submissions per size with pixel readback, including a drag and cancellation. The browser compared a 10 × 10 crop under the pointer before and during a drag, cancelled and compared the whole frame, then moved the map and opened the translated stop. Neither host submitted while idle in the check. Lines allows 512 strokes and 16 additional labels. A published packet takes 19,552 bytes plus a candidate while drawing. Wasm memory was 1,114,112 bytes. The shared coverage texture takes 4 MiB apart from metrics.

The trial has one active journey per thread and a simulated board. These checks leave simultaneous views, live changes during a gesture, physical trackpad feel and assistive speech on both hosts open.
