# Lorien

The line you draw can be the line you arrange things along. Bend the boundary between two spaces and both interiors move with it.

[Build a first particle and atom](API.md#a-first-particle-and-atom) · [Keep moving parts attached across frames](API.md#move-divide-and-gather) · [Call Rust from Swift](#call-rust-from-swift)

[Concepts and terminology](CONCEPTS.md) · [Implementation reference](docs/geometry-and-motion.md)

[Conceptual model · second edition](FOUNDATIONS.md) · [First edition](docs/foundations-v1.md) · [Architecture requirements](REQUIREMENTS.md)

[Original conversation](NORTH_STAR.md) · [Geometry in Rust](API.md) · [Outcomes](SPEC.md) · [Checks and gaps](docs/design.md) · [Performance](docs/research.md) · [Decisions](docs/decisions.md)

## Start a component

Keep the full checkout. Cargo resolves One Path against the neighbouring Lodestone crate, and some examples and tests share code with Ops Bench. From `lorien/`, run `cargo test --offline --locked -p lorien --doc` to exercise the [Rust guide](API.md) without building the gallery.

Start with the [meter](API.md#a-first-particle-and-atom). Its value survives a resize because the component keeps the fraction along the line. Pointer input converts a position back to that fraction. A key press can change the same value directly.

For a component of your own, keep its identity, state, actions and help together. Use Lorien to measure the shapes, place the parts and map input back to them. When parts move independently, [carry the last presented frame forward](API.md#move-divide-and-gather) so a reversal starts where the person saw it. The host supplies drawing, time, focus and platform accessibility.

Try the [500-module exercise](web/tests/bank.rs) for [detail within a dock](API.md#fit-an-atom-to-its-dock) and the [navigation checks](components/tests/navigation.rs) for [guided entry and settling](API.md#choose-a-route-and-settle).

## Call Rust from Swift

On macOS with Rust, just and the Apple developer tools, run `just swift` from `lorien/`. This command builds a Rust static library and runs a [Swift caller](tests/macos/layout.swift) without opening a window. It checks that a writing margin shares the right edge on a wide view and the bottom edge on a narrow one. A zero width must fail.

The [Rust bridge](bridge/margin.rs) exposes one component through a [C header](bridge/margin.h). Swift copies the rectangles before the next layout call reuses the buffer. The [AppKit caller](tests/macos/return.m) uses the same header. See [the build commands](justfile) for linking.

For a different component, expose its own inputs and results at that boundary. This example covers layout only. There is no general Swift binding or macOS accessibility integration yet.

## All examples in one tab

On macOS run `just gallery` here and open [Lorien](target/lorien.html). Keep the generated `studies/` directory next to `lorien.html`. The launcher opens on Plot and loads the selected study offline. Choose any example in the top strip. With a link focused, use the arrow keys to switch examples. Back and Forward retrace visits. The lowercase name after `#` is a direct link.

| Study | Try this |
|---|---|
| [Plot](target/lorien.html#plot) | Pull a point vertically. Choose Edit as rows and follow a day’s guide as it turns. Choose Wed to see its row divide and curl into three reservoirs. Edit one and press Enter. The daily value is their mean. Escape returns to the week’s graph. |
| [Pulse](target/lorien.html#pulse) | Enter the pulse and hold a frame. Follow it into the waterfall, then pick a stage to see its place in the callback. Hold and Resume control sampling. |
| [History](target/lorien.html#history) | Pull the margin right. Choose 17 and start a reply. Release 18. Enter the survey through the question, follow a landmark and return to your sentence. Visit 18 and come back to 17. The draft and selection belong to 17. |
| [Mixer](target/lorien.html#mixer) | Play, separate the voices, choose Reed, then C₃. Reed and C₃ stay above their children. Drag across the third partial or focus its name and press an arrow key. Return through C₃, then Reed. |
| [Station](target/lorien.html#station) | Enter the sample station. Follow the amber line to a collaborator and open the console. Try `log`, `links`, `tasks`, `open Astra` and `back`. The console reads local sample records only. |
| [Agents](target/lorien.html#agents) | Pin a neighbour, open another agent and enter `pause`, then `run 32`. Select a few characters in an unfinished command, switch agents and come back. Escape returns to all six. |
| [Relay](target/lorien.html#relay) | Enter Nova and start a command. Enter Playback, then the tall fourth sample. Click the read line to reach Iris and try `block 4`. Zoom out to see where Iris lives. Repeat the crossing and use Escape to retrace it to the unfinished command. |
| [Lines](target/lorien.html#lines) | Drag the map. Escape cancels a drag and Home recentres it. Roll into a stop or select it to open its timetable. Use the arrows to move along the line. Escape returns to the stop where you entered. |

Relay and Lines require a WebGPU adapter. Relay sends each drawing through [one Rust check](web/examples/relay_ink.rs) before upload. If it fails, new input requests a fresh drawing before a control can act. Each draws the whole study including lettering in one WebGPU pass. A missing adapter gives an explicit notice. The [gallery review](docs/rendering-review.md) covers the other nine studies and the separate HTML navigation.

Building the offline glyph atlas uses clang and macOS Core Text. To package with an existing compatible atlas instead, set `LORIEN_ATLAS` to the path of the generated `target/font.bin`. The packed gallery needs neither the compiler nor that file at runtime.

Relay simulates a playback session. Vale asks how much buffering to allow. Kite offers a change to the disk read. Try either and run `test` with Nova. Each console also accepts `block 1` through `block 7`, `clear`, `help` and local notes. All results come from the same seven sample blocks. The session has no shell, network or live agent connection.

Agents runs six local geometry checks against Lorien’s Rust code via WebAssembly. Each agent has a live output log and its own command history. Open the pinned agent by its name or diagram to type there. Try `help` for commands. The terminals control these jobs only. There is no shell or connection to external agents. Sampling suspends while the study is hidden. Reload starts fresh.

In Relay, try the two lines leaving the overview. At the left, follow the read into its cold and prefetched timings. At the right, compare the output with the buffer. Click a line or its label to cross the edge. Zooming out from Vale brings back the map with Vale focused. Escape instead retraces the last step. Zoom into the terminal or a sample to inspect it. Only direct connections travel with the current subject. Moving over a sample or tabbing to it carries that block’s readings along the lines. Try Playback → Iris → Disk reads → Kite, or Playback → Sol → Echo → Output → Vale.

Hover for the reason behind a connection. Scroll up or click along the line, or Tab to its destination and press Enter. A light nudge previews a route. A flick settles and a fresh push can continue through the same spot. Scroll down or press Escape to retrace your steps. A long transcript keeps ordinary scrolling in the full terminal. Scroll in its margin to leave.

The first five studies also offer actions beneath the drawing. Escape backs out one step or cancels a drag. In the gallery, leaving Mixer or Duet pauses audio. Switching keeps the loaded views, including unfinished text. Reload clears the new studies. [Ribbon](target/lorien.html#ribbon), [Weave](target/lorien.html#weave) and [Duet](target/lorien.html#duet) also retain their individual builds.

Plot and History are local examples. Plot uses three equal capacities and shares a daily edit across the reservoirs with room left. The survey illustrates how different landmarks could inform an edit. It contains no real tide or navigation data.

Pulse measures up to 36 intervals between starts of its own browser drawing callback. It suspends sampling during the journey so the trace can unfold in place. It times the work to prepare strokes and update controls, then the call to submit paint. The remainder includes scheduling and any other elapsed time. It cannot attribute GPU execution time or establish display refresh rate. Near zero, the clock may return identical readings. Mixer draws a schematic waveform from the frequencies and levels used by its synthesiser.

## Try Ribbon

Run `just ribbon` here and open [Ribbon](target/ribbon.html). Drag the centre through the straight position. Gold travels without turning, mint follows the bend along its whole length, and blue turns as a rigid piece. At zero bend the three shapes should match. The drawing turns through a quarter turn on a portrait screen.

Set a bend of your own. Choose **Straighten**, then **Restore bend** halfway through. Try straightening again, visiting another example and returning. Restore brings back the last committed nonzero bend. An unfinished drag or a frame of motion never replaces it.

On the grip, use arrows to adjust, Shift for fine steps, Home or End for the limits, 0 to straighten, R to restore and Escape to cancel a drag. Both hosts use the [same edit rules](components/examples/ribbon/bend.rs). The browser uses WebGPU where available and keeps Canvas ready. The macOS host uses Metal. Run `just ribbon-native` then `./target/ribbon-macos` on a Mac with the command line developer tools.

The [attachment](components/src/attachment.rs) belongs to the component library. A [single Rust caller](components/examples/ribbon/main.rs) supplies both hosts. [Measurements and remaining cases](docs/research.md#ribbon) include a turn that looked different on web and desktop.

## Build a shape

Start with [the three placements](API.md#three-placements) and try them in [Ribbon](#try-ribbon). Change the bend and watch what each attachment keeps. The [Rust example](components/examples/ribbon/main.rs) evaluates the line and attachments for both hosts.

For a new Rust caller beside this directory, use `lorien = { path = "../lorien" }` in its dependencies. The [public examples](API.md) cover placing a control on a seam and mapping input back into the space it divides. Run `cargo test --offline --locked -p lorien` for the geometry alone.

For a [nested example](tests/divide.rs), see `nested_attachment_follows_a_bend_and_retraces_it_after_an_edit`. A straight line inside a moving region becomes a curved boundary on screen. The test follows an attachment and checks the drawing against that curve.

Run `just weave` and open [Weave](target/weave.html) to try [three nested divisions](examples/weave/main.rs). Drag the dot between the red and green lines, then bend the whole drawing from the top dot. The first edit travels with its parent. Press Escape during the drag to return to the edited drawing. The dot on the blue boundary moves the middle division.

Tab reaches each dot. Use the arrows, Shift for smaller steps, and Home or End for the limits. To keep all four regions available, this example limits bend to 32–78%, branch to 20–83% and fork to 23–71%. Reset returns to the initial drawing. The page is offline and reload forgets edits.

For an interrupted split, [present a movement](API.md#move-divide-and-gather) and keep it for the next leg. A label a quarter of the way out can turn back from there. Previewing the end leaves the label where it was.

For rows in a bent or rotated view, use [`Rows`](API.md#arrange-a-page) from `lorien-components`. [Duet](web/src/sources.rs) uses three rows for one waveform. The [revision 17 exercise](components/tests/revision.rs) uses the same placement for a moving list of changes. Run `cargo test --locked --offline -p lorien-components --test revision` for the local, nonvisual exercise.

For a working composition, see [the writing margin](components/src/lib.rs). Its only production dependency is Lorien. The [native caller](research/margin.rs) and [Duet's Wasm entry point](bridge/margin.rs) use the same layout. Run `just check` to compare them.

To exercise the shared return behaviour, run `just native` on macOS with the command line developer tools. It drives a local AppKit window offscreen with synthetic text and exits. For the browser, run `just pack` and then `node tests/browser.mjs "$CHROME" resume`. Both reverse halfway, extend a backward selection and type before the next return finishes. Run the browser case `multiline` for the three-line selection and a caret move without typing. [Evidence and limits](docs/research.md#one-return-in-two-hosts).

## Try Duet

From this directory run `just pack`, then open [target/index.html](target/index.html). The file is self-contained. It needs no server, microphone, account or network. To begin at rest, append `#dot` to the URL. To try Canvas even with WebGPU available, append `?canvas` before the fragment.

1. Drag up from the blue point. Watch the waist pinch into a dividing line as each lobe opens into a four-second part. Reverse before release to gather them. A click plays the same opening. Press **Play** for sound. Move the large dot to change the mix at the middle of the phrase. Pull either small dot to change both ends. The two percentages give each part's average share of the space. Gain follows the square root of the local share at each instant.
2. Move between **Line** and **Loop**. Each note keeps its time. The fine strokes measure peaks in the audio. The pale stems encode pitch.
3. Stay with both parts. Drag any ring along its path to move the note in time. Pass another note or land on its beat. Their handles separate and fine lines point back to the beat. Pull across the path to change pitch, or hold **Shift** before grabbing and drag vertically. A small scale shows the current pitch. The first direction of travel decides which value changes.
4. Rest the pointer near the top of **Tide** or **Ember**. Scroll up a little and let go, then try lower down. The part opens around your pointer before settling into place. A light turn returns on its own. Drag up on empty space to hold any point on the way in, then pull back to retrace it. Inside a part, enter a note to inspect 160 ms of that part's waveform. Adjust its start by a millisecond. Back out twice, bend the line again and find the same note.
5. Keep scrolling over the waveform, or press **Enter** on its note. The waveform parts into the three notes that make it. Each row now spans the same four seconds. Try dragging two starts into line. Select one ring, press **Mute**, then return with **Esc**. The waveform is back at the original note with that contribution removed. Undo restores it. Try moving the inspected note in the full phrase. A committed time change moves the close view with it. Cancelling, changing pitch or adjusting another contributor keeps the same window.
6. Open the pen at lower right. Choose the selection tool, mark a note and write a comment. Expand the tools, switch between pushing and floating, tuck the panel and return. Keep the comment. Move the note, then follow the saved comment back to it. The saved label records what you heard when you wrote it.

| Intention | Input |
|---|---|
| Enter | Click or tap a side or note. Drag up on empty space to control the journey. Tab and Enter work on the name and note. Scroll up over the subject to go in. A quick flick from the dot should stop at the pair. Keep a steady roll or push again to enter the part under the pointer. No pointer movement is needed. |
| Return | Drag down on empty space, scroll down, press Escape or use the back arrow. Entering on a note returns to that note. Entering through a name or the surrounding space returns to the name. From the pair, this gathers both parts back into the point. Escape cancels an active drag or wheel preview first. |
| Shape the mix | Drag the divider's controls or use arrows. Shift makes a finer change. |
| Edit a note | Left and right move by 100 ms, or 20 ms with Shift. Inside a note they move by 1 ms, or 10 ms with Shift. Up and down change pitch. |
| Balance the notes | In the three rows, select a ring or Tab to it. The bottom slider sets its level from Mute to Full. The other notes keep their levels. |
| Gather | Back from the pair. Home gathers outside sliders. On a slider Home and End choose its limits. |
| Play or pause | Play, or Space on the work surface. Hiding the tab pauses sound. |
| Undo a score edit | Undo or ⌘/Ctrl Z outside the comment field. The field keeps normal text editing. |
| Keep a comment | The check mark or ⌘/Ctrl Enter in the field. Remove has its own Undo. |
| Show the controls | Press **?** or use the top right help button for labels attached to the music. |

Both parts repeat every four seconds. The two ends of the open line play on the same beat. There is no minimum spacing. The close view allows 36 ms earlier or 92 ms later from the entry time, within the phrase. Press **Esc** to move further. Each part has 13 pitch steps. A note at its limit says “lowest” or “highest” during a pitch drag.

Score edits and writing use this tab's session storage where available. If the tab cannot save, a warning stays beside the title. Nothing is sent. Up to 48 comments of 4,096 UTF-16 units each, one draft and 32 in-memory score undo steps. Audio starts only on request. Reload starts paused. Reduced motion keeps the destinations and removes moving playback cues.

## Build and check

The nested Cargo workspace keeps the experiment separate from the terminal reader. Use Rust 2024 with the `wasm32-unknown-unknown` standard library, Node with type stripping, Deno for formatting and lint, and just. Run from `lorien/` in this checkout.

```sh
cargo test --offline --locked -p lorien
just check
just swift  # macOS
just gallery-browser "$CHROME"
just renderers "$CHROME" webgpu
just ribbon-browser "$CHROME" canvas
just ribbon-browser "$CHROME" webgpu
just ribbon-compare  # macOS with Metal
just browser "$CHROME"
just weave-browser "$CHROME"
just recovery "$CHROME"
just legacy
just bench
just gaps
```

Set `CHROME` to a Chromium executable. The additional recovery check requires WebGPU. Each browser case uses a disposable profile and an 18 second deadline. Set `LORIEN_FRAMES=1` to save frames under `target/`. All generated files and measurements stay out of Git.

- [lorien](src/lib.rs) provides measured geometry using caller storage. It has no dependencies. A point has a position, a line has a way along and an area has an inside.
- [one-path](one-path/src/lib.rs) retains the original continuous curves and their [drawing operations](../ops-bench/examples/atoms/bend/API.md). The [old study](../ops-bench/examples/atoms/bend/core/README.md) builds the same source with its original bridge. The existing examples and tests stay at their original addresses.
- [lorien-components](components/src/lib.rs) owns [attachments](components/src/attachment.rs), [rows](components/src/rows.rs) and the [feedback layout](components/src/margin.rs). Its tests also exercise measured curves from One Path.
- [lorien-web](web/src/lib.rs) uses Lorien and One Path to place the score and re-exports the margin for existing callers. The browser owns input, time, colour, sound and the actual form fields. The [packer](web/pack.mjs) reuses the existing stroke painter and Ops Bench glyphs.

Duet is an instrument for exploring the geometry. The two voices, their scale, the camera, the annotation limits and the choice of where a panel docks are all local choices. The feedback margin is a separate use of the geometry. It has no connection to a live review room.
