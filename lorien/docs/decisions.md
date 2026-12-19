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

## 2026-12-18 · Keep three geometric primitives

Point, line and region can each express an element, a location for elements, or both. Placement and appearance are independent. The [nested divisions](../examples/weave/main.rs) use the same geometry for drawing and placement.

The previous rule allowed an unmet composition to justify a new primitive. Such a case now opens a discussion only. The set remains closed unless the project owner and design lead explicitly agree together to a specific addition before implementation. This applies regardless of what the proposed primitive is called.

## 2026-12-18 · Detail, nested spaces and participation

The [first edition](foundations-v1.md) left the relationship between detail and entry ambiguous. The [second edition](../FOUNDATIONS.md) allows a space to contain other spaces. A divided workspace needs independently usable interiors. Duet can already show a waveform in greater detail before separating its voices. Neither example needs a fourth composition role. Keep atom nesting open until a caller can distinguish it from inspection or independently reachable subjects. A frame change or a percentage of screen coverage alone cannot settle that distinction.

Retain [continuity during travel](#2026-12-18--continuity-belongs-to-the-caller). Treat newly created information, discovery and notifications separately. A carried window holds a reference. Its lifetime differs from that of its source. Revisit if an interruption can redirect a gesture or lose a draft in the [workspace case](../REQUIREMENTS.md#workspace-and-hosted-content).

Leaving accessibility entirely to each host would require it to infer what the composition means. The composition supplies meaning, meaningful order, choices and help. The host supplies platform bindings. The [cross-input case](../REQUIREMENTS.md#participation-and-assistance) can reveal where that division fails. The new outcomes remain proposals. No new renderer or service contract has been implemented.

## 2026-12-18 · Let the composition choose what an attachment inherits

A placement can carry the local axes unchanged, turn them at the anchor or follow the direction along the route at each sample. Keep the choice in [the component library](../components/src/attachment.rs). Offsets use the route's units. A measured corner keeps its direction convention. A smooth curve can supply a tangent at the measured point. A blanket smoothing rule would round real corners. Adding samples alone left a step in the [slow movement check](research.md#ribbon). Revisit if another caller cannot express its intended attachment through those choices and the existing point, line and region.

The first web and Mac comparison uses the existing stroke painter's eight floats per instance. Considered sharing a complete renderer and drawing each view independently. Sharing the ordered output allows different graphics backends to consume identical work and exposes host drift directly. Keep this a caller format until another component exercises it. The [margin comparison](#2026-12-18--share-a-composition-before-choosing-a-renderer) still covers live text.

## 2026-12-18 · Keep the examples in one tab

An index of links would discard edits each time someone left a drawing. The [gallery](../web/gallery.mjs) starts each example on first use and retains it until reload. The [switching test](../tests/gallery.mjs) follows a changed bend and fork, a playing score and a selected draft. Hiding an example leaves the browser tab visible, so Duet needs an explicit signal to stop sound. Keep the individual builds as independent test inputs. Revisit retention if the examples grow beyond this small set or idle pages begin doing repeated work.

## 2026-12-19 · Keep the gallery interactive

The static clock let someone see a fixed selection without making one. Removed the example and kept the round trip from a boundary position to a picked point in the [ellipse test](../components/tests/compose.rs). A future example earns a place when someone can try an interaction and see its consequences.

## 2026-12-19 · Restore the edit a person made

The browser returned to the opening 72% after a change to 67%. The Mac could only straighten. Considered resetting to the opening pose, remembering the last frame and remembering the last accepted edit. A frame depends on the instant of reversal. Keep the last committed nonzero bend. Setting zero by any route retains it. A new nonzero edit replaces it. Straighten and Restore are distinct requests so a repeated command cannot undo itself.

Keep the [decision](../components/examples/ribbon/bend.rs) in the composition. Hosts map gestures and keys, present help and own timing. The [two hosts and a caller without pixels](research.md#ribbon-interaction) exercise the same operations. Revisit generalisation when an independent composition needs the same behaviour.

## 2026-12-19 · Return through the mark used to enter

Inferring the way out from the current voice sent a reader back to its name after entering on the third note. Using the last edited mark instead would lose the starting place whenever someone worked on a different contributor. Retain the entry control independently of the inspected onset and current edit. An entry through empty space still returns to the name. The [retrace journey](../tests/browser.mjs) changes all three and rotates the layout. Revisit storing a live control when the host recycles its views.

The inspection window follows a committed source time change. Recomputing it on every edit shifted the waveform after cancellation or a pitch change. Keep the previous window with the timing edit for this visit only. When returning to an editor, a subsequent focus or selection choice supersedes the parked selection. This extends [the earlier return decision](#2026-12-18--a-return-can-be-superseded).

## 2026-12-19 · Resolve the subject while the order is known

Use one [row layout](../components/src/rows.rs) over a region. It borrows a count and has no record storage. A stack of individual dividers would consume depth for a flat list. Multiplying a fraction by the count rounded the position immediately before 9/22 onto the boundary. Comparing directly with the boundaries resolved that ambiguity. An initial convention giving ties to the next row disagreed with an ordinary horizontal division. Share its rounding allowance and give ties to the earlier row.

A row number is valid for one ordering. The [revision caller](../components/tests/revision.rs) holds the selected file and revision across an insertion. It rechecks the relationship at use. Revisit the layout with a real need for unequal row heights. Revisit the choice of key when more than one change can refer to the same file and revision.

## 2026-12-19 · Move the boundary without inverting a sliver

Dividing at each intermediate dock width could refuse an otherwise valid frame just before a tuck finished. Reserve the fully usable region once per evaluation and interpolate its edge. Likewise, [source rows](../web/src/sources.rs) borrow the fully separated layout while they still coincide. The [edge sweep](../research/margin-edge.mjs) compares both directions of docking with direct arithmetic. The checks on inverse precision still apply to every region. Revisit when a caller needs to use the moving sliver itself as an input space.

## 2026-12-19 · Use one host for the five new journeys

Considered standalone pages and adding study-specific controls to the geometry crate. The [scores](../web/scores.mjs) instead share a browser host for movement, input, focus, drawing and suspension. The host uses [Rust rows and measured lines](../web/src/abi.rs) for placement and route picking. A revision, a frame and an oscillator each keep their own state. A line can still be drawn without any of these behaviours. The [browser journeys](../tests/studies.mjs) cover returning to a specific edit and following an actual drawn route. Revisit the split when a second host needs one of the five scores. The browser scores have no native parity claim.

## 2026-12-19 · Carry the control with its subject

The endpoint tests let Plot replace its value at landing and let Pulse grow labels in empty space. A crossfade would still leave the origin unexplained. The [studies](../web/scores.mjs) use the same progress for the source, the attachment and the return. Plot keeps one field from point to row. Mixer carries the chosen voice and note above their children. A related subject gets its own address, as with the survey behind a revision. No geometry type was added. Revisit if a branch cannot be retraced or the connection obscures the work. See [Follow the stroke through the turn](#2026-12-19--follow-the-stroke-through-the-turn).

## 2026-12-19 · Follow the stroke through the turn

A guide retracting beside a growing bar passed the distance check. Slowing that motion would leave two unrelated strokes. In Plot, turn the scale itself, carry its reading and divide the selected row by each reservoir’s contribution. History opens the discussion line into banks. Station lends its middle stroke to the timeline. Pulse folds the ruler into the next row. Mixer carries the shared colour through a split. The [checks](../tests/continuity.mjs) follow the specific handoffs. Revisit if a change breaks one of these relationships even when nearby ink hides the break.

## 2026-12-19 · Keep the job separate from its surface

Opening a second console for a pin would duplicate the work and split its history. Keep one [job](../web/agents.mjs) and one [terminal](../web/workstation.mjs) per session id. A pin rearranges the view. The reference log remains selectable while only the current terminal accepts commands. Replacing the log on every result erased the selection, so append lines and retire only the bounded prefix. Revisit when a host can end a session independently of its view.

## 2026-12-19 · Follow a task without replacing the work

Equal space for six jobs made comparison easy but left little room to work. In the [withdrawn Desk study](research.md#desk--withdrawn) the seat keeps a station on the rail. One surface can use all the remaining space or share it with another. A pin keeps a surface available, a citation copies a result into a draft and an answer changes the decision. None implies either of the others. The fixture exercises those distinctions without external authority. The [signal journey](#2026-12-19--follow-a-signal-into-the-work) supersedes this layout.

## 2026-12-19 · Load the requested study

The old index embedded every document even though it created frames lazily. Separate [offline payloads](../web/pack-gallery.mjs) let new studies load on demand over file URLs. A shared binary supplies independent instances. Moving the gallery now requires copying the sibling studies directory too. Revisit retaining every visited frame if many open studies exceed the tab's memory budget. Preserve drafts before releasing a surface.


## 2026-12-19 · Follow a signal into the work

Opening a conventional workspace from a small symbol hid the connection between the overview and the work. In [Relay](../web/relay.mjs) the station boundary encloses the working space. [Full-view entry](#2026-12-19--let-the-entered-space-fill-the-view) revises how that boundary works. The prompt travels from the disc to the insertion point. The seven points in its signal remain individually addressable as they separate by contribution and return. A kept station retains its own reading. Only an explicit answer or trial changes the run. Revisit this approach if following one contribution makes another impossible to recognise or if actual terminal output needs more space.

## 2026-12-19 · Verify the presenting surface

A renderer label could describe the stroke pass while a second surface drew the rest. Relay now draws regions, strokes, selection, focus and letters into one WebGPU texture. Browser controls supply input and semantics. Without an adapter this study reports unavailability. Other studies retain their existing behaviour. The [audit](rendering-review.md) records both paths. Revisit the glyph atlas before handling arbitrary transcripts or building on a host without Core Text. Revisit the DOM layout dependency before claiming a portable workspace.

## 2026-12-19 · Let the entered space fill the view

A stroked perimeter around an inset workspace left a panel inside the view. Equal angular samples also missed the corners. The [opening](../components/src/passage.rs) now supplies both the available width for placement and a fill that reaches all four corners. The parent recedes behind it. The entered space has no enclosing stroke. The source arcs divide into the trace and the neighbouring stations. Keep the initial pointer and subject for the return. Revisit if a measured edge misses its contents by more than a quarter pixel or a reversal changes the selected subject.

## 2026-12-19 · Follow the existing connection

A separate Follow action picked a route for the reader. A wheel over the transcript never reached the camera. Relay now uses the same line for drawing, pointing and travel. The first version carried only directly connected peers into the working view. [Preserving the outer routes](#2026-12-19--preserve-the-outer-routes) supersedes that limit. The overview offers either end of a line by proximity. Inside the station the line leads to the peer. The terminal accepts zoom over its text and Enter on its transcript. Once expanded, a long transcript keeps ordinary wheel scrolling. Revisit if an inertial tail carries a reader into a second place or if the chosen end surprises them.

## 2026-12-19 · Preserve the outer routes

Folding distant connections into their far stations left detached ends. Drawing all remaining lines to a peak implied that every relationship explained the peak. Relay retains the five relationships across the overview, station and chart. The sample supplies readings and the relationships supply destinations. The overview allows either direction. In the working view the whole length of a line leads outward from the current subject. Splitting the line at its midpoint sent an attempted trip to the trial back to the read station.

The [browser journey](../tests/relay-browser.mjs) follows both outer connections on the same sample. The [next study](#2026-12-19--follow-a-line-beyond-the-window) supersedes the all-stations view and tests a cycle.

## 2026-12-19 · Follow a line beyond the window

Keeping all six stations visible made the edge of the screen look like the end of the network. The [working view](../web/relay.mjs) shows only direct relationships. The line continues through the boundary and carries the selected block into the work at its other end. The same measurements can be reached from the investigation or the trial. Escape retraces the actual journey, even around a cycle.

Revisit if two relationships share an endpoint and the person cannot tell which one will be followed. Check [both crossings](../tests/relay-browser.mjs) before changing line placement.

## 2026-12-19 · Try two services with identical endpoints

A destination alone loses the choice between express and local. [Lines](../research/rendering-trial/lines.rs) follows a relationship by address and records the boarding stop separately from the current selection. A missing service refuses entry even if another service reaches the same destination.

Keep the four candidate modules private to the trial. A shared interface would be premature while the hosts still exchange a single selected stop as an integer. Revisit when another caller needs independent journeys on the same thread or moves between live, changing sources. [Checks and limits](../research/rendering-trial/README.md#lines).

## 2026-12-19 · Leave from here or retrace a visit

One stack previously chose both the destination of a wheel gesture and the previous visit. After crossing a line the two destinations can differ. A click or keyboard activation follows a relationship. Zoom leaves the current subject for its surroundings. Escape retraces the visit. Retain the trail during a partial exit so reversal has the same destination. Revisit when a subject has several containing spaces and a choice becomes necessary. This remains [specific to Relay](../REQUIREMENTS.md#thoughts-to-revisit).

## 2026-12-19 · Require an origin for a movement

An interpolated position alone allowed a label to grow at its final location. A [movement](../src/motion.rs) starts at one point and retains all its local slots. A slot moves, separates from a continuing slot or gathers into one. The [caller test](../tests/motion.rs) takes four sites through a point, a segment and a rectangle in both directions. Keep geometry usable for placement without ink. A renderer can still bypass the movement contract by emitting raw drawing commands. See [checking a drawing](#2026-12-19--check-a-drawing-at-submission) for the two portable studies and [Relay submission](#2026-12-19--relay-submission) for the browser workspace.

## 2026-12-19 · Check a drawing at submission

A line drawn to a moving endpoint changed its bend as it withdrew. A second seed at the tip also satisfied a position check. Keep the measured prefix and carry the original point with the placement. The [two-host drawing pass](../research/rendering-trial/ink.rs) rejects a different origin before publishing a packet. The cost is two doubles per placement and per motion. The three geometric primitives remain usable for layout alone.

A canvas click used the relationship under the release. At 390 px a press on one connection and release on another entered the second station. Bind the press to the visit, connection and destination and cancel on mismatch. The [browser case](../tests/relay-browser.mjs) also checks focus and selection at 320 px. Revisit when live relationships can be replaced during a press. For successive frames see [redirect from the displayed pose](#2026-12-19--redirect-from-the-displayed-pose).

## 2026-12-19 · Redirect from the displayed pose

Planning from the endpoint skipped the rest of an interrupted split. Retain the last successful fraction and each slot’s starting extent. Keep preview and planning available without publishing. A scoped [presentation](../API.md#move-divide-and-gather) prevents a second seed at matching coordinates from satisfying the drawing contract. A lifetime check needs no runtime IDs. The added storage is one double per slot and an optional fraction per movement.

[Lines and Playback](../research/rendering-trial/ink.rs) keep the root beside the last usable packet. The composition owns subject identity and the clock. Revisit if two independent views share a trial thread or if a child needs to survive a change of parent outside that movement.

## 2026-12-19 · Relay submission

Checking the measured route still left the browser free to emit unrelated ink. Give the composition only attachment operations. Keep native editing and text measurement in the host. Use [one presentation](../web/examples/relay_ink.rs) to build all three batches and publish them together. A separate Wasm instance keeps the two fixed packets out of the other studies. The [browser refusal](../tests/relay-browser.mjs) uses a retired caption at identical coordinates. For moving children see [retained parts](#2026-12-19--retained-parts). Revisit when two views need to share a submission or when the [measured cost](research.md#one-relay-submission) exceeds the device budget.

## 2026-12-19 · Retained parts

A common root admitted a fully visible child at 30 and then 290. Assign each independently moving part a slot. A slot can supply local ink. Ink cannot supply a slot. For a rebuilt plan, check the last accepted arrangement before drawing. A speed limit would misclassify direct input, reversal and reduced motion. Giving every stroke a persistent identity would bind the composition to its sampling resolution. Revisit if a [caller](../tests/motion.rs) loses a part during a change of layout.

## 2026-12-19 · Direction at a turn

An [interior point](../tests/follow.rs) picked up the following edge’s direction when rounding erased its distance to the corner. Measure from the nearer end. Scale a small edge by an exact power of two to preserve a tiny projection. A snapping tolerance would hide the error. Revisit if the [Wasm caller](../tests/host.mjs) recovers another direction or loses a representable address.

## 2026-12-19 · From particle to space

Keep one atom across its useful scales. Let its dock choose the detail. A size threshold alone cannot distinguish adjusting a mix from entering the tracks, as the [Duet bank](../SPEC.md#from-particle-to-space) illustrates. Use the existing geometry for containment and anchoring. Revisit if a placement requires a relationship these geometries cannot express.

Require visual continuity and let designers opt into navigational continuity. A station can promise a way through every task while an editable meter can stand alone. Let spaces settle in their allotted region. Separate attraction on approach from hold after arrival. Revisit if the same settings cannot distinguish a fading flick from continued travel across nested spaces. The general meaning of Back across links and the sharing of state across simultaneous views remain [open](../REQUIREMENTS.md#thoughts-to-revisit).

## 2026-12-19 · Reversing across a join

Replacing a movement at its end loses the preceding route. Keep a bounded sequence of existing movements with a single progress value. [Exact joins and their neighbours](../tests/motion.rs) must remain distinct. The [composition](../components/src/composition.rs) pairs the last accepted pose with stable subject IDs. A new task can take a position without inheriting a [held press](../components/tests/station.rs). Revisit the fixed budget if an ordinary station cannot fit its visible parts or routes.

## 2026-12-19 · Keep a press within its visit

Matching a subject and depth at release revived a cancelled press after leaving and returning. A reused Console button could also open another subject. [Station](../web/scores.mjs) gives each visit its own control lifetime and uses the [composition](../components/src/composition.rs) to capture the selected rail. Repainting within a visit preserves the press. Changing its destination cancels it. Revisit if a live source changes a relationship within one visit. [Caller checks](../tests/continuity.mjs) · [Storage](research.md#journey-storage).

## 2026-12-19 · One drawing for two journeys

Nesting two independent submissions lost a held step when the outer drawing failed. A single flat plan required the station to know the steps of every task. [Unfold](../components/src/composition.rs) matches the task root to its existing mark, samples both routes and accepts both only after the common builder succeeds. The [caller](../components/tests/unfold.rs) chooses between two tasks after arrival and reverses through either with one progress value. Revisit if a third independently moving composition needs to participate in the same submission.

## 2026-12-19 · Keep the open task and the exact join

Two [failures](../components/tests/unfold.rs) survived ordinary round trips. Another instance with the same ID could replace an open task. Rounding the child progress could leave a fully gathered part selectable. Keep a checked pairing key until both journeys return to the map. Recognise the exact address of a child stop in the whole route. An epsilon would swallow real samples on either side. Revisit if an open pair needs to be transferred between hosts.

## 2026-12-19 · Fit and travel independently

The [bank](../web/tests/bank.rs) fits an edited instrument to a changing dock while the viewport stays fixed. Select a presentation from the dock and let a separate gesture enter the track. Keep shared [landing behaviour](../components/src/navigation.rs) in Rust so each page can supply its own destinations without copying a wheel filter. Revisit if a recorded gesture disagrees with the [synthetic traces](research.md#coasting-at-a-landing).

## 2026-12-19 · Local room and arrival

A narrow part of a parent outside a dock suppressed a usable ring. Measure only the [occupied interval](../components/tests/dock.rs). Keep the strict coordinate domain. Round a [landing](../components/src/passage.rs) inward only when its computed ends would miss the view. For [wheel input](research.md#coasting-at-a-landing), retain the peak for fresh impulses and follow recent pace for continued effort. Revisit if further bends hide a fitting control or recorded coasting crosses a stop.
