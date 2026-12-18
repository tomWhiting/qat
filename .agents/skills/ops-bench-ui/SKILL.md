---
name: ops-bench-ui
description: Design or review a graphical interface, icon family, live indicator or reusable UI element. Use for shared design principles, glyphs, spatial navigation, unfolding a data mark into a working surface, motion, accessibility and Ops Bench feedback tools. Excludes terminal pager work.
---

# Design an interface that keeps your place

Start with the work someone came to do. Sketch it with the tools put
away. Follow one interruption through to the moment they can resume.

**Keep each addition [disappointingly small](../../../ops-bench/WORKSPACE.md#keep-each-addition-disappointingly-small).**
Think through the wider consequences. Name one thing the existing pieces
cannot do together. Make that possible and try it. Which choices can
remain with the person or the host? What can we leave out entirely?

## Seven design principles

Use these questions to judge a choice. Where two pull in different
directions, compare the same task with a newcomer and a frequent user.

| Principle | Question to try in the actual interface |
|---|---|
| **Give the work the screen.** | Remove a persistent control. Which everyday task got harder? Could the action live beside its subject instead? |
| **Keep the full depth within reach.** | Can someone discover a quick action, summon detailed controls by keyboard and put them away in one move? |
| **Make beauty useful.** | What does the silhouette, spacing or typography make easier to recognise, remember or enjoy? Try slight softening, fine lines or none before adding a box. |
| **Let the picture carry information.** | In a still monochrome view, what can someone tell from shape and position before reading? Can they reach the same meaning without the picture? |
| **Let actions follow context.** | Can I tell what this control will do before I act? What happens if its context changes under my hand? |
| **Show where things go.** | Can I follow a tool out from its origin, reverse halfway and find it again? Do reduced motion and motion off preserve the destination and focus? |
| **Protect attention and edits.** | After hiding, resizing and returning, do I have the same subject, selection, words, caret, scroll and focus? Can I still find an error I missed? |

### Two conventions for protecting attention and edits

**Remember useful work and make it easy to clear.** Favour keeping
unfinished input and deliberate selections where losing them would cost
effort. Decide what should survive a return. Make restored state obvious
and offer a clear way to reset just that part of the work.

**Keep the rest of the interface usable unless a decision must come first.**
Before blocking, name the consequence someone could accidentally accept by
continuing. If they can safely carry on, let them. If a destructive choice
needs their exclusive attention, explain what will change and give them
a safe way back. See [resuming and clearing work](references/ui-elements.md#resuming-and-clearing-work).

## Choose a perspective

Ask what should come close for this person, now. Looking deeper into
one task may reveal a collaborator across the organisation. Keep the
subject recognisable as a glyph grows into a working pane. Let someone
find it directly, pin it and take it elsewhere. Try the same decision
with a newcomer and a specialist, each free to choose a picture, search,
list or spoken route. Compare what each can understand **and do**.
See [the guiding light and a worked exercise](../../../ops-bench/WORKSPACE.md#let-the-person-choose-what-comes-close).

## How the parts fit together

**Going closer gives you somewhere useful to go.** Follow the same
record from a mark into a working surface. Let its parts become the
next places a person can visit. For a glyph, graph or control that
opens into a space, read [Unfolding a component](references/unfolding.md).

**Icons carry information.** Borrow from strategy games. Use shape and
position to show what is happening and what someone can do next. Give
each family a recognisable root. A clock can change its hands to offer
a direction. A waveform can respond to real sound as a read-only badge
or inside a button. Keep the current action clear even when the picture
is still. For drawing, complements, data and variants, read
[Icon design](references/glyphs.md).

**UI elements compose.** Build a pick list that fits inside a message
and a toolbar that can grow into a docked workspace. Share visual defaults
and interaction behaviour. Let the host supply the subject, inputs and
permitted actions. Keep the familiar control in place as its meaning
changes and show its new purpose before someone acts. For tokens,
composition, configurable state and reuse, read
[UI element design](references/ui-elements.md).

Choose only the guides relevant to the task. When a control changes both
its drawing and its action, check the two together.

- [Visual language](references/visual-language.md) covers layout,
  dyslexia, reading order, colour and diagrams.
- [Motion and input](references/motion.md) covers gesture paths,
  interruption, reversal and focus.
- [Review room interactions](references/review-room.md) gives the specific
  launcher, history, marking and writing behaviour for Ops Bench.

For Ops Bench, read the [workspace conventions](../../../ops-bench/WORKSPACE.md)
and affected [outcome](../../../ops-bench/README.md#current-progress).
Use the [feedback plan](../../../ops-bench/FEEDBACK.md) for the next joint
walkthrough. Keep proposed interactions distinct from shipped behaviour.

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

## Design and assess

Choose one action that could look right and still mislead. For a view of
a record, name what should follow the latest version and what stays pinned.

- Identify how to restore each action by keyboard. Put instruction in
  contextual help. Keep consequences, focus, unsaved state and errors visible.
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

Exercise the affected paths in the actual host, using a real browser for web UI.
Vary width, text size, input method, theme and motion as relevant. Report
which paths were observed and which remain proposals. A screenshot
cannot establish keyboard operation, speech or recovery.

Evaluate function, intended behaviour, visual composition and ease of use
separately. Inspect the actual glyph and its neighbours in the live
application. Include changed data and interrupted motion. Report where
the result diverges from the brief even when every automated test passes.
