# Feedback wherever the work is

*Design and work plan · 15 December 2026*

[Design skill and seven principles](../.agents/skills/ops-bench-ui/SKILL.md) ·
[Icon guide](../.agents/skills/ops-bench-ui/references/glyphs.md) ·
[UI element guide](../.agents/skills/ops-bench-ui/references/ui-elements.md) ·
[What works today](CAPABILITIES.md) ·
[Three reviews of the existing tool](examples/feedback-spaces/README.md) ·
[Try a small change in the room](examples/feedback-spaces/revision-c.md)

**I notice something while working. I bring out one control, point to
what I mean, say or type it, and carry on. Later I can see what came of
it and return to the exact thing I meant.**

## Start with half an hour together

| Time | Try it in the feedback tool | Watch for |
|---|---|---|
| First 10 minutes | Pick one real irritation. Bring out feedback, identify the subject, leave a short private draft and return to the work. Predict each action before pressing it. | The first hesitation. What did the control suggest? What did a second click close? |
| Next 10 | Take the same draft into the workspace. Move the dock, explore another revision, return and press Escape. | Which way should each arrow point? Follow the launcher, clock, selection, exact revision, words and caret. |
| Last 10 | Replay the hardest moment. Sketch the smallest change. Decide whether it belongs to the host, feedback or a shared component. | What gesture would distinguish a real improvement from a cosmetic change? What must stay put? |

Record the intended action, prediction, actual result, thing to preserve
and next check. Separate an agreed change from an experiment. Start with
the reported backwards workspace arrow. Before explaining it, ask the
reader to indicate where the panel will appear and where Quick will
return. Try both directions on each edge. An arrow can rotate exactly
as programmed and still lead someone the wrong way.

| First observation | What to establish together |
|---|---|
| The workspace arrow feels backwards. | Does the reader expect the glyph to show the panel's destination, the path the icons travel or the edge the tools retreat to? |
| The launcher and the adjacent arrow can both make something disappear. | Before each press, point to what should remain. After it, check what disappeared and where focus landed. |
| Returning to the task matters as much as raising a problem. | Leave a word selected in an unsent note. Can the reader put the tools away, return to the same word and keep typing? |

### What to preserve from the first walkthrough

