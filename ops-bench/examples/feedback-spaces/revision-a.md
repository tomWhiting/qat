# Revision A · Keep the writer’s words through interruptions

15 December 2026 · [Worked example](revision-a.html) · [Reviews compared](README.md) ·
[Design skill](../../../.agents/skills/ops-bench-ui/SKILL.md)

This proposes changes to the current comment composer and capture strip.
It responds to [A](review-a.md), [B](review-b.md) and [C](review-c.md). The
worked example is a standalone offline page. Speech, peers and a second
tab are simulated. Nothing is sent. None of this is shipped behaviour.

## One sentence of intent

Whatever arrives while you write, your words, selection, list and focus
stay where you left them. Text the recogniser never confirmed reaches a
note only when you choose it. A refusal or removal can be found and
reversed where it happened.

## Wider gaps · keep, change, defer

| Gap (review refs) | Decision | Reason |
|---|---|---|
| Linking · A2–3, B3, C4, C9 | **Change**, deep below | A failure here loses selection and focus. Lines `review/live.ts` 520 and 2865–2869 close the list on any reply. |
| Speech · A1, A15, B2, C8, C11 | **Change**, deep below | `ui/dictation.ts` `stop()` calls `finish()`, which saves, then `abort()`. Escape turns a guess into draft text. |
| Refusals in a 3.8 s toast · A4, B6, C4 | **Change** | Refusals that block the current note become a standing line beside it (`formStatus` already persists). The toast remains for incidental news. |
| Staged removal · C5 | **Change** | Undo in place. The receipt then describes the current state, not an earlier event. |
| Capture strip moves under a still pointer · A13, B11, C2 | **Change**, recommendation below | It is the clearest destructive risk and an inexpensive layout fix. |
| Held-key consent · C1 | **Change**, not drawn | Require a separate keyup→keydown activation. The existing double-click guard stays. This is an input rule, not layout. |
| Deselect all, conditional pause · A keep, B keep, C5 | **Keep** | This is the model for justified blocking. The example reuses it for Clear → Marks. |
| Delivery retry, reserved identity, name asked in place · B keep | **Keep** | Unchanged. The example’s Send follows delivery and keeps its label in sight. |
| Live/Staged toggle · A7, B12 | **Change** lightly | Use two named choices with one selected. Staged is the first-run default. Send says “Stage on A” or “Post to A”. |
| A draft while viewing B · C7 | **Change** lightly | Show the destination beside the action only when subject and view differ. |
| Restored draft invisible at rest · B9, C12 | **Defer** to the launcher work | It needs a launcher glyph decision. The example’s destination line is the in-composer half. |
| Next step then click · B1, C3 | **Defer** | This belongs to the capture model, separate from this scenario. B’s smallest change stands. |
| Unrequested recogniser end · B2, C11 | **Change**, partly drawn | A standing line says the browser ended dictation and how to continue. Held words appear as for Escape. |
| Comment mic ignores the local port · B4 | **Defer**, decision needed | Destination routing is a product choice. The composer should name the speech destination either way. |
| Forced-colour marks · B8, C10 | **Change**, small | Use a system-colour outline with a dashed variant for removed marks. The example adds a `forced-colors` rule. Unverified. |
| Picker reuse · B14, FEEDBACK F4/L1 | **Change**, interface only | Use a generation per opened list, listeners instead of property handlers, host wording and focus by request. See *Reuse*. |
| Accent contrast, dark default, motion during arrow order · A16, A17, A19 | **Defer** | Each needs a measurement or a browser observation first. |

## The scenario in detail

The journey in the example replays deterministically. Each step can be
reached by pressing its title.

