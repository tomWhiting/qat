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
- Carry the same operation through client controls and, where supported,
  a native dynamic tool. Keep authorisation and cancellation at the owning
  host. Avoid holding a parent request lock while waiting on the child.
- Keep actual product changes in Roost. This directory is for cross-area
  tests and evidence. Extend the existing dependency guard deliberately
  when wiring in the libraries. Do not link history into the renderer.

## Acceptance

- [ ] Drive a real terminal client against local peers. Select a passage,
  preview and decline a proposal, then accept one. A declined proposal
  leaves the original intact. The original draft and scroll position survive.
- [ ] Run A–F with the actual history implementation. Open D and E by
  reference. Show that previewing either leaves C unchanged. Accept only
  the selected edits and compare the resulting bytes with F. Surface E's
  competing edit without losing the parent's change.
- [ ] Close and reconnect during an assignment. Late, duplicate or wrong
  identity results cannot change another conversation. Opening an old
  action cannot execute it. Show missing history and uncertain outcomes.
- [ ] Disable the integration and exercise ordinary conversation controls.
  A slow repository or worker does not stall input or redraw an idle view.

Run `just check-touchstone` from qat. Run the relevant Roost regressions
and the shared checks once per integrated candidate. Report the exact
session steps, evidence and outstanding provider or scale checks. Coordinate
live inference and any load trial separately.
