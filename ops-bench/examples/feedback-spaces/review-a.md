# Feedback tool review · A

*Independent source review of the existing Ops Bench feedback room · 15 December 2026*

Reviewed against `.agents/skills/ops-bench-ui/SKILL.md`, the five references in
`.agents/skills/ops-bench-ui/references/` (including the resuming, clearing and
blocking conventions in `ui-elements.md`), `ops-bench/WORKSPACE.md`,
`ops-bench/REVIEW.md`, `ops-bench/FEEDBACK.md` and the working tree. The
prototype studies in `ops-bench/examples/feedback-spaces/` are excluded.

**Evidence** means read in source or reproduced by a synthetic offline check.
**Inference** means it follows from the source but has not been observed in a
browser. No browser, server, room or user data was used. All browser
confirmation is still to come.

## Ranked findings

| # | Finding | Kind | Basis |
|---|---|---|---|
| 1 | Interrupting dictation keeps unconfirmed words as ordinary draft text | Gap | Evidence: source and synthetic probe |
| 2 | A live reply while linking words closes the picker and can strand focus | Gap | Evidence: source path. Browser effect inferred |
| 3 | Escape from element search strands focus, and old results stay active | Known gap, fix unintegrated | Evidence: source |
| 4 | Refusals that block an action appear only in a 3.8 s toast | Gap | Evidence: source |
| 5 | Send is silently disabled while dictating | Gap | Evidence: source |
| 6 | The Deselect all pause names consequences that may not apply | Gap against the new convention | Evidence: markup |
| 7 | The Live/Staged toggle changes its name with its state and defaults to Live | Gap, plus a first-use question | Evidence: source. Confusion inferred |
| 8 | Every dictation start needs the disclosure again | New request | Evidence: source |
| 9 | Quick compose tools stay 30 px on touch | Gap | Evidence: CSS |
| 10 | Dictation is tied to room element IDs, which blocks a second host | Reuse gap | Evidence: source |
| 11 | A failed link copy silently stops following the latest revision | Question | Evidence: source |
| 12 | A return walk is held in the whole-design draft | Question | Evidence: source |

### 1 · Interrupting dictation keeps unconfirmed words as ordinary text

- **Gesture.** Start dictation in the quick note or the panel. While a phrase
  is still provisional, do any of the following: press Escape, fold the note,
  tuck the tools with Ctrl+Shift+Space, or open another panel.
- **Locations.**
  - `ui/dictation.ts:237` `stop()` calls `finish()`, which calls `save()`,
    then calls `rec.abort()`. Nothing removes or flags `session.pending`.
  - The callers that reach it:
    - `review/live.ts:2701` (Escape)
    - `endNote()` at `review/live.ts:959` (fold)
    - `quiet()` at `review/live.ts:2612` (tuck)
    - `openPanel()` at `review/live.ts:1040` (panel change)
- **Evidence.** The probe reuses the stubs from `tests/dictation.ts`:
  `start('Note: ', 6)`, then a provisional `'the gauge lags'`, then `voice.stop()`.
  The field and the saved draft both read `"Note: the gauge lags"`, `listening`
  is false and no notice is shown.
- **Impact.**
  - Words the recogniser never confirmed become indistinguishable from typed
    words, and the next Send posts them. This is FEEDBACK F2's rejection case
    (late or unconfirmed words standing in for what was meant).
  - The walkthrough path keeps unconfirmed words lighter, so the two speech
    paths disagree.
  - `abort()` also discards a final result that `rec.stop()` would still have
    delivered.
- **Smallest change.** Choose one rule and apply it everywhere `stop()` is called:
  - finish gracefully with `rec.stop()` and keep a "Finishing…" state until `onend`, or
  - remove the provisional ranges and say what was dropped.

  An explicit "keep provisional words" choice could come later.
- **Retest.** Rerun the probe with the patched `ui/dictation.ts`. After
  `voice.stop()` the saved draft is either `"Note: "` with a notice naming the
  dropped words, or still listening until the final result arrives.
  Rerun `tests/dictation.ts` and the corrected-speech browser path in
  `tests/live.mjs`.

### 2 · A live reply closes Link words and can strand focus

