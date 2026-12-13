# Components for review

[Design](../REVIEW.md) · [Working room](../README.md#review-five-designs)

Start with a single question. Can the reader put the tools away and get
back to the same mark, wording and unanswered question? The browser
[caller](../tests/live.mjs) uses two independent contexts and a disposable
archive. The manual trial still needs a real speaker and listener.

## Boundaries

| Module | Give it | It owns | Keep with the caller |
|---|---|---|---|
| [Glyphs](glyph.ts) and [motion](glyph.css) | Registered name, current colour, optional `--glyph-size` and `--glyph-accent` | Two strokes on a 24-unit grid, state cues, reduced motion | Action, accessible label, focus and badge |
| [Quick actions](palette.ts) | A root, stable buttons, flyouts and activation callbacks | Hover, held state, directional navigation, diagonal path | What an action does, when to tuck and where to restore focus |
| [Surface](surface.ts) and [geometry styles](surface.css) | Positioned host, root, viewport and edge and dock controls | Four edges, float or push, pointer and keyboard sizing | Panel contents, draft, marks and assignment of controls |
| [Split](split.ts) | Two existing panes | Divider, keyboard and pointer adjustments | Which views belong together |
| [Keys](shortcuts.ts) | A selector, action handler and frame broadcast | Extra modifier, local preference, frame matcher | Browser conflicts and per-action alternatives |
| [Peers](peers.ts) | A named element in a sandboxed page | Visible candidates and reason for matching | Which candidates to mark |
| [Source](source.ts) | A named mark and a pinned page | Read-only literal matches for a marker attribute or tag helper | Interpretation, source maps, permissions and any patch |
| [Dictation](dictation.ts) | Composer, disclosure, save and status callbacks | Provisional ranges, corrections and recognition session | Permission, who receives the text and when to publish |
| [Reading](listen.ts) | A draft or visible text, status callback | Local voice selection and disposable highlights | What to read and when to stop |
| [Collection](collection.ts) | Current draft and storage access | Staged copies, citation offsets and write contention | Posting and the current author |
| [Steps](steps.ts) and [playback](walkthrough.ts) | Ordered targets, step cues and immutable message ID | Versioned step addresses, validation and one-use completion tokens | Authorisation, revisiting the view, clocks and delivery |

The room uses strict, erasable TypeScript. Node strips types when serving
a fixed list of modules. Type checking happens in `just review`. The
existing server and the sandbox bridge shared with the offline file
remain JavaScript. The room is the only integration so far. Some controls
still expect room-specific selectors and [styles](../review/room.css).
Do a second host trial before promising a general public component API.

## Constraints to exercise

- The launcher stays in one place while the tools unfold. A sheet starts
  368 px wide at the available height. A drawer starts 360 px tall. A
  pushed view keeps at least 180 px for the work. On a small screen the
  surface can borrow the other orientation or decline to push. Try reduced
  motion, the narrowest width and a larger text size with a long reply.
- Matching requires the same tag, declared role, display, font size,
  padding, border style and radius. The scan visits up to 4,096 elements
  and 512 named marks and offers up to 32. A centre-point visibility
  check can miss a partially covered control. Structural paths and
  ambiguous names are unsuitable for a durable component identity.
- Staging uses browser storage and Web Locks. A stale tab must reload
  before changing the collection. A combined draft keeps its own copies.
  A return walk starts only with an available new-comment draft. Clear
  the step wording before removing a mark that owns a caption or question.
- A comment and a step can be read aloud. A speech boundary ranges over
  visible text nodes, including linked words. Some local voices supply
  no usable boundaries. Playback timing is separate from speech. Moving
  between steps stops reading. No real voice is required for the suite.
- Private drafts, the five design frames and the room archive have
  different lifetimes. A view can change without reloading the room.
  Do not treat a browser signature or a saved link as authority.

## Next host trial

Describe a control with a stable ID, glyph, text alternative, current
properties, enabled actions and the event it emits. Render the same
declaration in a second host. Let a LuaD behaviour offer a named action
with typed arguments. Validate the schema and the caller's capability
at the host before dispatch. Test an unknown action, stale revision and
revoked permission. A presentation description cannot supply executable
code or grant itself a capability.

Run the same walkthrough over a service trace. Change working directory
and environment between the direct and mediated routes. An unavailable
read must never turn into a write. A repeat, missing step or changed
input must remain visible. A separate explicit action may request a new
run. An agent should be able to make that distinction from the structured
record alone.
