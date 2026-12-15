# Components for review

[Design](../REVIEW.md) · [Working room](../README.md#review-five-designs)

Start with a single question. Can the reader put the tools away and get
back to the same mark, wording and unanswered question? The browser
[caller](../tests/live.mjs) uses two independent contexts and a disposable
archive. The manual trial still needs a real speaker and listener.

## Boundaries

For reuse outside the room, exercise the same control in a second
application with its own actions, wording, focus order and colours.
Import it directly, without a room, archive, network connection or
global shortcuts. Use the same glyph for the same action and give each
button a name that makes sense in its host. Check two instances, keyboard
focus, narrow layout and reduced motion. Two callers in the review room
establish reuse within that room. Cross-application use needs its own
evidence.

| Module | Give it | It owns | Keep with the caller |
|---|---|---|---|
| [Room scope](room-scope.ts) | The page URL | Recording identity, storage keys, server paths, shared links and tagged return state | Storage access, locks, delivery and the choice of address |
| [Glyphs and buttons](glyph.ts) and [motion](glyph.css) | Action ID, glyph name, accessible label, optional shortcut and state | Drawing, directional variants, accessible state and one count badge | Dispatch, focus, current action and meaning of the count |
| [Feathered backdrop](mist.css) | A positioned group with `.ob-mist`, paper colour and optional blur and feather sizes | One masked backdrop per group, opaque fallback | Intrinsic size, hit areas, contrast against the actual page |
| [Quick actions](palette.ts) | A root, stable buttons, flyouts, activation callbacks and frame departure time | Hover, held state, directional navigation, diagonal path and edge return | Action meaning, tuck policy, frame messages and focus restoration |
| [Design deck](history.ts) | Designs and chronological save indices | Return card, visible saves, keyboard path | Choosing and pinning the actual revision |
| [Quick feedback](feedback.ts) | The existing composer, column and Comment button | Side placement, viewport fit | Draft, selection, identity, staging and delivery |
| [Selection tray](selection.ts) | Ordered marks with ID, label, design, version and save number, visibility and busy state | Keyed items, captions for clipped names, keyboard travel, removal focus and docking | Visiting a saved view, protecting citations, converting steps and restoring focus when empty |
| [Choices](choices.ts) and [ranking](match.ts) | Search field, list, labels in source order and button factory | Bounded matching, original indices, arrows and Enter | Candidate scope, selection state, stale results and dismissal |
| [Help](guide.ts) | Review root, labelled controls and optional settings callback | Group overview, connected detail, shortcut hints and keyboard travel through topics | Entry point, topic destinations and Escape priority |
| [Surface](surface.ts) and [geometry styles](surface.css) | Positioned host, root, viewport, edge and dock controls and optional tuck button | Four edges, float or push, pointer and keyboard sizing, suppression of clicks after dragging the tuck button | Panel contents, draft, marks and assignment of controls |
| [Split](split.ts) | Two adjacent panes in a flex column | Divider, keyboard sizing, pointer capture and rollback on cancellation | Pairing, tab actions and preserving reading positions while folded |
| [Keys](shortcuts.ts) | A selector, action handler and frame broadcast | Modifier choice, per-action rebinding, local preferences and frame matcher | Browser conflicts and dispatch |
| [Peers](peers.ts) | A named element in a sandboxed page | Visible candidates and reason for matching | Which candidates to mark |
| [Source](source.ts) and [code](code.ts) | Named mark, pinned page and invoking button | Literal candidates, line numbers, syntax colours, navigation and focus return | Interpretation, source maps, permissions and any patch |
| [Dictation](dictation.ts) | Composer, disclosure, save and status callbacks | Provisional ranges, corrections and recognition session | Permission, who receives the text and when to publish |
| [Field controls](field.ts) | Panel, status callback and a way to stop competing audio | Active field, disclosure, explicit start, insertion of final phrases and cancellation | Provider configuration, drafts and publishing |
| [Walkthrough dictation](private-voice.ts) and [audio frames](voice-frames.ts) | Operator-selected ears port, explicit start and field callbacks | Private handshake, mono 16 kHz audio in blocks of up to 320 samples, final phrases and cancellation | Trusted local peer, field lifetime, selection and publishing |
| [Capture](capture.ts) | Clicks, selected text, gestures and optional local speech or tab stills | Temporary evidence, timing estimates and draft cues | Public targets, approved content and delivery |
| [Live captions](margin.ts) | Ordered targets, visible rectangles and editable speech | One set of editors beside marks or in the transcript, insertion mode and scroll position | Frame isolation, event order and committing changes |
| [Tab frames](frames.ts) | Playing video from a chosen tab, relative clock and failure callback | Six reusable surfaces up to 720 × 480, sampling and a still within 250 ms of a mark | Consent, stopping tracks, private evidence lifetime and gaps |
| [Voice settings](voice-settings.ts) | Settings host, preferences and capture state | Local voice and rate, input meter, session report and explicit model checks | Operator policy, trusted peer and permission to change a shared model |
| [Walk editor](walk-editor.ts) | Ordered draft marks and captions | Grouping, merging and a map from old to new positions | Remapping citations and evidence before persistence |
| [Phrase labels](readings.ts) | Caption and reviewer-selected words | Speaker and tone annotations, edit invalidation and display | Saving the draft and deciding when to share it |
| [Walkthrough speech study](walk-voice.ts) | Playback, exact text, timed Voicecore chunks and native sample position | One-use request, timing provenance and completion after drain | Rendering, speaker clock, stopping the sink on seek or pause and displaying cues |
| [Reading](listen.ts) | A draft or visible text, status callback | Local voice selection and disposable highlights | What to read and when to stop |
| [Collection](collection.ts) | Current draft and storage access | Staged copies, citation offsets and write contention | Posting and the current author |
| [Steps](steps.ts) and [playback](walkthrough.ts) | Ordered targets, step cues and immutable message ID | Versioned step addresses, validation and one-use completion tokens | Authorisation, revisiting the view, clocks and delivery |

The room uses strict, erasable TypeScript. Register each browser module
and stylesheet in [the asset list](../review/assets.txt). The server reads
the list for each `/ui/` module or stylesheet request and strips types
before serving JavaScript. The [asset check](../tests/review-server.mjs)
adds and removes a module and a stylesheet in a disposable room.
Refresh the page after adding a listed asset. Changes to the server code
itself require a restart. Type checking runs in `just ui` and `just review`.
The existing server and the sandbox bridge shared with the offline file
remain JavaScript. The [offline trace viewer](trace.ts) is the only
other host. It imports [glyphs](glyph.ts) alone and needs no room module,
but it copies room tokens into [its styles](trace.css) and publishes
`reviewState` for the room bridge. Glyph buttons add no globals or
listeners and create elements in the document the caller passes, or the
global one. [Their styles](glyph.css)
still read unprefixed `--accent`, `--button`, `--glyph-size` and
`--glyph-accent`, any ancestor's `data-edge` and the root's `data-motion`.
[Choices](choices.ts) reports an empty or truncated list as elements,
assigns `on*` handlers to the field and list, clears the field and takes
focus when bound. Some controls still expect room-specific selectors and
[styles](../review/room.css). Two room callers or a viewer from this
project do not establish cross-application use. Try a host with its own
meanings for those names before promising a general public component API.

## Recording rooms

`server.mjs --recording <file>` reads the file once. The SHA-256 of its
raw bytes names the room at `/r/<hex>/`, which hosts design E alone.
The rendered viewer page has its own SHA-256 as the E revision, so a
viewer change adds a revision without moving the room. Replacing the
input file after start changes neither. Each room keeps its own archive,
`recordings/<hex>.sqlite`, under the data directory.

[`live.ts`](../review/live.ts) builds one `roomScope` from the address
and injects it. Components never read `location` themselves.

| Caller | Receives |
|---|---|
| Stored drafts and settings in `live.ts` | `room.key(name)` |
| [Collection](collection.ts) | `room.key('collection')` as its storage and lock key |
| Post intents ([receipt](receipt.ts)) | `room.key(draftKey)` as the record and lock key |
| [Tree](tree.ts) | The scope. `recording` selects one group and notes use `key('tree.' + id)` |
| [Source](source.ts) | `room.design`, which accepts only E with a 64-hex version in a recording |
| [Voice settings](voice-settings.ts) | `room.models`, plus shared preferences through the stored helpers |
| Events, posting, links and history | `room.events`, `room.messages`, `room.link`, `room.save` and `room.recall` |

- **Addresses.** Only `/` and `/r/<64 lowercase hex>/` are accepted.
  Anything else throws instead of falling back to the ordinary room.
- **Keys.** The ordinary room keeps `bench.room.v1.<suffix>`, so existing
  saved work still loads. A recording uses
  `bench.room.v1.record.<hex>.<suffix>`. Each new suffix is private by
  default. Through `room.key`, only `author`, `theme`, `accent`, `motion`,
  `readingRate`, `readingVoice` and `inputMeter` are shared preferences.
  [Shortcuts](shortcuts.ts) (`bench.room.v1.modifier`, `bench.room.v1.keys`)
  and [surface layout](surface.ts) (`bench.surface.v1.<root id>`) bypass
  the scope and stay shared across every room on the origin.
- **Locks.** A Web Lock uses exactly the key of the record it serialises.
- **History.** `save` tags walk return state with the recording.
  `recall` accepts only a matching tag. Untagged entries are accepted only
  in the ordinary room. Occurrence and walk origin stay out of shared
  links. `link` keeps the path, including the `/r/<hex>/` room prefix,
  and the query. It replaces only the hash, which addresses a place
  within that room.
- **Limits.** Browser storage belongs to an origin, which includes the
  port. Scoping separates rooms within one origin. Any script on the
  origin can read every key, so scope is not access control. Identical
  bytes always reopen the same room, even under a different file name.
  Another `--data` directory separates only the server's messages and
  revisions. Private browser drafts for the same bytes on the same origin
  are still shared. A different origin or port, or another browser
  profile, separates them, along with the preferences. A recording ID
  grants no authority.

The [scope check](../tests/room-scope.ts) covers keys, preferences, tags,
paths, rejected addresses and an intent written under a held lock. The
[recording check](../tests/recording-room.mjs) runs two recordings on one
port, file path, data directory and message ID. The ordinary root and
the other recording return 404, and a restart reuses the earlier message.

## Changing a control

Use `just ui` for the browser-free checks. Add a failure case beside
the affected component. The host supplies the label, action and state.
Keep new primitives independent of the service and archive. Give each
glyph a registered name. Directional variants share a landmark stroke
and declare whether they follow the edge or the reading direction.

Use `iconButton` to create an action or `adoptIconButton` to keep a host
button and its children. Change the drawing and name together with
`setIconAction`. Use `setIconState` for pressed, expanded, disabled and
badge changes. An aria-disabled button stays focusable. Guard dispatch
in the caller. A badge reports one count and adds its meaning to the name.

Both element search and citation search keep the original record order
within each tier. Exact matches precede prefixes, ordered word starts
and ordered characters. Case and accents fold. Ranking considers the
first 4,096 labels, skips labels longer than 256 UTF-16 units and rejects
queries over 120 units. The picker renders up to 80 buttons. Element
search reports truncation. Citation search starts with at most 32 marks.
The ranking limit does not bound the bridge's initial scan of named elements.

The [room](../review/room.css) sets the shared icon size, gap, padding,
radius, rule, glass, shadow and motion tokens. A new surface should use
those values and honour both reduced motion and the room preference.
Exercise the integrated control with `just review "$CHROMIUM"`. The
[toolbar trace](../tests/toolbar.mjs) measures the actual buttons during
motion and checks focus, drafting and the destination after reversal.
Review the rendered result alongside its neighbours before handoff.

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
- The [code reader](code.ts) accepts up to 1,048,576 UTF-16 units.
  Show at most six literal candidates, with two lines either side or
  eight on request. Clip surrounding fragments to 160 units. Render text
  nodes only. A match in a comment can look like a declaration.
  [Exercise ambiguity and clipping](../tests/source.ts) separately from
  [fetching the original revision](../tests/live.mjs).
- Staging uses browser storage and Web Locks. A stale tab must reload
  before changing the collection. A combined draft keeps its own copies.
  A return walk starts only with an available new-comment draft. Clear
  the step wording before removing a mark that owns a caption or question.
- A comment and a step can be read aloud. A speech boundary ranges over
  visible text nodes, including linked words. Some local voices supply
  no usable boundaries. Playback timing is separate from speech. Moving
  between steps stops reading. No real voice is required for the suite.
- The [room](../review/live.ts) keeps the walkthrough step and starting
  save through Quick and Resume reply. Changing layouts pauses the timer.
  An interrupted frame may finish loading while folded. Only the active
  player can show it. The [toolbar check](../tests/toolbar.mjs) delays a
  frame, then checks a deliberate design change separately.
- The optional local dictation route applies to capture, captions and
  questions. A missing private acknowledgement stops the attempt before
  microphone capture. The [browser check](../tests/private-voice.mjs)
  uses a generated tone and simulated peer. The [frame check](../tests/voice-frames.ts)
  covers the final short block and queue exhaustion. Verify a real
  deployment separately, including its recording and retention policy.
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
