# Lorien · Architecture requirements

*First draft · 18 December 2026 · Companion to the [second edition](FOUNDATIONS.md)*

This is a contract for observable behaviour. **Must** is required when a capability is offered. **May** leaves a choice to the composition or host. **Must not** identifies a failure even when the result looks convincing. A capability can be absent from a small composition. For example, a slider needs no network service, and a decorative mark needs no keyboard stop.

The [specification](SPEC.md) names the outcomes. The [progress table](docs/design.md) distinguishes exercised cases from targets. The three-primitive limit is agreed. New cross-system requirements below are proposed for review. They do not prescribe a wire format, class hierarchy, solver or window manager.

## Responsibility

| Owner | Supplies | Leaves to others |
|---|---|---|
| Geometry | Positions, routes, interiors and their measurements | Meaning, style, input, time |
| Composition | The subject being expressed, visual relationships, semantics, available operations and continuity | Device events and authority to execute |
| Disco | Associations, their direction and the basis for each permitted connection | Which inquiry matters |
| Groove | The current inquiry, route, focus and return through those connections | A new copy of the subjects or permissions |
| Authoritative service | Subject state, versions, allowed reads and actions, and the outcome of an attempt | The user's private arrangement |
| Host and renderer | Live surfaces, input, accessibility bindings, timing, drawing and resource budgets | Reinterpreting the subject or expanding access |

These responsibilities may coexist in a single local program. Movement, proximity, continuity, scale, direction and possession are words for describing relationships. They impose no six-part implementation.

## Geometry

A primitive can supply a visible element, a location, or both. Placement must work without allocating a visual object. Appearance may vary independently. Drawing, input and attachments must refer to the same geometry at the same instant. A larger hit area may aid selection without changing the visible boundary.

| Primitive | Must provide | May express | Must not assume |
|---|---|---|---|
| Point | A position in a known frame, distance and interpolation | Dot, anchor, origin or destination | Visibility, a particular glyph or an action |
| Line | Ordered travel, length, placement by fraction, projection, split and join | Stroke, guide, route, outline or divider when eligible | Every line divides a region or every point has a unique tangent |
| Region | Defined membership and boundary. A mapped region also supplies placement and its inverse | Fill, container, clip, dock or shared division | Every closed outline has usable interior coordinates |

