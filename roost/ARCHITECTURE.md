# Roost architecture and maintenance

Roost lets people use the same conversation from different views. Closing a
view leaves the work running. A provider owns its native conversation. Roost
coordinates access to it and keeps what its backend cannot send again.
Text that a backend keeps in a file is [read from the
file](#reading-what-a-backend-keeps-in-files) and not held.

Keep this document current when ownership, dependencies or process lifetimes
change. Put user instructions in the [README](README.md), experiments in
[research](research/README.md) and the reasoning behind durable decisions in
the [decision log](../docs/decisions.md). A feedback list can be cleared
without losing the rules here.

## Where a change belongs

| Directory | Owns | Keep out |
| --- | --- | --- |
| [src](src) | CLI arguments and composition of the executable | Provider handshakes and rendering |
| [core](core) | Conversation state, bounded records, [positions of text kept in files](core/source.rs), provider contract and local wire format | Concrete providers, launch policy and views |
| [daemon](daemon) | Attached clients, dispatch, workspace persistence, queues and shutdown | Terminal state and native provider message formats |
| [providers](providers) | Codex projection, external adapter bridge and process transport | User interface and project selection |
| [client](client) | Connection selection, history queries and native command discovery | Daemon state and drawing |
| [terminal](terminal) | Input, drafts, speech helpers, layout and painting | Choosing which host process to start |
| [gui](gui) | Browser and desktop views, local web bridge and trusted window launcher | Independent host selection policy |
| [plugins](plugins/README.md) | Executables for Claude Code, Lyx, KKS and optional helpers | Dependencies on a renderer |
| [harness](harness/README.md) | Portable native protocol types, framing and generated method tables | Process launch, sockets and Roost state |
| [markup](markup) | Shared text interpretation | Session and provider behaviour |

These boundaries compile into the existing executable and optional helpers.
A crate boundary costs no extra running process. A Rust dependency points
from a consumer to a service it uses.

```text
roost (CLI)
├── terminal → client → core
└── daemon → providers → core

client, providers and plugins → harness protocols
terminal and GUI lexer → markup
```

The [dependency allowlist](../tests/boundaries.py) records the exact permitted
edges, including local paths. QAT, its terminal and view primitives, and
Lodestone stay usable without Roost. Keep production dependencies local.
Communicate with harnesses over their protocols. Never link a vendor runtime
into the reader or either renderer.

## Session ownership

By default the first built-in launch starts one daemon per private user
registry. The daemon admits a project and provider over a private Unix
socket. Each runtime has its own provider process, command queue and
listener. No runtime changes the daemon's working directory or environment.
Each provider starts with the requesting client's environment, passed over
the private socket for that launch. Closing a listener leaves the others
running. With no runtime left the daemon can exit.

An endpoint's socket generation and slot identify a live conversation.
The provider's native ID identifies a saved conversation in its account.
There is no global ID for an unsent draft across restarts. A view pins its
endpoint before acting and rejects a replaced socket. The web page receives
opaque handles. Only the trusted launcher selects a path or executable.

Built-in clients check a fingerprint of selected launch variables before
reusing a managed endpoint. This catches accidental profile changes within
one OS user. It cannot detect an account change inside a file or provide
isolation against another process running as that user. For custom identity
selection use `ROOST_IDENTITY`. A different profile cannot occupy an already
used provider socket in the same project. Keep earlier hosts reachable until
their work ends. They predate this check. Custom adapters, manual serving,
observers, demos, disabled registries and overlong paths can use standalone
hosts.

- Route capabilities, approvals, credentials and replies to their owning
  conversation. Preserve read-only observers. Fail closed on a stale target.
- Start runtimes on demand. Browsing a list must not start a worker per row.
  Reuse processes only across compatible identities, settings and permissions.
  A failed provider must leave unrelated providers usable.
- Keep unsubmitted text, stashes, selection and scroll position with the view.
  Queued work belongs to the host. A turn ending does not prove the worker is
  idle. A background task or outstanding control may still need it.
- Bound queues, frames, retained history and outstanding requests. Give waits
  deadlines. Keep slow provider calls and history scans off the input path.
  Wake the affected views when work changes. An invisible session needs no
  frame buffer or redraw loop.

## Working from earlier messages

The CLI maps `longhand` to the existing `touchstone` provider key before
routing. The terminal displays Longhand. Registry identities, JSON, sockets,
MCP names and history paths stay unchanged, including across upgrades.

[Longhand](../touchstone/SPEC.md) owns session storage, source identity,
instructions and tool inheritance. Roost is a client. The native route
starts `longhand --stdio` as an external provider, using the client's launch
environment. Longhand gives the launcher the project directory, selected
history checkout and pinned system prompt. Roost uses the same bridge
regardless of Longhand's inference provider. Longhand starts its own
ephemeral Codex app server or Claude Code CLI on demand. On macOS its
inference process can use [Responses](../touchstone/tools/README.md#direct-responses-on-macos) over streaming HTTP or a WebSocket.
It can also use a custom launcher. Existing Roost provider sessions stay independent.
The client can pin a displayed
message via its recorded turn and item identity. It never captures another
copy. The [terminal check](tests/touchstone_native.py) drives this route
through both the device daemon and a project host. During an upgrade,
an [older daemon](tests/touchstone_upgrade.py) can reject the Touchstone
provider or socket name before launch. In those two cases the client
starts a project host with the same identity checks and device registration.
Other failures propagate. Existing sessions keep running.

Roost links no Touchstone crate and opens no Touchstone history. The
[dependency check](../tests/boundaries.py) refuses a Touchstone edge from
any Roost crate and a Roost source file including one by path. A backend
offers the actions on kept references by advertising `references` in its
greeting. `longhand --stdio` does. Codex and Claude driven directly do not. Their
conversations are not recorded in Touchstone's format, and a request there
is [refused in the backend's name](tests/touchstone.py) before anything
is sent.

For a backend offering them, the [daemon](daemon/host/references.rs) checks
the conversation and view generation under the host lock and forwards one
`reference` request with the action, its argument and the conversation.
It waits for one private reply outside the lock, for at most 30 seconds.
The reply is text for the view. After a lost reply the outcome is unknown,
and the notice says to list before retrying. [Touchstone](../touchstone/tools/references.rs)
resolves every reference in its own history. No reference request starts
a model.

Selection is explicit. Roost names each chosen message by the run and item
identity it was shown under, with the displayed text and any byte range.
Longhand compares the text with its recording and refuses a difference.
With nothing selected, Keep means the final answer of the newest turn.
Roost names the run of the newest prompt entered in the room and nothing
else. The room remembers that run after a long turn pushes the prompt out
of the display. A view sends the generation it has seen with every Keep,
so one that is behind keeps nothing.
Longhand alone decides whether a run recorded a successful answer, by
one rule for the default and for a selected answer.
After a failed turn it refuses. It never falls back to an earlier answer,
commentary or partial text. The [keep check](tests/touchstone_keep.py)
drives both cases through the real binary.

## Reading what a backend keeps in files

A backend can name a file and a byte range in place of an item's text or
a call's output. The [adapter contract](plugins/README.md#text-kept-in-a-file)
states the rules. The host records the position as one entry, whatever
the length, and reads nothing. A reader takes a long range as consecutive
[pages](core/source.rs) of 64 KiB at fixed offsets from the start of the
item and numbers them itself. Whoever reads a page moves each inner end
forward to the next line start, by a rule that depends only on the bytes
after that end. Neighbouring pages therefore agree without reading each
other and cover the item exactly once.

- The [terminal view](terminal/ui/window.rs) asks the host for positions
  with `/3` on its view request. It holds an item as its last page and
  makes any other page when a frame reaches it. It keeps the text of
  pages on screen and lets go of pages the screen has left. A page after
  the first has no heading and no gap, so an item reads as one message. Jumping to the oldest row measures nothing on the
  way. The file's size and time are compared on every look. A change lays
  the page out again and a range that no longer fits shows one line.
- A page is laid out alone, so it is [handed](terminal/ui/carry.rs) what
  the pages before it leave open: a code fence with its lexer part way
  through the code, a script named by the item's first line, or a line
  longer than a page that is cut part way through. The rest of such a line
  opens and closes nothing. That state is only ever stepped from the page
  before, at any offset in an item of any size, and never guessed. Reading
  on costs no read. A look reads at most 32 pages, 2 MiB, to reach a
  state. A page further than that from every state held is shown plain,
  and the event loop walks towards it 32 pages at a step, looking for
  input between steps, then draws the page again. Each repaint drops the
  requests and only pages on screen that are still plain renew them, so
  nothing is walked for a page that has left the screen and the loop
  waits as usual once none is wanted. Up to 1,024 states of 64 bytes are
  held for an item, for each of two panes: one for each page read and
  one every 32 pages of a walk, the least lately used let go first. They
  belong to one size and time of the file. After a change, rows already
  drawn stay until the state in the new file is known. A table or a
  Mermaid diagram that a page end divides is drawn as two parts, and an
  item of several pages that is one JSON value is drawn as prose.
- A call's record names its file in a `raw-file` section and holds the
  first 4 KiB of output, then one line that gives both sizes and says to
  open details and press Enter for all. The [output pane](terminal/ui/output.rs)
  walks the same pages from the call's details, made as they are reached.
- The [export](core/model.rs) that search reads streams every entry and
  every page and holds none of them. A page of a file is read by the
  thread that writes it to the socket, outside the host's lock, through
  one buffer on its stack. A hit opens at its line. A call's row there
  leaves its output to the pages, so a line is found once.
- A text item still streaming past the item limit holds its newest text
  within that limit, under one line that says the earlier text is not
  held. The complete item replaces it.
- Readers that ask with `/2` or nothing, including the graphical view,
  `show` and `events`, are sent text for the newest bytes within the
  history limit and a one-line statement for the rest.
- Keep names a selected item kept in a file by run, ID and range, with no
  text. The [daemon](daemon/host/references.rs) checks the range against
  the item's length and reads no file.

The host asks once, when a backend names a file, whether it is a regular
file that holds the range, and refuses the event otherwise. A real file
therefore bounds an item, and nothing else does: there is no largest
item. A text item keeps its limit of 32 KiB, or 128 KiB for a prompt.

## Entries that leave the window

Every conversation holds a window of its newest 512 entries and 256 KiB
of their text. Codex pages older history from its own store, and a slot
that follows another program's record has that record, so those drop
what leaves the window. An adapter is never asked for older history
again. The host therefore writes each entry that leaves such a
conversation's window to a [file of earlier entries](core/earlier.rs),
one per conversation, and holds nothing for it. Short text that a backend
sent inline has nowhere else to be read from. An entry whose text is in
the backend's own file is written as its position.

- A record carries its length before and after it, so the file is read in
  either direction from any record's end, a bounded piece at a time. The
  view's header names the file, the length written so far and how many
  records no longer stand. A reader never looks past that length, so it
  never reads a record that is still being written. Nothing is synced:
  the file lives as long as its host, and the backend has the record.
- The [terminal view](terminal/ui/earlier.rs) follows the window alone.
  When its reader goes further back it reads the file a piece of 16 KiB
  at a time, holds the pieces around the screen and lets the rest go,
  the window included once the reader is a piece above it. Following
  again holds the window alone. Jumping to the oldest entry reads the
  first piece and nothing between. A search hit or a Keep on an earlier
  entry finds it in the file.
- The export walks the window and then the file, newest first, turning
  each record into its row where it lies in the block that was read.
- Readers that cannot follow the file, which are `show`, `events` and the
  graphical view, are sent the window under one line: `[N earlier entries
  are not shown here · the terminal view and the export reach them]`.
- An entry can change for as long as its turn runs. A change to one that
  has left the window marks its record as replaced and puts the entry
  back as the newest, so there is one version and every reader sees the
  final form. A second file beside the first, a [table of
  places](core/earlier.rs) by a hash of turn and key, finds the record
  without holding anything per entry. The table is emptied when no turn
  with records runs. A call that left without its result is brought back
  and marked `no-result` when its turn ends. An entry of a turn that has
  ended does not change.
- Keep [checks the selection](daemon/host/references.rs) under the host's
  lock, reads the file once outside it and refuses as stale if the
  conversation, its file or its count of replaced records changed
  meanwhile.
- The files hold conversation text. They live in a [directory beside the
  host's socket](daemon/host/shelf.rs), named from the socket's whole
  file name, with mode 0700 and a marker the host wrote. The files have
  mode 0600 and numeric names. A host removes its files when it stops and
  removes those a killed host left when it next starts. Before either it
  proves, without following a link, that the directory is a real one it
  made and its user owns. It removes only files with the names it writes
  and unlinks one only when it is the file it has open. A path that fails
  the proof is left as it is: the host says so once in each conversation
  and keeps every entry in memory instead.

Memory therefore follows the window, never the conversation's length or
the bytes behind a file. The [measurements](research/README.md#conversations-kept-in-files--2026-12-20)
give the figures and what remains.

## Extending Roost

For a capability already understood by the clients, teach the adapter how
to advertise it and translate its operations. Renderers should consume the
same discovery data and stay independent of provider names. Preserve native
operations with their own validation and approval rules. If a provider
cannot perform a requested action, explain that at the point of use.

Core owns the [tool call record](core/data/activity.rs). An adapter or
projection states a call's name, label, status and typed sections under the
provider's call ID. Views group and format records without knowing which
tool or provider made them. Add a section type or fact in core before
teaching a view to show it. Meaning is established where the provider is
known: an adapter types a section from the tool's own definition and lists
everything else by name. The record is what is retained, within the room's
limits. How much of it a view shows is the view's own budget. Sections
whose type starts with `raw` hold what was sent, what was returned and
what else the provider reported, each in its own section, for explicit
inspection.

A renderer can use the local protocol without importing daemon or provider
state. Share the meaning of actions across views. Leave layout, keyboard,
pointer and accessibility choices to each view. Keep platform helpers
optional and outside the shared libraries.

Prefer a module for a single responsibility. Introduce a crate when a compiler
boundary protects a dependency direction or enables independent reuse. Keep
handwritten adapters apart from generated tables. Refresh the latter with
the [generator](harness/generate/README.md) and retain input versions.

## Before shipping

Run `just check-roost` from the repository root for the offline Roost suite.
The root `just check` includes it. Extend the dependency checks with a
forbidden edge when a new boundary matters. Test the caller with a successful
case and a refusal, cancellation or stale result. A new provider should be
testable with local fixtures without credentials.

For GUI changes run the [GUI checks](gui/README.md). For provider upgrades
also compare the retained protocol snapshots and run the relevant
[loopback checks](research/README.md). Report what needed external inputs.
For performance-sensitive changes record the workload, latency and memory
before and after. Keep measurements reproducible and avoid machine-specific
timing thresholds in the ordinary suite.
