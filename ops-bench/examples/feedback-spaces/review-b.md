# Review of the feedback tool as it stands

*Independent review · 15 December 2026 · the real room, not the studies*

Measured against the [design skill](../../../.agents/skills/ops-bench-ui/SKILL.md),
its five references, [Workspace](../../WORKSPACE.md), [Review](../../REVIEW.md)
and the [feedback plan](../../FEEDBACK.md).

## Basis

Almost everything here comes from reading source, styles and caller tests
in the working tree. Nothing was run in a browser for this review. Each
finding says which kind of evidence it rests on. A second pass added
browser dictation, failure states, editing, playback, Help and the
cancellation of split and dock gestures.

| Label | Meaning |
|---|---|
| **Read** | The behaviour follows directly from the cited lines. Not seen running. |
| **Observed** | Seen in an isolated offline caller run earlier the same day, on an unchanged copy of the cited code. Evidence is held outside the repository. |
| **Inferred** | Follows from the cited lines plus platform behaviour. Needs a browser to confirm. |

Each finding is also classed as a **gap** (never worked), a **regression**
(worked before) or a **new request**. No regression was established. That
would need history this review did not read.

## Keep

- **Clearing marks pauses only when meaning would be lost.** Plain marks
  clear at once. Linked words, captions or a return walk open a dialog
  whose safe choice has focus (`review/live.ts:1354-1393`,
  `review/room.html:44-49`). This is the persistence convention done well.
  The same action is reachable from the tray and the workspace
  (`ui/selection.ts:61-67`, `review/room.html:104`).
- **A failed send keeps a standing account.** Unconfirmed delivery, a
  conflict, a missing mark and a refused post stay in the composer status
  with an attention style until resolved (`review/live.ts:455-470`). A
  retry reuses the reserved identity (`review/live.ts:2172-2182`).
- **A missing name asks once, in place, with the words intact**
  (`review/live.ts:2160-2165`).
- **Tuck parks focus and returns it**, including to the note field with
  its selection (`review/live.ts:2612-2641`, `2591-2605`).
- **The quick note folds to the control that opened it** by Escape and by
  a pointer control, and caller tests check text, selection and focus on
  each return (`review/live.ts:1009-1019`, `tests/toolbar.mjs:454-456`).
- **Motion off and reduced motion share the settled geometry.** Both
  remove transitions outright (`review/room.css:346-348`, `364`). The one
  `transitionend` listener only repositions a note
  (`review/live.ts:2245-2247`), so no state waits on an animation.
- **Stale late results cannot move the reader.** A send races the room
  snapshot and the slower path is ignored (`review/live.ts:2122-2146`).
- **A shortcut for a design the room lacks no longer pauses playback**
  (`review/live.ts:2727-2734`).

## Findings, most consequential first

### 1. Next step, then a click, leaves a step that is counted and then dropped

- **Gesture.** Start a walkthrough. Click one element. Press Next step.
  Click a different element. Finish.
- **Result.** The strip, the frame numbers and the captions show three
  steps. Review opens with two. Step 2 was an empty repeat of the first
  mark and is discarded without a word.
- **Where.** `ui/capture.ts:77-82` pushes a copy of the last target with
  no text. `ui/capture.ts:71-75` always pushes another for the click.
  `Transcript.result` skips an advanced step that never received words.
  `ui/capture.ts:472-482` paints the count from the raw list.
- **Evidence.** Read. No caller test was found that presses Next and then
  immediately clicks elsewhere, or that compares the visible count with
  the saved walk. `tests/walk-browser.mjs` was not read.
- **Impact.** The speaker's count and the reviewer's record disagree. A
  spoken "on step three" points at nothing.
- **Class.** Gap. The roadmap check WT03 names it.
- **Smallest change.** When a click arrives and the trailing step is an
  advance with no text, no words and no pending phrase, retarget that
  step instead of adding one.
- **Retest.** Repeat the gesture. Visible count before Finish equals the
  number of steps in Review. Then press Next and speak before clicking.
  The repeat step must survive with its words.
- **Related, already recorded.** Late timed words from before the first
  click insert a row at the front and renumber every step mid-take
  (`ui/capture.ts:92`).

