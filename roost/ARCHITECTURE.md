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

client, providers and plugins → harness protocols
terminal and GUI lexer → markup
```

The [dependency allowlist](../tests/boundaries.py) records the exact permitted
edges, including local paths. QAT, its terminal and view primitives, and
Lodestone stay usable without Roost. Keep production dependencies local.
Communicate with harnesses over their protocols. Never link a vendor runtime
into the reader or either renderer.

## Session ownership

The current host serves one provider in one directory. Its socket generation
and slot together identify a live conversation. The client resolves the
destination once. Every view must reject stale addresses, including when a
replacement host reuses a slot. The web page receives opaque handles. Only
the trusted launcher can select a local path or executable.

The destination design is one daemon per OS user on the device. Every
directory connects to that daemon. Give sessions stable IDs and keep the
provider, project, working directory, identity and provider-native ID explicit.
A new window's directory can suggest where to start work. It cannot silently
change an existing session. Keep old hosts reachable until their work ends.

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

## Extending Roost

For a capability already understood by the clients, teach the adapter how
to advertise it and translate its operations. Renderers should consume the
same discovery data and stay independent of provider names. Preserve native
operations with their own validation and approval rules. If a provider
cannot perform a requested action, explain that at the point of use.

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
