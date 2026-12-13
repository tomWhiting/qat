---
name: ops-bench-ui
description: Design or review an Ops Bench workspace interaction, visualisation or shared UI component. Use for glyph design, animation, review tools, navigation, accessibility and state across views. Excludes terminal pager work.
---

# Keep your place

Read the [workspace conventions](../../../ops-bench/WORKSPACE.md) and the
affected [outcome](../../../ops-bench/README.md#current-progress). Keep
proposed interactions distinct from shipped behaviour.

## Shared design context

Read the original, relevant user discussion and its latest correction.
Give every contributor the same source brief and conventions within
their access. Use the exact interaction when one was specified. Keep
optional ideas separate. If only a summary is available, name what is
unknown. A private brief stays private.

Identify the subject, the controls it meets, the expected gesture and
what should stay still. Share that reading before implementation.
One person owns the composed experience across drawing, placement,
motion and behaviour. A passing component check can leave a bad join.

- For layout, reading, colour or diagrams, read [Visual language](references/visual-language.md).
- For symbols, controls or counts, read [Glyphs and complements](references/glyphs.md).
- For state changes, hover or gestures, read [Motion and input](references/motion.md).
- For review work, read [Review room interactions](references/review-room.md).
  Keep these specific arrangements separate from the general principles.

## Design and assess

Start with a real question and a record. Name what must survive a change
of view, what follows the latest version and what stays pinned. Pick a
counterexample that would make a polished rendering misleading.

- Sketch the work with the controls dismissed first. Identify how to
  restore each action by keyboard. Put instruction in contextual help.
  Keep consequences, focus, unsaved state and errors visible.
- Give each visual encoding a meaning. Show the same claim through a
  labelled, nonvisual route. Check units, direction, omissions and access
  after changing the perspective. Derive spoken wording from the same
  evidence, including the strongest exception.
- Follow a link beside the original, change the split, hide the rail and
  return. Check selection, revision, focus, zoom, scroll and draft.
  Reopen a shared link separately. Check what it deliberately excludes.
- For live changes, replay a duplicate and a missed update while reading
  or editing. Watch for stolen focus, moving targets and stale results.
  Compare idle work and input latency before adding a rendering layer.

Exercise the affected paths in a real browser when implementing. Vary
width, text size, input method, theme and motion as relevant. Report
which paths were observed and which remain proposals. A screenshot
cannot establish keyboard operation, speech or recovery.

Evaluate function, intended behaviour, visual composition and ease of use
separately. Inspect the actual glyph and its neighbours in the live
application. Include changed data and interrupted motion. Report where
the result diverges from the brief even when every automated test passes.
