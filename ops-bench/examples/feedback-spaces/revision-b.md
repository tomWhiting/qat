# Revision B · Five seats for a walkthrough

15 December 2026 · [Worked example](revision-b.html) ·
[Three reviews](README.md) · [Design skill](../../../.agents/skills/ops-bench-ui/SKILL.md) ·
[Feedback plan](../../FEEDBACK.md)

A proposal for the current feedback tool. Nothing here is shipped. The
worked example is one offline file with simulated speech. It contains no
microphone, recogniser, network request or post.

## The proposal in one paragraph

The capture strip gets five seats that keep their place in every state:
**Discard · Mic · Next · Pause · Finish**. Only the occupant of a seat
changes. Two rules follow.

1. **A seat never accepts the gesture that changed what it holds.** A key
   still held down and the second click of a double click are not a new
   decision.
2. **A seat's second occupant is the way back.** Pause becomes Resume.
   Discard becomes Restore. Finish becomes Back to capture.

A second, separate press in the same place reverses the first. It
returns the take, paused and with the mic closed. It does not return a
microphone that was open. A held key or the second click of a double
click does nothing at all, so the first action stands. In no case does
a resting pointer inherit a different consequence.

## Wider gaps: keep, change, defer

IDs refer to reviews [A](review-a.md), [B](review-b.md) and [C](review-c.md).

| Gap | Decision | Reason |
|---|---|---|
| Held Enter accepts the provider notice (C1) | **Change now** | A privacy consequence from one sustained gesture. Worked below. |
| Pause moves Review and Discard (A13, B11, C2) | **Change now** | Destructive action under a stationary pointer. Worked below. |
| Next then click drops a counted step (B1, C3) | **Change now** | The record disagrees with what was shown. Worked below. |
| Discard has no way back (A13) | **Change now** | One press loses the take. Worked below. |
| Speech ends silently; local failure leaves no trace (B2, B5, C11) | **Change now** | The roadmap's own disproof. Worked below. |
| Comment promotes guessed words; mic ignores the local port (A1, A15, B4, C8) | **Change now, same part** | See the Comment recommendation. |
| Help cannot be reached during capture (A14, B7) | **Change now** | One line per seat, in place. Worked below. |
| Caption selection lost across the transcript (C6) | **Change now** | Small and local to `ui/margin.ts`. Worked below. |
| Unconfirmed words lost on reload (B10, C11) | **Change with the above** | They are stored with their step and stay marked. |
| Escape strands focus in pickers; refusals live in a toast (A2–4, B3, B6, C4, C9) | **Change next** | Same standing-line idea applies. Not worked here. |
| Forced colours remove marks (B8, C10) | **Change next** | Needs observation in a real forced-colours mode first. |
| Restored unmarked draft invisible (B9, C12); stale staged receipt (C5) | **Change next** | Small indicators. Independent of capture. |
| Live or Staged wording (A7, B12); two destinations (C7) | **Defer to the joint walkthrough** | A prediction question. Ask before redrawing. |
| Workspace arrow direction; tuck strip size (B13) | **Defer** | Open in the feedback plan. Needs a first-guess test. |
| Shared parts that assume the room (A10, B14, C reuse) | **Defer, but start here** | The speech part below is written for two hosts. |
| **Keep unchanged** | | The fixed launcher, the double-click safeguard, conditional Deselect all, late-result guards, bounded failure wording, clean pointer-drag cancellation, playback keeping its step. |

## The assigned journey

Open [revision-b.html](revision-b.html). Set Width to 390. Each step gives
the gesture, the consequence and what would reject the design.

