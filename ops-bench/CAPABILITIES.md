# Ops Bench capabilities

**What have we asked for, what can we try, and what is still missing?**

[Toolbar](#toolbar-and-panel) · [Selection](#selection-and-writing) · [Voice](#speech-and-reading) · [Walks](#walkthroughs-and-gestures) · [Versions](#versions-and-source) · [Delivery](#conversation-and-delivery) · [Design](#design-and-access) · [Workspace](#five-connected-views) · [Evidence](#project-records-and-evidence) · [Research](#reuse-and-research) · [Handoffs](#working-together)

First reconciliation on 14 December 2026 against the discussion, an independent
reading of 47 entries including repeats, and the work integrated through `5626677`.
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
the design has been accepted or every device tested. The [browser checks](tests/live.mjs)
and [service checks](tests/review-server.mjs) show the precise automated coverage.
The [outcome table](README.md#current-progress) owns the next checks for B1–B5.
[qat and Lodestone](../docs/design.md#current-progress) have their own product outcomes.

## Toolbar and panel

[Interaction brief](REVIEW.md#keep-the-hand-in-place) · [Quick actions](ui/palette.ts) · [Surface](ui/surface.ts) · [Room layout](review/room.css)

**Start here for a design review.** Open a reply, select some words, return to
quick tools, then expand again. Check the launcher with the pointer still.
Try the clock during the slide. Tuck the entire panel and return from the edge.

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| T01 | One small launcher at the lower right. Hover reveals one column. Click or tap holds it. | Room | The work gets the full window while the tools are dismissed. |
| T02 | The nearest action above the launcher opens the full panel. The nearest action beside it returns to quick tools. | Room | Follow both directions. The launcher centre stays fixed and clicking it closes the open panel. |
| T03 | Quick actions become destinations along the perpendicular axis through the launcher. Only the active tab gains a name. | Room | Look for a vertical jump, clipping or a duplicate toolbar as the panel expands. |
| T04 | Keep operations separate from navigation. Put workspace controls along the edge and local tools by their subject. | Partial | Selection moves out of the tab row. Review the remaining footer controls and contextual choices together. |
| T05 | Clock becomes Forward in place. Only Back slides out. Mirror on the left. Keep full history in the panel. | Partial | The settled pair is checked. Interrupt opening, reverse midway and check the two centres on every edge. |
| T06 | Individual design choices slide into their own save choices and back in the same space. | Room | Reach an earlier save without opening the full panel or changing design by mistake. |
| T07 | Protect diagonal movement into a flyout without trapping direct movement along the rail. | Room | Aim at the last choice, then move straight to an adjacent action. |
| T08 | Tuck the button, quick column or whole panel towards the nearest edge. Recover the same arrangement. | Partial | Panel nudge and return have a regression. Check quick and closed modes, inline editing, touch and all edges. |
| T09 | Counts never shift a glyph. Show a small round badge once for each distinct signal. | Room | Compare zero, one and two digits. Unread activity and selected marks have different meanings. |
| T10 | Float over the design or push it aside. Snap to left, right, top or bottom. Drag freely and resize both axes. | Room | Move with the side control or arrows. Try a narrow screen, cancel a drag and reload. |
| T11 | Keep two destinations together by dragging a tab or using Shift with click or Enter. Resize the split. | Room | Compare a reply with Revisions. Retain the selected words and both views. |
| T12 | Embed history directly in Designs or give it a pane. | Room | Toggle the clock in the panel tools, then compare with Split. |
| T13 | Offer contextual tab actions for combining, splitting or opening a neighbouring window. | Wanted | Hover or focus Revisions beside Designs. Keep ordinary activation available. Allow side-by-side and independently pinned views. |
| T14 | Preserve draft, focus, caret, scroll, selection and playback when moving between layouts. | Partial | A reply survives Quick and back. Check an interrupted spoken step, offscreen selection and independently scrolled panes. |
| T15 | Preview conversations or other contextual choices from a quick action. | Explore | Compare a small scrollable preview with opening Conversations directly. |

## Selection and writing

[Composer and marks](review/live.ts) · [Similar elements](ui/peers.ts) · [Staging](ui/collection.ts)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| S01 | Comment on a whole design, one element, or a set spanning pages and revisions. | Room | Switch designs and check the original marks still cite the original bytes. |
| S02 | Show selectable elements on demand. Browse, search, add and remove by keyboard or pointer. | Room | Try fine detail inside a group. Hover alone must never add a mark. |
| S03 | Show individual pins and one common boundary. Place the pen just below the lower right of the visible group. | Room | Select the upper-left mark last. Keep the pen clear of the launcher and viewport edge. |
| S04 | Expand the pen into a quiet, blurred writing surface with a baseline, no header or close box. | Room | Write and submit beside the marks, fold with Escape, or carry selected text into the panel. |
| S05 | Offer more actions at the selection itself. | Partial | Writing, speech and citation tools are local. Similarity, inspection and visual proposals still need the panel. |
| S06 | Set a display name once in Settings. Ask unobtrusively on the first live submission if missing. | Room | Asking must preserve the words and leave the post unsent. |
| S07 | Cite another mark at the caret or attach it to selected words. Distinguish evolving concept tags. | Room | Follow two phrases to different proposals. Removing an earlier mark must preserve both references. |
| S08 | Link prose to arbitrary items, terms, rules, studies and external references. | Partial | Mark citations and searchable concept tags work. Add typed targets beyond this room. |
| S09 | Find similar elements and accept or exclude individual matches. | Partial | Visible named peers on this page use appearance and role. Compare across versions, components and behaviour. |
| S10 | Collect small notes, group related or contrasting feedback and retain the originals and citations. | Partial | Ordinary staged notes combine. Preserve explicit membership and audience when regrouping submitted discussions. |
| S11 | Edit rich Markdown with reversible source and addressable spans. | Wanted | Round-trip formatting and references through keyboard and speech. Compare tagged interchange only if relationships are lost. |
| S12 | Keep drafts recoverable and surface failed saves, conflicts and uncertain delivery without permanent success text. | Room | Interrupt posting or edit in two tabs. Never turn a local draft into a live message automatically. |

## Speech and reading

[Dictation](ui/dictation.ts) · [Other fields](ui/field.ts) · [Listening](ui/listen.ts) · [Narration study](examples/narration.rs)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| V01 | Dictate into editable text. Replace a selection, insert at a fixed point or append while editing elsewhere. | Room | Synthetic results cover corrections to provisional wording. Real device behaviour remains to be checked. |
| V02 | Dictate anywhere text can be entered. | Partial | Other panel text fields accept final phrases. Extend the same editing modes and disclosure to each host. |
| V03 | Read any passage, selection, comment, draft or step aloud. | Partial | Local voices serve selected review surfaces. Check real voices, arbitrary document passages and missing voices. |
| V04 | Pair a skimmable written summary with spoken wording that keeps the units, qualifications and exceptions. | Study | Compare the flat gain and nested loss. Reverse the comparison and check the words change too. |
| V05 | Highlight words, table cells and graph marks together. Pause, seek, repeat and resume at a section. | Partial | Browser word boundaries and simulated marks exist separately. Test a real voice through a pane change and late callbacks. |
| V06 | Keep original words, optional cleanup, corrections and proposed rewrites separately recoverable. | Wanted | Change 2026 to 2027. Reject a stale rewrite and keep the correction through the next phrase. |
| V07 | Disclose where audio goes. Support private transcription independently of posting. | Partial | Browser recognition may use a provider. Prove a nonpublishing Voicecore path before offering it for private capture. |
| V08 | Retain word times, pauses, sound cues and prosody where authorised. Let the speaker reject a tentative tone label. | Explore | Try quiet, labelled, removable badges. No inferred emotion may decide routing or become an outcome label. |

## Walkthroughs and gestures

[Structured exchange](REVIEW.md#one-exchange-in-either-direction) · [Steps](ui/steps.ts) · [Playback](ui/walkthrough.ts) · [Drawing](ui/ink.ts)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| W01 | Both submitter and reviewer can author an ordered walkthrough. Preserve structured steps, targets, captions and questions. | Room | Remove every optional media rendition. The account must remain intelligible. |
| W02 | Navigate manually or autoplay, pause at questions, answer, step back and send a linked return walk. | Room | Answer the second question after moving back to the first. Replay must perform no external action. |
| W03 | Keep manual capture, assisted capture, playback and delivery independent. | Partial | Auto-caption seeds labels only. Add opt-in action and speech capture with pause, manual correction, resume, discard and redaction. |
| W04 | Mark points, draw a region or demonstrate a path with a hotkey. | Partial | Shift-drag stores a timed viewport path. Add several strokes, point sequences and anchoring through scroll and resize. |
| W05 | Show the actual sequence beside a proposed shorter route with source, speech and optional sampled frames. | Wanted | Preserve timing and gaps. Let agents inspect the events without decoding a movie. |
| W06 | Drag principles, requirements, rules or metrics onto steps and question their applicability. | Wanted | Keep the exact version of the criterion and a keyboard alternative to dragging. |
| W07 | Walk through a service, function or trace without a visible page. | Wanted | Follow input, branch, result and retry. Replaying must never repeat the call. |

## Versions and source

[Archive](review/server.mjs) · [Revision tree](ui/tree.ts) · [Lineage study](tests/lineage.ts) · [Source](ui/source.ts) · [Visual suggestions](ui/suggest.ts)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| R01 | Load multiple proposals, watch saves, follow latest or pin one revision and step through observed history. | Room | Revert to identical bytes. Keep each observed stop and one copy of its conversation. Intermediate writes can be missed. |
| R02 | Show a branching family of alternatives and borrow elements across its breadth and depth. | Partial | The tree shows design groups, saves and local child requests. Establish actual ancestry separately from order, influence and requests. |
| R03 | Attach submitter, rationale, questions, requirements and requested measurements to a version. | Partial | Authored descriptions and local notes exist. Share structured criteria, results and outstanding answers with provenance. |
| R04 | Select a component to see its documents, feedback, prior versions and related conversations. | Partial | Same-ID threads are leads. Verify continuity across moves, renames, duplicates and splits before rebinding. |
| R05 | Try an old component inside a newer page. | Study | A compatibility example checks inputs, state and host. Render only compatible substitutions and label the experiment. |
| R06 | Follow the selection to source and suggest an edit. | Partial | The archive shows possible literal declarations. Add exact revision, path, blob, range and syntax-aware mapping. Check ambiguity with Mantle. |
| R07 | Preview width, height and border changes, undo and attach the values to a mark. | Room | A suggestion must leave the archived page unchanged. Test the proposed dimensions under layout constraints. |
| R08 | Propose direct manipulation on the page and return a reviewable source patch. | Wanted | Move the actual edge, inspect properties and reject a stale patch after a source change. |

## Conversation and delivery

[Room contract](README.md#review-five-designs) · [Delivery and authority](REVIEW.md#delivery-plan)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| C01 | Search conversations, follow pins and replies, deep-link a revision and exchange updates in real time. | Room | A second browser receives a reply without losing the first browser's unsent edit. |
| C02 | Choose Live or Staged independently of what is being captured. | Room | Stage a walk or reply, recall it individually and check no post occurred. Only ordinary notes merge. |
| C03 | Address the submitter, another person, an agent or a group per note or batch. | Wanted | The room currently broadcasts to local clients. Show the audience and review attachments before sending. |
| C04 | Unify permitted communications while retaining origin links, access, delivery, acknowledgement and answer history. | Wanted | Reconnect after revocation. No inaccessible preview, count or duplicate delivery may appear. |
| C05 | Explicitly request a fork to try an alternative and return the result to its dispatcher. | Explore | A replay, ordinary post or reply grants no authority to start work. |
| C06 | Receive review events in Liminal or Lyx with optional CLI or MCP access. | Explore | Local snapshots and events exist. Test duplicate delivery, explicit routing and a missed response with a real adapter. |

## Design and access

[Design principles](WORKSPACE.md#design-principles) · [Glyph study](README.md#try-the-glyphs) · [Shared conventions](../.agents/skills/ops-bench-ui/SKILL.md)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| D01 | Give the work the screen. Preserve vertical space, dismiss chrome, reveal labels on demand and avoid permanent help text. | Partial | Judge each new surface with tools hidden, a short viewport and enlarged text. Every remaining control needs a reason to stay. |
| D02 | Use fine lines, restrained corners, quiet glass, meaningful colour and legible light, dark and monochrome alternatives. | Partial | The room has theme and accent settings. Check contrast over busy content, forced colours and reduced transparency. |
| D03 | Use original glyphs with a recognisable root and related variants for extra actions. | Partial | Group the full history clock and both navigation variants at 19 px without motion or colour. Repeat the blind reading with people. |
| D04 | Animate the meaning of a change. Keep the stationary landmark still, support interruption and honour reduced motion. | Partial | Try the opposite rotation of Planes, the book leaving Library and the mark rising on Cite in the study. Assess them in use. |
| D05 | Provide keyboard navigation, discoverable actions, anchored help and separate configuration. | Room | Toggle help at a control. Rebind an action, resolve a clash and try the binding inside a design. |
| D06 | Make detailed content approachable through adjustable type, spacing, density, reflow, symbols and a nonvisual route. | Partial | Individual studies vary. Check the same investigation with keyboard, screen reader, speech and no chart. |
| D07 | Give human and programmatic audiences equal care. Expose the same identities, context, actions, limits and errors. | Wanted | An agent should answer the same question from structured evidence with the same access restrictions. |
| D08 | Keep the workspace responsive, predictable and quiet when idle. | Partial | Push and size limits exist. Measure first useful action, input latency, memory through repeated splits, burst recovery and idle wakeups. |

## Five connected views

[Offline workspace](README.md#open-the-workspace) · [Atlas](WORKSPACE.md#atlas) · [Chronicle replay](README.md#replay-the-chronicle)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| A01 | Move between Atlas, Content, Project, Analytics and Chronicle with the same subject selected. | Study | Follow a chart mark into prose, a task and a dated decision, then return. The workspace uses a bounded example. |
| A02 | Zoom through nested wholes from a universe of projects to a person’s contribution, paragraph or measurement. | Study | The Atlas has authored scales. Add arbitrary depth, stable landmarks and useful detail at each level. |
| A03 | Explore overlapping regions, a graph and orthogonal planes through the same record. | Study | Count a shared observation once. Turn between workload and history with independent filters, dates and scales. |
| A04 | Browse documents and code with familiar navigation, citations, rich figures, tables and linked spoken sections. | Partial | Fixed excerpts work. Add a general explorer with syntax, references, source history and an accessible outline. |
| A05 | Edit one project through nested plans, list, drag-and-drop board and Gantt views. | Study | Five sample tasks support moves, durations and dependencies. Preserve identity in real shared plans and reject cycles. |
| A06 | Explore performance and other metrics with dimensions, filters, distributions, baselines and outliers. | Study | Fixed R52 comparisons demonstrate reversals and missing values. Support new datasets, environments and measurements interactively. |
| A07 | Follow a Chronicle of decisions, events, experiments, communications and lessons. | Study | Two pinned histories exercise rewind. Distinguish authored accounts, generated summaries and what was knowable at each point. |
| A08 | Search across records, code, discussions, terms, references and commands from any pane. | Partial | Local searches exist separately. Join permitted results without leaking private items or counts. |
| A09 | Open a link here, preview it or place it beside the current view. Float, dock, maximise and restore independent views. | Study | The workspace links two panes. Recover pinned context, search, scroll and zoom after a detour or a shared deep link. |

## Project records and evidence

[Core model](MODEL.md) · [Prior art](PRIOR_ART.md) · [Document sync](MODEL.md#collect-and-reconcile) · [Outcomes B1–B4](README.md#current-progress)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| E01 | Use a small set of versioned items and relationships with flexible, scoped vocabularies and nested work. | Study | Keep identity through moves. Permit multiple collections. Reject containment cycles without forbidding cycles of inquiry. |
| E02 | View values, intentions, hypotheses, observations and work through different frames. | Study | Direction, Inquiry, Observation and Work may overlap. Closing a task must never prove its hypothesis. |
| E03 | Give a relationship named participants, direction, evidence, scope and its own review history. | Study | Reversing a comparison changes its meaning. Retain two interpretations and their exact inputs after a correction. |
| E04 | Track decisions, dependencies, contrary evidence, uncertainty and reopening conditions. | Study | Follow a losing case to the decision and smallest relevant check. Distinguish an assertion in source from an observed run. |
| E05 | Keep cited, available, later and corrected evidence distinct across branches and multiple origins. | Study | Rewind text and relationships together. A late arrival must not appear in an earlier account. |
| E06 | Collect repository documents, code and history automatically. Support optional templates, front matter, aliases and corrections. | Partial | Pinned imports read selected passages. Detect stale indexes, propose ambiguous matches and reconcile accepted edits at their source. |
| E07 | Rebuild the same permitted view after missed, repeated or reordered notices. | Study | Reopen from durable inputs after restart. Reject missing history and respect revocation before publishing. |
| E08 | Trace philosophy and goals through capabilities, requirements, tasks and evidence. | Partial | This index links the records. A queryable matrix across revisions, platforms, builds and verification methods remains open. |
| E09 | Record build, test and experiment outcomes and change history. | Wanted | Separate attempts, retries, failures, skipped checks, stale results and infrastructure blocks. Track feedback time and cache invalidation. |
| E10 | Connect terminology and lessons to research, worked examples, code and counterexamples across projects. | Wanted | Show where a result transfers, how it could fail and what the receiving project still needs to measure. |

## Reuse and research

[Reusable components](ui/README.md) · [Live work](WORKSPACE.md#live-work-and-shared-components) · [Learning proposal](REVIEW.md#feedback-into-practice)

| ID | Capability | State | Check or remaining work |
|---|---|---|---|
| X01 | Offer the review room as an embeddable module with reusable glyph, toolbar, panel, speech and annotation primitives. | Partial | Strict TypeScript modules share one host. Try a second host without importing room policy, storage or delivery assumptions. |
| X02 | Compose generative interfaces from LuaD and Liminal with typed properties, actions, events and permissions. | Explore | Render one described comparison locally and remotely. Handle unknown controls, stale versions and revoked actions safely. |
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