| # | Gesture | Consequence | Shape and position |
|---|---|---|---|
| 1 | Select **late⏎against**, Ctrl+K | The list opens under the field and quotes the selection, with ⏎ visible. Focus moves to its filter. | The list grows from the Link words button. Its width matches the composer, so the words above stay visible. |
| 2 | Type **tre**. A comment lands on B. A reply lands in this thread. | The list, query, selection range and focus are unchanged. B adds “Elsewhere · 1 new”. The reply appears in the thread above. | The thread scrolls only if it was already at its tail. The composer does not move. |
| 3 | Enter on **2 · Trend line** | Refused **inside the list**: “Links stay within one line.” One fix is offered: **Link “late” only**. | The reason sits under the options, in warning colour with words. It stays until something changes. |
| 4 | Esc | The list closes. Focus returns to the field with the **same range and direction**. A standing line says “Not linked · the words crossed a line · Ctrl+K to try again”, with Dismiss. | The standing line sits under the field, where Send’s reason will also appear. |
| 5 | Select **trend line**, Ctrl+K, type 2, Enter | Linked. The standing line clears. The caret sits after the link. Undo is offered for the link. | |
| 6 | Dictate “and the export button hides”, Esc mid-phrase | The unconfirmed phrase is **held apart** as “Not confirmed · not in the note · never sent unless kept”, with Keep in note and Drop. The note text is byte-identical. A late final is ignored. | While listening, provisional words show on a line under the field with a dotted underline, never inside the text. |
| 7 | View **B** | “Draft for A” gains the chip **viewing B**. Send reads **Stage on A**. | The chip appears only when subject and view differ. |
| 8 | **Keep in note** | The words are inserted where they were spoken. The anchor follows earlier edits. Undo is available. | This deliberate acceptance is separate from stopping speech. |
| 9 | Clear… → **Marks**, then Esc | Clear offers three scopes with counts: Words, Marks (n · linked), Held speech. Marks with links pause **inline** with **Keep marks** focused. Esc keeps everything and returns to Clear. | Not modal. The rest of the composer stays usable. |
| 10 | Open **What would go out**, Stage on A | The preview shows the exact body, each link as “words → A · 2 Trend line”, plain marks, and “Not included: …” for held or provisional speech. Staging is private. | A disclosure under the tools. It is the same function the send path would use. |
| 11 | **Remove** staged note 1, then **Undo** | The row becomes “Removed note 1 · …  Undo” **in place** with focus on Undo. The receipt changes to “Removed staged note 1 · 0 left”. Notes keep a stable number in lists, receipts and held-word labels, so removals do not renumber them. Undo restores it at the same index and returns focus to its Remove button. | No toast. |

Also try these in the example: **Other tab removes mark 2** while the
list is open, then **Browser ends dictation**.

- **Other tab removes mark 2.** The option is struck through. Choosing it
  is refused in the list. If words already link to mark 2, Send refuses
  with “Mark 2 is missing” and offers **Unlink words to 2**. Undo can
  reverse the unlink.
- **Browser ends dictation.** The standing line says “The browser ended
  dictation · press Dictate to continue”.

### Reversals

| Action | Reverse |
|---|---|
| Open the list | Esc or Ctrl+K again. Focus and range are restored. |
| A refusal | Esc keeps the selection. The fix is one press. Retrying needs no reselection. |
| Link | Undo |
| Keep held words | Undo |
| Drop held words | Undo |
| Clear words, marks or held speech | Undo, with the scope named in the label |
| Clear linked marks | Pause first, then Undo |
| Remove a staged note | Undo in place |
| Stop speech | Nothing is lost. Held words wait. |

There is one undo slot, and it names its action. A multi-level history
is deferred.

### Keyboard, narrow and motion

- **Keyboard path:**
  - Ctrl+K opens and closes the list from the field.
  - ↑ ↓ choose through `aria-activedescendant`, so focus never leaves the filter.
  - Enter links. Esc goes back one layer: confirm, list, Clear menu,
    listening, then the room’s fold.
  - Every action in the journey works without a pointer.
- **Narrow:**
  - The 390 px toggle stacks the panes.
  - The list stays full width under the field, so the quoted words and
    options don’t cover the selection.
  - Coarse pointers get 44 px controls.
- **Motion:**
  - With System motion, the list scales from the Link words button over
    160 ms.
  - Reduced and Off both remove the motion entirely. Its position, focus
    and destination are the same as with motion on.
  - No state waits on an animation.

### Privacy

Unconfirmed speech is private by default.

- It is never in the text, the preview body, a staged note or a post
  unless it is kept explicitly.
- The preview lists what is held back.
- In the example, held words exist only in memory, matching walkthrough
  capture today. Whether they should survive a reload is a decision below.

Nothing in the example touches storage, network or microphone.

## Capture strip recommendation

**Evidence.** In C2, at 390 px, a pointer aimed at Review sat over
Discard after a pause, and a pointer aimed at Pause sat over Review. The
mechanism is in the current source:

- `ui/walk-editor.css` at ≤680 px anchors the strip left with a 1 px gap.
- `ui/capture.ts` hides the mic while the take is paused or finishing,
  and hides the screen button when it is unavailable.