| # | Gesture | Consequence | Reject if |
|---|---|---|---|
| 1 | **Start walkthrough.** Press the mic seat once. | A standing notice says where audio may go. The mic stays closed. The seat now reads Start browser dictation. | Any microphone or recogniser call. |
| 2 | **Hold Enter** on the mic seat. | Nothing more. Repeated key events are refused and counted under "gestures ignored". | The recogniser starts before the key is released. |
| 3 | Release, **press Enter again.** | The mic opens. The seat shows a waveform and Listening · browser provider. | A deliberate second press, or an assistive click, fails. |
| 4 | **Begin a phrase, Confirm the phrase.** | Words appear dashed while provisional, then solid in the step's caption. | A provisional phrase becomes caption text by itself. |
| 5 | Mark Route card. **Press Next, then click Legend.** | Next opens step 3 as a hollow dashed ring on Route card. The click moves that ring to Legend and fills it. The count never showed more steps than Review will hold. | The count falls, or a settled pin changes number. |
| 6 | **Press Next, Begin a phrase, click Comparison direction, Confirm the phrase.** | Speaking claims the open step, so the click adds a new one. The late words land where they began. | A phrase attaches twice or follows the click. |
| 7 | Rest the pointer on **Finish. Press Escape.** | The take pauses and the mic closes. Finish is still under the pointer, Pause is now Resume in the same place, Discard has not moved. | A resting pointer is over a different action. Repeat with Behaviour set to the control to see it fail. |
| 8 | **Resume.** | Marking resumes. The mic stays closed until the mic seat is pressed. No second notice within this take. | Any control other than the mic seat opens a mic. |
| 9 | **Discard**, then press the same seat. | A standing line says the walkthrough is set aside and how long that lasts. The same seat restores every step, caption and tentative word, paused, mic closed. An empty take closes at once. | A nonempty take is lost in one press, or an empty one asks a question. |
| 10 | Open the mic, Begin a phrase, press **Finish**, then **Provider closes**. | Finish holds its seat and reads Finishing. Then Review opens with every caption editable, the unconfirmed words set under their step with Use these words and Drop. Focus goes to the Review heading unless someone is typing. Nothing is sent. | Late words are lost, or anything is posted. |
| 11 | In Review, press the Finish seat (now **Back to capture**). | The take returns, paused. | The way back opens a mic. |
| 12 | Select part of a caption backwards. Open the **transcript** and return. | The same caption has focus, the same range and the same direction. If the words under the range changed, the caret collapses instead of selecting other words. | Shift with an arrow extends from the wrong end. |
| 13 | Press **?** during a take. | One line per seat for the present state appears above the strip. The take continues. Escape closes Help first, then the transcript, then pauses. | Help covers a seat, pauses the take or needs Settings. |

**Partial and failure.** On the bench, Provider closes while listening
gives "Dictation ended by the browser · words so far are kept · press the
mic to continue". Silence gives "No speech heard · mic closed" and is not
called a failure. Microphone blocked and Provider unreachable give a
bounded reason that stays through other actions until the mic seat is
pressed. The local service fails the same visible way.

### Shape and position

- **Position is meaning.** Discard sits alone at the leading end, set
  apart by space and a dashed outline. Finish is the one filled seat at
  the far end. At 390 px their near edges are more than 100 px apart.
- **Everything else grows upward.** The notice, the count, Help and the
  secondary controls sit above the seat row, which is anchored to the
  bottom edge. Nothing above can move a seat.
- **A hollow dashed ring is an open step.** A filled disc is a settled
  one. A dashed underline is words nobody has confirmed. Each reads in
  still monochrome and in forced colours, and each has a text equivalent.
- **Motion.** Only the drawing inside a seat changes. The standing line
  fades in. Reduced and off use the same geometry immediately.
- **Narrow and keyboard.** Seats are 40 px at 390 and 36 px at 320.
  Finish is wider and carries its name from 376 px up. At 320 it is the
  check alone, named by tooltip, Help and its accessible name. Every
  seat is a tab stop and left and right arrows move between them. An inert
  seat stays focusable and says it is waiting, so focus never falls to the
  page.

### Privacy

A mic opens only from a mic seat, after the notice, on a fresh press.
Pause, Resume, Restore, Back, reload and a return to the tab never open
one. Consent lasts for one take and is not stored. A discarded take is
kept in memory only and is not written to storage. Unconfirmed words
stay private and apart until used or dropped.

## Recommendation for Comment

Use the same speech part in the composer, with the host supplying where
words go.

1. **One rule for the engine.** With a local port configured, the comment
   mic uses it. Without one, it shows the same provider notice before a
   second, fresh press. The mic label names its destination before it opens.
