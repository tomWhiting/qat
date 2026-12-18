# Portable harness protocols

The two Rust crates can be consumed independently. Each depends on
`harness-wire`, which uses only the local Lodestone JSON reader. No build
script, provider executable, network call, package registry or Roost process
is needed to compile them. A consumer outside this workspace can use a
Cargo path dependency on either provider directory. Keep the relative
path to Lodestone when moving the sources.

```rust
let params = harness_codex::scoped("thread/read", "{}", thread_id)?;
let line = harness_codex::request(1, "thread/read", &params)?;
let query = harness_claude::request("q2", "get_context_usage", "{}")?;
```

- A caller supplies IDs, the connection and its lifecycle. Write one line
  with a newline after each encoded message. Do the provider handshake
  before ordinary calls. Claude also exposes `user_text`.
- `parse` returns a borrowed frame. Use `descriptor()` on callbacks and
  events, or look up the request by ID for a reply. The raw value retains
  nested data and unknown variants. A missing descriptor gives the consumer
  a chance to report a newer method. Refuse unsupported callbacks explicitly.
- `reply` encodes a decision supplied by the consumer. Codex takes the
  original JSON ID token. Claude takes a decoded string ID.
- `harness_wire::Calls<K,T,N>` correlates a caller-chosen continuation
  with each response. Use fresh IDs, `poll` before dispatch and on the
  returned deadline, `resolve` on reply and `disconnect` at EOF. No timer
  runs when idle. The owner chooses deadlines and what a timeout means.

Frames cap at 16 MiB. Parameter and control objects reject duplicate
top-level fields, more than 256 keys, or keys over 1024 encoded bytes.
Request builders check direction, required top-level keys and framing.
The provider validates individual values, nested constraints and state.
The tables are generated descriptors with named constants, not a separate
Rust struct for every nested type. [Generation](generate/README.md) also
exports the complete schemas for tools that need them.

## Coverage at this revision

| Provider | Captured | Client routing |
|---|---|---|
| Codex Channels 0.177.2 | 293 JSON operations and 5 additional TypeScript declarations | 194 outbound requests including initialize, one initialized notification, 10 reverse requests and 88 notifications. The five extra declarations stay excluded. |
| Claude Code 2.1.352, SDK 0.3.352 | 41 declared controls and 41 message variants | 36 outbound controls including one duplex, four callback-only controls and one unsupported control. 47 additional SDK implementation names stay separate. |

Roost offers 193 direct Codex calls and 34 Claude controls after reserving
initialization and Claude interrupt. It presents selected notifications.
Five Codex request kinds have answer paths, including legacy approvals.
Claude presents one-shot tool decisions. The adapters refuse unsupported
callbacks. No automatic retry follows a lost response.

[Host checks and limitations](../research/README.md#native-protocols)
distinguish synthetic framing, CLI recognition and end-to-end tests.
