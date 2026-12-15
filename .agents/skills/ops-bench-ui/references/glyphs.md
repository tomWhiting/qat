# Icon design

Start with a prediction. Show the drawing in place at its smallest intended
size. Ask what it means, what pressing it would do, or whether it can be
pressed at all. Ask before revealing the label. Keep a wrong reading as a
case to try again.

## Define the family

- **Always specify** the meaning, role, recognisable root, smallest useful
  size and still appearance. Name the landmark that survives changes.
  Use familiar cues with original geometry. A stock robot says little
  about whether the action is to draft, compare or read aloud. Draw the
  particular action. Add a short visible label if the idea stays ambiguous.
- **For an action**, give the host an action ID and a name for what happens
  next. Keep shape, accessible name, shortcut and dispatch in agreement.
  Keep the hit area steady and larger than the drawing. Hide decorative
  paths from assistive technology.
- **For information**, give the value or status a text equivalent. A badge
  can stand alone without a button, hover affordance or tab stop. Keep a
  count outside the drawing's layout. Make clear what it counts.
- **When useful**, add a complement, orientation, named moving part,
  attention cue or data input. Each should answer a question the root
  cannot answer alone. A caller should be able to use the root by itself.

Draw original paths on one grid with a shared optical centre, stroke
weight, accent convention and treatment of negative space. Let the host
choose colour. For each new action, provide a distinct still shape and
an input route. A generic arrow beside an unchanged clock can lose the
family resemblance. A rotating clock can suggest travel where none exists.

## Name the action at the point of use

Use words on the control when they make the choice clearer. A state like
“Local” leaves the destination and the result of a press open to guessing.
Name the action and its object, for example “Save private note” or “Find
an element”. A toggle should explain both its state and the next action.

Give a small glyph a shared label on hover and keyboard focus. Let it
arrive promptly and gently beside its source. Keep the hit area, the
writer's line and the next control clear. Use the same name for assistive
technology. Make names available without hover through the in-place guide.
Keep a destructive or public consequence clear before the first press.

Try a long draft, a narrow screen and each dock edge. Can someone predict
the effect, reach the neighbour and read the last word without moving
the work? Try it again with motion off.

## Decide which things can change

| Example | Keep | Vary and check |
|---|---|---|
| History | Clock rim and index | Transform the hands into a direction. Offer the opposite direction as a companion. Keep earlier and later readable when the dock changes sides. Try up and down only for a vertical sequence. |
| Workspace | Rail and control centre | Bind the arrow to the chosen edge and destination. Predict where the workspace opens, then where the tools return. Try both states on all four edges. A literal “dock left” stays left. |
| Dictation | Audio motif and control position | Try a mic becoming a waveform when input starts. The status can read “Listening” while the action reads “Stop dictation”. A playback badge can use the wave alone with its own source. |

## Bind individual parts

Treat the drawing as named parts. A host can choose complements, bind
a part to a value or leave it at its default. Keep one question per
signal. For example, a waveform can use height for level and colour for
a second signal. Remove the colour binding. The level should still read
correctly and the second signal should still be available in words.

For each bound part, name the source, range, mapping, fallback and when
to disconnect. For example, let a normalised level from 0 to 1 change
wave height inside fixed bounds. At zero show quiet input. When readings
stop, show unavailable input. Keep listening status legible through both
silence and pending words. Never simulate measured activity. Expose
meaningful state changes without announcing every sample.

A ring can encode measured completion. A spinner can indicate work of
unknown duration. Give each a distinct still reading. Reserve colour
for a separate, named signal with a non-colour equivalent. Make the
source and uncertainty of any estimated value inspectable.

## Rehearse the transition

Describe the starting state, trigger, changing part, destination and
return. A host or deterministic behaviour can select a named transition.
Keep drawing independent of device access and command execution. Hover
or focus can reveal a companion. Activation changes the action only when
the underlying state warrants it. Let one detail move smoothly between
states while the target stays put. An alert can draw attention briefly.
Leave a readable indication afterwards, including with motion turned off.

Try rapid reversal, a failed start, a disconnected source and removal
during motion. Old updates must stop. With reduced motion and with motion
off, keep all states distinguishable, including pending and unavailable.
Compare still monochrome, light, dark and forced colours. Check focus,
touch without hover, and a label read aloud. Record which variants people
confused and what the surrounding placement contributed.

## Check the family in place

Compare the apparent centre with the hit area at actual size, including
16 and 19 px in the room. Inspect clipping, contrast and both disabled
endpoints. Try no count, one digit and two digits. Distinguish unread
activity from selection. Avoid filling a tile for a transient state or
repeating the same count on the launcher and destination.

Put the history destination beside the two quick directions. With
labels, colour and motion removed, can a reader group all three, tell
which opens history and choose the earlier revision? Restore labels and
check again. Record whether the drawing, position or behaviour misled.

In this repository, inspect [the glyphs](../../../../ops-bench/ui/glyph.ts)
and [their checks](../../../../ops-bench/tests/glyph.ts) before drawing a
second version. The examples above are design options. Verify each
binding in its host before claiming support.