- **Gesture.**
  1. In tab A, open a conversation, select words in the reply and choose Link words.
  2. Arrow to the first result.
  3. In tab B, reply to the same conversation.
- **Locations.**
  - `events.onmessage` (`review/live.ts:2865`) calls `composer()` when
    `panel === 'write' && reply && fresh.length`.
  - `composer()` ends in `formStatus()`, which calls `closeLinks()` on
    every run (`review/live.ts:520`).
  - `composer()` also rebuilds `#targets` with `replaceChildren`.
  - `refresh()` calls `composer()` too (`review/live.ts:1170`), so a
    reconnect or new revision while the write panel is open has the same effect.
- **Impact (inferred).**
  - The citation list disappears under the hand, and focus sits on a removed
    result or inside the hidden `#linkFilter`, so Enter does nothing.
  - A focused mark row in `#targets` is replaced, so keyboard and screen-reader
    users lose their place.
  - This contradicts "watch for stolen focus, moving targets and stale results"
    (SKILL.md, Design and assess).
- **Smallest change.**
  - Remove `closeLinks()` from `formStatus()` and close the list only at real
    dismissal points: fold, panel change, Escape and choosing a result.
  - When `composer()` rebuilds rows, restore focus to the row with the same
    mark identity.
- **Retest.** In a two-tab browser run, after B's reply A still has
  `#citations` visible, `document.activeElement` is still the same
  `[data-cite]` button, and Enter inserts `[words](#1)` with the caret after it.
  Then confirm that fold and Escape still close the list.

### 3 · Escape from element search strands focus, and old results stay live

- **Gesture.**
  - *Escape.* In the Comment panel choose Find an element, arrow into the
    results and press Escape.
  - *Stale results.* Open results, fold to Quick, reopen Write, then
    activate a result button you were holding from before.
- **Locations.**
  - `review/live.ts:2713` hides `#chooser` without moving focus.
  - `review/live.ts:672`, `1095`, `2019` and `2031` hide it without retiring the
    picker.
  - `ui/choices.ts` has no disposal and assigns the field's `oninput` and
    `onkeydown`.
  - FEEDBACK §Where to begin already notes that the picker "takes over the
    input on binding".
- **Impact.** Focus falls to the document after Escape. A result button kept
  from an earlier list can still act after its list was dismissed. This
  rejects the boundary check in `references/ui-elements.md` §Challenge the boundary.
- **Status.** A reviewed fix (a disposable picker plus host dismissal points)
  exists in a separate assignment and is not in the working tree. The shared
  `ui/choices.ts` and `review/live.ts` are unchanged at HEAD.
- **Retest.** Run the S1 browser cases recorded with that fix:
  - Escape returns focus to Find an element.
  - A held citation or element button does nothing after fold or a panel change.
  - Tuck and resume keeps the results usable.

### 4 · Refusals that block an action only appear in a transient toast

- **Gesture.** Link mark 2 in the draft, then remove mark 2 from the
  list. Wait five seconds.
- **Locations.**
  - `notify()` (`review/live.ts:207`) writes to `#toast`, which has
    `pointer-events:none` and hides after 3.8 s.
  - Refusals that go only there:
    - `1408` "Remove the link to mark n…"
    - `1401` captions
    - `1363` "Stage the walkthrough first…"
    - `1439` "Select words within a single line…"
    - `1476` "Selection changed…"
    - `1358` and `1404` dictation
- **Impact.** The action does nothing and the reason is gone before many
  people look for it. The SKILL asks "Can I still find an error I missed?",
  and `ui-elements.md` asks to show errors "with a reason and a way back".
  The draft-level status `#saving` already exists and persists.
- **Smallest change.** Send composer-scoped refusals to `#saving`. Make the
  attention state persist until the next edit or successful action. Keep the
  toast for routine confirmations.
- **Retest.** Trigger the remove refusal, wait 5 s, and check that
  `#saving[data-attention]` still holds the reason. It is announced once and
  clears after the link is removed.

### 5 · Send is silently disabled while dictating

- **Gesture.** Start dictation, then press Ctrl/⌘+Enter or point at Send.
- **Location.** `formStatus()` disables Send when `voice.listening`
  (`review/live.ts:504`). The title stays "Post to room" and `#saving` says
  nothing. The keydown handler clicks the disabled button.
