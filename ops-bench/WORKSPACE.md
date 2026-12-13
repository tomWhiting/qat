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
| Atlas | What depends on this? | Follow a labelled relationship in either direction. Isolate the claims affected by withdrawing one observation. |
| Analysis | Where does the result reverse? | Brush a range, split by workload and inspect the source samples, units and missing values. |
| Library | What does the original say? | Browse files, headings, code and references. Open a cited span beside its current version. |
| Planning | What should happen next? | Follow an open question into a plan, task or capability matrix. Return to the evidence that would close it. |

Each view can occupy the whole workspace. The [perspectives](MODEL.md#domains-supply-meaning)
cut across them. Looking at a graph through the lens of work should still
let someone inspect the observation behind a task.

## Atlas

**Zoom changes the detail. Turn changes the question. Follow changes
the subject.** Try these as three independent actions. Each should work
from a keyboard and a list as well as on the map.

Treat a place as a holon, a whole with its own interior that can belong
to several larger wholes. Zoom from the whole estate through a project
and an experiment into a single observation, or through a collaboration
to one person's contribution. The R52 row can belong to a performance
study and a decision review. Keep both routes back. A region can group
it differently in each frame. Count the observation once across regions
and keep supporting and contrary paths distinct when bundling lines.

Try two planes meeting at the selected row. In one, move across workloads
to see where the improvement reverses. Turn through the same row into
history to see when that evidence became available. Lay the planes flat
beside each other to compare. Link the selection while allowing independent
scales, filters and dates. If a pinned revision predates the row, show
its absence there. Never project later evidence into the earlier scene.

Give the user two independent ways to see more. A region can open into
parts when there's room. A mark can open into readable text or a table
on focus, even at the widest scale. Use different thresholds for opening
and closing so a small movement cannot flicker between them. Keep nearby
landmarks still. Bind focus and return paths to identities and versions
even when the renderer recycles a card. Test a deep link after changing
the grouping, zooming out and restoring a dismissed overview.

## Listen across a section

Give a section, paragraph, table row or plotted mark a spoken cue tied
to the evidence it describes. Let the reader start there or follow a
continuous account. Highlight the current words in the spoken transcript
and the corresponding clause, cells and stroke in the visible views.
“About one and a quarter milliseconds slower” points to **1.28 ms slower**
and its two source cells, even when the table has been sorted.

Use actual speech boundaries where available. If wording differs or
timing is coarse, highlight the smallest aligned phrase or element.
Never estimate a word from elapsed time. Let a listener explore elsewhere
without moving playback, explicitly seek from a mark, or return to the
current cue. Keep keyboard focus independent. Preserve pause through
reflow and pane changes. Discard callbacks from a previous utterance,
including after returning to the same selection.

## Glyphs

The [first study](glyphs.svg) tries a shared vocabulary. Atlas uses
contours around a focus. Cite brackets a passage. Ask puts that selection
inside a speech bubble. A symbol should identify the action even if the
service answering changes. Show the actual recipient before sending.

Use motion to preview a consequence. Split opens its brackets. Listen
moves a cursor. Keep each state legible in one colour and still. Test
recognition at rail size with labels hidden, then restore the labels
and ask which symbols people confused. The sheet tests geometry and
response. Recognition remains an open question.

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

Try generating the same comparison from a local document and from a
Liminal service using LuaD. Let the service compose a versioned description
of a table, plot, cues and actions from the result. Refer to the same
cells by identity in every component. The host owns rendering, accessible
names, permissions and limits on data and work. Keep a readable data view
when a component is unknown. Test a revision that changes a plot to a
table while a reply is in progress. Preserve its target, draft and focus.
Give agents the same references, named actions and explicit omissions.

Start with accessible web controls and a small scene. Bind visual channels
to declared properties with units, scale and a missing-value treatment.
Try WebAssembly for layout or analysis and WebGPU for dense drawing
independently. Compare the same graph, selections and update trace against
the simple implementation. Measure time to first useful action, keyboard
and pointer latency during bursts, memory after repeated splits, idle
wakeups and recovery after device loss. Keep a usable path without GPU
acceleration. Extract a reusable library when a second host can use the
same interactions without importing project policy.