- A point can become a line or region and return. Split pieces must retain a route to their source. The composition carries subject identity across representations.
- An attachment must specify what it follows. Half the distance along a bent line and halfway down a region can be different places. Following position need not inherit rotation, stretch or deformation.
- A failed measurement, invalid division or exhausted budget must leave the caller able to retain its last usable state. The current [bounds](API.md#bounds) include 24 nested mapped divisions. This limits a single mapping, independently of how far a route can travel.
- Only point, line and region are permitted. Another geometric primitive requires prior discussion and explicit agreement between the project owner and design lead.

**Check · L1, L2, L4.** Bend the line carrying a label, a train and a coloured band. The label stays upright, the train follows the tangent where defined and the band deforms. Edit an inner division, move its parent and cancel. Keep the inner edit and the original outer route.

## Composition

| Role at this perspective | Must | May | Must not |
|---|---|---|---|
| Particle | Express its geometry using only primitives | Carry meaning through its parent or have an action of its own | Require a separate subject, drawing allocation or focus stop merely because it exists |
| Atom | Present a coherent subject through primitives and particles | Expose handles, actions and several levels of detail in place | Require entry into another space just to inspect or edit it |
| Space | Provide places and a way to orient, select and return among independently reachable contents | Contain primitives, particles, atoms and nested spaces. Allocate a region to a hosted surface | Force every descendant into memory or confuse the current focus with ownership |

A role is local to a presentation. One subject may have several presentations at once. Direct atom nesting remains open. Before introducing a new structural distinction, demonstrate an interaction that cannot be expressed by more detail within an atom or by a space of independently reachable subjects.

Each interactive composition must let the host recover the following information at the point of use. A simple control can derive it from its parent. The model leaves storage and encoding open.

| Information | Example from the review |
|---|---|
| Stable subject and current presentation | File B at revision 17 in the left pane, also visible in search |
| Meaning, current value and available alternatives | This pane follows latest. It can stay on 17 instead. |
| Action, scope and effect | Keep 17 in this pane. Other panes continue following latest. |
| Help and recovery | Explain what keeping does without executing it. Offer a way to resume following. |
| Place and return | Restore focus to the draft and its moving selection end, unless the user has since moved it. |
| Result for the current participant | Kept on 17, declined, unavailable or still pending. Give the reason when safe. |

**Check · L3, L4.** Inspect a wave and move a handle without leaving the recording. Unfold its voices without increasing its size. Divide a workspace into two spaces and divide one again. Moving the inner boundary leaves the other workspace, its draft and its remembered focus intact. Only the active destination receives input.

## Navigation and continuity

| Experience | Must preserve | May change | Failure |
|---|---|---|---|
| Transform | Subject and the origin of each changed mark | Geometry, appearance and role | Swapping unrelated pictures at zero size |
| Inspect | Subject and the place under inspection | Scale, frame, detail and controls | Forcing a new subject because a width threshold was crossed |
| Unfold | The relation from the source to the subjects now reachable, and a way back | Who or what can be explored | Moving the selected subject aside and replacing it with an unrelated view |
| Return | The route and valid private place, including intervening edits | Layout after resize and permitted content after change | A late callback replacing newer typing, focus or selection |

Leaving a place for its surroundings and retracing a visit are separate intentions. After crossing from one agent to another, zoom out from the second agent. Explicit Back can still return to the first.

Spatial travel must begin with intent. It may curve towards the chosen subject and settle as it becomes whole. A resting pointer must not start travel. One flick must settle without its tail choosing the next subject. Sustained input must continue from the current position without a pointer nudge. Reversal must start from the displayed state. Reduced or disabled motion must preserve destination, focus, meaning and cancellation.

During ordinary travel, marks move, split, change or reunite with an intelligible source. Creation, discovery, deletion and loss of access have different meanings. A live update may arrive independently. Indicate only what is known and safe to disclose. An item leaving the viewport must not imply deletion.

**Check · L3, L7.** Reverse halfway through a split. Repeat with motion off. Compare subject, edit and return point. Present an old record newly discovered and a newly created record. A creation time must never be inferred from when it first appeared.

## Associations and routes

**Disco must** distinguish subjects from relationships and expose enough information to explain a permitted connection and its direction. A composition may offer several ways to integrate related views or leave them separate. A relationship must not force a layout or confer access. Authorisation applies to connections and derived results, including counts, even when both endpoints are visible.

**Groove must** let a caller follow a relationship for a purpose, change lens, choose a branch, retrace a step and tell what a shortcut traversed where permitted. The same route must be usable from a graphical view, a nonvisual view and a program. It may be built as the inquiry unfolds, saved or shared. A shared route must not transmit private drafts, authority or a recipient's default perspective.

Keep these facts independently addressable when relevant. They need not be fields on every primitive.

| Fact | Example | What can change independently |
|---|---|---|
| Subject | File A | Name or position |
| State in time | Revision 17, or an explicit choice to follow latest | Publication of 18 |
| Representation | Map, table, terminal or speech | Lens, arrangement or host |
| Private place | Focus, scroll, selection direction, draft and route | Another viewer’s actions |
| Authority | What this participant can inspect or change now | Revocation while a view is open |

Resolve the actual version for an edit or consequential action. Before execution, the service must check the target, relevant version and current authority. Refuse a stale or ambiguous request without silently retargeting it. A gap may be explained only to the extent permitted. Never disclose a protected association through the explanation itself.

**Check · L7.** Two people reach 17 by opposite routes. One pins 17 and selects words backwards in a draft. The other follows latest and chooses the second change. Before it opens, publish 18 with a new change at the top. Only the follower’s list advances. The original choice opens the same change, now third. Repeat with an explicit switch to the new change. This time the new choice wins. Return to the pinned draft with its selection and scroll intact.

Share the route with a third participant who may read the files but lacks access to their association. Check both the direct result and counts. Revoke permission to write before execution and verify no write.

## Participation and assistance

Meaning belongs to the composition. Each host must expose that meaning through the facilities of its platform. The same intended action must resolve to the same subject, consequence and permission check regardless of input.

| When present | Must expose | Must not require |
|---|---|---|
| A meaningful subject | A usable name, role, current state or value, and context that distinguishes similar items | Seeing its colour, position or animation |
| A collection or space | An entry point, meaningful reading order, available branches, current place and a way back | Traversing the whole network or following one compulsory sequence |
| An operation | A discoverable name, target, effect, availability, help on demand and an accessible outcome | Hover, precise dragging, speech, vision or an assistant as the sole route |
| A running operation | Progress when useful, whether it can still be stopped, what completed and how to recover | Guessing whether interruption reversed a committed effect |

Keyboard, screen reader, voice and authorised programmatic use must have access to the same meaningful choices for a given participant. The host may translate names, provide shortcuts, show help at the control or speak it. Keep decorative geometry out of the reading order. A live update must not steal focus or trigger a stream of redundant announcements.

An assistant may explain, guide, carry out a delegated step or hand back control. It must distinguish help from execution, resolve ambiguity before acting, respect the delegated scope and accept interruption. No pending gesture or queued instruction may acquire a different target when a view changes. After a stop, dispatch no further steps. Cancel outstanding work where possible and distinguish confirmed, cancelled and still uncertain effects.

**Check · L8.** Without a pointer, request help on two files with the same name. Resolve the intended one by context, combine it with history and return. Repeat by voice, keyboard, screen reader and a program without rendered pixels. Switch from voice to keyboard mid-task. Interrupt before the next write, then after a confirmed write. Verify the recorded effects and focus in both cases.

## Workspace and hosted content

| Layer | Must | May | Must not |
|---|---|---|---|
| Explored space | Keep its own route, subject and place | Divide, resize and host live content | Lose its place when another layer opens |
| Carried references | Keep the referenced identity and version policy while a window moves | Pin, summon, tile automatically, float, rearrange or dismiss | Move the source, change its owner, duplicate its session or terminate it on dismissal |
| Notices and help | Explain the event or control and allow a return to the work | Arrive independently, point to a source or offer a follow action | Invent an origin, steal an in-flight gesture or block unrelated work without a specific reason |

A region may host a DOM element, native editor or terminal. The composition supplies placement and meaning. The host manages clipping, focus, event delivery and the live surface. Keep session lifetime separate from presentation lifetime. Recheck access when a reference is opened. An ended session must be identified as unavailable. Starting a replacement is a separate action.

**Check · L9.** Pin a terminal, travel elsewhere, summon it beside a draft, retile and dismiss it as a notice arrives. Verify the original session is still running, input reaches only the focused surface and the draft returns unchanged. End the session explicitly and reopen the pin. A replacement session under the same display name must not receive input.

## Rendering and cost

The target is shared Rust composition logic on desktop, web and mobile, with WebGPU on web and mobile. A host may use a native surface or a different drawing backend. Presentation changes must not alter the subject, available actions, geometric placement or navigation semantics.

Retrieval, layout, accessible traversal, agent context and rendering must each have a bounded working set. A view may request summaries, page children, refine detail or prefetch within its budget. Preserve the focused subject and a return reference when releasing detail. Late results for an abandoned view must not replace its successor. A quiet, settled view schedules no further frames.

**Check · L5, L6, L10.** Compare identical visible content over 1,000 and 1,000,000 records. State the device, viewport, permitted visible set and budgets before running. Record fetched records and bytes, peak CPU and GPU memory, work per frame, idle callbacks and time to the first usable view. Repeat with a program reading the same summary and count the material it receives. Fail if the overview enumerates all records, a budget is exceeded, or the last page cannot be reached without loading all earlier pages. Reverse while a detail request is pending. Verify that obsolete work cannot replace the view or steal focus. An exhausted budget must leave a usable overview or an explicit recoverable refusal.

The [existing geometry budget](SPEC.md#outcomes) covers only geometry. End-to-end budgets for each device class remain open. A Linux graphical environment is a longer-term application of these contracts. No kernel, compositor, assistant model or service protocol is selected here.
