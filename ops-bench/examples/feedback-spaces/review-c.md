# C · What happens between two actions?

15 December 2026 · [Design principles](../../../.agents/skills/ops-bench-ui/SKILL.md) ·
[Compare the three reviews](README.md)

The question for this pass was whether a person can start an action, get
interrupted and carry on with the same intention. A settled screenshot or a
successful send can conceal a different action, subject or wording.

## First pass through the room

The observations below come from the working room in disposable browsers.
Proposed changes and rejection checks follow each observation. Locations are
relative to ops-bench at the time of review.

### C1 · Holding Enter accepts the speech disclosure

In a room with browser dictation available and no local speech port, start
Walkthrough. The mic control has focus. Send Enter down, a single repeated
Enter down, then Enter up. On the first down the provider disclosure appeared
and the recogniser had no calls. On the repeat the test recogniser received
construction and start **before key-up**. Both trusted button clicks had
detail 0. Two separate Enter presses also worked.

[narration.ts](../../ui/narration.ts) lines 31–40 filters pointer click
counts. [capture.ts](../../ui/capture.ts) lines 614–636 advances the
disclosure. A second event is insufficient evidence of a second decision.
Require a distinct activation. Keep keyboard and assistive activation usable.
Reject if holding the key calls the recogniser at all, or if a deliberate
second press fails. Keep the existing double-click check. The fake recogniser
establishes a start request only. No audio was captured.

### C2 · Pause puts Discard under a stationary pointer

At 390 × 844 with a spoken test phrase, aim at the centre of Review
(260.125, 810.625 CSS pixels). Press Escape to pause. The hit at the same
coordinates became Discard. A single click there ended the take with no
review draft, question or undo. In a separate take, click Pause at
(226.375, 810.625) and press again in place. Review opened instead of
resuming. At 320 × 844 and 1100 × 720 the old Pause centre missed the strip
after pausing. The destructive overlap was observed at 390.

[capture.ts](../../ui/capture.ts) lines 396–415 and 535–552 hides mic and
screen actions while [walk-editor.css](../../ui/walk-editor.css) lines 3–25,
94–104 and 150–155 reflow the strip. Reserve stable places for Pause/Resume
and Finish across listening, pause, failure and draining. Keep Discard out
of those places throughout the transition. Offer recovery for a nonempty
take. An empty take can close immediately. Check hit targets at the original
coordinates with motion on and off, including while the final words arrive.
A smooth slide alone would leave the same risk.

### C3 · The third pin becomes the second step

Speak “Review before routing” before marking, press Next step and click
Comparison direction in A. The status counted three and the new pin read 3.
The second row repeated the prior target with no words. Review retained two
steps, moving Comparison direction to 2.

[capture.ts](../../ui/capture.ts) lines 71–83, 250–259, 390–394 and 472–482.
Allow a fresh empty advance to take the next clicked subject. Preserve an
intentional repeat when the person speaks, types or has words pending there.
Exercise both orders with a late final. Reject renumbering of settled steps
or a phrase attached twice.

### C4 · Escape and a refused link both lose the writer

In Comment on A, Find an element, type `nstd`, arrow to the nested result,
then Escape. Focus became BODY. Tab landed on the panel walkthrough button.
Return focus to Find an element. In Conversations, Escape with “A phrase”
in the search box closed the workspace and reopening retained the filter.
Decide whether the first Escape there should clear or leave the field.

With a mark, select offsets 7–13 in “Change [here] and here” and try to
link the bracketed text. The refusal preserved text and range, closed the
picker and left focus on BODY. Tab moved to the revision control. The
reason disappears after 3.8 seconds. Return focus to the selected words,
keep a specific correction beside them until resolved, and let the writer
retry without reselecting. See [live.ts](../../review/live.ts) lines
207–212, 1430–1452, 1472–1479 and 2698–2718.

### C5 · A private note can disappear under a success message

Stage one note privately. Remove its only copy. The list emptied while
the composer still read “Staged privately · not posted” with a time. Reload
confirmed the absence. The receipt describes an earlier event accurately,
but no longer answers “where is my note?” Offer scoped Undo and update the
status when that particular note is removed. Check removing an older note
while a newer one remains. See [collection.ts](../../ui/collection.ts)
lines 268–280 and [live.ts](../../review/live.ts) lines 394, 481 and 1484–1491.

Keep the different treatment for Deselect all. With linked words the
confirmation focused Keep selection and Escape returned to the clear button.
This is a useful test of when exclusive attention earns its cost.

### C6 · Caption text survives a view switch but the selection does not

Select offsets 2–7 backwards in “First phrase” beside a mark. Switch to
the transcript and back. The hidden field still held 2–7 backwards. Reopen
it and the range collapsed to 12–12. [margin.ts](../../ui/margin.ts) lines
46–55, 135–141 and 163 place the caret at the end. Remember the range and
direction per caption. Check a second caption and a late correction while
the first is closed. The restored range must belong to the right words.

### C7 · Two accurate destinations compete

