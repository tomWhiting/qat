# Move the review tools out of the way

15 December 2026 · [Design principles](../../../.agents/skills/ops-bench-ui/SKILL.md) · [Proposed changes](room-ab.patch)

Open `target/feedback-ab/Compare.html` locally in Chromium. The current room is on the left.
The proposal is on the right. Open either neighbouring HTML file on its own for full width.
Both use the same five bundled designs, one save each, and separate local keys. Both allow
private staging only. There is no room connection, microphone, screen capture or peer.
The patch includes [the earlier capture proposal](revision-c.md). Apply neither to a live room.

## Try it before reading further

At 390 px, read both differences in the table with Quick open. Move the tools away
from them. Start a note, select a word backwards and pull the launcher near the upper
left. Expand the note, return through Quick, reopen Comment and type a replacement.
Try Escape halfway through a second drag. In Full, try a different edge, then push.

## What changed and why

- A fine rim replaces the fading mask. The shared glass blurs the design inside its edge.
  The 38 px column keeps the existing button areas. Light is the proposed first-use
  setting. Explicit dark and system choices remain. Try a dark or busy design before
  adopting this default.
- Drag the pen and ruler itself. Shift plus an arrow moves the focused launcher by
  16 px in compact mode. The two arms turn into available space. A floating sheet
  opens shorter, grows from the grip and can still be resized. A minimum-size sheet
  can force the grip to move when there is insufficient space. Folding restores the
  compact position.
- The subject, Walkthrough, selection and search share one line. Selection refinements
  appear in context. The duplicate selection action in the footer steps aside. Escape
  from element search returns to its button. Local names the destination before staging.
  A receipt still follows the act. The return glyph now carries the three marks of the grip.
- Pausing keeps Finish under the hand. Holding Enter across a disclosure cannot give
  microphone consent. The offline copies omit microphone access, so that case required
  a separate simulated recogniser.

## Independent objection and decision

> I withhold acceptance of the floating transition. After moving Quick near the top left, opening Full shifts the launcher roughly 327 px down at 390 px wide and 270 px down at 1120. I can’t click again under my hand to dismiss it. Returning restores the selected word, but I have to hunt for the control first. The wider frame has room to grow downward.

Accepted. An explicit check caught the move from (92, 106) to (35, 432) at 390.
After the correction the centre remained (92, 106) in Quick and Full at both widths.
The independent ruling on the updated frames follows.

> I withdraw my objection to the launcher’s final position. Both updated pairs show Full growing downward with the launcher centred at the same point, around (92, 106), though stills cannot verify motion, reversal or click behaviour.

## Evidence and limits

The original failed the pointer-following check. In isolated Chromium the proposal
followed the drag, rolled back on Escape and returned a backward selection at offsets
5–9 at both widths. The 390 px keyboard check moved the launcher, opened Quick,
returned from search and reached selection options. Four edge choices and the dock
toggle kept the draft at desktop width. Pause kept the offline actions in place at
320, 390 and 1220 px. A separate simulated run before the final placement fix checked
held Enter, Pause and Finish at 320, 390 and 1280 px and reduced motion at 390.
It recorded zero posts. Type checking, scoped lint and the surface, glyph and capture
tests passed. The full integration suite was not run.

Still open for a person to judge are first-use recognition of the grip and return arrow,
reading over varied backdrops, touch, enlarged text, assistive output and mid-motion
reversal. A freely placed panel can still obscure work. No progress row is closed.