### 2. Browser dictation can stop by itself and say nothing

- **Gesture.** In a room without local speech, start a walkthrough,
  accept browser dictation and narrate. Let the browser end recognition,
  as it does after a pause or a provider hiccup. Keep talking.
- **Result.** The strip returns to "Notes · mic off". No notice, no
  standing line. Words spoken afterwards go nowhere. Browser mode has no
  input meter, so the small state label is the only signal.
- **Where.** An end the reviewer did not ask for is treated as a normal
  end (`ui/narration.ts:259`). The host then sets idle and notifies only
  on failure (`ui/capture.ts:595-603`). The level meter is fed by local
  speech alone (`ui/capture.ts:691`). A silent pause that the browser
  reports as `no-speech` becomes "browser dictation failed"
  (`ui/narration.ts:201`), and restarting takes two presses because the
  disclosure is shown again.
- **Evidence.** Read. How often a browser ends a continuous session is
  Inferred. The caller test's recogniser ends only after a requested
  stop (`tests/walk-browser.mjs:48-51`).
- **Impact.** The roadmap's own disproof: the speaker believes they are
  being recorded and the words disappear. Thinking pauses are routine.
- **Class.** Gap in a feature added this week.
- **Smallest change.** Give an unrequested end its own standing line,
  for example "Browser dictation ended · press to continue". Within one
  take, let the next press restart without repeating the disclosure.
  Do not call silence a failure.
- **Retest.** A scripted recogniser ends without a stop. The strip shows
  a reason that stays. One press resumes. Words before the end are
  kept and none after it are lost unnoticed.

### 3. Escape from a search field drops focus, and the next Escape closes the workspace

- **Gesture A.** Open Comment in the workspace. Press Find an element,
  arrow to a result, press Escape. Press Escape again.
- **Result A.** The list closes and focus falls to the page body. The
  second Escape closes the whole workspace.
- **Gesture B.** Open Conversations, type in the search field, press
  Escape.
- **Result B.** The workspace closes at once. The native behaviour of a
  search field, clearing its text, is prevented.
- **Where.** One global ladder handles every Escape
  (`review/live.ts:2698-2718`). The picker branch hides the list and
  moves no focus (`2713`). Nothing in the ladder looks at the focused
  field, and the listener prevents the default for every Escape
  (`2753-2756`).
- **Gesture C.** Focus the divider between two panes, or the Move panel
  handle. Adjust with the arrow keys. Press Escape to back out.
- **Result C.** The adjustment stays and the workspace closes. Neither
  key handler takes Escape unless a pointer drag is in progress
  (`ui/split.ts:50-55`, `84-94`, `ui/surface.ts:461-471`, `499-508`). A
  pointer drag can be cancelled. A keyboard adjustment cannot.
- **Evidence.** A is Observed for the unchanged picker
  (`ui/choices.ts`, same content now) and Read for the current ladder.
  B and C are Read.
- **Impact.** A keyboard reviewer loses their place twice: first the
  focus, then the panel with the draft in view. The reference asks that
  Escape go to the nearest active layer first.
- **Class.** Gap.
- **Smallest change.** In the picker branch, return focus to Find an
  element. Before the panel branch, let a search field with text clear
  and stop there.
- **Retest.** C: Escape on a separator or the handle leaves the panel open.
  A: after one Escape the active element is Find an element
  and the workspace is open. B: one Escape clears the query and keeps
  the panel. A second Escape may then close it. Draft text and caret are
  unchanged throughout.

### 4. The comment mic offers browser speech even where private local speech is configured

- **Gesture.** In a room started with local Voicecore, open Comment and
  press the mic.
- **Result.** The disclosure says the browser may send audio to its
  speech provider, and Start dictation uses the browser recogniser. In
  the same room the walkthrough mic and step captions use the local
  service.
- **Where.** The comment dictation is created with no knowledge of the
  port (`review/live.ts:345`, `ui/dictation.ts:188`, `256`). Only step
  captions are routed locally (`ui/field.ts:105-108`). The walkthrough
  module states the opposite rule for itself: with a port configured,
  never offer another recogniser (`ui/narration.ts:10-12`).
