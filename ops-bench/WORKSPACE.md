# Ops Bench · Keep your place

*Design for review · 14 December 2026* · [North Star](NORTH_STAR.md) ·
[Model](MODEL.md) · [What runs today](README.md#what-runs-today)

**Can I follow a surprising result as far as I want and come back to
exactly where I was?** Try this before choosing a visual theme, framework
or renderer.

## First interaction

Start at [D42](../docs/decisions.md#2026-12-13--d42--paired-selection-for-membership).
Why keep the portable walk? Leave the decision in sight. Select the
[R52 comparison](../docs/research/membership.md#experiment-r52) and
trace the same change across two inputs.

| Time to a settled page | Paired | Shared | Change |
|---|---:|---:|---:|
| 128 flat objects per line | 26.86 ms | 24.33 ms | 2.53 ms faster |
| Nested, false projection | 26.73 ms | 28.01 ms | 1.28 ms slower |

Try a shared zero line with two fine strokes extending in opposite
directions. Label the ends with the differences. Each stroke is a link.
The reversal should be visible before anyone has to read the decimals.

1. Focus the slower case. Preview its source, then dock the exact row
   beside the comparison. Keep the workload selected in both.
2. Ask for CPU time. Show that Shared lacks that measurement. Preserve
   the pair. Offer an explicit switch to a pair with CPU figures.
3. Dictate a question about the result. Hide the controls, narrow the
   window, follow the decision back through the Chronicle and return.
   Recover the unsent draft, panes, time, scale and keyboard focus.
4. Share the row. A second reader opens the same comparison and revision
   without receiving the draft or inheriting the first reader's layout.

Try the same investigation by listening. A spoken summary might say
“With flat objects, Shared was about two and a half milliseconds faster.
With nested objects, it was about one and a quarter milliseconds slower.
Both comparisons are against Paired, measuring time until the page settled.”
Offer the exact figures and source on demand. Generate both summaries
from the same values, units and evidence. Reversing the comparison must
reverse both accounts. Keep the losing case in a short summary.

## Five ways into the same work

| View | Question | Useful interaction |
|---|---|---|
| Chronicle | How did the explanation change? | Scrub between revisions. Watch a new relationship appear even when the original paragraph stays unchanged. |
| Map | What depends on this? | Follow a labelled relationship in either direction. Isolate the claims affected by withdrawing one observation. |
| Analysis | Where does the result reverse? | Brush a range, split by workload and inspect the source samples, units and missing values. |
| Library | What does the original say? | Browse files, headings, code and references. Open a cited span beside its current version. |
| Planning | What should happen next? | Follow an open question into a plan, task or capability matrix. Return to the evidence that would close it. |

Each view can occupy the whole workspace. The [perspectives](MODEL.md#domains-supply-meaning)
cut across them. Looking at a graph through the lens of work should still
let someone inspect the observation behind a task.

**First spatial hypothesis.** Give places a stable meaning. Try decisions
as landmarks surrounded by the questions they settle, the observations
they rely on and the work they leave open. Changing the question lights
different paths through familiar places. Keep a shared observation in one
place when several paths reach it. Use labelled relations for support,
contradiction and dependency. Proximity alone carries no verdict.

Borrow the strategic overview, selectable layers and local actions of a
strategy game. At a distance show regions and change. Closer in, reveal
named connections, then exact passages and values. Let a compact overview
stay visible over a document or disappear entirely. Offer the same paths
as a navigable list. Test whether people can return to a landmark after
filters change before committing to the spatial arrangement.

## Interaction conventions

- **Protect vertical space.** Start without a permanent top bar. Expand
  a slim side rail from symbols to labels, pin it or dismiss it completely.
  Keep a discoverable way back, including by keyboard. Let search reach
  records, source, relationships and commands from any pane.
- **Make actions recognisable.** Use consistent icons, accessible names,
  generous targets and visible focus. Offer persistent labels by choice.
  A help overlay anchors names and shortcuts to the controls in place.
  Dismiss it back to the invoking control. Reserve inline text for content,
  consequences, errors and state that would otherwise be ambiguous.
- **Give links a choice of destination.** Follow here, preview temporarily
  or open beside. Promote a preview in place. Split, rearrange, resize,
  maximise and restore with keys as well as a pointer. Stack panes on a
  narrow screen. Preserve each pane's navigation and scroll. Link selections
  deliberately so a pinned comparison can stay still.
- **Keep state legible.** Distinguish a link to a moving item from a citation
  to a fixed version. A saved workspace may include layout by explicit
  choice. Keep drafts private, recoverable and visibly saved, pending,
  conflicted or failed. Never erase a draft on dismissal or reconnect.
- **Make reading adjustable.** Allow reflow, text size, line measure,
  spacing and density changes. Pair structured summaries with speech
  phrased for listening. Pause, repeat and resume at a passage. Show
  dictation state and let the speaker correct a transcript before sending.
  Expose what leaves the device and keep private material under its access rules.
- **Use finish to aid orientation.** Try fine lines, restrained colour,
  light and dark themes, and smooth slides between related states.
  Translucent, softly blurred surfaces can preserve context over a map.
  Supply opaque and reduced-motion alternatives. Keep focus, labels and
  meaningful marks legible over changing backgrounds, without relying on hue.

## Live work and shared components

Allow a conversation to dock beside its subject. Search permitted threads,
cite the selected version and compose a reply with its destination and
audience visible. Preserve links to the originating service and distinguish
queued, sent, failed and acknowledged. A private exchange cannot silently
become a public project record.

Subscribe to changes. Reconcile a missed sequence against a snapshot and
ignore duplicate delivery. Combine paints during bursts. Leave the idle
workspace asleep. Show incoming changes without taking focus, reordering
the item under the pointer, interrupting speech or advancing a pinned view.

Share meaning across surfaces. A component should describe its data,
actions, selection, focus, accessible representation and change events.
Try composing the same comparison from a local document and from a
LuaD function in Liminal. Give agents stable references, named actions,
bounded results and explicit omissions. Check the same permissions and
consequences for each caller.

Start with accessible web controls and a small scene. Bind visual channels
to declared properties with units, scale and a missing-value treatment.
Try WebAssembly for layout or analysis and WebGPU for dense drawing
independently. Compare the same graph, selections and update trace against
the simple implementation. Measure time to first useful action, keyboard
and pointer latency during bursts, memory after repeated splits, idle
wakeups and recovery after device loss. Keep a usable path without GPU
acceleration. Extract a reusable library when a second host can use the
same interactions without importing project policy.
