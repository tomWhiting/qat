# Ops Bench capabilities

**What have we asked for, what can we try, and what is still missing?**

[Toolbar](#toolbar-and-panel) · [Selection](#selection-and-writing) · [Voice](#speech-and-reading) · [Walks](#walkthroughs-and-gestures) · [Versions](#versions-and-source) · [Delivery](#conversation-and-delivery) · [Design](#design-and-access) · [Workspace](#five-connected-views) · [Evidence](#project-records-and-evidence) · [Research](#reuse-and-research) · [Handoffs](#working-together)

First reconciliation on 14 December 2026 against the discussion, an independent
reading of 47 entries including repeats, and the work integrated through `5626677`.
The [15 December room review](examples/feedback-spaces/README.md) adds
observed gaps to the affected UI rows.
The latest explicit correction takes precedence. Requests are grouped by behaviour.
The private transcript stays out of the repository.

| State | What it means |
|---|---|
| Room | Available in the [local review app](README.md#review-five-designs). Use the check in the last column to assess the detail. |
| Partial | Part works. The last column identifies the missing behaviour or evidence. |
| Study | Exists in a separate example, mockup or experiment. |
| Wanted | Requested or agreed direction with no working route identified yet. |
| Explore | A candidate approach or open choice. No commitment to a technology or provider. |
| Practice | A convention for contributors. |

**Availability and acceptance are different.** A Room entry does not mean
the design has been accepted or every device tested. Run `just ui` for the
component checks. Run `just review "$CHROMIUM"` for those checks plus the
[toolbar](tests/toolbar.mjs), [simulated private dictation](tests/private-voice.mjs),
[two browser contexts](tests/live.mjs) and [service](tests/review-server.mjs)
against disposable copies. The [offline Studio check](tests/studio.mjs)
and [deliberate stalls](tests/browser-stall.mjs) run separately.
The [work plan](ROADMAP.md) connects the next trials across the team.
The [outcome table](README.md#current-progress) owns the next checks for B1–B5.
[qat and Lodestone](../docs/design.md#current-progress) have their own product outcomes.

## Toolbar and panel

[Interaction brief](REVIEW.md#keep-the-hand-in-place) · [Quick actions](ui/palette.ts) · [Surface](ui/surface.ts) · [Room layout](review/room.css)

**Start here for a design review.** Open a reply, select some words, return to
quick tools, then expand again. Check the launcher with the pointer still.
Try the clock during the slide. Tuck the entire panel and return from the edge.

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| T01 | One small launcher at the lower right. Hover reveals a column of destinations and a row of tools. Click or tap holds it. | Room | The [toolbar check](tests/toolbar.mjs) measures equal spacing during the rise and at rest. Move away to dismiss a preview. Click to hold the column. Try a physical tap and a short viewport. |
| T02 | The nearest action above the launcher opens the full panel. The nearest action beside it returns to quick tools. | Room | The [round trip](tests/toolbar.mjs) checks a fixed centre, focus and reversal. Ask a new reader to predict what each arrow closes. The launcher closes the panel, while the adjacent action returns to Quick. |
| T03 | Quick actions become destinations along the perpendicular axis through the launcher. Only the active tab gains a name. | Room | [Float moves together](ui/palette.css). In push mode the nearest action arrives first. The [caller](tests/toolbar.mjs) checks alignment. Verify that only the active tab gains a label. Inspect the push sequence on all edges. |
| T04 | Keep operations separate from navigation. Put workspace controls along the edge and local tools by their subject. | Partial | The [toolbar check](tests/toolbar.mjs) separates Select and Walkthrough from the vertical destinations, checks both axes in motion and returns focus with arrows. Check the mirrored row on a physical touchscreen. |
| T05 | Keep the revision clock in place. On the left it becomes Previous and Next slides right. On the other edges Next stays put and Previous slides left. | Room | The [toolbar check](tests/toolbar.mjs) reverses the slide, checks alignment and steps both ways across all four edges. With the left panel pushed, focus Next at save 1 and narrow to 420 px. Focus returns to the clock and Enter reaches save 2. Try a physical touchscreen. |
| T06 | Individual design choices slide into their own save choices and back in the same space. | Room | The [deck](ui/history.ts) retains one return card, four recent saves and a path to full history. Escape returns one level. Clicking held Designs releases only the deck. Try a deeper breadcrumb across branches. |
| T07 | Protect diagonal movement into a flyout without trapping direct movement along the rail. | Room | [Quick actions](ui/palette.ts) allow 200 ms after overshooting a preview. Click to hold while browsing. The [pointer check](tests/toolbar.mjs) crosses to the last design then moves directly to the clock. |
| T08 | Tuck the launcher, quick column or panel towards its edge. Recover the same arrangement. | Room | The [toolbar check](tests/toolbar.mjs) delivers the frame's departure before and after the return move on all four edges. A nudge stays tucked. The first move back restores Quick. Chrome touch emulation covers one-tap reopening, a held save list, selected draft text and the panel. Check the software keyboard and system edge gestures on a phone. |
| T09 | Counts never shift a glyph. Show a small round badge once for each distinct signal. | Room | Compare zero, one and two digits. Unread activity and selected marks have different meanings. |
| T10 | Float over the design or push it aside. Choose an edge directly, drag freely and resize both axes. | Room | [Choose an edge](ui/surface.ts) by pointer or keyboard. Escape should leave the edge unchanged. Check a wrapped footer and a long draft on a short display. |
| T11 | Drag another tab into the panel to split. Shift-click or Shift-Enter toggles a companion. Drag the divider or use its arrow keys. | Room | The [toolbar check](tests/toolbar.mjs) commits a resize on release and rolls it back on Escape or emulated touch cancellation. Repeat on a touchscreen. The [room check](tests/live.mjs) pairs a reply with Revisions. |
| T12 | Embed history directly in Designs or give it a pane. | Room | Toggle the clock in the panel tools, then compare with Split. |
| T13 | Hover or focus an inactive tab to split into rows or keep just the active pane. A plain click still switches views. | Partial | The [toolbar check](tests/toolbar.mjs) follows the arrow toward the panel from the bottom and top, then returns with Escape or the opposite arrow. Side-by-side panes and independently pinned windows remain open. |
| T14 | Preserve draft, focus, caret, scroll, selection and playback when moving between layouts. | Partial | The [toolbar check](tests/toolbar.mjs) keeps both scroll offsets at a 20% split. Quick and Resume reply preserve the paused walkthrough step, starting save and selected answer text. A late frame cannot change the design while folded. A deliberate design change survives reopening. Check spoken playback with a real voice. The [room check](tests/live.mjs) covers focus around a revised frame shortcut. The earlier [B5 stall](README.md#current-progress) remains unexplained. |
| T15 | Preview conversations or other contextual choices from a quick action. | Room | Open a recent thread or search all conversations. New replies must leave the preview order still until reopened. |
| T16 | Click the inward grip to hide or drag it to resize. | Room | The [toolbar check](tests/toolbar.mjs) cancels a mouse drag with Escape and interrupts a press by resizing the window. Neither may hide the panel. Emulated touch cancels and commits a drag on each edge, then restores the chosen size. Check physical touch near the screen edge. The [separators](ui/surface.ts) retain keyboard sizing. |

## Selection and writing

[Composer and marks](review/live.ts) · [Selection tray](ui/selection.ts) · [Search](ui/choices.ts) · [Similar elements](ui/peers.ts) · [Staging](ui/collection.ts)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| S01 | Comment on a whole design, one element, or a set spanning pages and revisions. | Room | Switch designs and check the original marks still cite the original bytes. |
| S02 | Show selectable elements on demand. Browse, search, add and remove by keyboard or pointer. | Room | The [keyboard journey](tests/toolbar.mjs) finds a named element by nonadjacent letters, adds another design and clears both marks without staging the words. Check fine detail inside a group. Escape from a result lost focus. Retest return to Search ([C4](examples/feedback-spaces/review-c.md)). |
| S03 | Show individual pins and one common boundary. Place the pen diagonally beyond the lower right or on the tray for more than one design or save. | Room | The [group case](tests/live.mjs) selects the upper-left mark last. Check interrupted outline changes near the viewport edge. Selected and hovered outlines disappeared in forced colours ([C10](examples/feedback-spaces/review-c.md)). |
| S04 | Expand the pen into a quiet, blurred writing surface with a baseline, no header or close box. | Room | Start from Comment in the column or the pen by the marks. Fold with Escape or carry the selected words into the panel. |
| S05 | Offer more actions at the selection itself. | Partial | The [tray](ui/selection.ts) docks above or below. A clipped label reveals its full name and origin. [Delete on a cited mark](tests/toolbar.mjs) keeps the mark and focus. Test 32 marks by touch. Element previews, questions and metrics remain open. |
| S06 | Set a display name once in Settings. Ask unobtrusively on the first live submission if missing. | Room | Asking must preserve the words and leave the post unsent. |
| S07 | Cite another mark at the caret or attach it to selected words. Distinguish evolving concept tags. | Room | Follow two phrases to different proposals. Removing an earlier mark must preserve both references. |
| S08 | Link prose to arbitrary items, terms, rules, studies and external references. | Partial | The [picker](ui/choices.ts) ranks visible element names and, separately, selected marks for links. [Ranking](tests/match.ts) keeps original indices. Add filters for project items, concepts, principles, values, rules and tags. Test two types sharing one name. Keep focus through a refused link and an unrelated incoming comment ([C4, C9](examples/feedback-spaces/review-c.md)). [Comment study](examples/feedback-spaces/revisions.md) covers that interruption offline. |
| S09 | Find similar elements and accept or exclude individual matches. | Partial | Visible named peers on this page use appearance and role. Compare across versions, components and behaviour. |
| S10 | Collect small notes, group related or contrasting feedback and retain the originals and citations. | Partial | Ordinary staged notes combine. Preserve explicit membership and audience when regrouping submitted discussions. |
| S11 | Edit rich Markdown with reversible source and addressable spans. | Partial | [Inline captions](tests/inline.ts) retain source and labelled spans for emphasis, bold and code through Review and playback. Try nested Markdown and typed links across general feedback. |
| S12 | Keep drafts recoverable and surface failed saves, conflicts and uncertain delivery without permanent success text. | Room | Interrupt posting or edit in two tabs. Never turn a local draft into a live message automatically. |

## Speech and reading

[Dictation](ui/dictation.ts) · [Other fields](ui/field.ts) · [Listening](ui/listen.ts) · [Narration study](examples/narration.rs)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| V01 | Dictate into editable text. Replace a selection, insert at a fixed point or append while editing elsewhere. | Room | Synthetic results cover corrections to provisional wording. Real device behaviour remains to be checked. Escape promoted tentative words into a sendable draft ([C8](examples/feedback-spaces/review-c.md)). |
| V02 | Dictate anywhere text can be entered. | Partial | [Field tests](tests/field.ts) exercise cursor, fixed point and append. Check provisional speech in ordinary panel fields, which currently insert only final phrases. |
| V03 | Read any passage, selection, comment, draft or step aloud. | Partial | Reading tools reveals draft reading in both views. Check arbitrary passages and missing local voices with a real reader. |
| V04 | Pair a skimmable written summary with spoken wording that keeps the units, qualifications and exceptions. | Study | Compare the flat gain and nested loss. Reverse the comparison and check the words change too. |
| V05 | Highlight words, table cells and graph marks together. Pause, seek, repeat and resume at a section. | Partial | The [native trial](../research/voicecore/run.py) feeds generated Voicecore timings to pinned steps. The [playback study](tests/walk-voice.ts) checks fractional sample boundaries and stale responses. Connect a real playback clock and check a pane change with delayed callbacks. |
| V06 | Keep original words, optional cleanup, corrections and proposed rewrites separately recoverable. | Partial | Review retains original words and timing privately in this tab until reload. Check a proposed rewrite against an intervening correction. Automatic rewriting remains open. |
| V07 | Disclose where audio goes. Support private transcription independently of posting. | Partial | [Local walkthrough dictation](tests/private-voice.mjs) checks privacy acknowledgement, cancellation and draft recovery in Chrome with synthetic audio and a simulated peer. Verify the deployed service including its journal. Other fields may use a browser provider. After [C1](examples/feedback-spaces/review-c.md), the [browser test](tests/walk-browser.mjs) checks that holding Enter leaves the disclosure in place and a separate press starts the simulated recogniser. |
| V08 | Retain word times, pauses, sound cues and prosody where authorised. Let the speaker reject a tentative tone label. | Partial | [Reviewer labels](tests/live.mjs) attach to the exact phrase through staging and replay. Automatic suggestions and acoustic evidence are still missing. No inferred emotion may decide routing or become an outcome label. |
| V09 | Distinguish multiple speakers within one step. Let reviewers assign, correct or clear a name or alias. | Partial | [Two speakers](tests/private-voice.mjs) can be labelled manually. Test a private stream with A, B, A, overlapping voices and an unknown speaker before offering automatic attribution. |
| V10 | See whether the microphone is live, inspect the active model and adjust speech settings. | Partial | [Voice settings](README.md#capture-a-walkthrough) include a meter, a local reading voice and speed, and optional operator-enabled switching. [Simulated loads](tests/voice-host.mjs) separate requested from active. Measure first visible words and test two clients on a real model change. |

## Walkthroughs and gestures

[Structured exchange](REVIEW.md#one-exchange-in-either-direction) · [Steps](ui/steps.ts) · [Playback](ui/walkthrough.ts) · [Drawing](ui/ink.ts)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| W01 | Both submitter and reviewer can author an ordered walkthrough. Preserve structured steps, targets, captions and questions. | Room | Remove every optional media rendition. The account must remain intelligible. |
| W02 | Navigate manually or autoplay, pause at questions, answer, step back and send a linked return walk. | Room | The [toolbar check](tests/toolbar.mjs) keeps an unsent answer attached to step two across Quick, another design and a split. The [exchange](tests/live.mjs) checks linked return walks. Replay must never submit an answer. |
| W03 | Keep manual capture, assisted capture, playback and delivery independent. | Partial | [Start before marking](README.md#capture-a-walkthrough). Next step repeats a subject without interrupting dictation. The [caller](tests/private-voice.mjs) checks insertion modes and a late final. Try a real screen-share interruption. At 390 px, pausing moved Discard under Review. Next then click changed the step count at review ([C2–3](examples/feedback-spaces/review-c.md)). [Walkthrough study](examples/feedback-spaces/revisions.md) reproduces the movement and tests a fixed layout offline. |
| W04 | Mark points, draw a region or demonstrate a path with a hotkey. | Partial | Shift-drag stores a timed viewport path. Add several strokes, point sequences and anchoring through scroll and resize. |
| W05 | Show the actual sequence beside a proposed shorter route with source, speech and optional sampled frames. | Partial | [Tab sampling](tests/frames.ts) keeps recent frames for private stills. Compare two routes across a pause and show capture gaps. A side-by-side comparison remains open. |
| W06 | Drag principles, requirements, rules or metrics onto steps and question their applicability. | Wanted | Keep the exact version of the criterion and a keyboard alternative to dragging. |
| W07 | Walk through a service, function or trace without a visible page. | Wanted | Follow input, branch, result and retry. Replaying must never repeat the call. |
| W08 | Group and reorder steps alongside general comments in the same submission. | Partial | [Draft edits](tests/walk-editor.ts) move captions and questions with marks. [Group names survive posting and restart](tests/review-server.mjs). Published steps retain their original addresses. Check the group label and step number together on a return walk. |
| W09 | Follow speech beside its subject or read the entire take while editing earlier words. | Partial | [Browser caller](tests/private-voice.mjs) switches views during dictation. [Continuations](tests/capture.ts) keep long takes across captions. Check prolonged use over moving content on a physical phone. Reopening a caption after switching views lost the backward selection ([C6](examples/feedback-spaces/review-c.md)). |

## Versions and source

[Archive](review/server.mjs) · [Revision tree](ui/tree.ts) · [Lineage study](tests/lineage.ts) · [Source](ui/source.ts) · [Visual suggestions](ui/suggest.ts)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| R01 | Load multiple proposals, watch saves, follow latest or pin one revision and step through observed history. | Room | The [toolbar check](tests/toolbar.mjs) opens a thread from save 1 after save 3 restores the same bytes. Back restores the focused row in the split, Forward reaches 2 and reloading the thread keeps save 1. Walkthroughs retain the starting save through a reload on another design and a step back. A shared URL resolves to the newest matching save. Intermediate writes can be missed. |
| R02 | Show a branching family of alternatives and borrow elements across its breadth and depth. | Partial | The tree shows design groups, saves and local child requests. Establish actual ancestry separately from order, influence and requests. |
| R03 | Attach submitter, rationale, questions, requirements and requested measurements to a version. | Partial | Authored descriptions and local notes exist. Share structured criteria, results and outstanding answers with provenance. |
| R04 | Select a component to see its documents, feedback, prior versions and related conversations. | Partial | Same-ID threads are leads. Verify continuity across moves, renames, duplicates and splits before rebinding. |
| R05 | Try an old component inside a newer page. | Study | A compatibility example checks inputs, state and host. Render only compatible substitutions and label the experiment. |
| R06 | Follow the selection to source and suggest an edit. | Partial | The [viewer](ui/code.ts) highlights one of up to six possible declarations. The [navigation check](tests/toolbar.mjs) visits a second match in a comment and returns. The [room check](tests/live.mjs) compares the line and surrounding text with the cited revision while another design is visible. [Literal matches](tests/source.ts) cannot establish a runtime binding. Repository mapping and patches remain open. |
| R07 | Preview width, height and border changes, undo and attach the values to a mark. | Room | A suggestion must leave the archived page unchanged. Test the proposed dimensions under layout constraints. |
| R08 | Propose direct manipulation on the page and return a reviewable source patch. | Wanted | Move the actual edge, inspect properties and reject a stale patch after a source change. |

## Conversation and delivery

[Room contract](README.md#review-five-designs) · [Delivery and authority](REVIEW.md#delivery-plan)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| C01 | Search conversations, follow pins and replies, deep-link a revision and exchange updates in real time. | Room | A second browser receives a reply without losing the first browser's unsent edit. |
| C02 | Choose Live or Staged independently of capture and confirm which happened. | Room | [Delivery check](tests/live.mjs) verifies a room receipt. [Private staging](tests/private-voice.mjs) sends nothing. Check recovery when a saved post loses its acknowledgement. Only ordinary notes merge. Removing the last staged note left its success status visible ([C5](examples/feedback-spaces/review-c.md)). |
| C03 | Address the submitter, another person, an agent or a group per note or batch. | Wanted | The room currently broadcasts to local clients. Show the audience and review attachments before sending. |
| C04 | Unify permitted communications while retaining origin links, access, delivery, acknowledgement and answer history. | Wanted | Reconnect after revocation. No inaccessible preview, count or duplicate delivery may appear. |
| C05 | Explicitly request a fork to try an alternative and return the result to its dispatcher. | Explore | A replay, ordinary post or reply grants no authority to start work. |
| C06 | Receive review events in Liminal or Lyx with optional CLI or MCP access. | Explore | Local snapshots and events exist. Test duplicate delivery, explicit routing and a missed response with a real adapter. |

## Design and access

[Design principles](WORKSPACE.md#design-principles) · [Glyph study](README.md#try-the-glyphs) · [Shared conventions](../.agents/skills/ops-bench-ui/SKILL.md)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| D01 | Give the work the screen. Preserve vertical space, dismiss chrome, reveal labels on demand and avoid permanent help text. | Partial | Judge each new surface with tools hidden, a short viewport and enlarged text. Every remaining control needs a reason to stay. |
| D02 | Use fine lines, restrained corners, quiet glass, meaningful colour and legible light, dark and monochrome alternatives. | Partial | The [shared backdrop](ui/mist.css) follows content. The toolbar test limits unused label width. Check contrast over busy content, forced colours and reduced transparency. |
| D03 | Use original glyphs with a recognisable root, optional complements and parts that can reflect supplied state. | Partial | The [glyph and button checks](tests/glyph.ts) cover edge arrows, clock variants, Split and Join, source navigation, Fold note and badges. Ask new readers to identify these without labels, motion or colour at 16 and 19 px. Try the [icon guide](../.agents/skills/ops-bench-ui/references/glyphs.md) with a live indicator and a missing signal. |
| D04 | Animate the meaning of a change. Keep the stationary landmark still, support interruption and honour reduced motion. | Partial | The [toolbar check](tests/toolbar.mjs) reverses mid-slide and compares settled geometry with reduced motion and animation off. Inspect return paths on other edges and interrupted selection and Help transitions. |
| D05 | Provide keyboard navigation, discoverable actions, anchored help and separate configuration. | Room | [Help](ui/guide.ts) opens on groups. Focus Settings and press Tab for topic links. The [390 px check](tests/toolbar.mjs) opens Display name without losing the draft. Check screen reader announcements and enlarged text. Longer topic guides remain open. |
| D06 | Make detailed content approachable through adjustable type, spacing, density, reflow, symbols and a nonvisual route. | Partial | Individual studies vary. Check the same investigation with keyboard, screen reader, speech and no chart. |
| D07 | Give human and programmatic audiences equal care. Expose the same identities, context, actions, limits and errors. | Wanted | An agent should answer the same question from structured evidence with the same access restrictions. |
| D08 | Keep the workspace responsive, predictable and quiet when idle. | Partial | Push and size limits exist. Measure first useful action, input latency, memory through repeated splits, burst recovery and idle wakeups. |
| D09 | Keep settings aligned and group related controls. | Partial | The [narrow check](tests/toolbar.mjs) changes themes and compares the accent swatch with the active theme. Try category navigation above the tabs with enlarged text and a short split pane. |

## Five connected views

[Offline workspace](README.md#open-the-workspace) · [Atlas](WORKSPACE.md#atlas) · [Chronicle replay](README.md#replay-the-chronicle)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| A01 | Move between Atlas, Content, Project, Analytics and Chronicle with the same subject selected. | Study | Follow a chart mark into prose, a task and a dated decision, then return. The workspace uses a bounded example. |
| A02 | Zoom through nested wholes from a universe of projects to a person’s contribution, paragraph or measurement. | Study | The Atlas has authored scales. Add arbitrary depth, stable landmarks and useful detail at each level. |
| A03 | Explore overlapping regions, a graph and orthogonal planes through the same record. | Study | Count a shared observation once. Turn between workload and history with independent filters, dates and scales. |
| A04 | Browse documents and code with familiar navigation, citations, rich figures, tables and linked spoken sections. | Partial | Fixed excerpts and [highlighted room source](ui/source.ts) work separately. Add cross-file references, source history and an accessible outline to the general explorer. |
| A05 | Edit one project through nested plans, list, drag-and-drop board and Gantt views. | Study | Five sample tasks support moves, durations and dependencies. Preserve identity in real shared plans and reject cycles. |
| A06 | Explore performance and other metrics with dimensions, filters, distributions, baselines and outliers. | Study | [Hinge](review/designs/c.html) compares eight R52 rows. The [browser check](tests/toolbar.mjs) follows the largest reversal in milliseconds from Flat to Unrelated field query (+1.32 ms), scrolls to row eight and checks Nested separately (+1.28 ms). Try other datasets and baselines. |
| A07 | Follow a Chronicle of decisions, events, experiments, communications and lessons. | Study | Two pinned histories exercise rewind. Distinguish authored accounts, generated summaries and what was knowable at each point. |
| A08 | Search across records, code, discussions, terms, references and commands from any pane. | Partial | Local searches exist separately. Join permitted results without leaking private items or counts. |
| A09 | Open a link here, preview it or place it beside the current view. Float, dock, maximise and restore independent views. | Study | The workspace links two panes. Recover pinned context, search, scroll and zoom after a detour or a shared deep link. [Pin an agent](WORKSPACE.md#let-the-person-choose-what-comes-close) from search, close the map and reorder the directory. Check who receives the next message. |

## Project records and evidence

[Core model](MODEL.md) · [Prior art](PRIOR_ART.md) · [Document sync](MODEL.md#collect-and-reconcile) · [Outcomes B1–B4](README.md#current-progress)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| E01 | Use a small set of versioned items and relationships with flexible, scoped vocabularies and nested work. | Study | Keep identity through moves. Permit multiple collections. Reject containment cycles without forbidding cycles of inquiry. |
| E02 | View values, intentions, hypotheses, observations and work through different frames. | Study | Direction, Inquiry, Observation and Work may overlap. Closing a task must never prove its hypothesis. |
| E03 | Give a relationship named participants, direction, evidence, scope and its own review history. | Study | Reversing a comparison changes its meaning. The [ruling example](examples/claims/conflict.rs) preserves the earlier disagreement after an amendment and distinguishes conflicting deliveries from missing ones. |
| E04 | Track decisions, dependencies, contrary evidence, uncertainty and reopening conditions. | Study | The [D42 handoff](../docs/research/collaboration.md#following-d42) traces a loss to the caller. The report separates registered assertions, reported checks and missing run receipts. |
| E05 | Keep cited, available, later and corrected evidence distinct across branches and multiple origins. | Study | Rewind text and relationships together. A late arrival must not appear in an earlier account. |
| E06 | Collect repository documents, code and history automatically. Support optional templates, front matter, aliases and corrections. | Partial | Pinned imports read selected passages. The [decision index check](../tests/progress.py) in `just gaps` rejects missing and unknown decisions. Detect other stale indexes and reconcile accepted edits at their source. |
| E07 | Rebuild the same permitted view after missed, repeated or reordered notices. | Study | The [restart caller](tests/restart.py) excludes a later public review after revocation. The [private receipt](MODEL.md#reopen-a-saved-selection) still relies on trusted inputs and simulated access. |
| E08 | Trace philosophy and goals through capabilities, requirements, tasks and evidence. | Partial | This index links the records. A queryable matrix across revisions, platforms, builds and verification methods remains open. |
| E09 | Record build, test and experiment outcomes and change history. | Wanted | Separate attempts, retries, failures, skipped checks, stale results and infrastructure blocks. Track feedback time and cache invalidation. |
| E10 | Connect terminology and lessons to research, worked examples, code and counterexamples across projects. | Wanted | Show where a result transfers, how it could fail and what the receiving project still needs to measure. |
| E11 | [Switch review focus](MODEL.md#what-are-we-reviewing) through nested or overlapping endeavours, with separate drafts, history and conversations. | Study | [Synthetic return](tests/focus.ts) preserves the unsent answer through a shared principle and checks both access changes. [Independent stores](haematite/check_focus.py) and a [late delivery](tests/replay-focus.mjs) exercise both revocations with a test-supplied permission signal. The room still shares a feed. Try [switching project spaces](FEEDBACK.md#switching-project-spaces) separately from changing the design tools within one project. |

## Reuse and research

[Reusable components](ui/README.md) · [Live work](WORKSPACE.md#live-work-and-shared-components) · [Learning proposal](REVIEW.md#feedback-into-practice)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| X01 | Offer feedback independently of Disco, from one embedded action to the full room, with reusable glyph, toolbar, panel, speech and annotation primitives. | Partial | The [component contracts](ui/README.md) cover glyphs, actions, state, glass, inputs, source and selection. Run [strict checks](../justfile) and try a [second host](FEEDBACK.md#1-make-feedback-useful-in-the-middle-of-a-task) without room storage, routing or delivery policy. Check the [control boundary](../.agents/skills/ops-bench-ui/references/ui-elements.md) when Disco disconnects. |
| X02 | Compose generative interfaces from LuaD and Liminal with typed properties, actions, events and permissions. | Explore | [One question](examples/feedback-spaces/one-question.md) tests two answer orders offline. The host still needs to bind the right question to a typed action and glyph. Drive an accent from a bounded data stream with a non-colour alternative. Reject stale events, unknown actions and revoked permissions in a second host. |
| X03 | Build composable visual scenes whose size, colour or motion carries a declared measure. | Explore | Compare the accessible reference with Canvas and WebGPU drawing, and WebAssembly layout independently. Use Graphmother as prior art. |
| X04 | Use the bench to compare infrastructure without imposing it on the reader. | Explore | Evaluate Haematite storage, Lodestone search, durable workflows and deterministic LuaD measures against identical inputs. |
| X05 | Collaborate on rich text with concurrent people and assistants. | Explore | Compare a versioned edit log and a CRDT under offline edits. Keep conflicting intent recoverable. |
| X06 | Stream an optional rewrite and separate link suggestions from bounded context. | Explore | Start with a writer without tools. Permission for project search or wider research is independent. Accept, correct or dismiss each suggestion. |
| X07 | Propose design and engineering rules from feedback. Identify scope, conflicts, exceptions and supporting examples. | Wanted | Route adoption through review. Export accepted conventions into a skill usable for interfaces, functions and services. |
| X08 | Learn from comparable situations and practices, never rank people. | Study | The [synthetic example](tests/practice.ts) uses no real training data. Test corrected labels, abstention, permission changes and reflection at close, a week and months later. |
| X09 | Evaluate a probabilistic adviser above deterministic Liminal and LuaD behaviour. | Explore | Compare Manifold-style hyperbolic cones for unseen tasks and multiple parents with simple baselines. Backtest on permitted history before advising. |

## Working together

[Coordination](../CONTRIBUTING.md#two-strands-one-integration-point) · [Handoff](../CONTRIBUTING.md#keep-gaps-visible) · [UI references](../.agents/skills/ops-bench-ui/references/review-room.md)

| ID | Commitment | State | Check or remaining work |
|---|---|---|---|
| P01 | Give implementers the same brief, latest corrections, design skill and relevant references. | Practice | Name the gesture, what stays fixed and the test that would reject it. The integrator checks the composed result in the app. |
| P02 | Use the room itself to develop its components. | Practice | A separate workshop can help, but it cannot become a prerequisite for fixing the real interaction. |
| P03 | Keep implementation and discovery moving with bounded assignments, shared verification and independent challenge. | Practice | State owner, files, outcome, evidence and limits at handoff. Route routine traffic to the responsible lead. Escalate conflicts. |
| P04 | Keep the record current without repeated prompting. | Practice | Review changed contracts, gaps, assignments and worktrees at handoff and every 25 minutes during active work. No idle wakeups. |
| P05 | Keep verification useful and inexpensive. | Practice | Review setup and waits across the suite. Run focused checks during implementation, share integration checks and keep speed comparisons in research. |

### Updating this index

Cite the stable ID in the assignment and handoff. Add a row for a new
request, or amend the existing one when the interaction is clarified.
Keep the check that would expose the original mistake. Link the relevant
caller evidence before advancing a claim. Record the next open case in
the existing outcome row. Reopen on contrary evidence. A contributor
handing back a file establishes neither integration nor design acceptance.