- **Evidence.** Read.
- **Impact.** One mic drawing, three places, two destinations for audio.
  The operator's choice of private speech does not hold in the place
  most people write. It is disclosed and needs a second press, so
  nothing leaves silently. Its failures are also weaker than the
  walkthrough's: a transient toast carrying the raw error code
  (`ui/dictation.ts:295-296`) against a mapped reason that stays.
- **Class.** Gap between two parts of the same tool.
- **Smallest change.** With a port configured, route the comment mic to
  local speech as captions are, or withhold the browser choice there.
  Reuse the walkthrough's reason wording and keep it in the composer.
- **Retest.** With a port set, no control in the room starts browser
  speech. Without one, every mic shows the same disclosure before
  starting. A blocked microphone gives the same sentence in all three
  places and it is still there ten seconds later.

### 5. A failed local mic leaves no trace

- **Gesture.** With local speech configured, start a walkthrough and
  press Start local mic while the service is down or the microphone is
  blocked.
- **Result.** A toast for 3.8 seconds, then "Notes · mic off", which is
  also what a mic that was never started looks like.
- **Where.** The local labels ignore phase and reason
  (`ui/narration.ts:48-51`). The error path only notifies
  (`ui/capture.ts:658-659`). Browser failures, by contrast, keep a
  mapped reason until the reviewer acts.
- **Evidence.** Read.
- **Impact.** The feedback plan says the original first-use mic failure
  still has no established cause. The interface cannot help establish
  it, because permission, service and timeout share one fading sentence.
- **Class.** Gap.
- **Smallest change.** Give local speech the same failed state and
  standing note that browser speech has.
- **Retest.** Refuse the microphone, then stop the service, then let the
  start time out. Three distinguishable lines, each still present after
  the toast has gone, each cleared by the next successful start.

### 6. Refusals live only in a four-second toast

- **Gesture.** With Staged off and dictation running, press the send
  shortcut. Or link words across two lines. Or try to remove a mark that
  a link still cites.
- **Result.** A sentence appears at the foot for 3.8 seconds and fades.
  It cannot be recalled. Pressing the same control again shows the same
  text, which a screen reader may not announce a second time because the
  live region's content did not change.
- **Where.** `review/live.ts:207-212` and `review/room.css:329-333`.
  There are 42 call sites. About half report a refused action, for
  example `759`, `1369`, `1408`, `1439`, `1445`, `1622`, `2150`.
  Read aloud reports a missing local voice the same way and names no
  place to load one (`ui/listen.ts:93`).
  A disabled send returns with no message at all (`2151`), so the send
  shortcut can do nothing without saying why when the note is empty or
  dictation is on.
- **Evidence.** Read. The repeat-announcement point is Inferred.
- **Impact.** The skill asks "Can I still find an error I missed?" Here
  the answer is no for everything except delivery. A reviewer looking at
  the design when the toast passes does not learn why nothing happened.
- **Class.** Gap.
- **Smallest change.** Route refusals that block the current note to the
  composer status line, which already persists and already has an
  attention style. Clear the toast text before setting it. Give a
  disabled send a stated reason.
- **Retest.** Trigger each refusal, look away for ten seconds, look back.
  The reason is still findable beside the control. Trigger it twice with
  a screen reader and hear it twice. Routine success still leaves no
  permanent line.

### 7. Help for the walkthrough cannot be reached during a walkthrough

- **Gesture.** Start a walkthrough. Look for what Listening, Pause or
  Review mean.
- **Result.** The control guide opens over the quick tools but does not
  include the capture strip or the captions beside marks. The written
  explanation sits in Settings, and opening Settings is refused while a
  take is active.
- **Where.** The guide collects targets from the rail, the quick note
  and the tray only (`ui/guide.ts:468-474`). All settings opens the
  panel (`review/live.ts:2518-2521`), which a take refuses
  (`1041-1043`). The capture help is one 524-character paragraph
  (`review/room.html:164`).
- **Evidence.** Read.
- **Impact.** Help is absent exactly where a first-time speaker needs it.
  The skill asks for help at the control, from the keyboard too.
