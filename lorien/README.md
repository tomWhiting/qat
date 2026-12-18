# Lorien

The line you draw can be the line you arrange things along. Bend the boundary between two spaces and both interiors move with it.

[Foundations](FOUNDATIONS.md) · [Original conversation](NORTH_STAR.md) · [Geometry in Rust](API.md) · [Outcomes](SPEC.md) · [Checks and gaps](docs/design.md) · [Performance](docs/research.md) · [Decisions](docs/decisions.md)

## Build a shape

Start with [the dial](examples/dial.rs). Run `just dial` here and open [target/dial.svg](target/dial.svg). One closed line supplies the outline, 60 marks and a place to attach the hand. Change the equation in `rim` and run it again. The marks follow the measured length and a fixed pointer still projects onto that same line. The SVG is a still of one input.

For a new Rust caller beside this directory, use `lorien = { path = "../lorien" }` in its dependencies. The [public examples](API.md) cover placing a control on a seam and mapping input back into the space it divides. Run `cargo test --offline --locked -p lorien` for the geometry alone.

For a [nested example](tests/divide.rs), see `nested_attachment_follows_a_bend_and_retraces_it_after_an_edit`. A straight line inside a moving region becomes a curved boundary on screen. The test follows an attachment and checks the drawing against that curve.

Run `just weave` and open [Weave](target/weave.html) to try [three nested divisions](examples/weave/main.rs). Drag the dot between the red and green lines, then bend the whole drawing from the top dot. The first edit travels with its parent. Press Escape during the drag to return to the edited drawing. The dot on the blue boundary moves the middle division.

Tab reaches each dot. Use the arrows, Shift for smaller steps, and Home or End for the limits. To keep all four regions available, this example limits bend to 32–78%, branch to 20–83% and fork to 23–71%. Reset returns to the initial drawing. The page is offline and reload forgets edits.

For a working composition, see [the writing margin](components/src/lib.rs). Its only production dependency is Lorien. The [native caller](research/margin.rs) and [Duet's Wasm entry point](bridge/margin.rs) use the same layout. Run `just check` to compare them.

To exercise the shared return behaviour, run `just native` on macOS with the command line developer tools. It drives a local AppKit window offscreen with synthetic text and exits. For the browser, run `just pack` and then `node tests/browser.mjs "$CHROME" resume`. Both reverse halfway, extend a backward selection, and type before the next return finishes. [Evidence and limits](docs/research.md#one-return-in-two-hosts).

## Try Duet

From this directory run `just pack`, then open [target/index.html](target/index.html). The file is self-contained. It needs no server, microphone, account or network. To begin at rest, append `#dot` to the URL. To try Canvas even with WebGPU available, append `?canvas` before the fragment.

1. Drag up from the blue point. Watch the waist pinch into a dividing line as each lobe opens into a four-second part. Reverse before release to gather them. A click plays the same opening. Press **Play** for sound. Move the large dot to change the mix at the middle of the phrase. Pull either small dot to change both ends. The two percentages give each part's average share of the space. Gain follows the square root of the local share at each instant.
2. Move between **Line** and **Loop**. Each note keeps its time. The fine strokes measure peaks in the audio. The pale stems encode pitch.
3. Stay with both parts. Drag any ring along its path to move the note in time. Pass another note or land on its beat. Their handles separate and fine lines point back to the beat. Pull across the path to change pitch, or hold **Shift** before grabbing and drag vertically. A small scale shows the current pitch. The first direction of travel decides which value changes.
4. Rest the pointer near the top of **Tide** or **Ember**. Scroll up a little and let go, then try lower down. The part opens around your pointer before settling into place. A light turn returns on its own. Drag up on empty space to hold any point on the way in, then pull back to retrace it. Inside a part, enter a note to inspect 160 ms of that part's waveform. Adjust its start by a millisecond. Back out twice, bend the line again and find the same note.
5. Keep scrolling over the waveform, or press **Enter** on its note. The waveform parts into the three notes that make it. Each row now spans the same four seconds. Try dragging two starts into line. Select one ring, press **Mute**, then return with **Esc**. The waveform is back at the original note with that contribution removed. Undo restores it.
6. Open the pen at lower right. Choose the selection tool, mark a note and write a comment. Expand the tools, switch between pushing and floating, tuck the panel and return. Keep the comment. Move the note, then follow the saved comment back to it. The saved label records what you heard when you wrote it.

| Intention | Input |
|---|---|
| Enter | Click or tap a side or note. Drag up on empty space to control the journey. Tab and Enter work on the name and note. Scroll up over the subject to go in. A quick flick from the dot should stop at the pair. Keep a steady roll or push again to enter the part under the pointer. No pointer movement is needed. |
| Return | Drag down on empty space, scroll down, press Escape or use the back arrow. From the pair, this gathers both parts back into the point. Escape cancels an active drag or wheel preview first. |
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
- [lorien-components](components/src/lib.rs) owns the [feedback layout](components/src/margin.rs). Its tests also exercise measured curves from One Path.
- [lorien-web](web/src/lib.rs) uses Lorien and One Path to place the score and re-exports the margin for existing callers. The browser owns input, time, colour, sound and the actual form fields. The [packer](web/pack.mjs) reuses the existing stroke painter and Ops Bench glyphs.

Duet is an instrument for exploring the geometry. The two voices, their scale, the camera, the annotation limits and the choice of where a panel docks are all local choices. The feedback margin is a separate use of the geometry. It has no connection to a live review room.
