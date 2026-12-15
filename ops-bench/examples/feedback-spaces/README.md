# Feedback room · three design reviews

15 December 2026 · [Design skill](../../../.agents/skills/ops-bench-ui/SKILL.md) ·
[Walkthrough plan](../../FEEDBACK.md) · [Progress](../../CAPABILITIES.md)

**[Latest study · Lightning](lightning.md#what-the-comparison-showed)** explores
moving the tools while keeping the draft and its destination. The study
patches are alternatives. The live room has its own checks.
[Compare the earlier glass workspace](room-glass.md).
The [earlier draggable proposal](room-ab.md) stopped halfway up the screen. [C · Keep Finish in place](revision-c.md)
proposes a small change there. The two [standalone proposals](revisions.md)
were rejected in full. Their tests missed the experience of using the tool.
See also [one question through a change of context](one-question.md).

**Start with a stationary pointer.** With a phrase in a walkthrough at
390 × 844, aim at Review and pause with Escape. Without moving, the pointer
now sits over Discard. A click erased the take. This is the clearest reason
to test a change of context while someone is acting. The icons are distinct
and each works in isolation.

## Three readings of the existing tool

| Pass | What it picked up first | Method and boundary |
|---|---|---|
| [A · Words and consequences](review-a.md) | Escape turns provisional dictation into ordinary draft text. An unrelated arrival can close the link picker. Discard lacks recovery. | Source, caller tests and an isolated dictation probe. No browser in this pass. |
| [B · Continuity and discovery](review-b.md) | Next then click counts a step that disappears in Review. Speech can end silently. A mark or restored draft can become hard to see. | Source, caller tests and earlier picker observations. No new browser run in this pass. |
| [C · Interruptions in the room](review-c.md) | One held key can start browser dictation. Pausing moves destructive actions. A transcript round trip loses a selection. | Six existing browser drivers and additional scratch journeys, including targeted checks of A and B. Synthetic input, unpublished local rooms. |

The first two reviews were written separately. C distinguishes direct
exploration from checks prompted by those reviews. A repeated finding is
one problem. The different methods and coverage preclude a ranking of
reviewers. The [space switcher](a.html) and [held place](b.html) studies
are separate proposals excluded from all three assessments.

## Where the evidence changes the answer

| Situation | What the comparison adds | Reject a change if… |
|---|---|---|
| **Consent** · B, C1 | The first review found that holding Enter could start speech. The [room regression](../../tests/walk-browser.mjs) now checks both a held key and a double-click. | The recogniser starts on one sustained gesture, or a second distinct keyboard activation cannot start it. |
| **Pause** · A13, B11, C2 | The danger extends beyond adjacency. Review can become Discard under the pointer. Pause can become Review. | A stationary pointer inherits a different consequential action. Test wrapping and a drain in progress. |
| **Speech** · A1, A15, B2, B4–5, B10, C8, C11 | Comment can promote tentative words. Walkthrough keeps them separately but loses them on reload. An unsolicited end can look deliberate. | The writer cannot identify the speech destination, tell what will be sent, recover an interruption or decide what to keep. |
| **Steps** · B1, C3, C6 | A mark changed number between capture and review. Returning to the caption kept its string but lost the backward selection. | The count changes silently or an edit resumes on the wrong range. Include Next then speech on the same mark. |
| **Linking** · A2–4, B3, B6, C4, C9 | Dismissal, validation refusal and an unrelated update all stranded the keyboard. In the last two cases the selected text survived. | The next keystroke cannot continue the task, or an old result can still change the draft. |
| **Legibility** · A16, B8–9, C10, C12 | Forced colours removed the on-page boundaries in emulation. An unmarked restored draft had no visible signal at rest. | Only colour distinguishes the selection, or a person must open each tool to find unfinished work. |
| **Clearing** · A6, C5 | Conditional confirmation protected linked text. Removing the only staged copy left its success message visible. | Clearing is ambiguous about scope, costs an unrelated draft, or leaves a misleading receipt. |

## Walk the changes in this order

1. **Protect deliberate actions.** Fix held-key consent and the moving
   capture controls first. Keep one stable Finish action through late
   words. Show the editable result without posting. Make nonempty
   discard recoverable. Keep empty dismissal quick.
2. **Follow one sentence.** Speak it, correct it, switch views and pause.
   Compare Comment with Walkthrough. Agree how to keep or drop unfinished
   words and what must remain private. Then link part of a reply as a
   second reader posts. Include refusal, Escape and return.
3. **Test what a newcomer can predict.** Ask which way the workspace
   opens, where an A draft will go while B is visible, which mic uses
   which provider, what Live means, and where to find Help during capture.
   Try one colour, a narrow screen and touch. Preserve the fixed launcher,
   scoped clearing, draft return and delivery retry while changing them.
4. **Check reuse in another host.** A chooser must accept the host’s
   language and retire results on close. A speech control must expose its
   actual destination and state without depending on room IDs. Give the
   same glyph family to a read-only indicator and a control, then verify
   meaning, keyboard behaviour, motion off and cleanup independently.

These are proposed priorities. The original microphone failure, system
colour contrast, physical touch, real speech, assistive output and
first-guess interpretation of the workspace arrow remain open. The six
passing suites do not establish those outcomes.