- Every control to the right of the mic then shifts left by one place.

The example models this order and geometry. At 390 and 320 px the model
reproduces Review→Discard and Pause→Review. The model is not a measurement.

**Proposal:**

1. **Fixed places.** `Discard · 16 px gap · status · mic · Next · Pause/Resume · Finish · ⋯`.
   - Nothing is hidden by state. Unavailable controls are shown as
     unavailable and keep their place.
   - Screen, Transcript and Point move into ⋯ at all widths. This keeps
     the row narrow enough for 320 px without wrapping.
2. **Discard at the start, apart from Finish.**
   - An empty take closes at once.
   - A nonempty take becomes “Take discarded · Undo” in the status place
     until the next deliberate action. It keeps no timer shorter than a
     reading.
   - Leaving the page with a nonempty take keeps it for return rather
     than discarding it. This is a decision below.
3. **One Finish.**
   - The same word in sight, tooltip, accessible name and Help, kept at
     narrow widths.
   - Uses `aria-disabled` while late words drain, so focus stays on it.
4. **Pause and Resume share one place.** Pressing again in place resumes,
   which is the intended toggle.

The model’s invariant: for every pair of states, the control under a
still pointer is the same control, its toggle partner, the status line,
or nothing. The proposal meets it at 390 and 320 px.

## Reuse across hosts

The list part should take its configuration from the host:

- the subject wording
- the empty message
- an `onChoose(index)`
- `focus: 'filter' | 'none'`
- a generation that retires old options

It should add listeners rather than assign `oninput` or `onkeydown`. A
refusal returns `{reason, fix?}` to the list, which renders it without
knowing the host. The standing line, held speech and undo slot are
composer parts that a Liminal message host could adopt without the room’s
shortcuts or storage. This is untested outside the example.

## Self-review against the principles

| Principle or convention | How the revision answers it | Weakness |
|---|---|---|
| Give the work the screen | No new persistent panel. Held words and standing lines appear only when relevant. | The preview disclosure adds height when open. |
| Keep the full depth within reach | Ctrl+K, scoped Clear and the preview are each one move away and closable in one move. | Clear… is one more menu. |
| Make beauty useful | Dotted underline for unconfirmed words, dashed for removed marks, and quoted selection in the list header. | Not judged in a browser. |
| Let the picture carry information | Solid ring for a mark, dashed for a removed mark, struck-through option, ⏎ shown in the quote. The monochrome toggle keeps these readable. | Forced colours unverified. |
| Let actions follow context | Send says where it goes. A chip appears when viewing differs from subject. A refusal names the exact cause. | Link words is unavailable while listening. That is a refusal to explain, not a hidden control. |
| Show where things go | The list grows from its button. Undo appears where the removed row was. Kept words return where spoken. | |
| Protect attention and edits | Peers never move focus, list or range. Direction survives Esc. Late finals are ignored. | One undo slot. |
| Remember useful work, easy to clear | Held words wait. Clear names three scopes with counts. | Held words are lost on reload (decision). |
| Block only when needed | Only Clear → Marks with links pauses, inline, with the safe choice focused. Everything else uses undo. | |

### Counterexample and revision

**Challenge.** Speak, press Esc so the words are held, then stage the
note. In the first draft, the held words stayed and pointed at position
0. **Keep in note** then put words spoken for note 1 into whatever note
came next, without saying so.

**Revision.**

- Sending now records which note the held words were spoken for, by its
  stable number, where it went and its subject. A later send never
  overwrites this.
- The line names the real destination:
  - “Spoken for note 1 · staged privately on A”
  - “… staged on A, since removed”
  - “Spoken for note 1 · simulated post to A”
- A composition check by the lead found the first wording, “Spoken for
  staged note 1”, shown beside “Would post to the A thread” after a Room
  send. That was wrong.
- The button names where the words would go: “Start a note with these”
  or “Add to this note”.
- T12 and T15 cover this. The pre-revision behaviour (M8), the always-“staged” label (M11) and an overwritten origin (M12) each fail.

**Two challenges from the lead's isolated browser inspection, both revised.**