Start an unmarked draft on A and switch to B with the design shortcut.
Full kept “Whole design A” above the editor while the lower edge near
Live showed B v1. Quick said “Draft for A · v1”. Staging saved to A correctly.
See [live.ts](../../review/live.ts) lines 468–476. Ask someone to predict the
destination before explaining. Try showing the destination alongside the
action only when subject and viewport differ. Preserve the return to A.
This is a comprehension question, with no observed misdelivery.

## Challenges prompted by the other reviews

These follow-ups used separate browser observations. They are cross-checks
of the other reviewers’ leads and should count once.

| Observation | Consequence and next check |
|---|---|
| **C8 · Unconfirmed words.** Start a comment with “Check ”, dictate a provisional “the blue label”, then Escape. The provisional label disappeared, Send became available and a late correction was ignored. Explicit Send produced the scratch-room receipt “Check the blue label”. [dictation.ts](../../ui/dictation.ts) lines 227–242, 284–296. | Nothing was posted automatically. The author lost the distinction between confirmed and guessed text. Keep the fragment identifiable through fold and restore. Require a choice to keep, edit or drop it before posting. Preserve typed corrections against a late final. |
| **C9 · An unrelated arrival closes a picker.** In a marked reply select “Here”, open Link words and type `nstd`. A second browser adds an unrelated comment. Focus changed from the filter to BODY and the picker closed. Query, draft and selection offsets survived. [live.ts](../../review/live.ts) lines 520 and 2865–2869. | Refresh the changed conversation without rebuilding an active picker. Retest both an unrelated arrival and removal of the actual target. Refuse the invalid link and leave focus with the writer. |
| **C10 · Selection in forced colours.** With Nested selected, hover Flat while picking. In Chromium forced-colours emulation both outlines disappeared. The numeral and tray survived. [bridge.js](../../review/bridge.js) lines 556–575. | Give hover and selection different visible strokes using system colours. Retest the union of two marks separately. The group boundary was not exercised in this probe. |
| **C11 · Speech can end without an explanation.** An unsolicited browser end after a final returned to “Notes · mic off” with no warning. An injected failure instead kept a reason. In another take after interruption, unconfirmed words remained in Review details and disappeared on reload. [narration.ts](../../ui/narration.ts) line 259 and [capture.ts](../../ui/capture.ts) lines 24, 312 and 595–604. | Distinguish an unrequested stop from an intentional one and give a retry route. Explain the lifetime of temporary speech before leaving. Keep unconfirmed audio-derived text private unless deliberately accepted. The original microphone incident remains unexplained. |
| **C12 · A restored draft can be invisible.** After reload an unmarked draft returned when opened. At rest the launcher and Comment gave no indication it existed. [live.ts](../../review/live.ts) lines 1156–1159 and 2578–2584. | Try a small draft indicator with a nonvisual equivalent. Keep it distinct from the count of selected elements and clear it with the draft. |

## Visual judgement and reuse

- **Keep the work visible.** At 390 px the compact editor left the design
  readable around it. A mark resembling an X from the page showed through
  near the controls. Try slightly more local separation behind active
  glyphs on busy content before adding a larger panel. Full used nearly the
  entire width and left a long visual gap between subject and delivery.
- **Keep depth reachable.** The five Settings help topics passed centre-hit
  checks at desktop and narrow widths. At 320 px the fifth design key
  wrapped alone. Judge grouping and readable backgrounds at rest and
  during resize separately. Centre hits alone say little about comfort.
- **Keep the family recognisable.** Retain the clock rim, directional
  variants and the fixed launcher. Ask for a prediction of Open workspace
  and Return to quick tools on each edge before showing the labels. A
  rotation test cannot answer that question. Give Finish one name by
  sight, tooltip, keyboard and Help, including at icon-only widths.
- **Share behaviour with its drawing.** [glyph.ts](../../ui/glyph.ts)
  separates an action from its drawing. [choices.ts](../../ui/choices.ts)
  still supplies element wording, assigns host event properties and moves
  focus. [palette.ts](../../ui/palette.ts) knows room controls. Prove reuse
  with a second host that supplies names, storage, destinations and cleanup.
  A closed list must retire its old actions even after a new list opens.

## Evidence boundary

Working tree on 5b0d71a including ongoing browser speech changes. Node
26.13.1, Chromium Headless Shell 1248, disposable profiles, copied designs,
temporary loopback rooms and synthetic inputs. The six existing drivers
[toolbar](../../tests/toolbar.mjs), [walk-browser](../../tests/walk-browser.mjs),
[walk-controls](../../tests/walk-controls.mjs), [private-voice](../../tests/private-voice.mjs),
[room-delivery](../../tests/room-delivery.mjs) and [live](../../tests/live.mjs)
each exited 0 with their existing deadlines. Run each separately with
`node ops-bench/tests/<name>.mjs "$CHROMIUM"`. Keep the duplicate-save,
focus, interrupted motion, keyboard, delivery conflict and retry checks.

The observations above extend those journeys in scratch probes. They do
not constitute permanent regression tests. The initial wrapper failed on
a reserved shell variable after logging observations. Two initial peer
setups failed on script scope before the corrected two-browser run.
No conclusion here depends on those setup errors. No real device, voice
provider, personal room, physical touch, enlarged text or screen reader
was tested. No measured contrast or release claim. The earlier intermittent
revision-focus stall remains separate and unexplained.
