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

At handoff another contributor had edits in `roost/providers/codex/routing.rs`
and `roost/harness/wire/src/json.rs`. Recheck the diff. Preserve their work,
coordinate any overlapping changes and keep new cases separate where possible.

## Investigate with two actual requests

First show the smallest child request and the next parent request against
a local peer. Distinguish the original A → B authoring job from the later
B → D assignment. The latter must not inherit the instructions for writing B.
Return a document and pinned sources. A return contract may require structured
output. Report unsupported enforcement honestly.

The following are leads from fork revision `54024de032`. Choose the simplest
correct route for each case.

- `codex-rs/app-server/src/thread_sample.rs` and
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
  live under `codex-rs/app-server/tests/suite/v2/`, especially
  `thread_sample.rs`, `thread_fork.rs` and `dynamic_tools.rs`.

If a case fails, save the smallest request and observed failure before
editing Codex. Implement the narrow fix in the fork and demonstrate the
same case passing. Preserve behaviour when the extension is absent. If the
existing protocol is sufficient, show that and leave the fork untouched.

## Acceptance

- [ ] Compare captured model requests. Only the authoring child receives
  [the authoring skill](../fixtures/author.md). The parent keeps its own
  instructions and can continue. No child tool traffic leaks into its input.
- [ ] Request B after C exists. Supply exactly the chosen sources in order
  or explain the unavailable boundary. No fallback to current content.
- [ ] Exercise success, invalid output, cancellation, late or duplicated
  results, out-of-order siblings and disconnect after submission. Distinguish
  unknown delivery from failure. No automatic duplicate launch.
- [ ] Show that an older server or disabled integration still supports
  ordinary Codex. Preserve identity, routing and approval boundaries.
  A matching cache key is insufficient evidence of a cache hit.

Run focused offline tests for the packages touched. Start with
`cargo test --offline --locked -p touchstone-execution` from Touchstone
once cases exist. Report which operations work unchanged, any fork delta,
both repository revisions, the request comparisons and remaining limits.
No live models, installs, service restarts or full Responses client.