2. **Tentative words stay apart.** Escape, fold or an interruption leaves
   an unconfirmed phrase as a dashed run under the field with Use these
   words and Drop. It never becomes draft text by itself.
3. **Send says why it waits.** "Stop dictation to send" or "Keep or drop
   the tentative words first", beside the button, for as long as it applies.
4. **Failures stand.** The same bounded reason sits under the field until
   the next press. No raw error code and no toast.
5. **One mic at a time.** A second mic is refused with the reason.

The lower part of the worked example shows this with the same model.

## Where the change would land

| Change | Present source |
|---|---|
| Refuse repeated keys on a seat | `ui/capture.ts` mic handler, `ui/narration.ts:36-40` |
| Fixed seats; Discard first | `review/room.html:28-43`, `ui/walk-editor.css:3-25`, the `hidden` assignments in `paint()` in `ui/capture.ts` |
| Open step takes the next mark | `mark()` and `next()` at `ui/capture.ts:71-82`, `result()` |
| Set aside and restore | `finish(false)` and `discard.onclick` in `ui/capture.ts` |
| Unrequested end; local failed state | `ui/narration.ts:48-51`, `259`, `ui/capture.ts:595-603`, `658-659` |
| Resume leaves the mic closed | `pause.onclick` in `ui/capture.ts` |
| Remember range and direction | `open.onclick` in `ui/margin.ts` |
| Help lines for the strip | target list in `ui/guide.ts` |
| Comment uses the same part | `review/live.ts:345`, `ui/dictation.ts` |

**Reuse.** The model in the worked example knows nothing of the room: no
element IDs, storage, shortcuts or wording beyond its own labels. A host
supplies the subject of a mark, the speech source and what to do with the
result. The walkthrough and the comment are two callers of it in one page.
A second application remains untried.

## Self-review

| Principle or convention | Where it holds | Where it is weak |
|---|---|---|
| Give the work the screen | One 40 px row at rest. Notices appear only while something waits. | The disclosure wraps to four lines at 390. |
| Keep the full depth within reach | Help in place by `?`. Transcript and Review one press away. | Snapshots and Point are not drawn in the example. |
| Make beauty useful | Space separates consequence classes. One filled seat marks the way forward. | Not yet seen beside the real launcher and tray. |
| Let the picture carry information | Ring, disc and dashed underline. The mic seat becomes a waveform. | The waveform is static. No level data in a simulation. |
| Let actions follow context | A changed seat refuses the gesture that changed it. | The double-click window is a 600 ms guess. |
| Show where things go | Restore sits where Discard was. Back sits where Finish was. | No travelling motion. The claim rests on position alone. |
| Protect attention and edits | Captions, tentative words, range and direction return. Focus stays on the seat. | Selection return is untested on touch keyboards. |
| Remember useful work, easy to clear | The take survives a reload paused. Start again clears only it, with a confirmation that names the count. | A discarded take is deliberately not stored. |
| Block only when a decision must come first | Nothing is modal. Discard uses undo. Only clearing a reviewed draft asks. | The comment's Send waits on tentative words, which is a soft block. |

### Counterexamples tried against this design

1. **A lost key-up.** The first draft armed consent only after the key was
   released. Holding Enter and switching windows would lose the release,
   and a deliberate second press would then fail. *Revised:* the seat
   refuses auto-repeat only. A new key-down is a new press. No key-up is
   needed, and an assistive click with no key events still works.
2. **A habitual double click on Discard.** If the second occupant is the
   way back, a double click would discard and silently restore. *Revised:*
   the second click of a double click on a seat that just changed is
   refused. The take stays set aside with its line showing.
3. **A silent repeat.** Someone presses Next to repeat a subject with no
   words, then clicks elsewhere. The open step moves, so the repeat is not
   recorded. This matches today's Review, which drops it later. The
   difference is that it was never counted. *Not revised.* If a wordless
   repeat matters, typing a caption or taking a snapshot should settle it.
4. **Resume after local speech.** Today Resume reopens a local mic. Here it
   does not. A frequent local speaker pays one more press per pause.
   *Kept, and listed as a decision*, because "what opened the mic" then
   has one answer.

