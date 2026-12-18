# Decisions

## 2026-12-18 · One geometry for drawing and placement

Considered introducing separate kinds of shapes for layout and rendering, replacing the original path engine, and measuring existing curves for layout. Chose the last. An ellipse can place its own controls and recognise its own boundary. A crossing arc can carry two interiors. See the [two independent callers](../components/tests/compose.rs). True curves, paint and saved path identity remain in One Path. The host owns the meaning of a mark across redraws. Revisit if a real attachment cannot keep its address through a change of measurement resolution.

## 2026-12-18 · Shared divisions

Considered two independent clipped shapes and a single boundary in the parent's local coordinates. Chose a single measured boundary, borrowed by both children, with forward and inverse maps. A strict crossing makes every row or column unambiguous. The [coverage tests](../tests/divide.rs) exercise skew, inversion, nesting and a moving seam. Arbitrary closed traces already support containment. Revisit when a real layout needs coordinates inside a folded or multiply connected region. Picking a point in a loop alone needs no new coordinate map.

## 2026-12-18 · Continuity belongs to the caller

Considered swapping views at a collapsed point and following the same marks through their movement. Chose the latter. Initially the divider grew out of the dot and both lanes unfolded from the divider. [Division at the point](#2026-12-18--division-at-the-point) revises that opening. Entering expands the selected interior as the other travels beyond its edge at finite size. A note's path straightens before its visible segments subdivide into a waveform. On return it keeps the same editable onset. The [score tests](../web/tests/score.rs) sample intermediate geometry. [Browser checks](../tests/browser.mjs) interrupt travel, follow saved subjects and test the return. Revisit if the next composition needs choreography inside a point, line or area.

## 2026-12-18 · Bounded measurement

Considered a full scan, indexed queries and an ordered walk. Use indexed placement for scattered addresses. For a batch use a directed walk unless the knot count exceeds 32 times the requested count. The [measurements](research.md) include the sparse case that made an unconditional walk untenable. Keep linear nearest-segment search for now. Revisit the threshold or add a spatial index only against paired traces where input projection or a new query mix accounts for a measurable cost.

## 2026-12-18 · Editing either part in place

The initial overview only allowed entry. The original editor kept 140 ms clear at the ends and 420 ms between notes. A three-pixel drift while raising pitch on a straight line moved the note by 28 ms at the tested width. A changing normal on a curve could change both axes.

Chose separate drags over simultaneous two-axis edits. After five pixels, choose time or pitch from the initial tangent. Pitch takes 18 pixels per step with a three-pixel margin either side of each midpoint. Move grips apart when the marks coincide, preserving the six identities and all four seconds. A press without a drag still enters. The instrument wraps the returning beat to sample zero and, if necessary, applies a common gain to the phrase to keep peaks within 0.98.

The [browser journeys](../tests/browser.mjs) include a wobble across a pitch threshold, a timing drag crossing two notes, and independent keyboard and pointer access at a shared beat. See [measurements](research.md). Revisit the axis choice if a player repeatedly needs to cancel and re-grab, or if physical touch makes the separated grips hard to choose.

## 2026-12-18 · Division at the point

The initial opening kept each position continuous, yet the two voices looked as though they faded in. Their very first strokes were too thin to follow and the underlying colour fields used a timed opacity change. Slowing that opening would have left the same problem.

Use each voice's own [coiled path](../web/src/lib.rs) as a lobe. The [drawing](../web/duet.mjs) joins the two rims with a waist that narrows to the point from which the divider extends. Each field expands outwards from its lobe at a constant central intensity. The ordinary arrow leaves the meaning of a click open. Grips keep their drag cursors. Pulling up from the point gives direct control of the split. Reversing the gesture retraces the positions.

The [score test](../web/tests/score.rs) rejects a quarter-open frame without two small, round neighbours, including when both final paths are straight. The [browser journey](../tests/browser.mjs) reverses the opening and cancels a pull from the point. Revisit if either lobe becomes impossible to follow at normal speed or the grip feels hard to discover without a magnifier.

## 2026-12-18 · Enter under the pointer

The earlier wheel threshold made a roll feel like a click. Changing the duration alone would still have sent every approach through the same place. Keep one aim per depth, sampled on entry. Apply a temporary magnification around that aim and ease into the final frame. Reuse the curve in reverse. Following the nearest control on every frame would let moving geometry change the destination under a stationary hand.

In Duet, 200 normalised wheel pixels span a leg. After 125 ms without input, a displacement of 40 pixels or more settles into the next space. Less returns to the original. The first policy held a roll to one level. [Continuing through a level](#2026-12-18--continuing-through-a-level) supersedes that limit. Reduced motion waits for the destination without the automatic preview. These are host choices. Revisit the distances and timing if a physical trackpad makes it difficult to inspect a part without entering it or to reverse a roll. See the [two failures and checks](research.md#entering-under-the-pointer).

## 2026-12-18 · Continuing through a level

The one-level limit made a held wheel feel stuck. Removing the stop entirely would let one large impulse run through several spaces. Complete a leg at 200 normalised pixels, or on release as above. The initial 64-pixel threshold is superseded by [Landing resistance](#2026-12-18--landing-resistance). Buffering one more leg during settling was superseded by [One flick, one landing](#2026-12-18--one-flick-one-landing). After a pause of 200 ms, begin fresh. Resolve the next subject at the latest screen coordinates in the new layout. Revisit the resistance on a trackpad that coasts past the intended part or stalls.

Looking more closely keeps the same subject and changes resolution. Going through it exposes a relationship and a new action. Here, inspecting the onset opens a 160 ms window. Continuing through the waveform answers which notes made it. Their shared four-second axis allows alignment and balancing even at the same beat. Return through the note used to enter, including when another note was adjusted. This is a choice for the instrument. Neither the line nor the camera needs to know what constitutes a source. Revisit if users expect to return through a different note. See [measurements](research.md#through-the-waveform).

## 2026-12-18 · Landing resistance

Absorb 80 normalised pixels of continued scrolling at each landing. A 110-pixel tail after a large turn previously entered the waveform and now settles on the part. Keep the initial response, immediate reversal and 200 ms reset. A longer time lock could drop a deliberate second turn. Coasting still skipped levels. See [One flick, one landing](#2026-12-18--one-flick-one-landing). See the [wheel and through cases](../tests/browser.mjs).

## 2026-12-18 · One flick, one landing

A simulated flick from the dot reached a waveform with ordinary motion and the source rows with reduced motion. Accumulating distance during the transition had let momentum choose a side before the pair could be inspected. A higher distance threshold still lets sufficiently long tails through. Requiring a pause breaks continuous travel.

Keep the 80 pixel resistance after landing. Observe the event trend through the flight without banking movement. A steady roll can continue after 260 ms from the last substantial rise. A fresh push, intentional reversal or pause can start sooner. The [input policy](../web/travel.mjs) uses time and wheel deltas and keeps no event log. A wheel stream alone cannot establish finger contact. Reopen if a physical flick still picks a side, a fresh push stalls or variable-speed rolling needs a pointer nudge. See the [positive and negative cases](research.md#coasting-at-a-landing).

## 2026-12-18 · Share a composition before choosing a renderer

Considered leaving the margin inside the score, putting it in the geometry crate and sharing it as a separate caller. The [margin](../components/src/margin.rs) needs two lines, a divided area and interpolation between positions. Its breakpoints and docking choices belong together in a component. The browser retains its original exports. The [native comparison](../tests/portable.mjs) exercises the same layout without a window, a clock or a GPU.

[Inspect and unfold](../FOUNDATIONS.md#navigation) describe different journeys. A change of shape alone implies neither. Leave the particular journeys in Duet until a second host can exercise the same interrupted trip. Revisit the component boundary if a host has to duplicate a layout or navigation decision. Evaluate the existing editor renderer before adding a shared drawing backend.

## 2026-12-18 · Preserve traversal and separate numerical error from hit radius

Keep the existing measured representation and errors. An interior split that rounds onto an end now returns `Precision`. Accepting a zero-length piece lost a requested part. Nudging it to an adjacent address would move the requested cut. Splitting a stationary point or deliberately cutting at an end stays valid. Revisit the absolute length representation if callers need to subdivide below its resolution.

For the nearest location, evaluate an edge and its exact reverse from the same endpoint. Retain the original traversal order for selection. A general tie tolerance would mask a genuinely closer parallel edge. Revisit for overlapping routes with different subdivisions if a caller needs a stronger tie guarantee.

For closed outlines, estimate floating-point uncertainty separately on each axis, then apply the caller's radius with round ends. A single error radius let a horizontal translation buy vertical hit area. Keep the caller responsible for any intentional extra target size. The [public cases](../tests/follow.rs) and [observations](research.md#precision-at-the-public-boundary) include both a sloping edge and a corner. The [local precision decision](#2026-12-18--local-precision-at-a-corner-or-seam) supersedes the original translation estimate after a diagonal strip produced a false hit.

## 2026-12-18 · A return can be superseded

The [first shared layout](#2026-12-18--share-a-composition-before-choosing-a-renderer) left a delayed browser callback free to reselect old words after the writer had already moved and typed. Considered a browser-only cancellation, shared ownership of the whole editor and a single pending bookmark. Chose the bookmark. A tuck keeps it, reveal makes it available once, and a later action can consume it before landing. Hosts keep the live field, time and motion. The core geometry stays unchanged.

The [same interruption in two hosts](research.md#one-return-in-two-hosts) exercises this boundary. Revisit if a real caller has to recreate its editor, maintain multiple simultaneous margins through one foreign interface or accept remote edits while parked.

## 2026-12-18 · Local precision at a corner or seam

Keep the public point, line and region operations. A cumulative distance can be distinct even when two distances have the same fractional address. Rejecting the whole measurement loses a usable drawing. Nudging the address can select another edge. Check the winning projection on the requested span and return `Precision` if its address loses a corner, collapses a distinct interior point onto an endpoint or misses by more than one part per million of that edge. This reuses the region precision budget. Revisit if callers need stable addresses at a finer scale than a fraction can express.

Compare distances inside an edge by its perpendicular, since reconstructing an intermediate point can introduce a spurious distance along the edge. Recover the rounding error of the second product in the determinant. Use the parent's coordinates for both child ownership and admission. Rounding after normalisation can make the two disagree.

A diagonal translated strip reopened the [earlier containment decision](#2026-12-18--preserve-traversal-and-separate-numerical-error-from-hit-radius). Estimate arithmetic error from local extent and allow half a spacing for rounding a sample into world coordinates. Revisit on a missed sample or a false hit outside that uncertainty. See [counterexamples and costs](research.md#local-geometry-checks--18-december-2026).

## 2026-12-18 · Carry edits in the parent's coordinates

[Weave](../examples/weave/main.rs) stores three fractions. A boundary inside one region supplies a place for the next. Rebuilding from those addresses after a bend preserves the edit. No node registry, parent pointers or new operation were needed in the public API.

Resampling a boundary around its moving attachment kept an exact vertex there but moved the rest of the line. Keep the drawing samples fixed in local coordinates instead. Resolve pointer movement against the same chords relative to pickup. If projection refuses precision and a displayed vertex is within 10⁻⁹ logical pixels, the host can use that vertex's known local address. Other refusals leave the last valid placement alone. This preserves the [precision contract](#2026-12-18--local-precision-at-a-corner-or-seam). Revisit the sampling choice if a junction separates by half a pixel, or a new scale or curve breaks the [measured cases](research.md#weave).