- **Class.** Gap.
- **Smallest change.** Add the strip's controls to the guide's targets
  with one line each. Break the long paragraph into the same lines.
- **Retest.** During a take, `?` names every strip control and the take
  keeps running. The same wording appears in Settings afterwards.

### 8. Marks may vanish in forced colours

- **Gesture.** Turn on a forced colours theme. Select two elements.
- **Result expected from the styles.** The outline around each mark and
  the group boundary are drawn only with `box-shadow` and a translucent
  fill (`review/bridge.js:557-560`). Forced colours removes box shadows
  and replaces backgrounds. No forced-colours rule exists in that style
  block. The numbered pins may remain.
- **Evidence.** Inferred. Needs one look in a browser.
- **Impact.** "Keep each selection identifiable" fails for the readers
  who most need a strong boundary. The room's own chrome does handle
  forced colours (`review/room.css:343-345`, `365-367`), so the gap sits
  exactly at the subject.
- **Class.** Gap.
- **Smallest change.** Add a system-colour `outline` to marks, group and
  focus in the frame overlay under `forced-colors: active`.
- **Retest.** In forced colours a mark, the focused candidate and the
  group boundary are each visible and distinguishable without the pins.

### 9. A restored note with no marks is invisible until Comment is opened

- **Gesture.** Write a comment on the whole design. Do not send. Reload.
- **Result.** The words come back. Nothing at rest says so. The launcher
  name and the Comment badge count only selected marks
  (`review/live.ts:2578-2584`, `1156-1159`).
- **Evidence.** Read.
- **Impact.** The persistence convention asks that restored state be
  obvious. A reviewer can leave the room believing nothing is pending,
  or start a second note elsewhere.
- **Class.** Gap against a convention added this week, so arguably a new
  request.
- **Smallest change.** Let the Comment control carry a quiet "draft"
  state whenever unsent words exist, with a text equivalent on the
  launcher name. Keep the number for marks only.
- **Retest.** After reload with words and no marks, the launcher name
  and the Comment control both say a draft exists. With marks and no
  words the count still reads as a count. After sending, both clear.

### 10. Words the recogniser never confirmed do not survive a reload

- **Gesture.** Narrate with browser dictation. Stop mid-phrase. Finish.
  Reload before sending.
- **Result.** Captions and marks return. The unconfirmed words, any
  unplaced speech and the timing notes are gone.
- **Where.** They are held in memory against the target objects
  (`ui/capture.ts:24`). Review says so inside a closed detail
  (`ui/capture.ts:312`). The reload warning applies only while a take is
  active (`566-568`).
- **Evidence.** Read.
- **Impact.** These are the words most likely to need a second look, and
  they are the only part of the draft that is not kept.
- **Class.** New request under the persistence convention.
- **Smallest change.** Keep unconfirmed and unplaced text with the step
  in the saved draft. Timing and images can stay tab-only.
- **Retest.** Reload in Review. The unconfirmed words are still listed
  under their step, still marked as not confirmed, and still not part
  of any caption.

### 11. The control that ends a walkthrough has three names and drops focus

- **Gesture.** During a take, read the end control by sight, by
  tooltip and by screen reader. Then press it while words are arriving.
- **Result.** It shows "Review", is named "Review steps before sending"
  and its tooltip says "Finish capture and review steps"
  (`review/room.html:40`). Below 880 px the word is hidden and a check
  mark remains (`ui/walk-editor.css:95-96`). On press it becomes
  disabled (`ui/capture.ts:415`), so keyboard focus is lost until the
  last words drain. The mic beside it uses `aria-disabled` to avoid this.
- **Evidence.** Read.
- **Impact.** The roadmap already lists "Review mistaken for a post" as
  the disproof. A check mark alone invites that reading.
- **Class.** Gap. WT07 names it.
- **Smallest change.** One name, Finish, in all three places and in
  Help. Keep the word at narrow widths. Use `aria-disabled` while
  draining.
- **Retest.** A first-time reader predicts the result before pressing.
  After pressing, the active element is still that control until Review
  opens. Zero posts.

### 12. Live or Staged reads as a state on one control and an action on the next

