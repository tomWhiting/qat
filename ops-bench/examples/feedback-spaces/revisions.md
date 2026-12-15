# Can I finish the action I started?

15 December 2026 · [Three reviews](README.md) · [Design principles](../../../.agents/skills/ops-bench-ui/SKILL.md) · [Feedback plan](../../FEEDBACK.md)

**Rejected in full on 15 December.** This is the original comparison for
the record. Neither example is a visual or interaction reference. The
existing room is the starting point for [the next pass](revision-c.md).

Open either HTML file directly. Both studies simulate speech, arrivals and
delivery. They use no microphone or live room. The surrounding controls let
you cause interruptions on cue. They are part of the experiment.

## Try the same mistake twice

**[B · Walkthrough](revision-b.html)** · [Design and checks](revision-b.md)

1. Set Width to 390 and Behaviour to **Current, as a control**. Start a
   walkthrough, click **Legend**, then aim at the check that ends capture.
   No mic needed.
2. Press Escape. Predict what the next click will do. Click without moving.
3. Choose **Start again**, select **Proposed seats** and repeat, aiming at
   **Finish**. The click now opens one editable step. Discard is at the
   opposite end. A separate press there after discarding restores the take
   paused, with the mic closed.

The control models the movement observed in the [room at 390 px](review-c.md).
It reproduces Discard arriving under the pointer. The proposal keeps five
places. Pause can become Resume because it reverses the action. A gesture
already underway must finish before the replacement can act.

**[A · Comment](revision-a.html)** · [Design and checks](revision-a.md)

1. Select from the end of “against” backwards through “late” on the line
   above. Open **Link words** with Ctrl+K. Type `tre`. Keep your eyes on
   the filter.
2. Press Alt+4 and Alt+5 to simulate a comment elsewhere and a reply here.
   The list should still offer Trend line. Press Enter. A link cannot cross
   a line break. The reason and a smaller selection are offered in place.
3. Press Escape, then Shift+Right. The selection should shrink by one
   character at the start. Select “trend line” and link it to mark 2.

Here the danger is losing the other end of a gesture. An arrival can leave
the same text highlighted while changing which end moves with the next key.
Both earlier space switchers ([A](a.html), [B](b.html)) restored offsets
2–7 at 390 px but Shift+Right produced 2–8. Without the interruption it
produced 3–7. Keep that negative example for the space-switching work.

## One decision the studies disagree on

In A, dictate, use Alt+1 for an unfinished phrase and press Escape.
Switch to **Room** and inspect what would go out. The note can go ahead
without the phrase. The phrase still names its original note and destination.
In B's Comment example an unresolved phrase blocks Send.

| Choice | What it protects | What could go wrong |
|---|---|---|
| A · Exclude and keep | I can get on with the note. | I may assume the final qualification went with it. |
| B · Resolve first | I see the omission before anyone else sees my words. | I have to handle even a stray sound before continuing. |

**Proposed next trial.** Let private staging keep the phrase beside its
source. Before a public post, show the outgoing words and offer Keep, Drop
or Send without these words only when needed. Try a final phrase that
reverses the meaning of the sentence, then a stray sound. Ask the writer
what the recipient will see before they act. Reject a silent omission or
an accidental inclusion. Neither study implements this combined policy.

## What survived a browser check

Independent checks used disposable Chromium Headless Shell profiles and
the offline files, A `c23407bb8eaa` and B `8815eca88506` (SHA-256 prefixes).
Both main journeys ran at 320 × 568 and 390 × 844 with reduced motion and
at 1280 × 820 with motion enabled. The narrower checks below ran at 390
unless stated. Widths are CSS pixels.

| Interruption | Finding and recheck |
|---|---|
| Peer messages during linking | The first A moved the filter centre from y 530.83 to 606.20. The revision held it at 530.92, retained the query and focus, and restored 16–28 backwards. Shift+Right produced 17–28. The next valid link targeted mark 2. |
| Replaced result | Invoking a detached Gauge result once linked the selected words to mark 1. The revised result did nothing. Removing a still-listed mark gave a reason and kept the words. |
| Stop and delivery | An earlier A still displayed Listening after Escape and later called a simulated post a staged note. Recheck hid Listening and identified the excluded phrase with note 1, simulated post to A. Removing and undoing a private note restored its receipt. |
| Hold Enter on the mic | B ignored two repeats. One fresh press opened simulated speech once. Restoring a discarded take kept three steps with the mic closed. |
| Next, then point or speak | After a whole-page phrase and Route card, Next then Legend gave three steps through Review. In a separate run, speaking after Next claimed that step. The following click made its own step. |
| Pause under the pointer | In B's control the click hit Discard. In the proposal Finish stayed at (270, 586.5) and opened Review. At 320 × 568 the first frame was too tall. The revised Finish stayed reachable at (220, 521). |
| Late words | Finish kept focus while waiting. Provider close moved focus to the review heading unless the writer had moved into Comment. Tentative words remained separate. A full 4,096-character caption survived attempted insertion and the extra words remained available. No posts. |
| Transcript round trip | The caption returned with 2–7 backwards. Shift+Right produced 3–7. |
| Width boundary | The first 390 px window left only 360 px inside the frame. After revision all five controls passed centre-hit checks at 320, 375, 376, 390, 420, 421 and 720 with no horizontal page overflow. Finish gains visible text at 376 inner pixels. |

The authors' separate model checks and deliberately broken cases are in
the two design notes. Browser checks exercised the examples. Product
acceptance still needs the room with its launcher, marks, captions and
tray present. Try a real touch target below 376, enlarged text, forced
colours, assistive speech and a real recogniser interruption. B leaves
Point and snapshot controls out. Test whether people resume speaking
with the mic still closed. The original first-use mic failure remains open.

## What is worth sharing

Start with one reusable rule. Keep the subject of an unfinished action
through a change of view. For a control that means a stable consequence,
for a link the intended mark and selection, for speech its original note.
For [an answer in a message](one-question.md) the same rule protects the
exact question answered. Try that with an inbox and an editor before
requiring either to adopt the other's workspace.
