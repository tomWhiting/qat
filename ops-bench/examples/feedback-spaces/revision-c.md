# Keep Finish in place

15 December 2026 · [Proposed patch](revision-c.patch) · [Existing room](../../REVIEW.md#keep-the-hand-in-place)

Open the familiar page. Leave the tools folded. The only feedback control
in view should be the launcher. Hover, start a walkthrough, mark something
and aim at the check. Press Escape. Click without moving. The take should
open as a private draft.

## What changed

In a disposable copy of the room the mic and snapshot controls dim on
pause. Their neighbours keep their places. The check says Finish on hover,
focus and wider screens. It stays focusable while the last words arrive.
Holding Enter on the dictation notice cannot supply the next press.
The strip fades in and out. Its labels give way to the audio disclosure.
Quick Comment blurs the underlying page independently of the soft edge so
the words behind a draft are less likely to compete with it.

The launcher, palette, dock, glyphs, design pages, inline captions and
shared composer come from the room. No changes to who can post, speech
destinations or how long work is kept are proposed.

## Why the previous work was rejected

The [two studies](revisions.md) replaced the work with test controls.
Their instructions explained the intended outcome before anyone could try
it. The brief rewarded standalone examples and reserved browser checks for
the lead. The lead checked gestures inside those examples and accepted the
wrong starting point. Inspect these differences before another handoff.

| Start in the room | What went wrong |
|---|---|
| Put all tools away. | A left three columns, instructions, a log and a composer. B left a console, mock boxes and a placeholder for the launcher. Neither could show the page at rest. |
| Hover, move diagonally, expand, reverse and dock on another side. | Neither proposal had the original column, horizontal tools or workspace. A list animation and a fade gave no evidence about the actual transitions. |
| Identify the controls at a glance. | Both introduced their own drawings, colours, boxes and sizes. B reused a dashed outline for different meanings. The existing glyphs and shared glass were available. |
| Write beside a mark and keep editing through speech. | A separated provisional words into another decision. B put captions into a mock page and added a separate review process. Both changed delivery or retention assumptions. |
| Keep the subject still through an interruption. | A compensated by scrolling the page. B measured selected controls in a model that omitted other buttons. Neither checked the whole gesture with the real work underneath. |
| Return with the keyboard or without motion. | Replacement shortcuts, focus order and explanations bypassed the room's bindings, attached Help, cancellation paths and accessible names. |

## What was checked

In an isolated room at 390 px, the original check centred at x 260.125.
After Escape that point hit Discard. One repeated Enter also started the
substitute recogniser. With the patch, one held gesture produced zero
starts, the next press started once and all eight button centres stayed
fixed through Pause. The check opened the caption in Comment, with no
message posted. The same checks passed at 320 and 1280 px and at 390
with reduced motion.

An initial correction still shifted the remaining controls without a
speech provider. Reserving the status width fixed that separate case at
320, 390 and 1220 px. The offline preview also kept the draft words through
left, top, bottom and right docking and a return to Quick. In a scratch
copy with the patch applied, the existing [browser speech](../../tests/walk-browser.mjs)
and [touch-emulated local speech](../../tests/walk-controls.mjs) drivers
passed with substitute providers.

These are proposal checks. The patch is unapplied. The local preview
uses fixture pages, private staging only and no mic, sharing or live
updates. It cannot establish device behaviour. Try real touch, enlarged
text, interrupted animation and a screen reader before adopting the change.
Direct Discard still ends the take. This pass addresses unintended movement
under the pointer, leaving discard recovery open.
