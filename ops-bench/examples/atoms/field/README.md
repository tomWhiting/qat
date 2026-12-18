# Field notes

One sound has an identity across its samples, place in a mix and caption.
Enter a sign, then point at a stroke or choose a clip by name. The three
signs below each editor keep that clip as you move. Escape reverses a
step, including a move in progress. Use Tab and Enter for every named
route. Left and right outside a field move between clips in the editor.

The two scores are original synthetic examples. Play mix and the smaller
play controls start sound only on request. The download contains the
current stereo mix as a WAV file. Captions and edits stay in this page
until reload. Changing scores keeps each score's place and edits.

| Sign | What its parts tell you | What you can do inside |
|---|---|---|
| Level | Each bar is the peak of a sample window | Adjust gain and listen |
| Trim | Brackets measure retained time | Set the start and end |
| Stereo | Each dial points to a pan position | Move a sound left or right |
| Order | Each step spans its share of playback | Move the clip earlier or later |
| Repeat | A dash stands for one play | Set one to four plays |
| Captions | The lines compare character counts | Edit, save a version or discard and undo |
| Layers | Lines gather into tone, texture and rhythm | Reclassify the clip |
| Find words | Ticks locate literal matches in a caption | Follow a match into a selected, editable passage |
| History | Each stack represents saved versions | Compare earlier text and restore it as a new version |
| Pair | The dot starts a comparison and the arc leads to its partner | Choose the second sound and audition the pair |

## Use one drawing

Start with [the input types](parts.ts). The five functions in
[signal.ts](signal.ts) take signal values. The five in
[passage.ts](passage.ts) take text and relationship values. All return
normalised polylines. Two coincident endpoints draw a dot. Call a
function once at each size with the same records. Interpolate matching
points to open or close the drawing. Colours, labels, actions and the
meaning of a key belong to the caller.

```ts
import { wave } from './signal.ts'

const marks = wave(readings, { width: 38, height: 38, compact: true })
```

For a host with both sorts of data, [instrument.ts](instrument.ts) projects
the marks into a rectangle centred at x and y. Its `pick` returns the
nearest record key within the supplied tolerance. A drawing index only
orders strokes within one record. Keep the key stable through a reorder.
Where lines coincide, offer a named route to every record.

## Trace a split

Enter Stereo, choose Rain, then enter Level. The other signs travel
past the edges with their names. Rain's short blue line opens into
the editor rule. Each of the three signs below it takes a stretch
from each sound's own drawing. On the way to Level the waveform and
dial pass on opposite sides. Press Escape halfway to retrace the move.

[motion.ts](motion.ts) matches existing strokes by identity. Extra
strokes start on a segment of the same record. A join runs that
correspondence backwards. Both sets of vertices survive resampling.
The host owns the layout, including where to send unrelated signs.

[studio.js](studio.js) supplies the browser interactions. It reuses the
Ops Bench glyphs and search ranking, with exact occurrence checks for
text selection. [sounds.ts](sounds.ts) supplies the PCM used by both
preview and export. [The painter](../strokes.js) is shared with Night
line. The study exercises four clips in each score. Above 56 hits the
match drawing groups nearby ticks. Above 28 versions the stack samples
interior sheets. Exact counts and the underlying records remain available.

Run `node ops-bench/examples/atoms/field/check.mjs` for records, geometry
and audio data. After [packing](../README.md#run-locally), pass a Chrome
executable as the first argument for the ten browser journeys. Append
`--canvas` to exercise the fallback.

Run `node ops-bench/examples/atoms/field/flight.mjs "<Chrome executable>"`
to step the Canvas clock in 26 ms increments at 390 and 1260 px. The
check samples the ten entrances, ten editors and thirty links, then
reverses each in flight. It checks stroke counts, widths and the return
coordinates. It cannot judge text legibility or frame pacing.
