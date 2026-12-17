# Roost graphical view

Run `gui/build` from the Roost directory. Keep `target/release/roost-gui/`
beside the release executable. The build uses the installed Rust
`wasm32-unknown-unknown` target, Node and, on macOS, Swift with AppKit
and WebKit. There are no npm packages or external production crates.

From a project directory with the release executable on PATH, run one of

```sh
roost gui
roost gui 2 --web
roost gui 2 --url
```

The first opens a Mac window, or the system browser on Linux. The second
opens slot 2 in the browser. The third prints a private launch address for
this machine. Treat the full address as access to the running conversations.
Keep the process running while using the browser. Ctrl-C ends the adapter.
Closing the Mac window ends its adapter. The headless host keeps working.

## Using the standalone client

**Resume session** browses saved Codex sessions here or across projects.
Type to filter the visible page, choose **Search titles** to search beyond
it, or paste a thread UUID and choose **Open ID**. A live badge identifies
a slot already open in this directory's Roost host. A terminal using
`roost open THREAD_ID` shares that slot. Each view keeps its own draft.
An independent Codex process can still write to the same saved history.
Finish its turn before switching.

Start or switch conversations, type, and press Enter to send or steer.
Shift-Enter inserts a line. While a turn is running, Ctrl-Enter queues
a message. Stop interrupts the running turn. Each conversation has its
own draft. Answer approvals and provider questions in the terminal.
Voice, history search, skills and terminal key maps remain terminal features.

Select words and drag the message's chain handle to a message, name or
sidebar conversation. Alternatively, click one handle, switch conversations
if needed, then click another handle or name. The handle by the title
references the conversation itself. Escape cancels a pending connection.

**Links** lets you label a connection, follow either end, remove it or export
JSON. Links and drafts live in this window. Save links before closing or
reloading. An export contains the two references and an optional label.
It includes explicitly selected source passages and omits display previews.
Treat it as private. Creating a link sends no message.

The client holds one live Roost view at a time, with the host's recent
512-item / 256 KiB window. Older items may fall out of it. It checks the
adapter context, slot, thread and available turn and item IDs before
following a reference. Local numbers are meaningful only in that context.
A name identifies an occurrence on an item. The client never infers that
two identical names refer to the same person. Missing or changed text is
reported instead of searching for a similar quote.

## Embed in a web application

Serve `surface.mjs`, `text.mjs`, `icons.mjs` and `surface.css` together.
Include `lexer.wasm` for optional syntax colouring. The renderer can run
without the launcher, Roost host or provider. Supply your own records.

```js
import {surface, lexer, referenceTarget} from './roost-gui/surface.mjs'

const mount = document.querySelector('#reading')
const view = surface(mount, {highlight: await lexer()})
await view.ready
view.put({
  key: 'entry-7',
  source: {document: 'notes', revision: 4, entry: 7},
  author: 'Observer',
  authorSource: {station: 12},
  text: 'The first change was **here**.'
})

mount.addEventListener('roost-reference', e => console.log(e.detail))
mount.addEventListener('roost-link', e => console.log(e.detail.from, e.detail.to))
const detach = referenceTarget(document.querySelector('#elsewhere'), ref => {
  console.log('Dropped on another object', ref)
})
// On unmount call detach() and view.destroy().
```

- Use an empty element per instance. Each has its own shadow root.
  The parent supplies size, scrolling, persistence and navigation. The
  component registers no global keyboard, wheel or zoom handlers.
- Supply a nonempty string `key`, a JSON-compatible non-null `source` and
  string `text`. Keys identify rows within a mount. The host decides what a
  source identifies. Keep credentials out of references. Optional fields
  include `author`, `authorSource`, `at` (Unix milliseconds), `tone` and
  `fold` (a summary for initially collapsed text).
- Pass new records to `put` to append or update. `replace(items)` reconciles
  order and membership by key. `remove(key)` drops a row. Bound the records
  supplied to a mount. `element(key)` returns its current element.
- `selection()` returns a reference for a selection inside one record.
  `roost-reference` and `roost-drag` carry `{source}` or
  `{source,start,end,quote}`. Offsets are half-open UTF-16 indices in the
  supplied string. A selection spanning formatted runs includes intervening
  source markup. `roost-link` carries `{from,to}`. Events bubble.
- `referenceHandle(element, read, emit)` and `referenceTarget(element, accept)`
  work outside the renderer. Both return cleanup functions. The first reads
  a reference and emits `(type, ref)`. The second passes `(ref, target)` to
  the host. Native drags use `application/x-roost-reference+json`. Validate
  external drops against your own data before acting on them.
- Resolve the source to a key in your application, then call
  `view.locate(key, ref)`. A match gives `{node, range?}`. Use standard
  `getClientRects()` on the range or node in your own coordinate system.
  A passage must still match exactly. Pass `{allowSource:true}` as a third argument
  to allow expansion of a folded item or reveal delimiters hidden by
  formatting. Re-measure after content or layout changes.
- Set `references:false` for a passive view without link handles. Customise
  the `--roost-ink`, `--roost-font`, `--roost-line`, `--roost-muted`,
  `--roost-panel` and `--roost-accent` CSS properties or style the `item`,
  `meta`, `name`, `avatar`, `stamp`, `actions` and `content` shadow parts.
  A custom `format(text, origins, highlight, raw)` can return a DOM node.
  Map each selectable text node to its source start with `origins.set`.
  The default uses text nodes, folds, tables and fenced code, with a
  plain-text fallback for oversized or complex messages.

## Embed on desktop

Bundle `target/release/roost-gui/embed.html` as a trusted local resource.
It includes the renderer, styles and Wasm. A web view can use `window.roost`
once ready. No server or Node process is required for this path.

For AppKit, include [RoostSurface.swift](macos/RoostSurface.swift) and add
`try RoostSurface(document: url)` to your view hierarchy. On its `ready`
event, call `try await surface.replace(records)` on the main actor. It
also supports `put`, `remove`, `selection` and `rectangles(_:reference:)`.
Rectangles are in CSS pixels relative to the web viewport. `onEvent` receives
the event name and payload. See [the native test](tests/WebKit.swift).

## Verification

Run `gui/check` from Roost. It builds the release, checks the modules,
starts a private host with the scripted provider and drives a fresh
headless Chrome profile. Set `CHROME` to the executable outside the default
Mac installation. On macOS it also runs the offline embed and live view
in WebKit. No model account, microphone or existing session is used.
See [measurements and limits](../research/README.md#graphical-view--2026-12-18).
