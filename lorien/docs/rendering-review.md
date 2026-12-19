# What draws Lorien’s gallery

19 December 2026 · [Try Relay](../target/lorien.html#relay) · [Repeat the checks](#repeat-the-checks)

## Abstract

Two of the eleven studies present their entire working surfaces through WebGPU. [Lines](../research/rendering-trial/README.md#lines) shares its Rust drawing data and picking with an offscreen Metal check. In Relay the terminal, command, selection, focus, labels, fills and strokes share a single render pass. The browser handles input, layout and accessibility. The camera and the boundary of each place come from the Rust components. Rust checks both ends of each submitted relationship and returns the measured portion for painting and picking. The simulated work, relationships and route choices live in the study.

Eight other studies issued WebGPU commands and also used browser drawing or visible HTML. Weave drew exclusively through Canvas 2D. The surrounding gallery uses HTML and eleven SVG marks. The gallery as a whole fails a WebGPU-only requirement.

The clearest distinction is visible in Plot. With the same browser, one opening recorded zero Canvas 2D paints and another recorded 68. Both reported WebGPU. A test that checks only the final renderer would pass both.

## One journey

The reference was the Unfold division study. Following the machine into its map, then a station into a task and on to a collaborator, showed what the old arrangement missed. The chosen place became the ground beneath the next action. Neighbours went past the edge as the camera approached. They retained their positions in the parent.

In [Relay](../web/relay.mjs), enter the playback station and start typing a command. The prompt travels from the centre of the mark to the insertion point. The station becomes the whole working view. Its lines continue offscreen. Enter Playback and move across the seven samples. The readings on the outgoing lines follow the selected block.

Click the read line through the investigating station into Disk reads. For block 4 the first read takes 9.2 ms and the prefetched read takes 1.8 ms. Continue to the trial. Retrace the route and take the encode line through the mix check to Output. The same block takes 13.6 ms against a 10 ms buffer. Follow the buffer line to the decision. Escape retraces the route back to the unfinished command and its backward selection.

A station, a sample and a contributor each supply a different place to work. Entering the terminal enlarges an existing editor. Keeping a reading carries a reference. Neither action changes a sample. Choosing a buffer or enabling prefetch changes the simulated run. The six stations are fixtures. Nothing here contacts an agent, grants access or runs a shell.

## Comparison with Liminal

The console’s `src/unfold/fold.ts` gathers places along their existing routes. A shared stem stays together until the fork. Relay had been moving the far station closer and redrawing the bend. It now withdraws the competing branch along a prefix of the same measured line. The [65 samples](../tests/relay.mjs) compare the retained knots and length. Relay starts at a local map. It does not reproduce the console’s entire network fold.

In `src/unfold/together.ts`, a relationship needs evidence and a station has an address independent of its display name. Relay uses a fixed set of simulated relationships and local addresses. The pressed connection and the visit must survive until release. The console’s `space.ts` can retrace a detour on zoom. Relay follows the agreed split between spatial exit on wheel and history on Escape. A station uses the full working view.

[Lines and Playback](../research/rendering-trial/ink.rs) retain the last successful root between packets. A scoped placement from one submission cannot be reused in another. Each composition still computes the children and the distance travelled between samples. Relay now submits strokes, regions, glyphs and selection rectangles to [a single Rust pass](../web/examples/relay_ink.rs). The composition receives attachment operations. Only the host can submit the returned packet. At 320 px an old caption at the correct position stopped the whole submission, a click failed to change route, and a fresh measurement restored drawing. No result here establishes cross-frame subject identity, permissions on a live exchange or a universal guarantee for third-party renderers.

## Which parts are shared

- [Passage](../components/src/passage.rs) projects a local address through a parent frame and supplies a closed line around the region. [The Wasm bridge](../web/src/abi.rs) exports these values, the contributor row centres and line distance for hover. It uses the established point, line and region. The station layout and camera timing are still JavaScript.
- [The stroke painter](../../ops-bench/examples/atoms/strokes.js) draws dots and lines. [The added layers](../web/gpu.mjs) fill the opening over the receding parent strokes. The new space’s strokes follow, then instanced glyphs and rectangles. The same WebGPU texture receives all three. Bounds restrict drawing to the stage except for header and footer lettering.
- [The host](../web/studies.mjs) retains transparent DOM controls for focus, picking, selection, scrolling and native editing. The glyph pass uses the projected coordinates of captions directly and reads the browser layout for native controls. It never takes a picture of a control. [Core Text](../web/atlas.c) produces the coverage masks at build time. This implementation still needs a browser for text layout.
- The [gallery](../web/gallery.mjs) loads each study on demand. It shares the packed geometry bytes and retains a frame for every visited example. Idle suspension saves work. Retaining visited frames can still accumulate devices and memory.

## Audit of the eleven opening views

The counts below came from a WebGPU-capable Chrome run. A submission is a call to a queue with work. The 2D count covers stroke, fill, fillRect, fillText and drawImage calls. Counts depend on startup timing. SVG is an element count inside the active frame. The gallery strip is additional.

| Study | GPU submissions | 2D paints | SVG | Geometry and visible work outside WebGPU |
|---|---:|---:|---:|---|
| [Relay](../web/relay.mjs) | 1 | 0 | 0 | Rust projection, contour, rows and distance. All study pixels on the GPU surface. |
| [Lines](../research/rendering-trial/lines.rs) | 1 | 0 | 0 | Rust places the stops, measures the lines and prepares every label. |
| [Plot](../web/scores.mjs) | 1 | 68 | 0 | Rust row centres. Browser cells and labels serve the graph, table and reservoirs. |
| [Pulse](../web/scores.mjs) | 20 | 42 | 0 | Rows locate the stages. The held frame and operation labels use HTML. |
| [History](../web/scores.mjs) | 1 | 5 | 0 | Rows locate versions. The report and revision-specific draft use HTML. |
| [Mixer](../web/scores.mjs) | 2 | 0 | 0 | Rows locate the voices. Track names and controls remain in the browser layer. |
| [Station](../web/scores.mjs) | 1 | 201 | 0 | Rows and measured line distance locate connections. HTML supplies the console and labels. |
| [Agents](../web/workstation.mjs) | 1 | 864 | 6 | Local [jobs](../web/agents.mjs) use Wasm geometry. Pin icons, commands and transcripts remain separate. |
| [Ribbon](../web/ribbon.mjs) | 2 | 2,422 | 0 | Rust supplies the stroke buffer. The host starts on 2D and retains native controls. |
| [Weave](../web/weave.mjs) | 0 | 75 | 0 | Rust supplies the lines. The host walks them with a 2D context. |
| [Duet](../web/duet.mjs) | 20 | 0 | 13 | Rust supplies poses, sources and projections. A second canvas fills regions. HTML and SVG furnish tools and editing. |

Every study except Relay and Lines requested at least one 2D context, even where the paint count was zero. The browser without an adapter rendered all nine through 2D. Relay and Lines requested no canvas context there and gave an explicit availability notice in HTML. No alternate study renderer takes over.

## Verification and limits

The [observer](../tests/observe.mjs) runs before the application. It counts context requests, nonempty draws by pipeline, submissions and uncaptured GPU errors in the active frame. The [gallery test](../tests/renderers.mjs) waits for the actual incoming study. The [Relay journey](../tests/relay-browser.mjs) also waits for submitted work to finish.

| Relay viewport | Submissions | Draws with text | Draws with strokes | Region draws |
|---|---:|---:|---:|---:|
| 320 × 744, reduced motion | 149 | 149 | 149 | 68 |
| 390 × 744 | 693 | 693 | 756 | 661 |
| 1280 × 830 | 863 | 863 | 931 | 824 |

No 2D requests, SVG elements or uncaptured WebGPU errors were observed in those journeys. The overview has no filled workspace. A frame can draw strokes on both sides of the opening in the same pass. Counts measure command submission. They give no display rate.

- At 320, making the native overlay fully transparent again preserved the captured image byte for byte. Hiding just the canvas changed it. The test repeated the comparison after destroying the test device. A second WebGPU context restored the view with the draft, direction and focus intact. Eight idle animation opportunities at home produced zero extra submissions.
- At all three widths the trace endpoints matched their positions in the full viewport to within one pixel. The terminal content reached within 21 logical pixels of all four working edges. The original inset and the angular contour both left corners outside the opening.
- Returning to Kite at 320 preserved the caption pixels with keyboard focus on the station. The transcript accepted wheel entry. At all three widths the wheel over the line and its label left the station unchanged. A click crossed to Vale. Rolling out returned to the overview with Vale focused. Escape on a separate visit retraced the crossing. The draft and backward selection survived the return.
- At 1280 a small wheel nudge returned to the overview. A decaying flick settled at Nova. A fresh push through the same screen position entered the terminal. Escape reversed a subsequent entry. The route keeps the initial pointer. The overview lines travel with their endpoints as the station opens. The header rolls in its slot with the passage. The tests do not establish a visual origin for every glyph.
- At all three widths a pointer four pixels inside the edge travelled from Playback through the read comparison to the prefetch trial and through the mix check and output to the buffer decision. The second sample survived both routes. At 320, applying prefetch and setting a 16 ms buffer left 9.8 ms spare on block 4.
- The previous breakdown silently substituted 13.6 ms for the selected reading. At 320 the browser followed block 4 through Read time (9.2 ms), Prefetch (6.2 ms, including 1.8 ms of reading) and Buffer (10 ms). Inspecting the proposed change left the running version alone. Applying it updated Playback to 6.2 ms.
- The other studies passed their exercised browser journeys on both browser configurations. These included a row edit, revision 18 arriving during a draft, a held sample, changing a partial, following a station link, pinning a job, cancelling a drag and returning to an edit. Duet and Ribbon exercised their own fallback after device loss. The gallery audit covers opening views. The additional journeys sample transitions and inputs.
- The route holds 32 entries including home. There is one kept reference, seven sample addresses, 40 rows per log and 480 UTF-16 units per command. The renderer budgets 384 sites including the view, 4,096 strokes, 261 vertices per path, 783 fill triangles and 8,192 glyph or rectangle instances. The Relay-only Wasm instance uses 3,276,800 bytes of linear memory, including 131,072 command doubles and two fixed packets. The atlas uses 4 MiB of coverage plus 4 KiB of advances. This is no proof of the million-record working set or sustained frame rate.
- The atlas covers a limited Latin repertoire and selected symbols. Other text can show replacement glyphs. Complex shaping, input methods, VoiceOver, physical touch, prolonged use, other operating systems and a permanently lost GPU remain unverified. A retained reading does not provide a second independently operable terminal.

## What to address next

1. Weave is the smallest independent check of the renderer. Its Rust geometry already exists. Carry the existing grip and cancellation behaviour through the GPU painter.
2. Exercise the shared lettering on Plot’s editable rows and History’s selection before generalising it. Keep native editing and semantic access. Recheck adapter startup, idle work and loss in every host.
3. Duet needs the separate wash and tools covered. Agents needs its pins and transcripts covered. The gallery strip needs a separate decision about its host. Until then a whole-gallery WebGPU claim would be false.

## Repeat the checks

Working tree on parent `2b87b90c4c7e`, Apple M5 Pro, macOS 26.6.2, Node 26.13.1, Rust 1.100.1. Headless Chrome 159.0.8154.108 provided WebGPU. Chromium headless shell 156.0.8078.4 exposed no adapter. The offline release pack produced `studies/relay.js` at 477,461 bytes (`7423e5aac54d0854`), `studies/lines.js` at 424,981 bytes (`359a30e1da849600`) and shared `studies/geometry.js` at 215,430 bytes (`d1dd1a5d810fe3c4`).

Run from Lorien with the two browser executable paths in `CHROME` and `SHELL_NO_GPU`. Use the second only with a browser known to have no adapter. The commands below include the individual browser checks. Captures are local under `target/`.

```sh
just check
just renderers "$CHROME" webgpu
just renderers "$SHELL_NO_GPU" canvas
node research/relay-frames.mjs "$CHROME"
LORIEN_FRAMES=1 just studies "$CHROME" webgpu
just studies "$SHELL_NO_GPU" canvas
for mode in webgpu canvas; do
    browser="$CHROME"
    if [ "$mode" = canvas ]; then browser="$SHELL_NO_GPU"; fi
    node tests/gallery.mjs "$browser" "$mode"
    node tests/ribbon.mjs "$browser" "$mode"
    node tests/weave.mjs "$browser"
done
node tests/browser.mjs "$CHROME" recovery
```
