# UI element design

Start with one real task and the smallest thing that helps. Find the
existing [component boundary](../../../../ops-bench/ui/README.md#boundaries)
or the equivalent in the host. Try improving the shared behaviour before
copying a control or introducing another layer.

## Describe the part a caller can use

Write a short entry beside the component. Include only relevant options.

| Question | What the next caller needs |
|---|---|
| Where does it fit? | Purpose, smallest useful form and suitable settings such as inline message, compact tool or workspace. Name a setting where it would get in the way. |
| What must I supply? | Stable identity, accessible name, current value or state and permitted actions. Say who owns each piece of state and how the caller hears about a change. |
| What can I vary? | Optional glyphs, complements, labels, shortcuts, slots, theme roles, data inputs and transitions. Give the default and a useful fallback when absent. |
| What belongs outside? | The host decides domain wording, permission, persistence, submission, app-wide keys and where to return. The control owns its local interaction and releases what it acquires. |
| How does it end? | What closes, cancels or merely hides it, what survives, where focus goes, and which pending results must be ignored. |

Compose a button and a field into a picker. Compose quick actions, a
dock and panes into a workspace. Let callers take any useful smaller
part without importing the larger surface. Offer deep controls on demand.
An occasional “Mission Control” can be as dense as a mixing desk if the
everyday path stays clear and the way back is obvious.

## Resuming and clearing work

Ask what it costs to reconstruct an input and what it costs to bring it
back unexpectedly. A half-written reply often deserves to survive a
reload. A hover preview rarely does. Decide which subject the state
belongs to and how long it stays useful. Show what came back. Keep
dismissal separate from clearing. Name the scope of the reset and let
the person see when it has taken effect.

A popover can leave the rest of the app available. Use an inline warning
or an easy undo when that protects the work. Reserve a blocking dialog
for a decision that cannot safely be deferred. Say what survives and
what would be lost. Give the safe choice initial focus. Let Escape
cancel and return focus to a useful place.

**Try both paths with the same control.** In the feedback room, reopen a
draft with marks. Find **Deselect all** without clearing browser data.

- With plain marks and no dependent edits, clear them directly. Check
  that unrelated input survives and the marks stay gone on reopening.
- With words linked to marks, clearing can turn those references into
  plain text. This consequence warrants a pause. Choose **Keep selection**
  and check the links and draft are intact. Repeat and confirm. Check
  that the words survive as a whole-design draft and the links are gone.

The justification for interrupting is the loss of relationships that
give the words meaning. A generic confirmation on every reset would
interrupt the first path for no corresponding benefit.

## Make the behaviour configurable

Separate a stable control from the choices a particular host makes.
For each state, identify what can change, the event that changes it,
the current action, optional companions and a way back. Use the same
state to drive the [icon](glyphs.md), label, keyboard route and command.
Expose useful properties individually. A caller may bind the direction
to a dock edge without enabling a flyout or changing the theme.

For example, a quick toolbar can offer a workspace action beside its
launcher. On opening, the launcher stays fixed, the destinations move
into the panel and the adjacent action becomes Return. Specify which
path is taken on a reversal or a dock change during travel. Compare
this composition with a plain button in an inline message. No panel,
dock or global key handler should be required for the button.

## Let a small part open into a working surface

Treat a live glyph as a small information graphic. Pick a real question.
For “where is work waiting?”, a queue mark might show the number waiting
and the age of the oldest item. Say which feature carries each measure,
show the scale and give the same reading in words. Distinguish an empty
queue from a lost feed. A reviewer's view might instead show unanswered
questions. Show the change of measure before anyone compares the counts.

Try four independent changes while a task is selected.

- Change **detail**. Open the glyph into a list, then a task editor.
  Allow direct keyboard entry. Keep the subject and the active end of
  a selection across the handoff from a drawn scene to a DOM field.
- Change **perspective**. Let the person rebind a supported input,
  preview it and revert it at runtime. Keep the original data available.
  A profile supplies a starting point. It grants no authority.
- Follow **a connection**. Show why another team has come into view.
  Keep a way back to the task, including when that link disappears.
- Keep **a companion**. Pin the worker's pane and navigate elsewhere.
  Reorder the workers, then remove the worker. The pin must never show
  or contact the new occupant of the old position.

For a Liminal exercise an inbox item can refer to an addressed Lua D
behaviour. Let the behaviour define how the shared thing changes and
which actions it offers this caller. It can also describe how a control
responds to events. Let the host present those actions in a message,
on a map or in a table. Closing a presentation releases its local work
without ending the shared activity. Check the intended subject and
current permission again at the point of action.

SVG, a dense WebGPU scene and native DOM controls are possible renderings.
Try the same task with the scene unavailable. Check one focus target,
one activation and one resulting edit when the renderer changes mid-gesture.
If the destination changed, cancel the gesture and let the person choose
again. Test [the whole journey](../../../../ops-bench/WORKSPACE.md#let-the-person-choose-what-comes-close).

## Fit the actual host

- Choose named roles for ink, surface, accent, warning, type, size, stroke,
  spacing, padding, corners, borders, glass and motion. Look for existing
  defaults first. Scope theme and instance overrides deliberately. Put
  differently themed instances side by side and change one dock edge.
- Use [alignment and space](visual-language.md)
  before edges and fills. Soften corners lightly. Avoid heavy rounding
  and blocky backings. Fit temporary backing to the content. Test busy
  backgrounds, contrast, forced colours, reduced transparency, enlarged
  text, narrow layouts and both themes.
- Prefer native semantics. Keep focus visible independently of selection.
  Show the current action before activation. One “Interact” control can
  become “Open” at a door and “Move” at a crate. If context changes
  between press and release, prevent an unintended action. Show unavailable
  states and errors with a reason and a way back.
- Trace pointer, touch and keyboard entry, action, cancellation and return.
  Make hover discoveries available without hover. Keep global shortcuts
  out of text composition. Give Escape to the nearest active layer first.
  Check reading order, target size and accessible output in the host.
- For [motion](motion.md), let menus and panels emerge smoothly from
  the control and return to it. Keep a landmark still. Try opening, folding,
  interrupting and reopening with normal, reduced and disabled motion.
  Keep the same focus and edits. On disposal release listeners, capture,
  subscriptions and pending work without clearing another owner's state.

## Challenge the boundary

Try the same implementation under different wording and actions. For a
picker, first find an element, then link selected words to a reference.
Keep an old result, change the query and activate the old result. Dismiss
the picker while a response is pending. Neither path should change a draft
or reopen a dismissed list. Check that a valid second result still works
and a refused choice leaves the selection and recovery action reachable.
Distinguish a component retiring its buttons from a caller accepting a
late response and creating a new list.

For proposed generated UI, try a deterministic Lua D behaviour selecting
a registered part in a Liminal message and mapping supplied values
to its named properties, transitions and actions. The host validates
the description, supplies data, renders and executes permitted actions.
Try an unknown binding and a workspace requested inside a message.
Keep the last usable view or offer
a compact alternative with an explanation. Revoke an action while
the message is open. A delayed event must respect the new permission.

Show the actual caller, a failing example and what remains untried.
Two uses in one application establish local reuse. To claim portability,
try another host with its own focus order, themes, actions and lifecycle,
without the first host's storage, global shortcuts or services.
