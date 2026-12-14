# Keep your place

*The design philosophy behind Ops Bench · 14 December 2026*

[Capabilities](CAPABILITIES.md) · [Principles](#design-principles) · [Walkthrough](#first-interaction) ·
[Atlas](#atlas) · [Design review](#review-it-together) · [What runs today](README.md#what-runs-today)

**Can I follow a surprising result as far as I want and come back to
exactly where I was?**

Ops Bench is a proposed workspace for understanding how a project came
to be. A line of code leads to a decision. A decision leads to an
experiment. One awkward row in a table changes how you read the result.
By the time you find it, you may have a question half written and someone
else waiting for a link.

The interface should make that detour inviting. It should also remember
enough that you can afford to take it.

## Design principles

**Give the work the screen.** Vertical space disappears especially quickly
in a browser. Begin with the document, map or investigation taking the
whole window. Powerful controls can live in a narrow rail, expand when
needed and disappear on request. A new reader should be able to discover
an action. Someone using it every day should be able to reach it in a
keystroke. Both should be able to get back with the controls hidden.

**Beauty helps people think.** A distinctive shape is easier to find
again. Two strokes pointing in opposite directions can expose an
exception at a glance. A panel sliding back to its rail teaches where
to retrieve it. Care in drawing, spacing, typography and movement also
makes a complicated tool feel worth exploring. Try explaining what each
visual choice helps someone notice, remember or do.

**Design for attention that changes.** The same person may skim a map,
listen to an account, inspect a table and dictate a reply. Dense prose,
unfamiliar symbols, fine motor control and remembering a sequence of
steps can each get in the way. Offer several ways in. Keep the full
detail close. Let someone stop, switch modes and resume without
reconstructing the thought they were following.

**Give every audience a first-class way to act.** A first-time visitor,
a specialist using a keyboard, someone using a screen reader and an
agent following references need different presentations. Ask the same
question through each. Can they find the exception, establish its source,
tell what is missing and challenge the conclusion? Give each surface the
same care, with access appropriate to the caller.

**Make complexity navigable.** A good strategy game lets someone oversee
a civilisation and intervene in one town. A metro map makes a transfer
obvious. A solar system can show a server, its queues, their workers and
work moving between them. Borrow the stable landmarks, selective layers
and actions available where the work happens. Choose a metaphor for the
relationships it explains. Give it a limit wherever the analogy breaks.

**Keep the evidence honest.** A summary must carry the exception that
could change a decision. A missing measurement stays missing. A suggested
connection looks different from an observed one. A beautiful animation
of a possible route must never imply that a journey actually happened.

These are principles for the design. The interactions below are proposals
to test against them. The [North Star](NORTH_STAR.md) sets the purpose and
the [model](MODEL.md) explains what a view can claim.

## First interaction

An experimental shortcut made a reader faster on one input. Should it
ship? Leave the [decision](../docs/decisions.md#2026-12-13--d42--paired-selection-for-membership)
in sight. Compare the existing implementation, **Paired**, with the
experimental **Shared** probe in [two measured cases](../docs/research/membership.md#experiment-r52).
The clock runs from pressing Enter until the page settles.

![Shared settled 2.53 milliseconds faster on flat objects and 1.28 milliseconds slower on nested objects.](comparison.svg)

| Time to a settled page | Paired | Shared | Change |
|---|---:|---:|---:|
| 128 flat objects per line | 26.86 ms | 24.33 ms | 2.53 ms faster |
| Nested, false projection | 26.73 ms | 28.01 ms | 1.28 ms slower |

Imagine each stroke opening the evidence behind it. The direction of
the change is visible before anyone has to read the decimals.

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
let someone inspect the observation behind a task. Keep the map in the
centre, dock a small overview alongside a long document, or dismiss it.
Two views may follow the same selection while answering different questions.

## Atlas

[Try the offline Atlas study](README.md#explore-the-atlas-study) with
the two workloads above.

**Zoom to change detail. Turn to change the question. Follow a link
to change the subject.** Try these as three independent actions. Each should work
from a keyboard and a list as well as on the map.

Treat a place as a *holon*, a whole with its own interior that can belong
to several larger wholes. A globe is one stop along the way. Pull back
until a project becomes one world among related projects, then a point
in a constellation of shared questions. At the widest scale the universe
is everything this observer can explore. Zoom all the way in to a single
measurement, source passage or person's contribution.

The valuable moment is crossing between worlds. Follow the same observation
from a reader's performance problem into a compiler experiment. Change
which relationships are visible while keeping a recognisable landmark.
Avoid assigning a fixed astronomical rank to a project or a person.
The R52 row can belong to a performance study and a decision review.
Keep both routes back. A region can group
it differently in each frame. Count the observation once across regions
and keep supporting and contrary paths distinct when bundling lines.

An observer's [frame of reference](NORTH_STAR.md#change-the-frame-of-reference)
includes the subject, region, question, assumptions and the evidence
available at the chosen time. Try two orthogonal planes meeting at the
selected row. In one, move across workloads to see where the improvement
reverses. Turn through the same row into
history to see when that evidence became available. Lay the planes flat
beside each other to compare. Link the selection while allowing independent
scales, filters and dates. If a pinned revision predates the row, show
its absence there. Never project later evidence into the earlier scene.
Keep a link to a place distinct from the camera position used to find it.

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

Build a small original vocabulary. Draw the action someone intends.
Ask puts a selection inside a speech bubble. Show the actual recipient
before sending. Let the host choose the accent, including monochrome.
Check the silhouette at rail size, with labels available on demand.

Use motion to show a consequence. Planes turns two surfaces in opposite
directions. Library draws a volume from a shelf. Cite draws a line and
raises a reference mark. A hover on Plan must never imply the task was
completed. Each state needs to work still, with keyboard focus and
without colour.

**What changed in the [second study](README.md#try-the-glyphs).**
The first contours read as a region and the branching Chronicle as a fork.
Two independent agents then saw one unlabelled image each, at rest or
active. Both recognised history, metrics and the library. Both read the
globe as the web and Listen as a mixer. Neither identified Cite. That
prompted an orbit, an ear and quotation marks. The revised marks still
need a fresh human reading. Ask for a first guess before revealing names.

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
  Put explanations in the dismissible overlay. Keep important warnings
  and the effect of the last action visible with help closed.
- **Give links a choice of destination.** Follow here, preview temporarily
  or open beside. Promote a preview in place. Split, rearrange, resize,
  maximise and restore with keys as well as a pointer. Stack panes on a
  narrow screen. Preserve each pane's navigation and scroll. Link selections
  deliberately so a pinned comparison can stay still.
  Deep-link to a section, graph mark, query or versioned comparison.
  Opening a link beside the current work should be as easy as replacing it.
- **Connect ideas in the sentence.** Let a reader attach different words
  in a passage to different objects. Hover or focus a phrase to locate
  its mark. Follow it to inspect the cited version. A concept can also
  lead to an evolving set of related passages. Give the two links
  distinct treatments and announce their destinations. Similar terms
  alone do not establish that two concepts are identical.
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

Use the [review toolbox](review/live.ts) as a first reusable interaction.
One handle unfolds vertically for destinations and horizontally for
tools. A choice can open to the side. When more space is needed,
destinations move to the foot of a floating panel. Keep tools close to
their subject. Docking reserves space on request. See the [review North Star](REVIEW.md)
for the two-way walkthrough and [component contracts](ui/README.md) for
the current limits. Keep the placement, motion and input
rules together in `quickActions` and its styles. The host supplies the
actions, their meaning and the content. Keep the draft and selection
with the work as the controls change shape.

Protect the diagonal path from the last pointer position on an action to
the near edge of the open choices. Aim at the settled edge even during
the slide. Release the path on arrival or after 400 ms in transit. Moving
straight to another action should work immediately. The [browser
check](tests/live.mjs) exercises both paths, keyboard access and a narrow
view with reduced motion.

Allow a conversation to dock beside its subject. Search permitted threads,
cite the selected version and compose a reply with its destination and
audience visible. Preserve links to the originating service and distinguish
queued, sent, failed and acknowledged. A private exchange cannot silently
become a public project record.

Subscribe to changes by push. Reconcile a missed sequence against a snapshot and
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

## Review it together

In the [live room](README.md#review-five-designs), start with the tools
away. Mark the flat and nested results by keyboard. Opening the picker
must leave both results in place at the original viewport size. Link
two phrases to these marks, then try removing the first mark. A link
to the second must never silently start pointing at another result.
Tag the idea under discussion and follow that tag across conversations.

Design A draws the two displacements on Canvas with one stroke apiece.
The endpoints, values, keyboard targets and table remain in the document.
Compare with B and E, which retain a few fine vector contours. Check
whether any extra lines imply a distribution the study did not measure.
These are visual studies. No comparison of rendering throughput has run.

In the [five independent proposals](README.md#review-five-designs),
find the workload where the result reverses. Select the mark that
gave it away and the words or cells that explained it. If a different
design made the connection clearer, add that element to the same note.
Hide the tools and retrace the path. Can the next person follow the
connection without an explanation from the designer?

Keep one window on the live page. In another, leave a reply half
written. Save a change to the design. The first window should follow,
the second should offer the revision without moving the draft. Send a
reply from the first window. Check the caret and open the original
marks by link. The [two-browser trace](tests/live.mjs) exercises this
distinction between following a page and citing it.

Open the [five-view workspace](README.md#open-the-workspace).
Try finding the same exception starting from a place, a paragraph and
a table. Keep the workload fixed for the first pass. On the second,
change it in one pane and see where you expect to find it in another.
Use the [earlier directions](README.md#compare-three-workspace-directions)
as a control. At 1280 × 800 the dock covered the end of the article.
Changing workloads left the map drawing identical. Check what can still
be read and which relationships change when opening a citation beside it.

Start with one person operating the workspace and another following the
reasoning. Swap roles halfway through. Use the same result throughout.

| Try | Watch for |
|---|---|
| Find the slower case with names hidden, then with labels visible. | Which shapes invite the wrong action? Does restoring names cost too much space? |
| Zoom out until the project is a point. Change the question and come back. | Can the observer explain what stayed fixed and what changed? |
| In Regions, select CODE and narrow to Compiler. Return to All and switch to linked tasks. | Is the excluded selection still identifiable? Do multiple routes to the same task inflate the count? |
| Move a card on the Board, open Gantt alongside it and resize a bar across its successor. | Is the same task selected? Can the observer spot the overlap and fix it without a mouse? |
| In both panes select F5.2. Start a note with a blank line, change stage in the other pane and reload after saving. | Do both copies retain the blank line? Does the next edit preserve it? |
| Listen to the result, pause and pick up in the table. | Can the listener find the exact cells and explain the exception? |
| Dictate a draft, split the view, hide the rail and reconnect. | Is the destination clear? Are the draft, position and focus still there? |
| Send just the evidence link to the other reviewer. | Can they challenge the same result without inheriting any private context? |

Record the first wrong turn, what the person expected and the smallest
change worth trying. A second pass should reveal whether the change
helped. The [UI review skill](../.agents/skills/ops-bench-ui/SKILL.md)
gives agents a repeatable version of this practice.
