# Assignment 3 · Roost and integration

Start in `/Users/deanwhiting/Developer/seats/astra/qat/touchstone/roost/`.
Read [conventions](../AGENTS.md), [the loop](../SPEC.md#the-first-useful-loop),
[A–F](../fixtures/README.md), [shared values](../lib.rs) and
[Roost's architecture](../../roost/ARCHITECTURE.md).

## Outcome

Select an old reply, create a plan, open the Markdown in an editor, send
work from a passage, take one result and return to the draft. A person can
see the original plan, the version assigned to either worker and the current
document. They've never had to understand the storage implementation.

## Ownership

Own the integration target here, shared contract and fixtures, workspace
wiring, dependency checks and [progress](../PLAN.md). Own Roost's daemon,
client, terminal, shared provider interface and end-to-end fixtures.
The execution contributor owns `roost/providers/codex.rs`, its child modules,
focused adapter tests and necessary changes in the external Codex fork.
The history contributor owns `touchstone/history/`. Coordinate shared
interface changes centrally. Keep the provider-specific code with its owner.

## Work

- Agree on a callable history example and a child request with the other
  owners. Start against local fixtures. Use the real boundaries as they land.
  No live account or replacement daemon is required to develop this loop.
- Use the existing selection, command palette and task views. Make the
  source, chosen revision, proposal and effect of acceptance clear. Preserve
  the draft and reading position. Use the smallest controls that make the
  choices discoverable. An ordinary link or checkbox cannot launch work.
- Keep work with the daemon across view closure. Bind results to the
  initiating project, identity, conversation and assignment. Persist enough
  to reconcile a restart. Do not route by slot number alone.
- Use explicit client controls. Reconsider a native tool when a concrete
  caller needs model-initiated dispatch. Keep authorisation and cancellation at the owning
  host. Avoid holding a parent request lock while waiting on the child.
- Keep actual product changes in Roost. This directory is for cross-area
  tests and evidence. Extend the existing dependency guard deliberately
  when wiring in the libraries. Do not link history into the renderer.

## Acceptance

The [terminal exercise](../../roost/tests/touchstone.py) and [app-server
loopback](../../roost/tests/touchstone_codex.py) use disposable local histories.

- [x] Record the original before selection. Recover it after editing and
  restarting. Keep identical replies in separate turns distinct.
- [x] Drive a real terminal client against local peers. Select a passage,
  preview and decline a proposal, then accept one. A declined proposal
  leaves the original intact. The original draft survives.
- [ ] Check the exact reading position after reviewing a proposal.
- [x] Keep one passage and a selection across two messages without
  inference. Assign work from a pin and an unaccepted proposal.
- [x] Recover a published acceptance with a stale job receipt. Reopen
  under changed context settings. Keep unrelated account history separate.
- [x] Run A–F with the actual history implementation. Open D and E by
  reference. Show that previewing either leaves C unchanged. Append only
  the selected finding and compare the resulting bytes with F. Surface E's
  competing edit without losing the parent's change.
- [x] Close and reconnect during an assignment. Late, duplicate or wrong
  identity results cannot change another conversation. Opening an old
  action cannot execute it. Show missing history and uncertain outcomes.
- [x] Disable the integration and exercise ordinary conversation controls.
- [x] Observe in-place saves and editor replacements while idle on macOS.
  A locked index delays publication only. Moving the verified checkout withholds
  the prompt. Recover the draft after restart.
- [x] Fill the queue and terminate a disposable recorder. Verify the
  visible gap warning, replayed items, original pins and one delivery.
- [ ] Measure input latency and idle redraws with a slow repository or worker.

Run `just check-touchstone` from qat. Run the relevant Roost regressions
and the shared checks once per integrated candidate. Report the exact
session steps, evidence and outstanding provider or scale checks. Coordinate
live inference and any load trial separately.