- **Gesture.** Tab to the delivery control. Listen. Tab to send.
- **Result.** The control's text is the current mode and it is also a
  pressed toggle (`review/live.ts:493-499`). Unpressed it reads "Live,
  not pressed". Its tooltip then describes the opposite action. The send
  control beside it carries the real action in its name and icon
  (`505-520`).
- **Evidence.** Read.
- **Impact.** The reference asks that the current action be legible
  before committing. For a first live post the only pause is the request
  for a name, and that happens once.
- **Class.** Gap. The first-use default below is a new request.
- **Smallest change.** Present two named choices with one selected, or
  drop the pressed state and keep the label as the mode. Leave the send
  name as it is.
- **Retest.** With eyes closed, a listener can say where the note will
  go before pressing send, in both modes.

### 13. The tuck strip is a 12 px target

- **Where.** `review/room.css:187` sets its width to the edge gap, which
  defaults to 12 px (`ui/surface.css:5`) and reaches 20 px only in one
  narrow layout (`ui/surface.css:109`).
- **Evidence.** Read for the size. Touch difficulty is Inferred.
- **Impact.** Putting the tools away is the first thing the feedback
  plan asks a reviewer to try. The keyboard route is fine.
- **Class.** Gap.
- **Smallest change.** Extend the hit area inward without moving the
  drawn grip.
- **Retest.** A finger tucks and restores on the first try at each edge.
  A press aimed at the nearest tool still reaches that tool.

### 14. Three shared parts still assume this room

- **Picker.** `ui/choices.ts:26-28` and `35` replace the caller's
  `oninput` and `onkeydown` by assignment. `22` hardcodes "No matching
  elements". `45` takes focus on binding. There is no way to retire a
  list, so a button kept from an older list still acts. The last point
  is Observed: an obsolete result marked an element after a new query,
  after Escape, after a design switch and after returning to quick tools.
- **Quick tools.** `ui/palette.ts:24`, `231` and `319` look up `#quick`
  and `#hide` by the room's own IDs.
- **Saved layout and keys.** `ui/shortcuts.ts:70-71` and
  `ui/surface.ts:152` use fixed storage names, so two hosts on one
  origin share modifier, key choices and dock.
- **Impact.** The feedback plan's F4 and L1 cannot pass as written. A
  message that takes a button and a list inherits element wording and
  loses its own key handling.
- **Class.** Gap for the picker lifetime. The rest are new requests
  against the reuse guidance.
- **Smallest change.** Give the picker listeners instead of property
  handlers, a caller-supplied empty message, optional focus and a
  dispose that retires its buttons. Pass the two external elements and
  the storage prefix in from the host.
- **Retest.** The reference's own challenge: keep an old result, change
  the query, activate the old result. Nothing changes. A valid second
  result still works. Two differently configured instances on one page
  keep separate edges and keys.

### 15. Touch has no route to a control's name

- **Where.** Quick tools are drawings. Their names appear on hover or
  keyboard focus after 280 ms (`review/room.css:104-112`). The control
  guide opens from `?`, from inside Settings or from the workspace
  footer (`review/room.html:82`, `180`).
- **Evidence.** Read for the styles. First-use difficulty is Inferred.
- **Impact.** A first-time reviewer on a tablet must press to find out
  what a control does. The skill asks that hover discoveries be
  available without hover.
- **Class.** Gap.
- **Smallest change.** Show names on the first reveal of the column, or
  on a long press, and let them fade once a control has been used.
- **Retest.** With touch only, a new reader names four of the six
  destinations before pressing any.

## Clear on reading

Each of these was checked along a real caller path and no counterexample
was found. None was run for this review.

- **Browser dictation needs two separate presses.** The first shows where
  audio may go and the note stays in the strip. The second click of a
  double click is not consent (`ui/narration.ts:36-40`). A caller test
  requires the disclosure before starting (`tests/walk-browser.mjs:111`).
- **Late recogniser events change nothing** after an end, failure or
  discard (`ui/narration.ts:118`, `134`, `170`).
- **Unconfirmed words never become a caption.** They stay lighter at
  their step and are listed in Review (`ui/capture.ts:139-145`,
  `298-302`).
- **Browser failures keep a bounded reason** and never echo a raw code
  in the strip (`ui/narration.ts:196-209`).
