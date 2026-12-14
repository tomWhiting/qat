# Ops Bench

**[Capabilities and requests](CAPABILITIES.md)** · [North Star](NORTH_STAR.md) ·
[Design philosophy](WORKSPACE.md) · [Review North Star](REVIEW.md) · [Data model](MODEL.md) · [Prior art](PRIOR_ART.md) · [Open cases](#current-progress)

**Why did the reader keep portable Rust when the ARM64 kernel was faster?**
Try answering from the page. Find a workload where adding the probe
hurts, inspect its original row and follow the decision to the caller.
What evidence would change the answer?

## Review five designs

Start the live review app from the repository root with Node 26. Open
[the local room](http://127.0.0.1:4317/) in two browser windows to try
an exchange. No package install or build is needed.

```sh
node ops-bench/review/server.mjs
```

The design keeps the full window. Hover over the toolbox at bottom right
to reveal one column of actions. Click, tap or press Ctrl Shift Space
to keep it open. Hover over the letter to switch designs. Choose a
design with multiple saves to see its recent revisions in the same
space. Hover over the clock or move to it with ↑ ↓. On the right rail
the hands become Forward and Back slides out to the left. On the left
rail Back stays under the pointer. Use ← → to move between them and
Escape to return. Open the full panel with the action nearest the
toolbox. That action also returns to the column. The toolbox itself
stays put and closes the panel. Settings holds name, theme, export,
accent colour, help and the choice of Ctrl, Command or Option with Shift.
Choose an action there to rebind its key. Press **?** in the tools to
see labels at the controls, then Escape to dismiss just that layer. Control
remains available if the system intercepts a shortcut.

| Action | How |
|---|---|
| Compare | Choose the letter, then a view and a design. Ctrl Shift 1–5 switches proposals. |
| Mark | Ctrl Shift Enter shows corners on named targets. Arrows step through the visible targets in sequence. Space or Enter toggles each mark. Escape keeps the marks and returns control to the design. |
| Point | With selection on, click several elements across pages. Hold Option or Alt to reach inside a group. Click again to remove. |
| Comment in place | With selection on, press C or choose the pen at the lower right of the group. Individual pins show citation order. The note includes selections on other pages too. Escape keeps the draft and returns to selection. |
| Expand | Reveal reading and concept tools with the small expansion glyph. Open the note in the panel or press Ctrl Shift M. The same draft, marks and selected words travel with it. Find named elements with the magnifier. With no marks, comment on the whole design. |
| Cite | Select words in a draft and choose the link beside a mark. After posting, follow the underlined words back to that page revision and view. Replies can cite the same marks. |
| Connect | Choose Tag concept beside the microphone or type `[[reading order]]`. The dotted link finds conversations in this room using that tag. |
| Find similar | Beside a named mark on the current page, ask for other visible marks with matching role and appearance. Toggle each candidate independently. |
| Sketch | Shift-drag while selecting. A timed path belongs to the starting mark. Drawing again replaces that path. Coordinates refer to the viewport and can drift after scrolling or resizing. |
| Propose | At a visible named mark, choose the size tool. Drag or use arrows on its pad, toggle the border, undo or cite the change in the draft. The preview leaves the archived source intact. |
| Inspect | Choose the angle brackets beside a named mark. Inspect up to six possible declarations in its exact archived page. A generated ID can have no literal declaration. |
| Dictate | Read the microphone disclosure before starting. Other panel fields offer final phrases and local reading on focus. In the comment the adjacent control cycles between the current selection, a separate insertion point and append. Correct provisional words directly in the comment. |
| Listen | Use the sound glyph on a panel draft, comment or step. Requires a local browser voice for the page language. Posted text highlights at word boundaries when supplied and otherwise as a passage. |
| Collect | Switch Live to Staged beside the submit glyph. Ctrl or Command Enter now keeps the note in this browser. The setting persists when storage is available. Select staged notes and combine them into an empty draft. Their citations move with them in staging order. The originals stay private until removed. Recall a reply or walk into an empty draft. Only ordinary notes can be combined. |
| Guide | Use Auto-caption to start each new mark with its label, or mark elements in order, choose Walkthrough, add captions and optional questions, write a summary and post. Choose a conversation to step through its views. Play advances on a reading timer and stops for a question. |
| Answer | Choose Answer this step. Moving on leaves the answer attached to that question. Return walkthrough opens a new draft starting with its mark. Add your own marks and captions. Both conversations link back to one another. |
| Arrange | The edge control cycles right, left, bottom and top. Dock to give the design its own space. Resize from the two inward edges with drag or arrow keys. Double-click or press Enter on the separator to reset. |
| Split | In Designs or Revisions use the split action or drag the other tab into the panel. Resize between the two views with the divider. Shift-click or Shift-Enter on another destination to pair it with the current view. The clock in the workspace tools embeds the revision tree in Designs. Drag the side control to float or snap. Arrow keys move it, Ctrl and an arrow snap to an edge. |
| Post | In Live, Ctrl or Command Enter posts to everyone in this room. The first attempt asks for a missing name. Enter one and submit again. Change it later in Settings. Replies and walks can also be staged and recalled individually. Drafts stay in browser storage where available. |
| Reply | Open Conversations. Pick a numbered pin or a thread, then follow its marks back to the cited views. The link button copies the local address. |
| Rewind | Open Revisions to see saves and their conversations together. Local branch requests and annotations are separate from observed saves. A named mark also links to earlier threads using its ID in that design. Follow a thread and use Back to return. Pin a save or follow the latest page. A new save leaves an active selection, draft or conversation on its original page. |
| Dismiss | Escape steps back. Ctrl Shift Space tucks the tools away and restores the panel on the same page, including a reply selection. Move the pointer back to the tucked edge to reveal the same tools. A stationary pointer and small movements along the edge leave them tucked. |

For example, `Compare [this curve](#1) with [these labels](#2) for [[reading order]]`
connects two marks in one comment. The numbers refer to the thread's
ordered marks. Removing an earlier mark renumbers later citations.
Remove a citation before dropping its mark. The room treats these as
plain text conventions, with no external links or inferred relationships.

The [server](review/server.mjs) watches the five self-contained pages
in `review/designs/`. It groups saves over 40 ms and keeps the last good
HTML when a file disappears or is incomplete. It records observed
revisions, so intermediate writes can be missed. Marks cite exact
page bytes by SHA-256, plus a named element or guarded structural path
and public view settings. Identical content after a revert reuses its
address. The timeline shows each observed return to those bytes and
lists their threads once, at the first occurrence. Posted threads and pages survive a restart in
`~/.local/share/qat/review/review.sqlite`. The static review file below
has separate notes. Nothing publishes reviews to GitHub.

Use this with trusted designs on one machine. Loopback clients can read
and post. Display names are self-reported. The app has no remote accounts
or automatic chat relay. A local tool can read `GET /state`, subscribe to
`GET /events` for full snapshots, and reply with `POST /messages` using
the [same message contract](tests/review-server.mjs). Each submission
has a unique ID for safe retries. Browser speech may send audio to its
provider. The service receives posted text, target metadata and any authored steps.
Walkthroughs use explicit marks, optional label captions and timed gestures.
The room does not record audio or video. A walk stays a private draft
until posted. Select a different mode of dictation between phrases. A
recogniser may revisit earlier wording, so read the result before posting.

For a structured walkthrough, attach `walk` to a root message, one
`{text, question?}` per target in order. Each caption allows 4,096 UTF-16
units and each question 1,024. An answer is a reply with `answer` set to
the original zero-based step. A return walk is a new root with its own
targets and `responds: {thread, step}`. Both require an actual question.
The server rejects a missing or mismatched reference. Replay changes
the displayed page and selection only. See [review direction](REVIEW.md)
for the longer design and [component contracts](ui/README.md) for reuse.

The prototype accepts 32 listeners, 32 marks per comment, 1 MiB per
page and 640 KiB per submission. The snapshot budget is 8 MiB excluding
archived HTML. Use `--data DIR` for a separate archive and `--port N`
for a distinct browser origin. To verify against disposable copies,
set `CHROMIUM` to a Chromium executable. The checks use Node 26 and a
TypeScript compiler supporting erasable syntax.

```sh
just review "$CHROMIUM"
```

### Offline review file

Build from the repository root, then open `target/studio.html` in a
browser. The file includes five independent proposals with curated
R52 evidence. It needs neither a server nor local Git history.

```sh
mkdir -p target
cargo run --locked -p ops-bench -- --studio > target/studio.html
```

Choose **Map** to compare the same view across A–E. **Any view** lets
each proposal keep its own place. Use **Explore** to try a design,
then **Select** to mark several elements, even across designs.
**Elements** searches named targets by keyboard. Choose a numbered
tag to return to its view. With no marks, a note covers the design.
Press Ctrl Shift Space to hide or restore the review tools.

Type or dictate, correct the text and press **Add note**. The microphone
asks before starting. Browser recognition may send audio to its provider.
System dictation into the text field is another option.

Feedback stays in this browser where local storage is available. Moving
the file or changing browsers can leave those notes behind. **Export**
copies saved notes or downloads Markdown or JSON with their targets.
Only the separate backup includes unfinished feedback. Review the text
and view settings before sharing. Nothing posts to the project.

The [browser regression](tests/studio.mjs) uses Node and a Chromium
executable in a disposable profile. It checks grouped marks, reload,
simulated speech, editing and the saved export. Real microphone access
and recognition quality need a separate trial.

```sh
node ops-bench/tests/studio.mjs "$CHROMIUM" target/studio.html
```

## Open the workspace

Run this from the root with [the R52 revision](https://github.com/tomWhiting/qat/tree/5c870c6)
in local Git. Open `target/workspace.html` in a browser. It is a single
offline file. External revision links open GitHub.

```sh
cargo run --locked -p ops-bench -- --workspace > target/workspace.html
```

In **Regions**, choose **Intersection**. Compiler research and filtering
share the R52 study and the D42 decision. Select either to follow its
relationships. The planes icon switches to linked tasks. A task reached
by two paths counts once. Choose **Study** to see all eight workloads,
then **Row** for the selected comparison.

Press **C** to open the cited row alongside the map. Drag the divider or focus it and
use the arrow keys. **F** floats the second view. Drag its title area
back to the right edge to dock, or press **S**. On narrow screens the
panes stack and the docking edge is at the bottom. **Escape** closes it.

| Keys | Action |
|---|---|
| 1 · 2 · 3 · 4 · 5 | Map · Content · Project · Analytics · Chronicle |
| Shift + number or Shift + click | Open a view beside the current one |
| [ or ] · − or + | Change workload in source order · change map scale |
| L · H · T | Toggle rail labels · hide or restore tools · change theme |
| / · ? | Find evidence and tasks · open the keyboard guide |
| R | Read the selected R52 Shared versus Paired result or stop. Requires a local English browser voice. |

Press **3** for five illustrative tasks on a 14-day plan. **List**, **Board**
and **Gantt** edit the same tasks. Drag a card or use the arrow keys to
change stage or order. Drag a bar to move it or its right edge to resize it.
On a focused bar, use left or right to move and hold Shift to resize.
Escape cancels a drag. Each task can link to a workload and follow one
predecessor. The plan flags overlaps and rejects dependency cycles.

Follow an evidence link to open a second pane, or copy its address.
Sharing the file and address fragment carries the view and selection.
The plan and notes stay in browser storage. If saving fails or another
tab has changed the draft, further edits stay in this session only.
Keep sensitive notes out of this prototype. The Chronicle links three revisions
and opens excerpts at the pinned checkpoint. Speech marks a whole workload.
There is no live sync, dictation or word tracking in this study.

## Try the review

From the repository root, with Rust and Git supporting `--no-lazy-fetch`,
use a clone containing [the cited revision](https://github.com/tomWhiting/qat/tree/5c870c675ed8697b26386eee324e684e7cea610f).

```sh
cargo build --locked -p ops-bench
target/debug/ops-bench > target/ops-bench.html
python3 -IB ops-bench/tests/review.py target/ops-bench.html
```

Open **target/ops-bench.html** in a browser. The file stands alone.
Switch between terminal comparisons, follow a workload to the published
row, or expand any of the seven excerpts. GitHub links are optional.
The snapshot describes the record at `5c870c6`. The measured binaries
have their own provenance. Generating this page runs no benchmarks.

The first cut is deliberately curated. The question, links between
records and commentary are authored here. The numbers, source excerpts
and positions come from Git. The page contains public evidence only.
The second investigation is also curated. Neither reads live run records.

## Audit the comment search decision

Why can a match start in a comment and still be wrong? In
`/*abc*//*def*/`, every byte of `*//*` belongs to a comment. No single
comment contains the match. The lexer marks each opener so the matcher
can start over even when two comments touch.

With the two F1 revisions and the D42 review revision in local Git,
run the [evidence audit](examples/evidence.rs).

```sh
cargo run --locked -p ops-bench --example evidence
```

At `4b9e3b1` F1 has a plan and a hand-labelled trace. At `78f6bc5` the
same trace accompanies D44, the implementation and PTY assertions. Byte 9
is the correct first plain hit. D44 reports it as an earlier failure when
searching only comments. The assertions expect 18 and 35. These passages
give no run receipt or timing result. Both cuts leave F1 open.

The audit checks each F1 span against Git, including registration in the
Rust PTY harness on supported targets. Removing the Python call while
keeping the test definition must break that chain. The audit requires
the published D42 tables only for the filtering investigation. It exits
silently on success and never runs the pager.

## Challenge two claims about one row

Run the [claims example](examples/claims.rs) with `5c870c6` and its
ancestor `d961d9c` in local Git.

```sh
cargo run --locked -p ops-bench --example claims
```

The [two claims](PRIOR_ART.md#two-claims-one-comparison) use the same
R52 row. A compares elapsed milliseconds and B compares summed CPU
milliseconds. The example checks the published environment, units,
columns, values and D42 heading at `5c870c6`. The earlier revision
contains the same row. Substituting its citation changes the claim and
must fail replay under the same ID and version.

The claim history, placements, review and task are simulated in memory.
B appears in two collections. Moving one placement from R52 terminal
to D42 review leaves the other in Energy questions. Both follow B to
version 3, which reports only summed CPU time. The open question about
energy use still cites version 2, where that interpretation was proposed.
Closing the task and replaying old entries leave the question intact.

The [history example](examples/claims/history.rs) also reopens a saved
selection after a simulated restore. Two attempts can become two different
attempts at the same positions. Even the final review can stay identical
while an earlier one changes. The example borrows both original histories
in memory, checks every captured record and applies current permissions.
It exercises two records per source. No private history goes into a link.

## Follow a spoken comparison

Run the [narration example](examples/narration.rs) with `5c870c6` available.

```sh
cargo run --locked -p ops-bench --example narration
```

The example reads two R52 rows from Git. It checks the subject, baseline,
direction and missing CPU figures, then follows one result through three
different display orders. Phrases and playback events are simulated.
It exits silently on success. Browser speech and highlighting remain
[designs for review](WORKSPACE.md#listen-across-a-section).

## Compare three workspace directions

Earlier design study. The floating controls obscured text and the planets
did not encode the selected result. Use the [workspace](#open-the-workspace)
for the five connected views.

Use a clone with the [pinned evidence](#try-the-review) available. Generate
one self-contained file and open it locally in a browser with JavaScript
enabled. You can send the generated HTML to another reviewer. Only the
links to GitHub require a connection.

```sh
cargo run --locked -p ops-bench -- --directions > target/directions.html
```

| Key | Starting point | Question to try |
|---|---|---|
| 1 | Orbit · a map with an inspector | Can you find the decision that followed the experiment? |
| 2 | Folio · a written account with figures in the margin | Where did the shortcut lose its lead? |
| 3 | Signal · a table with a shared zero line | Does the largest slowdown in milliseconds also lead in percent? |
| 0 | Compare · all three, stacked on narrow screens | Which information should stay visible when switching? |

Use **[** and **]** to change the selected workload in source order.
**C** inspects the citation, **H** hides or restores the controls, **T**
switches themes and **?** opens the key guide. The URL fragment carries
the direction, workload, sort order and units. For example,
`#signal/3/sp` selects the nested input, sorted by percentage change.

These are interactive mockups. The orbits are illustrative, the prose
is authored and the comparisons come from R52. A positive change means
Shared took longer. Percentages use Paired as the denominator.
The [review guide](WORKSPACE.md#review-it-together) also asks about
speech, drafts and live updates. Those interactions remain proposals.

## Explore the Atlas study

Generate one self-contained page with the same checkout and pinned
revision as the review. Open it locally with JavaScript enabled.

```sh
cargo run --locked -p ops-bench -- --atlas > target/atlas.html
```

Start on **Nested**. Zoom from **Universe** to **Study** to **Row**.
Switch to **Chronicle** and check the workload stays selected. Choose
**Flat** to see the direction reverse. Copy the address fragment
(`#Chronicle/Row/Flat`) into another copy of the page. Compare the
selected evidence and the link back to the published table.

This is a [design exercise](WORKSPACE.md#atlas). It uses two real rows
and five authored perspectives. The orbit layout illustrates one grouping.
The page has no live sync, speech, drafts or general graph navigation.

## Try the glyphs

Open a local copy of [glyphs.svg](glyphs.svg) directly in a browser.
GitHub's preview is static. Tab through the samples, switch themes, pick
an accent or try monochrome. **Active** holds the second poses for
comparison. **Hide names** switches to numbered samples. Open the file
with `#blind` appended to its URL for a first look without names.

To try one in a same-origin page, use
`<svg width="20" height="20" aria-hidden="true"><use href="glyphs.svg#listen"/></svg>`
inside a named control. The host supplies `color`, optional `--accent`
and `--glyph-active` (0 or 1). Split and Listen take independent
`--glyph-gap` and `--glyph-cursor` lengths. The sheet uses 2px and 8px
respectively on a 24-unit grid. Set `--glyph-motion` to a duration only
when motion is welcome. See the [design rationale](WORKSPACE.md#glyphs).

## Replay the Chronicle

With the same binary and the [two historical revisions](MODEL.md#chronicle-replay)
available locally, choose a new output directory. Keep its four HTML files
together. The command refuses an existing directory.

```sh
target/debug/ops-bench --chronicle target/chronicle
python3 -IB ops-bench/tests/chronicle.py target/chronicle
```

Open **target/chronicle/index.html**. D41 stays selected. Choose **Earlier
revision** to return to the in-memory trial. The link to D42 disappears.
Switch to the compiler perspective and move forward. The flat probe
nearly ties its portable counterpart and still loses to the paired walk
on nested input. Inspect the original row and the condition for reopening
the decision.

Each page contains only the excerpts from its selected revision.
The narrative is authored. The terminal figures come from the pinned
table. The two perspectives share one R52 observation per workload.
The pages show repository history and cannot establish who knew what.

## Design under review

**Start with the question a reviewer needs to answer.** Each view should
state which sources it can read, which conclusions are editorial and
what would make them stale. A local, reproducible answer gives every
future service and renderer a reference to beat.

```text
Repository revision ──► source spans ──────┐
Attempt records ──────► measured results ─┼─► permitted evidence ─► views
Review history ───────► assertions ───────┘            │
                                        claim ◄───────┘
                                          └─► original inputs
```

### What runs today

| Boundary | Responsibility | Failure to expose |
|---|---|---|
| [Source](src/source.rs) | Read fixed Git blobs by full commit and path. Preserve zero-based, half-open byte ranges and one-based inclusive display lines. | Missing local history, invalid UTF-8, oversized input or a missing passage |
| [Investigation](src/lib.rs) | Resolve one account at its chosen revision. Keep plans, expectations, reports, assertions and optional measurements distinct. | A citation no longer resolves or a report is mistaken for a run |
| [Measurements](src/chart.rs) | Read hundredths from two published tables. Keep kernel µs per record, elapsed ms and summed CPU ms separate. Compare explicitly named columns. | Shifted columns, duplicate workloads, absent values or numeric overflow |
| [Page](src/page.rs) | Render escaped excerpts, four comparisons and links back to the evidence. One common scale per comparison. | Failed writes or a missing destination in the generated page |
| [Chronicle](src/chronicle.rs) | Read five blobs across two fixed trees. Resolve D41's follow-up within each tree. Keep revision and perspective independently navigable. | Later evidence in the earlier account, duplicate observations or a lost counterexample |
| [Live review](review/live.ts) | Open five designs and exchange comments pinned to observed saves. | A later save moves a mark, an incoming reply steals focus or a private draft gets posted |

One Rust package shares workspace checks. It has no package dependencies.
The reader and Lodestone do not depend on it. Split a crate when a second
consumer needs an independently testable contract. Avoid service stubs.

The importer retains up to seven 64 KiB inputs per account, plus a one-byte
overflow probe per read, allocator capacity and process overhead. The audit
compares two F1 accounts together (two and seven inputs) with a separate
Git blob for verification. The importer validates the inputs before
emitting HTML. Missing history fails locally. Never silently
switch to the worktree. Discard output on error, since a failed write can
leave a partial file or an incomplete Chronicle directory. This experiment
assumes a trusted local checkout. Git process time and memory are outside
the input bound.

### Review the proposed model

Start with [one decision through four revisions](MODEL.md#a-historical-example-we-can-check-today).
Keep D42 selected while changing the revision. Its text stays fixed while
the work it leads to changes. A useful interface should make both visible.

- [Perspectives](MODEL.md#domains-supply-meaning) connect direction, inquiry,
  observation and work. A task can close while a hypothesis stays open.
- [Frames and the Chronicle](MODEL.md#a-frame-over-shared-records) let
  different observers follow the same investigation through time.
- [Temporal navigation](MODEL.md#time-belongs-in-the-navigation) separates
  what a decision cites from what was available and what arrived later.
- [Document sync](MODEL.md#collect-and-reconcile) uses the existing files
  as authorities. Test missed updates against a complete reconstruction.

### Questions for review

- Should a project own one containment tree with additional collections
  as views? Try moving a reviewed task while two plans still refer to it.
- Can a relationship carry its own history and evidence as an ordinary
  item? Compare both representations after role reversal and independent
  review. Count what each needs to reconstruct the same answer.
- Can a second investigation be described by existing headings and links
  plus a few authored bindings? Require a concrete ambiguity before adding
  mandatory front matter or a new document format.

### Current progress

| Outcome | Evidence today | State | Check before advancing |
|---|---|---|---|
| B1 · Trace a decision | [D42 review](tests/review.py) checks published rows and targets. [F1 audit](#audit-the-comment-search-decision) distinguishes a plan from D44 and its caller assertions. | Open | Before generalising import, give the [handoff question](NORTH_STAR.md#first-investigation) to a new reviewer. Check whether they can distinguish a reported failure from evidence of a run. |
| B2 · Challenge a claim | [Replay](#challenge-two-claims-about-one-row) keeps the review on B@2. [Two interpretations](examples/claims/conflict.rs) remain visible alongside a simulated ruling that names the reviewer and both input versions. Changing either input invalidates that ruling. | Open | Before accepting concurrent rulings, deliver opposing decisions from equally authorised reviewers in both orders. Keep the disagreement visible regardless of arrival order. |
| B3 · Rebuild a view | [D42 replay](examples/claims/history.rs) rejects [saved cursors](MODEL.md#time-belongs-in-the-navigation) after pruning, replacing or restoring either simulated origin. A fresh selection matches a permitted rebuild. [Interrupted moves](examples/claims/moves.rs) keep the last complete view. | Open | Before sync, reopen after process restart without borrowing the original records. Reject an edited earlier review even when the last record and source ID match. |
| B4 · Follow the learning | [Replay check](tests/chronicle.py) follows the links on four generated pages and checks each source range against Git. | Guard | On changes to the [two-cut replay](#replay-the-chronicle), require 1, 0, 1 follow-up links in both perspectives, no early R52 and one later R52 with its losing case and reopening condition. |
| B5 · Keep your place | The [capability index](CAPABILITIES.md#toolbar-and-panel) maps the detailed requests. The [workspace](#open-the-workspace) links five views. [Two browsers](tests/live.mjs) check the launcher through both layouts, edge dismissal after a nudge, the aligned revision pair and group pen, correct provisional dictation, combine private notes across proposals, resize a docked split and exchange [walks](REVIEW.md) anchored to the original question. The [service test](tests/review-server.mjs) checks persistence and invalid references. The [narration example](#follow-a-spoken-comparison) checks reordered marks and stale playback events. | Open | With a real local voice, read the nested loss while changing selection, docking its citation and narrowing the window. Verify the spoken mark, keyboard focus and draft separately. |

The next useful slice is the B1 reviewer trial. The local room tests
one review workflow. Storage and transport for the wider project remain open.
