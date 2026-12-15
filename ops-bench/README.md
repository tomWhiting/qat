# Ops Bench

**[Capabilities and requests](CAPABILITIES.md)** · [Work plan](ROADMAP.md) · [North Star](NORTH_STAR.md) ·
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
to reveal destinations vertically. Select and Walkthrough extend horizontally
along the bottom. From the launcher, press ← to reach Select, then ← again
to start a walkthrough with Enter. Click, tap or press Ctrl Shift Space
to keep it open. Hover over Designs to preview the deck. Click to hold
it while you browse. Choose a design to see its recent revisions. Use
the exposed card or Escape to go back one level. Clicking Designs
again releases the deck and leaves the column in place. Hover over the clock or move to it with ↑ ↓. On the right rail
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
| Compare | Open Designs in the workspace, then choose a view and a design. Ctrl Shift 1–5 switches proposals. |
| Quick feedback | Click Comment in the column. Type, post or stage without opening the workspace. Escape folds the field. Click Comment again to resume. Use the workspace arrow in the field to carry the draft and selected words into the full editor. |
| Threads | Choose a recent conversation to return to its original revision, or open All conversations to search. |
| Quick settings | Change the theme, follow system motion or switch animation off. Help opens the control guide. All settings opens the workspace. |
| Help | Press ? outside a text field or choose Help. Follow the lines from a group to its controls. Point or focus for details. From Settings, press Tab to visit the topic links and Enter to jump to a setting. Overview restores the groups, Shortcuts toggles key hints and Escape closes Help. |
| Mark | Ctrl Shift Enter shows corners on named targets. Arrows step through the visible targets in sequence. Space or Enter toggles each mark. Escape keeps the marks and returns control to the design. |
| Point | With selection on, click several elements across pages. Hold Option or Alt to reach inside a group. Click again to remove. |
| Selection tray | Choose a mark to revisit its design and save. Move along the tray with arrows. Hover or focus a clipped name to see its full label and origin. Drag the grip or use Alt ↑ or Alt ↓ to dock it. Delete removes a mark once its links and step text are clear. Deselect all keeps the draft on the current design and asks before converting citations and steps to plain text. |
| Comment in place | With selection on, press C or choose the pen beyond the lower right of the group. Pins show citation order. When marks span designs or saves the pen moves to the tray. Escape folds the note and keeps the draft. |
| Expand | Use More tools for reading. Open the note in the panel or press Ctrl Shift M. The same draft, marks and selected words travel with it. With no marks, comment on the whole design. |
| Find an element | Choose the magnifier in the editor. Type part of a name or initials, then use arrows and Enter to toggle a mark. Search considers up to 4,096 visible named elements and shows up to 80 results. |
| Cite | Select words and choose Link words. Search the selected elements or use the link beside a mark in the full editor. After posting, follow the underlined words back to that revision and view. Replies can cite the same marks. |
| Connect | Choose Link words then Tag a topic, or type `[[reading order]]`. The dotted link finds conversations in this room using that tag. |
| Find similar | Beside a named mark on the current page, ask for other visible marks with matching role and appearance. Toggle each candidate independently. |
| Sketch | Shift-drag while selecting. A timed path belongs to the starting mark. Drawing again replaces that path. Coordinates refer to the viewport and can drift after scrolling or resizing. |
| Propose | At a visible named mark, choose the size tool. Drag or use arrows on its pad, toggle the border, undo or cite the change in the draft. The preview leaves the archived source intact. |
| Inspect | Choose the angle brackets beside a named mark. The reader highlights the matching text in the cited save. Use More context for nearby lines and the arrows to inspect up to six possible matches. Comments can match and generated IDs may have no literal match. Escape returns to the mark. |
| Dictate | Read the microphone disclosure before starting. Other panel fields offer final phrases and local reading on focus. In the comment the adjacent control cycles between the current selection, a separate insertion point and append. Correct provisional words directly in the comment. |
| Listen | Use the sound glyph on a panel draft, comment or step. Requires a local browser voice for the page language. Posted text highlights at word boundaries when supplied and otherwise as a passage. |
| Collect | Switch Live to Staged beside the submit glyph. Ctrl or Command Enter now keeps the note in this browser. The setting persists when storage is available. Select staged notes and combine them into an empty draft. Their citations move with them in staging order. The originals stay private until removed. Recall a reply or walk into an empty draft. Only ordinary notes can be combined. |
| Guide | [Start a walkthrough](#capture-a-walkthrough) before marking or add captions and questions to existing marks. Open a conversation to step through its views. Play advances on a reading timer and stops for a question. Switching to Quick pauses the walkthrough. Reopen the panel to return to that step with your answer intact. Press Play to continue. |
| Answer | Choose Answer this step. Moving on leaves the answer attached to that question. Return walkthrough opens a new draft starting with its mark. Add your own marks and captions. Both conversations link back to one another. |
| Arrange | Hover over the edge control to preview four destinations. Click to hold the choices or press Enter, use an arrow to pick an edge and Enter to confirm. Escape cancels. Dock to give the design its own space. Click the inward grip to hide or drag to resize. Escape cancels a drag. Focus the separator and use arrows to resize or Enter to reset. |
| Split | Hover or focus another tab. Choose Split, or press the arrow toward the panel and then Enter. Repeat to keep just the active pane. Shift-click and Shift-Enter also toggle the pair. You can drag a tab into the panel. Drag the divider to resize and press Escape during a drag to cancel. The clock in the workspace tools embeds the revision tree in Designs. Drag the side control to float or snap. Arrow keys move it, Ctrl and an arrow snap to an edge. |
| Post | In Live, Ctrl or Command Enter posts to everyone in this room. The first attempt asks for a missing name. Enter one and submit again. Change it later in Settings. Replies and walks can also be staged and recalled individually. Drafts stay in browser storage where available. |
| Reply | Open Conversations. Pick a numbered pin or a thread, then follow its marks back to the cited views. The link button copies the local address. If you switch from an unsent reply to its companion pane, choose Resume reply to go back. Shift-Enter on that tab restores both panes. Quick Comment and the Comment shortcut open your separate comment draft. After changing saves, reopen the thread through Conversations. |
| Rewind | Open Revisions to see saves and their conversations together. Local branch requests and annotations are separate from observed saves. A named mark also links to earlier threads using its ID in that design. Follow a thread and use Back to return. Pin a save or follow the latest page. Reloading this tab keeps a pinned save even after a revert. A shared content link opens the most recent save with those bytes. A new save leaves an active selection, draft or conversation on its original page. |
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
lists their threads once, at the first occurrence. A walkthrough opened
from that row remembers its starting save across steps and reloads in
the same tab, even if you visit another design. Opening a copied link
uses the newest save with those exact bytes.

Posted threads and pages survive a restart in
`~/.local/share/qat/review/review.sqlite`. The static review file below
has separate notes. Nothing publishes reviews to GitHub.

Use this with trusted designs on one machine. Loopback clients can read
and post. Display names are self-reported. The app has no remote accounts
or automatic chat relay. A local tool can read `GET /state`, subscribe to
`GET /events` for full snapshots, and reply with `POST /messages` using
the [same message contract](tests/review-server.mjs). Each submission
has a unique ID for safe retries. Browser speech may send audio to its
provider. The service receives posted text, target metadata and any authored steps.

### Capture a walkthrough

1. Open the toolbox and choose **Start walkthrough**. No selection is
   required. Click through the page as usual. Choose **Point** to mark
   without activating a control, or Shift-drag in Point mode to draw.
2. **Notes · mic off** means you can mark things silently. Check the local
   Voicecore port and choose **Start local mic** to narrate. Without a
   port, the mic offers **Browser dictation…** where supported. Its first
   press explains that the browser may send audio to its speech provider.
   Press **Start browser dictation** to begin. **No dictation here** means
   neither engine is available. Keep typing and marking. A failure keeps
   its reason beside the mic and leaves unconfirmed words lighter at their
   step. A configured room never switches to browser speech. Watch for
   **Listening** and the input level. **Waiting for words** means a phrase
   or the end of the stream is pending. Click to change subjects, or use
   **Next step** to continue on the same mark without interrupting speech.
   Before the first mark, Next step refers to the page.
3. Read the words beside the mark. The lighter words can still change.
   Select the caption to edit settled text while you keep talking. New
   words join the end by default. While listening, the glyph below the
   editor switches to cursor, fixed point and back to append. Select
   words in cursor mode to replace them. Escape returns to the caption.
   Earlier notes can shrink to numbers or leave the margin when space
   runs out. **Show transcript**
   brings the whole take together. Scroll up to review an earlier step
   while new words arrive. Switch back to see those edits beside the marks.
4. Choose **Review** to finish the phrase and append steps to your draft.
   Edit captions, add questions, move steps or choose **Group above**.
   **Merge captions** keeps distinct marks together. Identical marks can
   collapse into one step when they don't need two separate questions.
5. Choose **Staged** before submitting to keep the walk in this browser.
   Start a fresh walk or recall a staged one into an empty draft.
   **Live** submissions go to the whole room. Look for **Posted to room**
   with a time after the server confirms the message. **Staged privately**
   means it has not been posted. Review alone never sends anything.

**Auto snapshots** asks you to choose one browser tab. The room keeps
six recent frames in memory, sampling up to four per second as the tab
changes. A mark takes a nearby still or requests one from the current
frame. Older browsers may capture only on a mark. **Pause** releases
the tab. Select it again to resume snapshots. **Discard** abandons
this take and leaves the previous draft alone.

Write `**strong**`, `*emphasis*` or inline code between backticks.
The caption shows its formatting in place. Focus it for the original
Markdown. Review and playback read the same source. With limited space,
the caption moves above or below the mark. If the mark leaves the viewport,
look just above the recording tools for the current caption and its label.

A take has ten minutes and up to 32 steps including any already in
the draft. Each caption has 4,096 UTF-16 units. Long appended speech
can continue in another step on the same mark. If the take fills up,
check the original or unplaced words in Review before leaving the tab.
With speech alone the starting
page is the target. Check the captions before posting. Word positions
are estimates and some results have only phrase timing. Stills and raw
timing evidence live in memory during editing. Staging and reloading
preserve the edited text and marks only.

**Two people, one step.** In Review, select words in a caption and choose
**Speaker · tone**. Without a selection it applies to the whole caption.
Use a name or an alias, an intended tone such as “sarcastic”, or both.
Choose **Done** and repeat for the next speaker. Choose a label to
correct or remove it. Changes save with the draft. If an edit changes
which words a label could refer to, the editor removes it and tells you.
Labels are visible to recipients when you post.

The current private speech stream supplies no speaker or emotion labels.
These are the reviewer's annotations. The room cannot recover who said
what from an earlier unlabelled recording.

**Try local dictation for walkthroughs.** If a trusted local Voicecore
ears service supports private streams, add `--voicecore-port PORT` to the
room command, replacing PORT with the ears port. This option applies to
narrated capture, step captions and questions. Other fields retain
browser speech. Rooms without the port offer browser dictation for
narration only after an explicit choice. Its words have no timing, and
Review labels them as browser speech.

Focus a step field, select any words to replace, then choose the microphone.
Check the displayed destination before pressing **Start**. Each final
phrase edits the current selection by default. During dictation, switch
to a fixed insertion point or append to keep the keyboard cursor independent.
**Stop** waits for the last phrase.
Escape or leaving the field cancels pending speech and keeps completed
edits. Check the draft before posting.

The browser contacts `ws://127.0.0.1:PORT/v1/private/stream` directly.
It waits for a private acknowledgement before requesting the microphone.
Failure ends the attempt without switching providers. The room saves
completed phrases in the local draft. Sharing requires a separate action.
The socket can omit hesitations and word timings. Use the original
reader evidence for a verbatim account. The acknowledgement
is a promise from the local process. Use synthetic examples until its
observer, voice line and journal behaviour have been checked on that build.
The [browser test](tests/private-voice.mjs) uses simulated replies and a
generated tone. Walkthrough reading still uses on-device browser voices.

**Settings → Voice and transcription** lets you choose a local reading
voice and speed. In a Voicecore room you can hide the meter and inspect
the last session's reported model. When available, the delay shown is
from the speech-end notification to final text. It excludes the time
taken to detect the end of speech.

**Check models** asks the configured local service for its current list.
The default is read-only. An operator on an isolated, trusted machine can
start the room with `--allow-model-switch` alongside `--voicecore-port PORT`.
This lets room users request a different declared recogniser **for all
sessions**. A request can still fail while loading. Check again for the
active model. The [service check](tests/voice-host.mjs) uses a simulated
peer. A room started before this route was added needs a server restart
to offer it.

For a structured walkthrough, attach `walk` to a root message, one
`{text, question?, group?, readings?}` per target in order. Each caption
allows 4,096 UTF-16 units, each question 1,024 and each group name 80.
When supplied, `readings` holds 1–32 ordered, non-overlapping annotations
`{start, end, speaker?, tone?}`. Use half-open UTF-16 offsets into the
caption. Include at least one label, each up to 80 units.
An answer is a reply with `answer` set to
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
TypeScript compiler supporting erasable syntax. Run `just ui` for the
strict type, syntax and component checks alone. The full review also
checks the service, toolbar, [private dictation with a simulated
peer](tests/private-voice.mjs) and two-browser exchange.

```sh
just review "$CHROMIUM"
```

One [two-browser run](tests/live.mjs) reached the 18-second deadline
after a revision change. The old report named the wait for Designs to
receive focus. That wait could already have finished. A diagnostic run
and the combined check passed without a revision-focus fix. The cause
remains unresolved.

A [separate case](tests/live.mjs) holds the replacement page while the
reader opens Designs with Ctrl+Shift+Space. The saved flat mark used to
take focus back and close Quick. The room now restores the evidence view
and leaves the next arrow key with Designs. If focus stays in the page,
the test checks that the nested mark keeps it on refresh. This shortcut
precedes the swap. The earlier timeout was reported after it.

The [browser harness](tests/browser.mjs) reports pending commands, the
last completed wait, elapsed times and the last focus and tool state
observed during a wait. The observation can predate the stall. Identify
the phase by its command number and caller line. The deadline applies
to the entire trace. To check the diagnostic separately, run
`node ops-bench/tests/browser-stall.mjs "$CHROMIUM"`. This deliberately
stalls one scratch page inside a wait and another in the next command.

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

On 14 December 2026 the offline test stalled with both the old file
and a fresh build. It could select from the previous dialog's hidden
list. In a diagnostic trace the first chart click hit the dialog
backdrop and only the second reached the chart. The test now waits
for the current picker and visible frame, clicks Select by pointer
and waits for a response from that frame. Three fresh Chrome profiles
confirmed the same two clicks selected `mark-flat` then `mark-nested`
and preserved both IDs across reload. The 18-second deadline is
unchanged. The separate live revision stall remains open.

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

## Check the evidence

Run `just evidence` from the repository root with `d25c744`, `d961d9c`,
`5c870c6`, `4b9e3b1` and `78f6bc5` in local Git. This runs `just claims`,
the F1 source audit and the D42 and Chronicle verifiers. It generates
temporary pages and leaves existing reports and the review room alone.
Use [the browser checks](#review-five-designs) for room interactions.
The [historical PTY trial](../docs/research/collaboration.md#what-happened-at-byte-9)
requires separate builds.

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
row, or expand a source excerpt. GitHub links are optional.
The snapshot describes the record at `5c870c6`. The measured binaries
have their own provenance. Generating this page runs no benchmarks.

Follow **Paired** from the pager through `any_truthy` to `try_pair_with`.
The library checks for fewer callbacks. The terminal fixture checks rows
and error order. A correct page alone cannot tell which branch ran.
The [handoff trial](../docs/research/collaboration.md#following-d42)
records where readers lost that distinction and what the revised report adds.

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
A [later reproduction](../docs/research/collaboration.md#what-happened-at-byte-9)
runs the same fixture against both builds. Keep its date and executable
separate from the earlier report.

The audit checks each F1 span against Git, including registration in the
Rust PTY harness on supported targets. Removing the Python call while
keeping the test definition must break that chain. The audit requires
the published D42 tables only for the filtering investigation. It exits
silently on success and never runs the pager.

## Challenge two claims about one row

Run the [claims example](examples/claims.rs) and its [restart test](tests/restart.py)
with `5c870c6` and its ancestor `d961d9c` in local Git. This check runs
separately from `just check` so a shallow checkout can still test the reader.

```sh
just claims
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

The [ruling example](examples/claims/conflict.rs) replays a split, agreement
and the earlier split again from the same four deliveries. An amendment
may arrive before its parent. A missing parent prevents resolution.
Two competing versions of the same amendment were initially treated
as missing. Both now appear with their author and rejection reason.
Only the other reviewer contributes an accepted ruling. The example
allows one amendment per reviewer on a fixed pair of inputs. R52 contains
no energy measurement.

Two simulated ledgers reuse the same question and reviewer IDs. One
starts split and reaches agreement. The other starts in agreement and
splits. In either delivery order, each history matches its own isolated
replay. An amendment naming the other ledger's parent is refused, and
the legitimate amendment under the same local ID still applies.
Copying the local IDs and origin label onto a different reading fails
even when only its grounds changed. Removing a reviewer's designation
in one ledger leaves the other ledger's amendment in force.

The [history example](examples/claims/history.rs) also reopens a saved
selection after a simulated restore. Two attempts can become two different
attempts at the same positions. Even the final review can stay identical
while an earlier one changes. The example borrows both original histories
in memory, checks every captured record and applies current permissions.
It exercises two records per source. No private history goes into a link.

The restart test closes the writer before opening the selection in a
fresh process. It passes a **private receipt** through pipes, then supplies
the history again. Changing only access should leave two attempts and one
public review visible after revocation. Changing an earlier record while
keeping the last one fixed must fail even with access revoked. A refusal
must return exit status 1, an empty view and only `history unavailable` on
stderr. All inputs are synthetic. The receipt can contain the private
review itself. Keep it out of shared links, logs and review messages.

The same receipt reopens against three reviews with `history open-v2`.
Even if the third publicly repeats the first, revocation leaves only the
second visible. Moving the old second review to third and editing the
second invalidates the receipt. The fixture accepts up to 120 UTF-8 bytes
per review and 1,024 bytes for the entire input including the receipt.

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

The importer retains up to seven 64 KiB inputs per account. The standalone
D42 report loads five additional blobs for dispatch and test coverage.
Allow a one-byte overflow probe per read, allocator capacity and process overhead. The audit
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
| B1 · Trace a decision | The [D42 handoff](../docs/research/collaboration.md#following-d42) exposed a missing dispatch link. The [report](tests/review.py) checks 17 spans. The [F1 handoff and replay](../docs/research/collaboration.md#what-happened-at-byte-9) separate source, reported failure and two later attempts. [Pinned accounts](examples/claims/attempts.rs) bind the fixture to each build and hide both on rewind. | Open | Before importing run receipts, keep two distinct invocations of the same binary and fixture even when their output matches. Reject a partial device trace. |
| B2 · Challenge a claim | [Replay](#challenge-two-claims-about-one-row) keeps the review on B@2. [Two simulated ledgers](examples/claims/conflict.rs) reject foreign parents and substituted readings under identical local IDs. Withdrawing one designation leaves the other ledger unchanged. | Open | Before replaying past authority, withdraw a designation between an original and an amendment. Compare the saved ruling and current view in both delivery orders. |
| B3 · Rebuild a view | [D42 replay](examples/claims/history.rs) detects pruning and replacement. [Interrupted moves](examples/claims/moves.rs) keep the last complete view. [Restart](tests/restart.py) keeps a public append outside the saved pair. [Haematite](haematite/check.py) rejects a changed predecessor behind an identical tail. A [silent notice loss](liminal/test-exchange.md#missing-change-notice) exposed a revoked link even after relay acknowledgement. | Open | Before cross-host use, stop the operator after a permit change but before notification. Keep the client connected and compare each visible view with a fresh authorised read. |
| B4 · Follow the learning | [Replay check](tests/chronicle.py) follows the links on four generated pages and checks each source range against Git. | Guard | On changes to the [two-cut replay](#replay-the-chronicle), require 1, 0, 1 follow-up links in both perspectives, no early R52 and one later R52 with its losing case and reopening condition. |
| B5 · Keep your place | The [toolbar test](tests/toolbar.mjs) checks four edges, touch cancellation and both scroll positions in a split. Returning from Quick restores a paused question, the selected answer text and the original save even after a revert. [Two browsers](tests/live.mjs) exchange walks and replies with reviewer labels on individual phrases. [Simulated private dictation](tests/private-voice.mjs) checks the meter, Next step, transcript and editing during dictation. [Browser narration](tests/narration.ts) uses substitute recognisers to check the explicit choice without a port, single placement, kept unconfirmed words, stale events and the stop deadline. [Model checks](tests/voice-host.mjs) separate loading from active. [Tab frames](tests/frames.ts) use a simulated track. See [persistence](tests/review-server.mjs), [spoken comparisons](#follow-a-spoken-comparison) and the [capability index](CAPABILITIES.md#toolbar-and-panel) for coverage and limits. | Open | The 18-second stall after a revision change remains unresolved. If it recurs, use the [diagnostic](tests/browser-stall.mjs) to identify the pending command. Measure [first visible words](ROADMAP.md#decide-where-a-voice-setting-belongs) during a real take. With a real local voice, read the nested loss while changing selection, docking its citation and narrowing the window. Verify the spoken mark, keyboard focus and draft separately. In a real browser without a port, check that the first press of Browser dictation requests no permission, then dictate, deny access and stop silently. |

Run [`just station`](liminal/test-exchange.md) to exercise public evidence
through a separate Haematite store and Liminal exchange. The [station
guide](liminal/README.md) covers choosing reads, piping responses to
Lodestone and opening a portable replay. The local review room continues
to use its own archive.