- **Impact.** The gesture appears broken. People who type while dictating, as
  REVIEW §North Star encourages ("continue writing while dictating"), get no reason.
- **Smallest change.** While listening, show "Finish dictation to send" in
  `#saving` and the Send title. Alternatively, let Send finish dictation
  gracefully and then submit.
- **Retest.** Listening plus Ctrl+Enter gives a visible, announced reason, and
  the draft is unchanged.

### 6 · The Deselect all pause names consequences that may not apply

- **Gesture.**
  - Link one mark in the draft, with no walkthrough, and choose Deselect all.
  - Repeat with step captions but no links.
- **Location.** `review/room.html:46` has static text: "Links to marks, step
  captions and questions will become plain text". The decision logic is
  correct (`clearSelection()`, `review/live.ts:1354`): it pauses only when
  words would change.
- **Impact.** The new convention asks to "say what survives and what would be
  lost". A fixed sentence listing three losses teaches people to skim the pause
  that the first walkthrough valued.
- **Keep.**
  - Keep selection has initial focus.
  - Escape cancels.
  - Plain marks clear directly.
- **Smallest change.** Build the sentence from counts, for example "1 link
  becomes plain text · your words stay as a whole-design draft".
- **Retest.** With one link and no walk, the dialog names "1 link" and does
  not mention captions or questions. The direct path still shows no dialog.

### 7 · The Live/Staged toggle and its first-use meaning

- **Gesture.** On first use, write a quick note and look at the word beside Send.
- **Location.** `formStatus()` sets the text to "Live" or "Staged", the
  label to "Live · switch to local staging" and `aria-pressed`
  (`review/live.ts:493–497`). The default is Live (`stored('delivery') === 'staged'`).
- **Impact.**
  - Evidence: the accessible name changes and `aria-pressed` flips, so a screen
    reader hears "Staged · switch to live posting, pressed", which is two
    competing signals.
  - Inference: in Quick, the soft "Live" can read as connection status rather
    than "Send posts to everyone on this server". FEEDBACK F2 rejects
    "mistake recording for posting", and F3 rejects a private draft leaving
    the device unexpectedly.
- **Smallest change.** Keep a constant name, such as "Stage privately", and use
  `aria-pressed` for the state. Leave the destination to the Send glyph and
  title.
- **Retest.** The name stays constant while pressed toggles. In the joint
  walkthrough, a first-time reader predicts what Send will do before pressing it.

### 8 · Dictation asks for the disclosure every time

- **Location.** `mic.onclick` toggles `#voice` every time it is pressed while not
  listening (`ui/dictation.ts:251`). The help says the *first* press explains.
- **Impact.** Every start costs two presses. This works against "summon
  detailed controls by keyboard" for frequent users.
- **Smallest change.** Remember the acknowledgement per speech provider. Keep the
  disclosure reachable from Settings.
- **Retest.** The second session starts listening on one press, and the
  disclosure is still available in Voice settings.

### 9 · Quick compose tools stay 30 px on touch

- **Location.** `ui/feedback.css:37` sets `#quick #composeTools button
  {min-height:30px;height:30px}` with no `pointer:coarse` rule. The tray and
  choices do enlarge (`ui/selection.css`, `review/room.css:145`).
- **Impact (inferred).** Fold, Link, Dictate and Send sit about 2 px apart
  at 30 px within a 320 px field on phones.
- **Smallest change.** Under `@media (pointer:coarse)`, use 40 px tools and
  allow the row to wrap before Send moves.
- **Retest.** At 360×640 with touch emulation, every compose tool's hit area
  is at least 40 px, Send stays inside the field and the caret is kept.

### 10 · Dictation is tied to the room's element IDs

- **Location.** `dictation($)` looks up `text`, `mic`, `interim`, `speechMode`,
  `voice`, `startVoice` and `dismissVoice` by fixed ID (`ui/dictation.ts:189–251`).
- **Impact.** A second host (FEEDBACK F4 and L1) has to reproduce the room's
  markup to get speech, which runs against "let callers take any useful
  smaller part".
- **Smallest change.** Accept the field and optional controls as arguments,
  with defaults for the room.
