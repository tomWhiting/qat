# Scoped text

Roost no longer contains the adapter, daemon wait or tests described below.
See [D96](../../docs/decisions.md#2026-12-20--d96--roost-asks-the-backend-for-touchstone-actions).
This remains the record of the request contract and its measurements.
Removed Roost files are named without links. Read them at qat `0276a38`.

For **Start agent from**, Roost instead starts a regular interactive
thread from the linked worktree using the ordinary provider path. It has
the tools and permissions available to that session. The [local integration
check](../../roost/tests/touchstone_codex.py), now retired, sent a scripted shell call
through Codex to verify the actual working directory and Git branch.
That test uses no live model.

## Native boundary at codex-channels 54024de032

Source review before changing the fork. In a persistent loaded root with
finished turns b and c, try the earlier checklist.

```json
{"id":7,"method":"thread/sample","params":{"threadId":"<root>","expectedTurnId":"b","prompt":"Measure memory."}}
```

The latest-turn check in `codex-rs/app-server/src/thread_sample.rs:180–209`
returns “sample source turn must be the latest finished turn”. The existing
`sample_rejects_invalid_sources_and_prompts` regression covers this refusal.
Even a successful sample inherits prior context and tool declarations. A
changed source can invalidate it after completion. An early delta can precede
null text. Cancellation signals a request on the same connection, and the
original RPC carries its outcome.

`thread/fork` can include b with `lastTurnId` or exclude c with
`beforeTurnId`. Neither removes unrelated text in b. Prediction mode
requires a loaded persistent source, an ephemeral child and no turn cutoff
(`request_processors/thread_processor.rs:5520–5612`). Injection appends.
`turn/start.outputSchema` can constrain a return value but cannot forbid
tool execution. Even a fresh root with

```json
{"id":8,"method":"thread/start","params":{"ephemeral":true,"environments":[],"dynamicTools":[],"sandbox":"read-only","approvalPolicy":"never"}}
```

still permits the default MCP environment (`core/src/mcp.rs:69–82`).
MCP, extensions and hosted tools are separate from dynamic tools
(`core/src/tools/spec_plan.rs:201–236`). The internal tool allowlist is
absent from thread/start. A dynamic tool callback would require registering
the declaration, validating the initiating thread, turn and call ID, and
answering the server request ID. That would introduce a waiting parent and
a model-visible tool result. The first loop uses explicit host dispatch.

## Calling the first loop

Pass `prompt(&assignment, |s| repo.read(s).map_err(|e| e.to_string()))`
the exact pins in dispatch order. Supply the authoring skill as a separate
instruction pin for the A → B job only. A B → D selection of bytes
`[15..44)` includes just that line. If the whole plan is needed, include
the full B pin separately. A reachable file is not an input. History owns
the byte lookup and UTF-8 boundaries. Execution checks that the resolved text matches the assigned byte range.

Use the host's unique hexadecimal assignment ID for dispatch and cancellation.
The adapter allocates a numeric request ID per call on the connection. The host records the
result on the worker branch and retains the original input list. A matching
report makes a document eligible for review only. Accept by editing the
receiving branch and citing the worker revision. Never merge histories.

## Experimental Codex operation

The local fork declares `thread/sampleText` for clients that opt in to
`experimentalApi`. Require `scopedText: true` in the initialize result.
Older servers keep ordinary conversation controls. No fallback dispatch.

```json
{"id":7,"method":"thread/sampleText","params":{"threadId":"<loaded-root>","prompt":"<resolved child prompt>"}}
{"id":7,"result":{"responseId":"r7","text":"<Markdown>","inputTokens":null,"cachedInputTokens":null,"outputTokens":null}}
```

The root selects provider, settings and applicable instructions. Core builds
a fresh prompt from its base, developer, collaboration, managed and loaded
project instructions and the supplied text. The existing HTTP transport
uses independent routing state. This path has no conversation history,
skill lookup, tool declarations, turn hooks or tool dispatcher. It requires
a provider supporting HTTP Responses. This is a new request with selected
historical text. No claim of replaying hidden context or a cache hit.

The separate Codex sample server allows 30 seconds
for sampling and 64 KiB of output. Only a final successful reply with
a response ID and nonblank text can propose a document. Null text after
a tool attempt fails. Structured output enforcement is unavailable.
`thread/sample/cancel` takes `{"requestId":7}`. Repeated cancellation
queues at most one successful write. The original RPC settles the race.
Disconnect or expiry closes the reply channel. The host keeps the unknown
outcome and never resubmits it. The adapter reclaims expired slots on the
next dispatch even if the writer was full. No timer thread is needed.
The 120 second limit mirrored the host wait in `roost/daemon/host/documents.rs`.
Keep them aligned if that wait changes.

## Inspect a request

Use `roost tasks N` or `/subagents` on the original thread. For example,
the offline fixture supplies the following values.

```text
eb · request 2 · completed · response resp_e · 103 in · 87 cached · 9 out
```

The first field identifies the assignment. The next two IDs identify the
app-server request and provider response. A reported zero stays zero.
`?` means missing or invalid. A null document can still have usage.
Opening the view sends nothing to Codex. It leaves the parent's token
counts and conversation untouched.

The adapter retains 64 recent receipts across the connection. The view
shows up to 64 active and recent calls belonging to this thread. It holds
no prompt or document bodies. The host receives a final result and its receipt on one private channel.
`/touchstone preview ID` reads the saved request number, response ID and
available counts after restart. Unanswered requests remain unknown.
A response arriving after the deadline can supply usage to the connection
view. It cannot change the durable outcome or complete a later assignment.

## Offline checks

From `touchstone/`, run `cargo test --offline --locked -p touchstone-execution`.
From `roost/`, run `cargo test --offline --locked -p roost-providers --lib codex::`.

At qat `21cfa401ac` with the working changes, the [prompt test](tests/prompt.rs)
and adapter tests in `roost/providers/codex/scoped.rs` compared the
assembled text and the decoded RPC prompt to the same [expected bytes](tests/child.txt).
The synthetic pins select B's first line, all of A, then that same line of B.
The measurement instruction includes a tab, quotes and Unicode. The next
parent turn contains only `next`. The two-worker fixture in `roost/tests/touchstone.py`
checked real Git pins after C with a scripted app-server peer.

The [integrator's capture](../../roost/tests/touchstone_codex.py) used
the modified Codex Channels build at `54024de032` with a local Responses
peer. Of three requests, only the middle one contained the authoring skill.
It had no tools and omitted the parent marker. This capture covers the
authoring job. A separate control exercised ordinary `thread/start` with
the ephemeral parameters above and `turn/start` against the same endpoint.
It advertised seven tools in this build. Repeating that control with the
[Roost minimal configuration](../../roost/providers/codex/context.rs) and
empty base and developer instructions still advertised `apply_patch`.
Keep the small text-only operation
until a stock call can give the same isolation. The multi-passage comparison above ends at the RPC boundary.

Before cleanup, eight unanswered calls and a full writer blocked the next
assignment indefinitely. The regression advances the deadlines without
sleeping, checks eight unknown outcomes and verifies a late result cannot
complete a fresh call. Other cases cover reversed replies, duplicate
cancellation, malformed output, disconnect and private receipt inspection.
