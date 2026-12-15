# A workspace that leaves the design readable

15 December 2026 · [Room changes](room-glass.patch) · [Earlier, rejected pair](room-ab.md) · [Design principles](../../../.agents/skills/ops-bench-ui/SKILL.md)

This is a proposal in a copy of the room. The patch is cumulative. It replaces the earlier patch for comparison. The product and its defaults are unchanged.

## Try it

Open the files in `target/feedback-glass/` locally in Chromium.

- **Proposed.html** gives the room the whole window. Write a note, select a word backwards and expand it. Drag the heading across the page. Try Escape part way, then try the opposite edge. Use Dock to make space beside the design. Fold to Quick. The launcher itself moves by dragging or Shift and an arrow.
- **Compare.html** keeps the original on the left and proposal on the right. Both work independently. Each gets half the width, so try the full window too. The first-use dock choice depends on the width of the individual room. Subframes can lose automatic focus in a local file. Focus a control before testing keys.
- **Review.html** puts five matched pairs of 390 px stills inside the proposed room. Use Designs to choose Quick tools, Switching designs, Writing, Workspace or Settings. Use Select elements on the outer launcher, pick a pictured control, then comment at the mark. Local staging keeps a note in the browser. Settings → Export local feedback includes staged notes and revision identities. The pictured controls are targets, not a second set of working controls. Some areas can only be marked as a group.

The three rooms have separate local keys. All use bundled designs, simulated snapshots, local staging only and no network, microphone or shared archive. Local file storage depends on browser policy. Export before moving files or clearing site data.

## Decisions to try

The previous sheet stopped halfway up and the light surface obscured the work. Restore full available height on a fresh side sheet, retain explicit sizes, and respect system appearance. Keep the circular launcher opening into the rail, vertical navigation, inward tools and reversible movement. Cut a fine rim around the glass. Protect text more than empty space. Keep the existing glyphs and show selection once. Reserve full revision status for the accessible name, hover, pinned and out-of-date cases. Keep the selected whole-design destination explicit when it differs from the design in view.

At a fresh width of at least 1120 px, try opening beside the design. The side sheet takes 29% of usable width, bounded to 368–480 px before fitting. Give the blank docked sheet to the editor. Once the discussion or marks need that space, the composer returns to the foot. A narrower or floating view keeps the baseline at the foot so the design can show through. These are choices for comparison. A drag deliberately floats the whole assembly. Selecting a side and reserving space are still separate actions.

## What changed the verdict

The first reading withheld acceptance. The sheet reached the top but type from the chart interfered with the note. The next reading still found dark shapes behind labels and the desktop sheet cut a decision heading in half. The final independent reading of frames and traces gave conditional acceptance. The owner’s hands-on comparison remains open.

> REMAINING DISSENT
>
> a. In final-keys-390 the closed launcher centre moves from 355 to 339. Smallest falsifier: name the step in between. Unless that step was an intended tuck, it's a moving landmark.
>
> b. When floating, the launcher travels with the panel (1245 → 866). This fits "move the whole assembly". The owner should confirm.
>
> c. These are static frames and traces only. I haven't seen continuous motion, snapping, touch, reduced motion or forced colours.
>
> d. At 390 the note still sits at the bottom, while on desktop it starts at the top.
>
> e. The contrast sampling method is unknown. An averaged backdrop could hide a local dark patch.

The 16 px move was Shift+Left. Without that key the centre stays at (355, 809) through rest, Quick, note and panel. Contrast used the least favourable individual pixel in the sampled interior after hiding the letters, comparing its sRGB relative luminance with the computed ink colour. The 390 px Designs minimum across both themes was 6.67:1, and the 1280 px quick note exceeded 7:1. These samples exclude a 4 px perimeter, selection colours, other pages and arbitrary user accents.

## Evidence and limits

Isolated Chromium Headless Shell 1248 on macOS, synthetic text. Local drivers, inputs, frames and logs are in `.local-notes/disco-feedback/room-glass-15-dec/`. From that directory, use Node 26 and pass the disposable shell path as the first argument to the browser drivers.

| Check | Result |
| --- | --- |
| `node final.mjs "$B" Proposed 390` and 390-dark, 1280, 1920 | Side sheet leaves 12 px at both ends. Earlier started at y=389 on an 844 px screen. Desktop design refits at 1280 and 1920. |
| `node draghead.mjs "$B" Proposed 1280` | Right dock x=900 → float x=540 → left x=12. Text and backwards selection 5–9 survive. Separate launcher drag checks cover Escape at 390 and 1120. |
| `node contrast.mjs "$B" Proposed 390` and 390-dark, 1280, 1280-dark | Note, editor, Designs rows, theme and animation labels clear 4.5:1 in those samples. |
| `node reduced.mjs "$B" Proposed 390` | Emulated reduced motion and forced colours together. Expansion settles without running animations, selection has a stroke, fold returns to Quick. |
| `node reviewtest.mjs "$B" Review 1280` | Marking the proposed launcher stages the exact note against proposed-restore. The intercepted export contains that note and five revisions. Actual download and later re-import untested. |
| Copied source | Strict no-emit type check, nine-file lint, surface, glyph and capture tests passed. Patch applies to the working copy at handoff. |

Physical touch, screen reader output, perceived motion, live delivery, voice and the full shared suites remain untested here. The default dock threshold and different writing positions need hands-on judgement. No capability status changed.