- **Retest.** A synthetic host with differently named elements dictates into
  its own field, and the room tests pass unchanged.

### 11 · A failed link copy silently stops following

- **Location.** The `$('link').onclick` catch sets `following = false`
  and reroutes (`review/live.ts:2651–2656`). The toast only says to copy the
  address.
- **Impact.** The pin may well be intended, so the address names an exact
  revision. But the reader stops following the latest revision without being
  told. Later saves show only "Newer available".
- **Question.** Should the notice say "Pinned this revision so the address is
  exact"?

### 12 · A return walk is held in the whole-design draft

- **Location.** `returnWalk()` writes `responds`, `walk` and a target
  into `draft()` (the new-comment draft, `review/live.ts:1617`).
- **Impact.** It is visible ("Return walk · step n ×"), but Quick Comment
  and Ctrl+Shift+M open that same draft. If the pinned step later changes
  revision, the return walk's target stays on the earlier one.
- **Question.** Should a return walk own a draft keyed by thread and step?
  Retest: start a return walk, fold to Quick, then open Ctrl+Shift+M. The
  composer either shows only whole-design words or clearly resumes the walk.

## What to keep

- **Delivery integrity.** The frozen envelope, a retry with the same ID,
  receipt matching and "Delivery unconfirmed · Retry as …" make uncertain
  delivery legible (`review/live.ts:312`, `404`, `439`).
- **Concurrent tabs.** Conflict detection never overwrites an unsent edit and
  tells the writer to copy it. "Session only" shows when storage fails.
- **Malformed input.** Snapshot validation keeps the previous view on
  malformed or invalid data and says so.
- **Draft persistence.** Drafts persist per thread with caret, direction and
  panel scroll (`rememberCaret`). Quick and panel carry the same words.
- **Deselect all.** The pause appears only when words would change, with
  focus on the safe choice.
- **Dictation.** A human correction wins over a late result (covered by
  `tests/dictation.ts`). Composition stops dictation.
- **Identity.** The name is asked for only at the first live send, inline.
- **Motion.** Motion off and reduced motion are handled in room, feedback,
  history and margin styles. The toolbar journeys in `tests/toolbar.mjs`
  assert settled geometry with and without motion.
- **Escape order.** Escape is layered for source, citations, fold, palette,
  pick and panel. The dialog blocks global keys while open.

## Journeys and coverage

