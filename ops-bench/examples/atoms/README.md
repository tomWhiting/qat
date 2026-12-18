# Particle, atom, space

[First thoughts](../feedback-spaces/atoms-and-scenes.md) · Offline studies with synthetic data.

**Navigation reference · 18 December 2026**

Open the [saved V12 Night line](reference/night-line-v12.html) directly
in a browser. The [five journeys](#v12--night-line) below describe what
to try. This copy lives outside the build output so later experiments
can change freely alongside it.

## What to carry forward

**Going closer gives you somewhere useful to go.** The last point on
the graph becomes a row. That row leads to the change that dropped a
train, the person who made it and a timetable where you can try a fix.
Someone starting with a passenger's message can reach the same train.

Keep the subject recognisable as its parts divide, move and come back
together. Let the person choose which connection matters. On the way
back, restore the work down to the direction of a text selection.
The five entrances and the railway layout belong to this example.
The guide is what a person can follow, do and return to.

## V1–V6 · Soundcheck and the map

V1–V5 use the same soundcheck cues. V6 uses an existing map. Its activity
line opens far enough to follow a single point before the points separate
into a table. The same gesture works on a count of messages and a service
response time. Only the selected reading needs an interactive label.

Move along the line or focus it and use the arrow keys. Open the sentence
or press Enter to follow the reading. Escape returns to its place on the
line. The rows glyph unfolds all twelve readings. The version control
returns to Soundcheck in the same tab. Reloading resets both studies.

## V7 · Follow a message

Open `index.html#metro` or choose V7. The six lines are conversations in
the fixture. Each car belongs to one message and points towards its reader.
Its speed is for replay. The times come from the messages, and equal
spacing on the strip represents order. Strokes above the line are outgoing,
those below are incoming. Length follows the size of the message.

Choose a stop or track to follow just that exchange. The dashed stem leads to
shared tasks when there are any. Open the car, its words or a task. Escape
returns to the same exchange. Choose the centre to include everyone again.
Reduced motion starts paused and keeps the car still.

In the console, a transport line can carry a published message to several
subscribers, a call to a service or a crossing between exchanges. A parent
link expresses a relationship. This study only replays the synthetic pairs.
It makes no claims about the underlying network route, delivery or latency.

## V8 · One exchange seen from both ends

Open `index.html#space` or choose V8. Each ring counts the messages in
one person's conversations in the sample. Both counts include the exchange
between them. The bright segments on the facing edges represent that same
exchange.

Choose another arc or name. The ring turns to bring that exchange into
the middle. Its strokes spread out in message order. Longer strokes mean
more text. Above the line is the first speaker in the breadcrumb, below
it the second. The two white marks in the rings locate the same message.

Move along the line or use the arrow keys. Open the message or press Enter
to read the conversation. Escape folds it back. Message and scroll position
are remembered by conversation until reload. The sample comes from the
same fixture as V7. The tinted areas group each person's exchanges,
independent of the physical machines and their network links.

[conversation.mjs](conversation.mjs) checks selection through an arc,
reversal during expansion, return to the last message, scroll and compact
controls. It takes the browser path and optionally `--reduced`.

## V9 · Through

Choose V9 or open `index.html#through`. Open the dot. Moving along the
line lets you look without travelling. Click a stroke or press Enter to
enter the conversation at that message. The nearest words take priority.
Scroll or use Up and Down to read either way.

Enter either person by name. Their rim opens into one small line per
conversation. Each tick is still one message. Move over a line or focus
the row and use Left and Right. Enter follows that message. The names
above the conversation let the route continue through either person.

Escape or the previous name retraces one step. Escape on the two rings
returns to the dot. The path is kept in this tab until reload. The sample
contains a finite set of exchanges. It has no historical system snapshots.

[entry.mjs](entry.mjs) exercises the nested route, exact message and
scroll return, reversal, a rim click and the dot at ordinary and reduced
motion. It takes the browser path and optionally `--reduced`.

## V10 · One continuous zoom

Open `target/atoms/zoom.html` or choose V10. Browser Back returns to the
chooser. The two rings are the starting scale. Move along the line to
preview a message in both rings. Scroll in over its white mark. The
distance between marks makes room for times, speakers and then words.
Scroll back out through the rings to the dot. Clicking leaves the camera
alone. The arrow keys preview, plus and minus zoom, and Escape backs out.

Try the centre of a ring. When it fills with little lines, move to a
mark on one of those and continue in. The same function draws a sequence
between two people and inside either person.

**Working rule.** A mark has a source, a position and room. The camera
keeps the chosen position fixed while changing scale. Reversing traverses
the same pivots in reverse order. The subject supplies what fits, and
can choose to associate several marks with one source. The painter can
be replaced without changing a single association or choosing a route.

The Liminal Console's `src/unfold/space.ts` holds the aim, `Lines.tsx`
folds routes along themselves, and `Place.tsx` scales an open page at
its settled layout size. Here the trial is narrower. [zoom.js](zoom.js)
projects the sample onto the screen. [strokes.js](strokes.js) takes just
two endpoints, a radius and a colour for each stroke. Equal endpoints
give a dot. WebGPU draws the visible strokes in one instanced draw.
Canvas reads the same buffer when WebGPU is unavailable. Text stays in
the DOM. Open `zoom.html?canvas` to compare.

The sample is finite. It is bounded at 4,096 visible strokes, 128 changes
of aim in one inward journey, 32× scale and 2× pixel density. Crossing
the horizontal to vertical layout breakpoint resets the camera to the
rings. Work on visibility and layout still runs on the CPU. A much larger
map would need to skip whole branches before generating marks.

Run [zoom.mjs](zoom.mjs) with a Chrome executable and optionally
`--gpu` or `--reduced`. The GPU check requires the WebGPU painter. The
driver samples the white mark and its surroundings in the composited
frame, compares message text, reverses during motion and exercises the
nested line and the dot. Its timing sample measures browser animation
callback intervals during one zoom. GPU time, input latency, sustained
throughput and the feel of a physical trackpad remain open.

## V11 · Sound and time

Open `target/atoms/small.html` or choose V11. Scroll or use + and −. At full
size move along the drawing or use the left and right arrows. Escape backs
out one step. Both examples return to the same dot.

- The four bars of the dictation glyph are the peaks of four parts of a
  synthetic sound. Each bar divides in two until each covers 10 ms. The
  reading gives the start of that window and its peak relative to the loudest.
- The history dial opens at six o’clock. Its rim straightens into the hour
  from 03:30 to 04:30. Move the minute, then fold the ruler back. The hands
  keep the time you chose.

Both use the V10 painter. No audio input, console or external assets at
runtime. Append `?canvas` to try the Canvas fallback.

## V12 · Night line

Open `target/atoms/night.html`. A traveller can see the 00:18 on the
platform board. The app ends at 23:48. Five ways into the same example
let a traveller and the night shift investigate together.

| Enter through | Follow the mark | Try something |
|---|---|---|
| Departures | Harbour → 00:18 → Hilltop arrival | Try a 03:00 cutoff. Back at Harbour the 00:18 is listed. |
| Trip count | The last point → its row → build 43 | Compare 42 and 43. Check the published count stays at three during the preview. |
| People | Sol → local console | Type `00:18` or `build 43` and press Enter. Back restores the query. |
| Messages | Last train → Harbour | Start a reply, select some words backwards, visit the timetable and return. |
| Checks | The thin arc → Verify the new cutoff | Follow the source, come back and mark the check done. The ring changes back at the map. |

Hover a connection on the main map to see its reason. Enter it to visit
the record behind it. Scroll in or click a mark. Arrow keys move among
places. Enter opens the focused place. Escape reverses a move, even in
flight. Follow the trail back or press Home outside a field. Bookmark
one place to reach it from another branch. Back retraces the visit.

The small graph and its rows use the same samples. Each line section
becomes its sample's bar. Each door has its own correspondence in
[night.js](night.js). The camera interpolates between stops. The number
of stops and the relationships in this example are finite.

Everything here is fictional and local. The console filters sample logs
and follows references. It has no shell or live connection. Nothing is
sent. Reload resets the draft, bookmark, checks and timetable preview.
Run `node ops-bench/examples/atoms/night.mjs "/path/to/Chrome"` for
WebGPU and append `--canvas` for the fallback.

## V13 · Field notes

Open `target/atoms/field.html` or choose V13. [Ten data drawings](field/README.md)
open onto two small, editable sound scores. Try Find words → “soft” →
Rain → Edit first match. Follow the same clip into Level, trim it, change
its position and listen to the mix. Switch to Harbour and back to check
which work travels with you. Edits stay in memory until reload.

## V14 · One path

Choose V14 or open `target/atoms/path.html`. [One path](path/README.md)
straightens into a timeline and curls into two rings. Follow the gold
segment across, watch it divide and gather everything into one dot.
Drag to reverse at any point. [The score](path/score.ts) contains the
drawing, separate from the player and renderer.

## V15 · Bend

Open `target/atoms/bend.html` or choose V15. Drag horizontally or press
Space to play. The arrows step, Shift with an arrow scrubs, Escape stops.

- **Orbit**. Pause between Ring and Time. Switch Bend to Straight in place.
  The [score](bend/score.ts) opens the whole circle before it divides.
  Follow gold through Split and Join. Click WebGPU to compare with SVG.
- **Ink**. Draw inside the disk at 1×. A smooth closed stroke cuts the paper.
  Follow the top right rim to 1,000×. Reset restores the sample.
- **Flight**. A [fresh composition](bend/guest.ts) made from just the
  [public operations](bend/API.md). The notes take wing, the augmentation
  dot rises and the five lines become waves.

## One path · two engines

[Build the comparison](bend/core/README.md) and open
`target/atoms/compare.html`. Switch between TypeScript and Rust while the
circle unrolls or while the gold task travels between the two rings.
This comparison has a separate build so V15 still runs without Rust.

## One path · Harbour

Open `target/atoms/groove.html` after its [separate build](bend/groove/).
Draw a path for a stereo recording. Press **I** to follow one stroke
to the samples behind it, then Escape to return to the same instant.

## Run locally

From the repository root, on Node with TypeScript stripping enabled, pack
the offline Unfold study with its adjacent fonts directory. The source
digest in [liminal.mjs](liminal.mjs) pins the camera and fixture this uses.
The input stays untouched.

```sh
node ops-bench/examples/atoms/pack.mjs /path/to/liminal-quiet-rims.html
```

Open `target/atoms/index.html` for the version chooser. The standalone
files are `target/atoms/liminal.html` for V6–V7 and `target/atoms/space.html`
for V8 and `target/atoms/through.html` for V9. Omitting the input builds an index
with only V1–V5. The files run from disk. No live console connection.

After packing, run [readings.mjs](readings.mjs) with the path to a Chromium
headless shell. It checks the selected source, keyboard return, row view,
resize and independent selections across meters. The earlier checks
(`check.mjs`, `navigation.mjs`, `continuity.mjs` and `turning.mjs`) take
the same argument.

[journeys.mjs](journeys.mjs) checks the moving car, source, separate task,
return, direction and reachable controls. Pass `--reduced` after the browser
path to exercise the same route with reduced motion.
