# Touchstone

Pick a sentence from an earlier conversation. Make it a plan, send work
from it, keep talking and bring one finding back. Anyone should be able to
open the files afterwards and establish which version each person received.

Conversation branches stay independent. [Read across them](SPEC.md#read-across-branches)
by reference. Taking a finding into your own document records a local edit
and a link to its source.

[Specification](SPEC.md) · [Plan](PLAN.md) · [Discussion](guiding-light-context.md) · [Shared example](fixtures/README.md)

## Hand out the work

Send one brief per contributor. All three start in the same qat checkout.
Only the execution brief also covers the separate Codex Channels checkout.

```text
Take the history assignment in /Users/deanwhiting/Developer/seats/astra/qat/touchstone/history/BRIEF.md. Read it and the linked conventions, then carry the assignment through its acceptance cases.
```

```text
Take the scoped execution and Codex assignment in /Users/deanwhiting/Developer/seats/astra/qat/touchstone/execution/BRIEF.md. Read it and the linked conventions, then carry the assignment through its acceptance cases.
```

```text
Take the Roost integration assignment in /Users/deanwhiting/Developer/seats/astra/qat/touchstone/roost/BRIEF.md. Read it and the linked conventions, then carry the assignment through its acceptance cases.
```

| Owner | Write here | First handoff |
| --- | --- | --- |
| [History](history/BRIEF.md) | `touchstone/history/` | Recover the pinned B passage after C exists. |
| [Execution](execution/BRIEF.md) | `touchstone/execution/`, Roost's Codex adapter and its focused tests, necessary Codex fork changes | Compare the child request with the next parent request. |
| [Roost](roost/BRIEF.md) | `touchstone/roost/`, shared files at this level, workspace integration and Roost outside the adapter | Select B, preview a proposal, accept it and return to the draft. |

## What the scaffold covers

This is a separate Cargo workspace. The small [shared library](lib.rs)
defines borrowed values for a pinned source, assignment and report. History
and execution depend only on those values. [The integration target](roost/two_workers.rs)
uses both as test dependencies. It adds no runtime to Roost. The parent
[dependency guard](../tests/boundaries.py) checks the permitted directions.

`Snapshot::select` checks a supplied revision, path and UTF-8 byte range.
`proposal_for` checks that a successful report belongs to the assignment.
Neither proves that a backend retrieved the right bytes. The real Git
recorder, scoped execution and Roost interaction remain to be built.

From the qat checkout run `just check-touchstone` for formatting, dependency
boundaries, Clippy and offline tests. Build products stay in the workspace's
normal `target/`. This check uses no provider, model account or running daemon.