On reopening the room, the reviewer found the earlier selections,
immediately found **Deselect all** and welcomed the confirmation in this
case. Keeping the marks saved effort. Being able to clear them just as
easily made that persistence useful. The pause gave the reviewer a
chance to reconsider before losing the links between words and marks.
Keep [both paths](../.agents/skills/ops-bench-ui/references/ui-elements.md#resuming-and-clearing-work)
in the review, including the simpler case where no pause is needed.

## What should be independent?

Use the room as a bounded place to test three responsibilities.

- **Feedback** can be one small part of a production app or a place to
  review, discuss and commission work in depth. A bug, an annoyance and
  a request to create a missing icon can begin with the same gesture.
- **Disco** can connect evidence, people, decisions and subsequent work
  across products. Keep open whether it ever needs a standalone app.
  [Disco and Groove](WORKSPACE.md#disco-and-groove) describe ways to
  follow that material. A product should be able to offer feedback
  without taking on the network or the room.
- **The shared UI library** supplies the building blocks. A generated
  message might need one button and a list. A design tool might use
  the whole dockable workspace. Improve the common behaviour in one
  place and let each host supply its own meaning.

Try this division of responsibility. The host can identify a subject
and version, reveal it again and say which actions are possible. Feedback
keeps private drafts and references, previews the evidence and audience,
and hands over only an explicit submission. A chosen destination can
return a reference to an issue, conversation or design request. If it
cannot accept the request, explain what happened and keep the draft
usable. This is a proposal to test.

## 1. Make feedback useful in the middle of a task

| Task | Smallest useful result | Reject if |
|---|---|---|
| F1 · Follow an interruption | Use a launcher or shortcut to mark a subject, type a comment and get back. Find the full editor when needed. Identify each permanent control that earns its space. | Reporting a small irritation requires the whole workspace, or I cannot tell what a second click closes. |
| F2 · Keep the reference and the draft | Carry the same words and target through Quick, full and back. Compare one comment on several marks with an ordered walkthrough. Distinguish taking notes, listening, waiting for words, reviewing and sending. | A new revision shifts my mark, late words replace a correction, or I mistake recording for posting. |
| F3 · Follow an outcome | Compare reporting a bug with requesting a new icon or element. Preview the destination, evidence and audience. Trace one authorised request from submission through a proposed change and review, then back to its source. | A private draft leaves the device unexpectedly, an uncertain delivery looks complete, or I cannot find the outcome. |
| F4 · Try an independent host | Give a product only a feedback button, a way to point and return, and its own destination. Disconnect Disco and reconnect it. | A short note needs the room archive, its navigation model or the full workspace. |

**First design study.** Try [switching project spaces](#switching-project-spaces)
as the first interruption in F1 and F2.

Use the [capture checks](ROADMAP.md) for the speech part of F2. Silent
marking must remain useful. Someone who wants to speak should find a
start action, understand where audio goes, and see listening and words
on the mark or an actionable reason and a way to recover. The original
first-use mic failure still has no established cause.

**Later probes.** Compare first-party embedding with invoking a Chrome
extension on demand. What page access is necessary? Can I inspect what
would leave the page? If the element has disappeared, show the unresolved
reference and let me choose again. Try a speaker and time range in a
two-person video, a cut of a podcast and a revision of a social post.
Can someone request a new asset or a different edit and still recover
the exact passage? These are ways to challenge the boundary. Building an
extension, media editor or production pipeline is outside this pass.

### Switching project spaces

Two questions should have independent answers.

- **Which project am I reviewing?** Open a space with its own navigable
  tree, conversations, history and unfinished work. Keep unrelated
  branches out of the way. Make the current destination clear before
  writing or sending. Allow a quick return by keyboard.
- **What kind of work am I doing here?** Choose an environment appropriate
  to the subject. The same project might need several. Changing tools
  should leave the project and the identity of the work intact.

| Environment | What earns space beside the subject |
|---|---|
| Document | A selected passage, its revision and the note attached to it |
| Interface | A control in context, its position and the interaction that caused friction |
| Icon library | Family, complements, actual sizes, still and moving states, and a way to vary an input |
| UI elements | A working control with different content, widths, input methods and states |
| Later experiments | A scene with layers and scale, or video with a time range and speakers. Revisit how to trace a visible symptom into backend behaviour separately. |

Compare independent designs on the same task. Leave an unfinished
comment on a sentence. The toolbar is in the way. Switch to the UI
project, mark that control and leave a different note. Compare a clock
family, then exercise a picker in that same project. Return to the
document. Check the exact revision, scroll, mark, unsent words, caret
and focus. Repeat at a narrow width and by keyboard. Record the first
wrong turn, how many actions a repeat visit takes and what stayed on
screen. Compare preferences after trying the task.

Reject a design if a late reply lands in the wrong project, clearing one
selection affects another space, or a private note follows an unrelated
switch. Sharing a reference is a separate deliberate action. The current
room still has one feed. Use the [focus trial](MODEL.md#what-are-we-reviewing)
to check isolation independently of any visual prototype.

## 2. Build a shared visual language through real controls

Start with the same workspace arrow. It joins the drawing, action,
spatial orientation and motion. Then try the shared part in a different
application before deciding where to package it.

| Task | Design work | Distinguishing check |
|---|---|---|
| L1 · Catalogue by use | Describe purpose, inputs, defaults, optional behaviours and fit. Try inline message, compact tool and workspace as tags. Compose glyph, badge, button, field and picker into pop-out, toolbar, dock and panes. | A message can take a button and list without adopting global shortcuts, room layout or review storage. |
| L2 · Share visual defaults | Inventory colour roles, type, sizes, strokes, spacing, padding, corners, borders, translucency and motion. Resolve shared defaults, host theme and local overrides deliberately. | Change one of two adjacent instances. Its accent and dock direction leave the other alone. |
| L3 · Design glyph families | Draw a distinctive root and optional complements. Use the clock to test time direction and the rail to test spatial direction. Include a read-only badge. | At actual size in still monochrome, a new reader recognises the family, distinguishes its actions and knows which items can be pressed. |
| L4 · Connect data to parts | Map real inputs to named visual properties. State the range, source, fallback and when updates end. Try the waveform below. | Silence, unavailable readings, zero progress, unknown duration and completion have distinct readings. Removed controls stop reacting. |
| L5 · Compose transitions | Let hover, focus, activation, attention and state changes explain what is available. Follow tools out from their origin and back. | Reverse midway without a jump. Check motion reduced and off. Position, name, shortcut and action still agree. |
| L6 · Try declarative use | Follow an ordinary Liminal message to [one shared question](examples/feedback-spaces/one-question.md). Let a Lua D behaviour offer a view using registered controls. Render it in the host and check the caller's authority when they act. | The question still works with the map closed. A change of view, a new question or a delayed receipt cannot transfer an answer. Unknown bindings leave a usable view. Revoke an action and try a stale event. |

For L4, try letting a mic become a waveform when input starts. Reuse the wave
for playback or as an indicator. Height could encode level while an
accent encodes a separate named signal. Try measured percentage beside
indeterminate work. Other possible sources include CPU load, time of day,
an opt-in filler-word count or a reviewer-supplied tone. Give each a
legend and a non-colour equivalent. If a provider offers a tone estimate,
expose its origin and uncertainty and let the speaker correct it. Leave
the mapping off when no trustworthy signal exists.

## Where to begin

1. Observe F1 together. Try L2, L3 and L5 on the first confusing control.
2. Follow one draft through F2 and F3. Use the [room guide](README.md#capture-a-walkthrough)
   and [delivery model](REVIEW.md) to compare intent with behaviour.
3. Pair F4 with L1. The [component inventory](ui/README.md#boundaries)
   describes the current split. [Room styles](review/room.css) name
   common values. The [glyph module](ui/glyph.ts) already serves the
   room and [trace viewer](ui/trace.ts). The [picker](ui/choices.ts)
   still assumes element wording and takes over the input on binding.
   Independent application use remains an open test.
4. Take L4 and L6 as small experiments when a real consumer needs them.
   Start from a readiness decision and follow the exception to the exact
   pointer action. Start again from that action and ask which decisions
   it calls into question. Give the same inputs to the behaviour twice
   and check that both descriptions agree.
   Keep the evidence in [Design and access](CAPABILITIES.md#design-and-access)
   and [Reuse and research](CAPABILITIES.md#reuse-and-research).