- **A typed correction outlives late speech in the comment field.** An
  edit that collides with a provisional phrase retires that phrase
  (`ui/dictation.ts:41-51`, `68-73`).
- **Pointer drags cancel cleanly** on Escape, lost capture, window blur
  and touch cancel, for the pane divider and for moving the panel
  (`ui/split.ts:36-55`, `74-82`, `ui/surface.ts:388-401`, `443-445`).
  Caller tests cover Escape during a drag and a cancelled touch
  (`tests/toolbar.mjs:671-673`, `762-769`).
- **Playback keeps its step.** It pauses when the tab is hidden, returns
  to the same step after a visit to quick tools and does not replay a
  settled jump (`review/live.ts:1583-1610`).
- **Reading aloud refuses a voice that is not local**
  (`ui/listen.ts:89-93`).

## Assumptions worth challenging

These need people, not source.

- **One Escape ladder for the whole room.** It is predictable for an
  expert and surprising inside a field. Finding 3 is the sharpest case.
  Try announcing what Escape will close before it closes.
- **Live as the starting mode.** A first-time reviewer's first send
  posts to everyone on the server (`review/live.ts:433`). Staged as the
  first-run default would make publishing a second, deliberate step.
- **The workspace arrow.** The feedback plan already reports that it
  feels backwards. This review did not assess it. The prediction
  exercise in the plan is the right test and no source reading replaces it.
- **Two ways to make the tools disappear.** The launcher closes and the
  strip tucks. Both are restorable. Whether a new reader can say which
  one keeps the panel is unknown.
- **Help inside Settings.** The gear is where a returning user looks for
  preferences. A newcomer looking for "what does this do" may not open it.
- **One mic drawing for every kind of speech.** Finding 4 shows the
  destination depends on which field holds the caret.
- **Consent per press.** Repeating the provider notice on every restart
  protects the first decision and taxes every later one.
- **Speech language.** Dictation follows the browser language
  (`ui/dictation.ts:275`, `ui/capture.ts:573`). Reading aloud follows
  the page language (`ui/listen.ts:91`). A reviewer who dictates in one
  language may hear it read back with a voice for another. Inferred.
- **Combining steps.** The editor can merge a caption into the step
  above (`ui/walk-editor.ts:49-61`). No reverse action was found by
  searching that file. It was not read in full, so this is a question,
  not a finding.

## Coverage and limits

- **Read in full or in the relevant parts:** `review/room.html`,
  `ui/palette.ts`, `ui/choices.ts`, `ui/narration.ts`, `ui/dictation.ts`,
  `ui/split.ts`, `ui/listen.ts`, the cited ranges of `review/live.ts`,
  `ui/capture.ts`, `ui/surface.ts`, `review/room.css`, and the test list
  in the `justfile`.
- **Searched only:** `ui/selection.ts`, `ui/shortcuts.ts`, `ui/field.ts`,
  `ui/walk-editor.ts`, `ui/guide.ts`, `review/bridge.js`,
  `ui/walk-editor.css`, and the caller tests for the gestures above.
- **Not read:** `ui/walk-voice.ts`, `ui/voice-settings.ts`,
  `ui/private-voice.ts` as it now stands, `ui/margin.ts` as it now
  stands, `review/server.mjs`, and the unit tests `tests/narration.ts`
  and `tests/dictation.ts`. Step voices, voice settings, caption layout
  and the server's refusals are outside this review.
- **Not observed at all:** layout at 390 px, enlarged text, both themes,
  contrast, touch, any screen reader, drag gestures, interrupted motion,
  any real recogniser or microphone. Caller tests exist for 390 px in
  Help, capture, browser dictation and one room journey
  (`tests/toolbar.mjs:1261-1278`, `tests/walk-controls.mjs:91-199`,
  `tests/walk-browser.mjs:87-92`, `tests/live.mjs:778`). None was run here.
- **Line numbers** are from the working tree at the time of reading and
  will drift. Function names are given where a range is likely to move.
- **Ranking** weighs damage to the record and loss of place above
  comfort. Findings 2, 8, 13 and 15 could move after one observation each.