## Evidence

**Observed, offline, by the author of this revision.** Node 26.13.1,
script extracted from the page.

- Syntax check passed. A type-checker pass over the script reported no
  undefined names. No external reference appears in the file.
- Twelve groups of synthetic checks passed against the model, each with
  the present behaviour as a negative control where one exists:

| Check | Proposed | Control |
|---|---|---|
| Held key and double click at the notice | 0 opens; a fresh press and an assistive click open | Opens on the repeated key |
| Next then click; Next, speak, then click | Count shown equals count reviewed; numbers stay | Shows 3, keeps 2, renumbers |
| 2,916 stationary-pointer probes at 320, 390, 720 | No seat inherits another action | 87 wrong inheritances, including Finish to Discard and Pause to Finish at 390 |
| Discard and restore | Identical steps return, paused, mic closed | Nothing kept |
| 40,000 random events | 110 opens, all from a fresh mic press in live capture; 0 posts | 92 opens on a repeated gesture |
| Selection 2–7 backward | Returns backward; Shift+Right gives 3–7 | Caret at 12; a lost direction gives 2–8 |
| Words arriving at a 4,096-character caption | Wait beside it; Use is refused until there is room | None. The first draft of this study cut them silently |

  Also covered: late final during Finish, unrequested end, silence,
  blocked microphone, local failure, Help leaving the take unchanged, the
  Escape order, reload, malformed stored records, and the comment's Send.

**Reported by the integrator from an isolated browser**, at 390 px with
reduced motion: real Enter repeat with no open until the second press,
Next then mark, stationary pause, discard and restore, three steps into
Review, and the Review focus handoff after late words while another
field was being edited, the refusal at a full caption, and the same
pixel under the control layout. That pass found two layout faults, since
corrected and not seen again in a browser: the page frame was taller
than a 320 × 568 window, and two secondary controls stayed visible in
Review because a display rule overrode `hidden`. Finish gained its
visible name at the same time.

**Untested.** Any real recogniser, microphone, provider or local service.
Touch, including whether a double tap reports a click count. A screen
reader. Forced colours, enlarged text, both themes and contrast. The
proposal inside the real room beside the launcher, tray and captions.
The control layout is a packing model of the mechanism and is not the
room's stylesheet; the real overlap is C2's observation. Whether moving
a focused field keeps its selection direction in every browser.

**Frame width in the study.** The seat model reads the frame's inner
width. Finish is named when that is 376 px or more. From the stylesheet:

| Window | Rule | Frame inner width | Finish |
|---|---|---|---|
| 320 | Edge to edge, no side border | 320 | Check alone |
| 375 | Edge to edge | 375 | Check alone |
| 376–389 | Edge to edge | Same as the window | Named |
| 390–420 | Edge to edge, capped by the chosen 390 | 390 | Named |
| 421 and wider | 14 px page padding each side, 1 px border each side | 390 − 2 = 388 | Named |

At 421 the space beside the frame is 421 − 28 = 393, which already holds
the 390 px frame, so no window width falls between the two rules.
Choosing 320 or 720 on the bench sets the frame width directly, less the
2 px of border above 420. This arithmetic is read from the CSS. The
edge-to-edge rule itself has not been seen in a browser by the author.

**Limits of the study itself.** A caption holds 4,096 characters. Words
that do not fit wait beside it under "No room in this caption" and are
never cut. That line also says "Not confirmed" once room exists, even
for words the recogniser had confirmed. A simulated phrase is cut at 400
characters, which the bench never produces. A stored record keeps the
newest 64 unconfirmed phrases per step.

## Remaining decisions

1. Should Resume reopen a local mic, as now, or leave every open to the
   mic seat?
2. Should consent last one take, as proposed, or be asked on every start?
3. How long may a discarded take wait: until the next take or leaving, as
   proposed, or a fixed time?
4. Are 36 px seats acceptable at 320, or should the secondary row take
   Next at that width?
5. Should Comment block Send on tentative words, or send with them
   visibly excluded?
6. Where do Auto snapshots and Point sit: the secondary row, as assumed,
   or a sixth seat?