1. **Content above the field moved it.**
   - At 390×844 with reduced motion, the setup was: field centred,
     backward selection, Ctrl+K, `tre`, then Alt+4 and Alt+5.
   - The filter's centre moved from y 530.83 to 606.20. The log and the
     thread had grown above the field. Meanwhile the log claimed the
     composer was unchanged.
   - Revision:
     - The study log now has a fixed height and lists newest first, so it
       never pushes the composer.
     - When something above a focused composer control changes, the page
       scrolls by the measured difference. This keeps that control at the
       same place on screen, without reserving persistent space.
       Native scroll anchoring is off so the correction is not applied twice.
     - The log wording now claims only what the model checks: focus,
       list and words unchanged.
     - A refusal caused by the writer's own action is scrolled into view
       with `block: 'nearest'`. This keeps it visible at 390 px.
   - These DOM changes are **not re-observed**.
2. **A retired option still acted.**
   - With an injected click, a detached Gauge option from before
     filtering by `tre` linked `[trend line](#1)`.
   - Revision:
     - An option can act only if the open list offers that mark now, by
       index and mark id.
     - A Fix button acts only for the refusal it was rendered with.
     - Handlers also ignore detached nodes.
     - The live refusal for a removed mark is preserved.
   - T13 and T14 cover this. M9 and M10 reintroduce the faults and fail.
   - The first version of T14 let M10 survive. A stale fix needs a newer
     refusal that has its own fix before it can show the fault, so that
     case was added.

**A further challenge, not revised.** A list that survives arrivals can
stay open indefinitely while the thread changes. A screen reader user
hears nothing of the arrival because focus does not move.

- The example counts B under Elsewhere, and the log region is polite.
- The room needs one polite announcement per arrival batch. It must not
  interrupt typing. This is left as a decision.

## Evidence

All checks ran on the HTML in this folder. No browser was used.

| Check | Result |
|---|---|
| Script extracted, `node --check` | Pass |
| Markup: balanced tags, unique ids, every `$('id')` exists | Pass |
| No network, storage, microphone or speech API references | Pass, none found |
| Model tests T1–T15: speech held on Esc, peer arrivals, stale lists, refusal and fix, removed mark, staged undo, scoped clearing, A while viewing B, full journey end state, strip invariant, backward selection direction, held-after-stage, retired option, stale Fix, held-word origin for staged, posted and removed notes | **15/15 pass** |
| Negative controls: twelve mutants. Seven reintroduce current behaviour (`stop()` saving guesses, `closeLinks` on reply, no generation, remove without undo, direction dropped, mic hidden on pause, refusal closing the list). Five are revision-specific: held-word origin lost, retired option, stale Fix, origin always “staged”, origin overwritten. | **12/12 fail their targeted tests.** The original passes. |
| Hidden-attribute check. Static: for each element the page hides or shows, find author `display` rules that would beat `[hidden]`. | Passes after adding `[hidden]{display:none !important}` and `.listen[hidden]`. The file as reported at 960dc8f1 fails on `.listen`, so the check rejects the broken case. |
| Lead's isolated browser run (390×844, reduced motion) | Reported passing: focus and text through arrivals, Shift+Right reduces the restored backward range, Undo focus. Reported failing at first: filter movement and the retired option. At 960dc8f1 the lead re-observed both as fixed at 390 and 1280. A later finding at the same revision: after Dictate, a simulated phrase and Escape, the Listening line stayed visible because `.listen{display:flex}` beat `[hidden]`. Fixed. The lead later browser-verified the hidden Listening line and the stale-result fix at 7c862d16. The held-word origin fix after it is not re-observed. |

**Observed by this author.** Only the model functions above, in Node.
The lead's browser observations are cited as theirs.

**Untested:**

- after the revisions: the scroll compensation, the nearest-scroll of a
  refusal, detached-node guards and the fixed log height
- the list’s growth origin and the 390 px layout as a whole
- screen reader output, forced colours, touch and enlarged text
- whether a real recogniser delivers a final after `abort()`
- isolated browser inspection, which the lead owns

## Remaining decisions

1. Should held speech survive a reload? It is a private, unconfirmed
   guess. The current walkthrough keeps it in memory only. A reload
   prompt or session-scoped storage are the options.
2. Should a nonempty take on page exit be kept for return or discarded?
   The capture code discards it today, at line 565.
3. Should comment dictation follow the local speech port when one is set
   (B4)?
4. How should arrivals be announced while a list is open: per batch,
   politely, or not at all?
5. Should marking on B while drafting for A add to the A draft or start a
   separate B draft? The example defers this. The current room allows
   marks across designs.
6. Is a single undo slot enough, or should undo be per scope?
