# Harbour

Open `target/atoms/groove.html` from disk. The page contains the Rust
geometry engine, the [sound score](../../field/sounds.ts) and the
[stroke painter](../../strokes.js). It works offline. Playback starts
only on request. The page uses no microphone, storage or remote assets.

## Follow one sound

1. Choose **Line** to unroll the recording. Click a stroke in the gold
   section and press **I** or the magnifier. The time under the white dot
   holds still as its neighbours spread out.
2. Step one sample at a time with the arrows. Shift moves ten samples.
   The two values are the signed left and right samples, rounded to
   three decimals. The bright and shaded halves of a stroke show the
   absolute peaks on those channels. The sample count starts at zero.
3. Escape returns to the sample you entered on. Pressing the magnifier
   again instead keeps the new position. Play starts there.
4. Choose **Oars** to spread the four taps apart and hear just that
   clip. Escape returns to the earlier place in the whole recording.
5. Choose **Draw** and trace a route. Try drawing it backwards. Loop
   and Line keep the sound at the same time. Draw again brings back the
   last route and arms a replacement. Escape cancels drawing. With a
   keyboard, use arrows to lay out the route and Enter to finish.

Focus the waveform to use Space for playback, Enter for clip focus,
Home and End for the current range, and arrows for 50 ms steps outside
sample inspection. Shift increases the step to 500 ms. Motion follows
the reduced motion setting. Append `?canvas` for the fallback painter.

## How little has to change

The host owns time, playback and the choice of what gets more room.
[Peak windows](peaks.mjs) split where the available space allows.
Their children start in the parent's position with its two peak heights.
Each clip keeps ten levels of splits. Finer windows read the original
samples. The magnification function keeps one third of the original
spacing everywhere, leaving both sides of a chosen sample in context.

The player asks [one path](../API.md#many-positions-one-measurement)
for 2,049 positions and tangents when the route changes. Ink, pointer
projection and playhead use that same mesh. A change of detail reuses
the mesh. Playback alone moves the marker on a separate canvas. An idle
page requests no frames. Freehand replacement bends from a snapshot of
257 knots. It never needs a chain of earlier drawings.

## Reproduce

From `ops-bench/examples/atoms/bend`, after the [core build](../core/README.md),
using Node with type stripping and Chrome in `CHROME`, run

```sh
node stream-check.mjs
node groove/peaks-check.mjs
node groove/pack.mjs
node groove/check.mjs "$CHROME"
node groove/check.mjs "$CHROME" --canvas
node groove/reverse.mjs "$CHROME"
node groove/touch.mjs "$CHROME"
```

The first browser pass and touch check require WebGPU. Both playback passes drive the audio clock
through a disconnected output and check the selected sample against the
rendered recording. [The reversal check](reverse.mjs) observes actual
Canvas stroke endpoints. [The touch check](touch.mjs) uses emulated
input at 390 × 844 with a 2× pixel ratio and destroys only the study
tab's test GPU device. It checks that Canvas resumes at the same mark. [Timing and limits](../../../../../docs/research/one-path.md)
separate work on the main thread from the GPU queue.

A self-intersection can represent two instants at one pixel. Pointer
projection picks the nearest segment, taking the first on an exact tie.
Use the keys for the other visit. The zoom is local to the chosen instant.
The raw readout stays exact to the selected sample even when several
samples share a stroke. Reload resets the study.
