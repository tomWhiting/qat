---
name: ops-bench-ui
description: Design or review an Ops Bench workspace interaction, visualisation or shared UI component. Use for navigation, accessible alternatives and state across views. Excludes terminal pager work.
---

# Keep your place

Read the [workspace conventions](../../../ops-bench/WORKSPACE.md) and the
affected [outcome](../../../ops-bench/README.md#current-progress). Keep
proposed interactions distinct from shipped behaviour.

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
