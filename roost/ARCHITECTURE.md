# Roost architecture and maintenance

Roost lets people use the same conversation from different views. Closing a
view leaves the work running. A provider owns its native conversation. Roost
coordinates access to it and keeps a bounded window for display.

Keep this document current when ownership, dependencies or process lifetimes
change. Put user instructions in the [README](README.md), experiments in
[research](research/README.md) and the reasoning behind durable decisions in
the [decision log](../docs/decisions.md). A feedback list can be cleared
without losing the rules here.

## Where a change belongs

| Directory | Owns | Keep out |
| --- | --- | --- |
| [src](src) | CLI arguments and composition of the executable | Provider handshakes and rendering |
| [core](core) | Conversation state, bounded records, provider contract and local wire format | Concrete providers, launch policy and views |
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
    └── touchstone-history, touchstone-execution → touchstone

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

[Touchstone](../touchstone/SPEC.md) owns session storage, source identity,
instructions and tool inheritance. Roost is a client. The native route
starts `ts --stdio` as an external provider, using the client's launch
environment. Touchstone gives the launcher the project directory, selected
history checkout and pinned system prompt. Roost uses the same bridge
regardless of Touchstone's inference provider. Touchstone starts its own
ephemeral Codex app server or Claude Code CLI on demand. It can also use
a custom launcher. Existing Roost provider sessions stay independent.
The client can pin a displayed
message via its recorded turn and item identity. It never captures another
copy. The [terminal check](tests/touchstone_native.py) drives this route
through both the device daemon and a project host. During an upgrade,
an [older daemon](tests/touchstone_upgrade.py) can reject the Touchstone
provider or socket name before launch. In those two cases the client
starts a project host with the same identity checks and device registration.
Other failures propagate. Existing sessions keep running.

The separate Codex integration records on writable Codex runtimes
advertising `recording`. Scoped inference is a separate capability.
The adapter freezes the request and supplies observations before display
truncation. A file writer checks ownership, syncs the prompt and exposes
it as dated Markdown before delivery. An ordered Git writer commits the
frozen prompt, delivery status, replies and native events independently
of the provider. The queues each hold 64 pending observations, with no per-item
or aggregate byte cutoff. Saturation is visible. A new checkout can require
Git setup before its first send.

Requests for original messages wait for earlier commits. On macOS file
events wake the Git writer for the affected main checkout. Orderly shutdown
drains both queues before clearing the recorder marker. See [observations](../touchstone/history/README.md#observations)
for crash behaviour and capture limits.

Selection is explicit. A request pins the view generation, thread and
selection before resolving the original message through Git. The
[daemon](daemon/host/documents.rs) rechecks the room under the host lock,
does Git work outside it and routes each final reply through a private
channel. It records the input pins, skill, return contract and an unknown
outcome on a branch and opens its linked worktree before dispatch. A host can have eight active assignments. A view
can leave without resubmitting or losing the result.

An interactive assignment uses the normal Codex slot and turn path. The
host sets its working directory before thread startup. A changed directory
withholds delivery. On first use the recorder binds the linked checkout
to the worker identity and verifies it on resume. Observation lookups and
index locks belong to the individual worktree. All branches share Git
objects. The latest assignment receipt on the first-parent chain remains
readable after independent edits. The scoped text request stays tool-free.

New imported sessions live in the same Touchstone home. The import key includes provider, native thread, project, Codex home
and explicitly named Roost or Lyx identities. Runtime flags, model settings
and credential rotation stay outside the archive key. The locator is a
fixed hash. Reopening compares the full owner record. An older repository
can be upgraded under its matching launch profile. The host caches the
verified checkout per slot and checks its filesystem identity on reuse.
It never caches the branch head. Git publishes an observation lookup with
the associated commit. Local review, explicit preservation and acceptance
work independently of dispatch.

A worker result and its provider evidence share a commit. Accepting creates
a separate dated message. The receiving commit carries a unique observation
so repeating acceptance after interruption repairs the job receipt without
duplicating a document. Appending cites the exact source on the receiving
branch. Ordinary editor changes stay ordinary saves.

The adapter advertises
`scoped` only when initialization returns `scopedText: true`. Keep the local
`thread/sampleText` extension private until the pinned protocol captures
include it. The renderer only sees the local client response.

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