| Journey | Assessed here | Notes |
|---|---|---|
| First use | Partly | #7, #8. The workspace arrow question remains for the joint walkthrough (FEEDBACK). |
| Expert keys | Partly | Escape chain, Ctrl+Shift set and `?` read in source. Modifier remapping not traced. |
| Quick ↔ full | Partly | `writeHere`, `endNote`, `openPanel` and `resumable` read. Palette and surface motion not traced (`ui/palette.ts`, `ui/surface.ts` not read). |
| Dock and split | No | Relied on test descriptions in `tests/toolbar.mjs`. |
| Writing and marking | Yes | #2, #3, #6, #12 |
| Speech and capture | Comment dictation yes (#1, #5, #8, #10). Walkthrough capture (`ui/capture.ts`, `ui/walk-*`) not reviewed. | |
| Review and send | Yes | #4, #5, #7 |
| Recovery | Yes | Receipts, conflicts and snapshots kept |
| Access | Partly | Names and states from source. No screen reader. Forced colours from CSS only. |
| Narrow screens and touch | CSS only | #9. Not rendered. |
| Reuse | Partly | #3, #10 |

## Limits

- No browser, server, room, screen reader or real device was used. Every
  "Impact (inferred)" needs the isolated browser run.
- `review/live.ts` (2878 lines) was read selectively: drafts, delivery,
  note placement, panel, selection, citations, composer, submission, tuck,
  shortcuts and the event stream.
- Not reviewed: walkthrough capture, guide, history, trace, palette and
  surface modules.
- The only synthetic check is the dictation probe. It lives outside the
  repository, reuses the stubs from `tests/dictation.ts` and is not a committed
  test.
- This reflects the working tree on 15 December 2026, which has uncommitted
  changes by others in `review/room.html`, `ui/capture.ts` and
  `ui/walk-editor.css`. `review/live.ts`, `ui/choices.ts` and `ui/dictation.ts`
  match HEAD.

## Second pass · capture, Help, history, palette, dock, motion and composition

This section adds to the first pass and does not revise it. Its coverage
table and limits replace the earlier ones. The evidence rules and limits are
the same, and still no browser was used.

**Modules read for this pass.**
- In full: `ui/palette.ts`, `ui/history.ts` and `ui/feedback.css`.
- In part:
  - `ui/surface.ts`: layout, keyboard, Escape and disposal
  - `ui/guide.ts`: explanations, `cue()`, hosts and targets
  - `ui/capture.ts`: paint, finish, review, suspend and the visibility and unload hooks
  - `ui/shortcuts.ts`: the bindings
  - `review/room.css`: motion, narrow-screen and transparency rules
  - the theme, accent, motion and revision-pair code in `review/live.ts`
- Caller tests were checked by searching `tests/toolbar.mjs`, `tests/live.mjs`,
  `tests/walk-controls.mjs` and `tests/private-voice.mjs`.

### Ranked additions

| # | Finding | Kind | Basis |
|---|---|---|---|
| 13 | Discarding a walkthrough takes one click, with no pause or undo, right beside Review | Gap against the blocking convention | Evidence: source and markup |
| 14 | The control guide never explains the capture bar | Gap | Evidence: source |
| 15 | The two speech paths disagree about unconfirmed words | Inconsistency (strengthens #1) | Evidence: source |
| 16 | A custom accent carries across themes with no contrast check | Gap | Evidence: mechanism. Contrast failure inferred |
| 17 | First use defaults to the dark theme whatever the system preference | Question | Evidence: source |
| 18 | Auto snapshots stop whenever the room tab is hidden | Question | Evidence: source. Workflow impact inferred |
| 19 | Keyboard order in Quick is taken from live geometry, even mid-slide | Risk | Inference |
| 20 | Unavailable revision and dock directions use native `disabled`, which hides their reason from keyboard users | Nit | Evidence: source |

### 13 · Discarding a walkthrough takes one click and offers no way back

- **Gesture.**
  1. Start a walkthrough and mark three steps with captions and speech.
  2. Arrow along the capture bar (End lands on Discard), or aim for
     Review and land one button over.
  3. Activate Discard.
- **Locations.**
  - `ui/capture.ts:536` sets `discard.onclick = () => finish(false)`.
  - `review/room.html:40–41` places `#walkStop` (Review) directly beside
    `#walkCancel`.
  - `pagehide` also discards without asking (`ui/capture.ts:565`). Only
    `beforeunload` asks, and only when there are points or a recording.
- **Tests.** `tests/walk-controls.mjs:196` and `tests/private-voice.mjs:293`
  check only that Discard ends the take. Nothing protects a take with content.
- **Impact.** One press loses every step, caption, aligned word and private
  snapshot. The new convention in `references/ui-elements.md` (§Resuming and
  clearing work) asks for "an inline warning or an easy undo" where work would
  be lost. Deselect all already pauses only when words would change.
- **Smallest change.** Make it conditional, like Deselect all. An empty take
  discards directly. A take with steps or words shows "Discarded · Undo" in
  `#walkStatus` and keeps it in memory until the next take starts. An inline
  confirmation with focus on "Keep" also works.
- **Retest.**
  - Two captioned steps, Discard, Undo: both steps, captions and words come
    back, and focus returns to the bar.
  - An empty take discards immediately.
  - A reload still never restores private audio.

### 14 · The control guide ignores the capture bar

- **Gesture.** Start a walkthrough. Press `?` outside any text field.
- **Locations.**
  - `ui/guide.ts:399` sets `hosts = [root, quick, tray]`.
  - The target selector at `ui/guide.ts:469` and the `explanations` table have
    no `walk*` entries.
  - The capture controls are explained only by `title` attributes and the long
    Help paragraph (`review/room.html`, `#instructions`).
- **Impact.**
  - The most demanding mode is the one without in-place help: mic source,
    Auto snapshots, Point, Next step, Pause, Review and Discard.
  - Titles never appear on touch.
  - This works against "Put instruction in contextual help" and "Make hover
    discoveries available without hover".
- **Smallest change.**
  - Add `#walkCapture` as a guide host.
  - Add state-aware explanations: mic off, listening or waiting; what Pause
    leaves out; that Review stays private; what Discard loses.
- **Retest.** During a take, `?` places a cue on each capture control, and
  Discard's cue names what would be lost. Add this case to
  `tests/walk-controls.mjs`.

### 15 · The two speech paths disagree about unconfirmed words

- **Locations.**
  - Capture keeps a provisional phrase as `unconfirmed` and explains it in
    review: "Dictation ended before these words were confirmed"
    (`ui/capture.ts:137–145` and `298–301`).
  - Comment dictation keeps the same kind of phrase as ordinary text (#1).
- **Impact.** The same speech outcome means different things depending on
  where someone spoke.
- **Smallest change.** Apply the capture rule to `ui/dictation.ts`. That makes
  this a fix for #1 rather than a new mechanism.
- **Retest.** Use #1's probe and check that a notice names the unconfirmed words.

### 16 · A custom accent carries across themes with no contrast check

- **Gesture.** In Settings, choose a dark accent with the light theme, then
  switch to the dark theme.
- **Location.** `tint()` and `accent.oninput` in `review/live.ts` (after
  `paintTheme`) store a single hex value for every theme. According to the
  guide's own text, that accent colours "marks, focus and the active tool".
- **Tests.** `tests/toolbar.mjs:1293` checks only that the swatch matches the
  computed value.
- **Impact (inferred).** Focus rings and marks can drop below a usable
  contrast against `--paper`, which breaks "Make focus obvious independently of
  selection".
- **Smallest change.** Either store an accent per theme, or warn and fall back
  when contrast against `--paper` is under 3:1.
- **Retest.** With `#5145cf` chosen on light, switching to dark keeps the
  focus ring at 3:1 or better, or shows the fallback with a reason.

### 17 · First use defaults to the dark theme whatever the system preference

- **Location.** In `review/live.ts:249–253`, when no theme is stored,
  `palette` becomes `'Dark'`, not `'System'`.
- **Impact.** A first-time reader on a light system sees a dark room.
  This may be intended. If not, change the default to `'System'`.
- **Retest.** With fresh storage and `prefers-color-scheme: light`, the room
  opens with `data-theme=light`.

### 18 · Auto snapshots stop whenever the room tab is hidden

- **Location.** The `visibilitychange` handler (`ui/capture.ts:562`) calls
  `suspend()`, which calls `releaseScreen()` (`ui/capture.ts:547`).
- **Impact (inferred).**
  - If someone chooses another tab in the same window and switches to it, the
    take pauses and the snapshots end.
  - The bar shows "Paused", but only in the room tab they have left.
  - If the intent is to pause whenever the reviewer looks away, that is a
    sound privacy rule. It should be stated at the snapshot choice.
- **Retest (browser).** Choose another tab and switch to it, then return.
  Either the snapshots kept running, or the bar and the snapshot disclosure
  both say capture paused because the room was hidden.

### 19 · Keyboard order in Quick follows live geometry

- **Location.** `tools.onkeydown` in `ui/palette.ts:210` sorts the
  destinations by `getBoundingClientRect()` on every key press.
- **Impact (inferred).** During the opening slide, positions are
  intermediate, so a fast ↑/↓ could visit the controls out of order. The
  toolbar tests run the keyboard journey with motion off (`tests/toolbar.mjs:1050`).
- **Smallest change.** Sort by the settled `--index`, or by DOM order for
  each edge.
- **Retest.** With motion on, press Ctrl+Shift+Space, then ↑ three times
  within 100 ms. The focus order matches the settled order.

### 20 · Unavailable directions hide their reason from keyboard users

- **Locations.**
  - `#older` uses `disabled` at the ends of history (`review/live.ts:1193`).
  - `#dock` uses `disabled` with "Dock unavailable at this size"
    (`ui/surface.ts`, `draw()`).
  - The shared glyph state uses `aria-disabled` (`ui/glyph.ts`, `setIconState`).
- **Impact.** The reason lives in a name nobody can reach by Tab. The guide
  does mark these controls as unavailable when they are visible.
- **Smallest change.** Use `aria-disabled` and an inert handler, to match
  the rest of the room.
- **Retest.** At the first revision, Tab reaches the unavailable direction
  and it announces "Previous revision · unavailable". Activating it does nothing.

### Also worth keeping

- **Palette.**
  - The diagonal path uses the menu's settled edge. Hover only previews and
    never overrides a pinned menu, a keyboard choice or an open composer.
  - A tap releases before the next command.
  - Hover rearms only after the pointer actually leaves the edge
    (`ui/palette.ts`).
- **Design deck.** An incoming save never retargets an open revision list
  unless the occurrence has disappeared. Escape and the reverse arrow
  return to the same card (`ui/history.ts`).
- **Dock.**
  - Escape cancels a drag and restores the earlier layout.
  - A size change cancels a drag that belongs to the old coordinates.
  - Separators expose minimum, maximum and current values in words, with
    Home, End and Enter.
  - `dispose()` releases everything the surface acquired (`ui/surface.ts`).
- **Capture.**
  - Unconfirmed words are kept and labelled.
  - The take pauses when the room tab is hidden.
  - The unload prompt appears only when there is something to lose.
  - The disclosure or failure note stays until acted on
    (`ui/capture.ts` `paint()`).
- **Motion.** Motion off and reduced motion remove transitions and keep the
  final geometry (`review/room.css:346`, `364`). The toolbar tests check the
  settled geometry in both.

### What existing tests miss

- Interrupted comment dictation (#1)
- A live update while Link words is open (#2)
- Focus after Escape in element search (#3)
- Whether a refusal is still findable after the toast (#4)
- The reason Send is disabled while listening (#5)
- The Deselect all wording matching the actual consequences (#6)
- Protection or undo when discarding a take with content (#13)
- Guide cues on the capture bar (#14)
- Accent contrast after a theme change (#16)
- Fresh-storage theme against the system preference (#17)
- Snapshots across tab visibility (#18)
- Keyboard order with motion on (#19)

### Coverage after both passes

| Journey | State | Basis |
|---|---|---|
| First use | Partly | #7, #8, #17. The workspace-arrow question is left to the joint walkthrough. |
| Expert keys | Mostly | Escape chain, shortcut table, palette arrows, design deck, surface keys |
| Quick ↔ full, palette | Mostly, from source | `ui/palette.ts` in full. Motion only from CSS and test descriptions. |
| Dock and split | Partly | Surface keyboard, Escape and disposal read. `ui/split.ts` and the pairing in `review/live.ts` not read. |
| Writing and marking | Yes | #2, #3, #6, #12 |
| Speech and capture | Partly | Comment dictation in full (#1, #5, #8, #10, #15). Capture state, discard and visibility read. `ui/private-voice.ts`, `ui/narration.ts`, `ui/walk-voice.ts` and `ui/walk-editor.ts` not read. |
| Help | Partly | Guide explanations, cues, hosts and targets. Its layout and placement code not read. |
| History | Yes for the Quick pair and design deck | The full Revisions view (`ui/tree.ts`) not read. |
| Review and send | Yes | #4, #5, #7 |
| Recovery | Yes | Receipts, conflicts, snapshots, capture unload |
| Access | Partly | Names, states and disabled patterns from source. No screen reader. |
| Narrow screens and touch | CSS and test descriptions | #9, #14. Toolbar tests run at 390 and 420 px wide. |
| Visual composition | Not assessed | Glyph drawings, spacing, glass over busy designs and both themes need the rendered room. |
| Reuse | Partly | #3, #10. The palette and surface constructors take their elements from a root, which is good for reuse. |

### Remaining limits

- No browser, room, server, screen reader or device was used. Every
  "inferred" impact and every judgement about visual composition or motion
  quality waits for the isolated browser run.
- Not read:
  - `ui/split.ts`, `ui/tree.ts`, `ui/margin.ts`, `ui/collection.ts`
  - `ui/walk-editor.ts`, `ui/walk-voice.ts`, `ui/private-voice.ts`, `ui/narration.ts`
  - the layout half of `ui/guide.ts`
  - most of `review/room.css` beyond the rules cited
- `ui/capture.ts` and `review/room.html` have uncommitted changes by others.
  These findings describe the working tree as of this pass.
- The only executed check is still the synthetic dictation probe from the
  first pass.
