# From a walkthrough to a decision

[Intent](NORTH_STAR.md) · [Model](MODEL.md) · [Capabilities](CAPABILITIES.md) · [Open checks](README.md#current-progress)

Start a joint review with the [half-hour walkthrough](FEEDBACK.md#start-with-half-an-hour-together).
The [two work blocks](FEEDBACK.md) connect the first interruption to a
reusable feedback tool and shared controls.

**Proposed order for the team.** Use one real question throughout. A reviewer
is explaining a principle when the toolbar covers the sentence. Can they
report that obstruction, return to their thought and later see which change
addressed it? A second person should be able to follow the reasoning without
access to private speech or an unrelated conversation.

## First, make the recording legible

The room is the first host. Try [the walkthrough](README.md#capture-a-walkthrough)
before building a separate component gallery. Work in parallel against the
same take, with a narrow phone viewport and a busy chart as well as prose.

| Responsibility | Next handoff | What would disprove it |
|---|---|---|
| Interaction and glyph design | Check Next step, transcript, Point, snapshots and Review in place, in monochrome at rest and with motion interrupted. Use the same action names in Help, key bindings and accessible labels. | A new speaker mistakes silent notes for a live mic, or Review for a post. A tool changes position as the meter appears. |
| Capture and speech | Trace voice activity, partial and final text, target changes and first visible paint on a single take clock. Include silence, fast clicks, a long utterance and two speakers. | The level moves but words disappear, a later phrase overwrites a correction, or a recogniser delay gets attributed to rendering. |
| Frame sampling | Compare a mark with the frame before and after a menu moves. Record the time distance or a gap. Exercise tab changes, mute, pause, cancellation and memory limits. | A private interval reappears in a still, a stale image looks current, or a missing frame loses the text. |
| Independent caller checks | Follow speech through a repeat on one mark, edit an earlier step, stage privately, then publish intentionally. Lose a reply from the server and reopen. | An unconfirmed send looks successful, a retry duplicates a walk or a staged draft leaks into a second browser. |
| Integration | Review the composed room with keyboard, touch, reduced motion, high contrast and assistive technology. Check each outcome against the [shared skill](../.agents/skills/ops-bench-ui/SKILL.md). | A component passes alone but covers the subject, drops focus or disagrees with the posted record. |

### First-time capture check · 14 December

Open on a chart. Speak before pointing, choose one row, keep talking
through a move to another, press Next, then click a link. Type a
correction while speaking. Finish, inspect, stage, reopen and explicitly
send. Use synthetic speech with delayed partial and final messages.
Run once with word times and once without. Record the actual targets,
captions and send count at each transition. These checks remain open.

- [ ] WT01 · I can tell the mic is receiving me. The mic responds to
  input and settles in silence. No alternating listening and waiting
  captions move the controls. Off, paused, permission denied, failed and
  finishing remain distinguishable without motion. Measure the delay
  until the first readable words appear separately from input activity.
  When local narration is unavailable, keep my draft and offer a
  deliberate choice of browser dictation where supported. Before I
  choose it, explain that audio may go to the browser's provider.
  No automatic switch or recording. With neither engine available,
  keep typing and pointing usable and make local setup discoverable.
  *Progress.* Without a port the rail offers browser dictation after a
  disclosure press, keeps provisional words on failure and labels them
  in Review. See the [substitute checks](tests/narration.ts) and
  [browser journey](tests/walk-browser.mjs). Live speech remains open.
  A configured room still has no
  setup or retry guidance beyond the toast.
- [ ] WT02 · I can tell where the next words will go. Before a mark,
  speech has a clear home. A new mark shows its own caption immediately.
  A delayed final cannot erase a typed correction. Keep earlier text
  accessible without making two steps appear to be one. Show uncertain
  assignments for correction. Check that every word appears once.
- [ ] WT03 · I can start another step here and then change subject.
  Show the active step at its subject. A deliberate repeat on the same
  subject survives. Pressing Next and immediately choosing a new target
  must leave no unexplained blank step, duplicate caption or count.
  Reconcile the visible count with the saved walk.
- [ ] WT04 · I can point without following a link. Teach the gesture
  where Point is used. Trial hold-to-point with a visible tap marker.
  Release, Escape or lost focus restores the prior mode. Keep a touch
  and keyboard route. Verify ordinary clicks still reach the design.
- [ ] WT05 · I can gather the captions together and return them to their
  subjects. Name the layout change. Trial a movable transcript with a
  keyboard alternative. Preserve the active step, selection, scroll,
  live words and edits through both moves.
- [ ] WT06 · I can recognise the target by a brief name. A long chart
  label must not turn into a clipped title or repeated measurements.
  Retain the exact citation, accessible detail and existing saved links.
- [ ] WT07 · I can finish without guessing. Use a consistent compact row
  with an explicit Finish action. Finish stops capture, retains late
  words and opens editable review with zero posts. Discard is distinct.
  Staging posts nothing. Only an explicit send can produce a receipt.
- [ ] WT08 · I can include frames without thinking about each shot.
  Offer tab choice at setup. With permission, capture automatically
  through the take. Keep sharing and stop visible without a permanent
  setup button. Declining leaves dictation usable. Check that stopping
  sharing releases the track and private frames stay off the wire.

For each ID record how it was addressed, where, the action tried, the
observed result and remaining gaps. Inspect the composed controls at
desktop and 390 px. An independent reviewer repeats the journey without
coaching. Keep the real speaker's judgement separate from scripted checks.

### Optional voice annotations

If Voicecore can suggest a tone or emotion for a passage, let the
speaker inspect, correct, dismiss or remove the suggestion. Keep it
separate from the words. A suggestion is an interpretation and may be
wrong. Check that dismissal survives a delayed update, removal survives
stage and reopen, and a recipient sees only the annotations the speaker
chose to share. The same reply must work without this capability.

### Decide where a voice setting belongs

| When it takes effect | Control and evidence |
|---|---|
| In the view | Meter visibility, transcript layout and editing position belong to the reader. Changing them should leave recognition running. |
| Next reading | Apply local voice and rate to the next utterance. Test a missing saved voice, cancellation, seek and late word boundaries. Keep playback and dictation independent. |
| Next capture | Trial language, partial-result cadence and end-of-speech sensitivity only when the provider advertises them. Compare time to first useful words, final delay, corrections and lost words on identical audio. Preserve unknown timings. |
| Shared recogniser | Display the active model separately from pending and refused requests. Before enabling changes in a shared room, test two concurrent sessions, a failed load and a mid-phrase switch. Establish which model actually served each session. |
| Service configuration | Keep local endpoints, model files, device and concurrency budgets, journal policy and permissions under operator control. Agree a capability and health response with Voicecore before exposing further settings. |

Start with synthetic audio and an isolated service. Measure time from
audio onset to visible text separately from the service's end-of-speech
notice to final delivery. Compare errors and timing together. Preserve
raw words privately, make speaker and tone corrections reviewable, and
check what the deployed service writes before using sensitive examples.

**First timing test.** Gate a tone at a known sample. Delay a scripted
partial at the sender, then move the same delay to the presenter. Record
message receipt, handling, first accepted text and the next animation
frame separately. A rejected partial cannot count as visible. A scheduled
frame alone cannot establish display latency. Keep window and flush
finals out of the end-of-speech measurement.

Voicecore source at `44425996` sets defaults of 500 ms between partial
attempts, 700 ms for endpoint silence and 12 s for the decoder window
in `src/ears/config.rs`. These are configuration values. At that revision
the hello endpoint setting affects the drain in `ears_serve/route.rs`
while `held.rs` opens the detector from service settings. Verify a changed
decision on identical audio before offering an endpoint control. Ask for
stream-relative sample positions for each decoder buffer and voice event
to remove the need to estimate their origin from receipt time.

## Then follow the same review across the bench

1. **Separate the two discussions.** Implement the [focus trial](MODEL.md#what-are-we-reviewing)
   first against two independent histories. Discovery supplies item, version,
   focus, occurrence and basis. The room restores the selection, scroll and
   unsent answer by those identities. Revoke access while one view is open.
   Check drafts, previews, search, links and counts after reopening. Today
   the room has a shared feed. A visual filter alone cannot isolate it.
2. **Connect the evidence.** Attach the obstruction to a work item and its
   proposed fix. Pin the source, fixture and each attempt separately (B1).
   Let two reviewers disagree and amend their readings (B2). Reopen an
   earlier basis after a retry, a missed event and a permission change
   (B3). Compare the result with a fresh rebuild before showing it.
3. **Test five readings of one record.** In Atlas, move from organisation
   to individual mark through overlapping regions. Open the cited passage
   in Library, move its task between board and Gantt in Work, compare timing
   and errors in Analysis, then rewind Chronicle to before the fix (B4).
   Keep the same selection and basis across layouts (B5). A second route
   cannot create another measurement. A missing observation stays missing.
4. **Prove reuse in another host.** Use the [component contracts](ui/README.md#next-host-trial)
   for a service trace with no page. Bind a root glyph, directional variants,
   typed properties and an authorised action in both hosts. Let Liminal
   supply a trace and try LuaD as a source of declarations. Replay must
   perform zero calls. Require a separate explicit action for dispatch or
   a fork. Reject stale and unauthorised events.
5. **Close the loop deliberately.** Link the original concern, contrasting
   designs, test and decision. Reopen the decision if its cited evidence is
   withdrawn. Use [stewardship](GOVERNANCE.md#stewardship) to propose a
   scoped convention. Keep disagreement and corrections. Only approved
   practice belongs in shared guidance. Evaluate advice on permitted past
   situations before exposing it to a team.

Keep the smallest outstanding caller case in the outcome table and product
availability in the capability index. Change this order when an experiment
exposes a dependency. Record the evidence with the affected subject.
