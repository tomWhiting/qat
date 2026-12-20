# Assignment 2 · Scoped execution and Codex

Start in `/Users/deanwhiting/Developer/seats/astra/qat/touchstone/execution/`.
Read [conventions](../AGENTS.md), [the scoped loop](../SPEC.md#context-and-scoped-work),
[shared values](../lib.rs), [A–F](../fixtures/README.md) and
[Roost ownership](../../roost/ARCHITECTURE.md).

## Outcome

A parent can ask for a document based on earlier messages. A fork receives
the selected context, detailed authoring instructions and return contract.
The parent can keep working. It receives the proposal and references. Its
next request contains none of the child's private working material.
A second assignment can start at B after the parent has reached C.
Return a pinned reference to the worker's result. Resolving it must work
without merging the worker branch or keeping its checkout open.

## What belongs where

| Location | Responsibility |
| --- | --- |
| Your `touchstone/execution/` | Interpret an assignment, resolve its ordered inputs through a caller, scope the skill, correlate outcomes and describe unsupported operations. Keep this independent of Codex. |
| Your [Roost Codex adapter](../../roost/providers/codex.rs) and [its modules](../../roost/providers/codex/) | Translate the required operations and replies to the app-server protocol. Own focused adapter tests. Use existing protocol definitions. |
| Your Codex fork changes, if needed | Expose the smallest missing general operation behind an opt-in capability. Include protocol declarations, implementation, focused regressions and any generated files required by that repository. |
| History owner | Revision lookup, storage, worktrees and acceptance of edits. Pass source references across the boundary. |
| Integrator | Host lifecycle, tool registration policy, callback coordination, shared wiring, command palette, workspace manifests and Roost protocol regeneration. Send them the precise wire examples and any missing capability. |

The fork is `/Users/deanwhiting/Developer/tom/projects/harness/ref/codex-channels`.
Verify its current revision and local instructions first. Keep its existing
channel handling, normal CLI, configuration, approvals and sandbox intact.
Keep Touchstone terminology, Git handling and authoring policy in the client.
No new dependency from Roost to a vendor runtime.

## Compare requests using a local provider fixture

Show the child request and the next parent request. Distinguish the original
A → B authoring job from the later B → D assignment. The latter must not
inherit the instructions for writing B. The child produces the document.
The host uses history to pin it and returns the reference with the report.
If the caller requires structured output, report unsupported enforcement.

The following paths are relative to `codex-rs/` at revision `54024de032`.
Choose the simplest correct route for each case.

- `app-server/src/thread_sample.rs` and
  `app-server-protocol/src/protocol/v2/thread_sample.rs` implement experimental
  `thread/sample`. It checks the latest turn of a loaded persistent root.
  Text can be null after a tool attempt. Verify source eligibility,
  cancellation and cleanup. A provisional delta is insufficient for success.
- `app-server-protocol/src/protocol/v2/thread.rs` and
  `app-server/src/request_processors/thread_processor.rs` cover historical
  forks. Check `lastTurnId`, `beforeTurnId` and the restrictions on prediction
  mode. A selected passage may share a provider turn with later input.
  Make the effective boundary explicit.
- `turn/start` already accepts `outputSchema`. Check a fork plus a scoped
  turn before adding another RPC. History injection appends items. It cannot
  establish that a provider reconstructed an identical historical request.
- For a native function, inspect `dynamicTools` and `item/tool/call`. Check
  response routing and cancellation with a waiting parent. Relevant tests
  live under `app-server/tests/suite/v2/`, especially
  `thread_sample.rs`, `thread_fork.rs` and `dynamic_tools.rs`.

If a case fails, save the smallest request and observed failure before
editing Codex. Implement the narrow fix in the fork and demonstrate the
same case passing. Preserve behaviour when the extension is absent. If the
existing protocol is sufficient, show that and leave the fork untouched.

## Acceptance

- [x] Compare [captured model requests](../../roost/tests/touchstone_codex.py). Only the authoring child receives
  its chosen instructions. The parent keeps its own
  instructions and can continue. No child tool traffic leaks into its input.
- [x] [Request B after C exists](../../roost/tests/touchstone.py). Supply exactly the [chosen sources in order](tests/prompt.rs)
  or explain the unavailable boundary. No fallback to current content.
- [x] [Exercise success](../../roost/providers/codex/scoped.rs), invalid output, cancellation, late or duplicated
  results, out-of-order siblings and disconnect after submission. Distinguish
  unknown delivery from failure. No automatic duplicate launch.
- [x] Show that an older server or disabled integration still supports
  ordinary Codex. Preserve identity, routing and approval boundaries.
  A matching cache key is insufficient evidence of a cache hit.
- [x] Recover all eight slots after unanswered calls. Verify late delivery
  cannot complete the next request. See [offline checks](README.md#offline-checks).
- [x] [Inspect provider IDs and token counts](README.md#inspect-a-request)
  on the active connection, including cached input when reported.
- [x] Inspect response IDs and counts in a reopened job with scoped work
  unavailable. The [client exercise](../../roost/tests/touchstone.py) uses Git-backed receipts.

Run focused offline tests for the packages touched. Start with
`cargo test --offline --locked -p touchstone-execution` from Touchstone.
Report which operations work unchanged, any fork delta,
both repository revisions, the request comparisons and remaining limits.
No live models, installs, service restarts or full Responses client.
