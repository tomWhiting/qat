# Collaboration

Use the same standard for changes to [how we work](../../CONTRIBUTING.md)
as for changes to the reader. State what should improve, what could get
worse and what evidence would change the practice. Keep observations about
the work anonymous. Record the result once, without copying conversations.

## Experiment R36

**Can a contributor reproduce a result and still find a flaw the author
missed?** A worked example may save time while anchoring a reviewer to
the author's assumptions. Test both effects before recommending a format
across projects.

On the next two comparable changes, use one short handoff with the claim,
revision, command and budget. For the other, add the author's smallest
failing input and expected output. Ask a fresh reviewer to reproduce each
result and try to disprove it with a different case. Keep the time budget
equal. Swap the order on the next pair to check for familiarity effects.
Allow direct questions at any point.

| Observe | What to record |
|---|---|
| Reproduction | First independently verified result, active minutes and missing prerequisite, if any |
| Challenge | One distinct failure mode tested, how to reproduce it and whether the claim survived |
| Coordination | Time waiting for a reply separately from active work, any duplicated work and any decision the owner learned too late |

If the example speeds up reproduction but reviewers stop exploring other
failure modes, try revealing it after the reviewer proposes a case. If
coordination costs exceed the saved work, simplify the handoff. Compare
like tasks and retain inconclusive results. Two cases can expose a problem
but cannot establish a general productivity gain.

**Starting observation, 2026-12-13.** The [regex example](../../CONTRIBUTING.md#start-with-a-disagreement)
at `b89b946` returned `0..4` from a clean source copy on macOS arm64 with
rustc 1.100.1. That checks the instructions. The author already knew the
answer. Independent reproduction and the comparison remain open.

**Independent challenge, 2026-12-13.** A review of the ordered executor
identified a retained producer after a query limit. The reviewer supplied
a drop witness. Integration reproduced two failures and verified the fix
against the unchanged assertions in [R46](pipeline.md#experiment-r46).
There was no paired handoff or time measurement. The comparison stays open.

**Reciprocal pilot, 2026-12-13.** At `96b2f6c` a visiting reviewer
spent about one active minute and no reported waiting time on the public
executor. The [crossing case](../../lodestone/crates/lodestone-pipeline/tests/retention.rs)
puts a one-item limit between two generators. Spend the last grant on the
upstream emission. Before publication, only downstream may still hold
state. Cancel with work exhausted. Cancellation wins and releases both.

Run `cargo test --locked -p lodestone-pipeline --test retention`. All four
tests passed. In a scratch copy, guard the release in `Take::drive` with
`turn.grant != 0`. Only the crossing case failed, with both holders live
at yield. The contributor also reported that checking work before
cancellation failed only this case among the four. This adds coverage
without establishing a production defect. Integration cost was unmeasured.
Repeat at a different boundary under the [review protocol](../../CONTRIBUTING.md#reciprocal-review)
before drawing conclusions about productivity.

**Direction change, 2026-12-13.** A second source review spent about
five active minutes looking at rapid direction changes in `73897f0`.
With two truthy rows followed by a long false tail, filter on `.` and
press `j j k`. At `ecee1a1` the [controlled scan](../../src/pager/records/filtered.rs)
ended at byte 5 in a burst and byte 0 with a settled scan after each
key. A long final record reproduced the same error without a filter.
[The terminal case](../../tests/records.py) stayed at byte 99,032 instead
of 24. The implementation subtracted a reverse move from a forward move
that could never succeed. Preserve the order until the boundary is known.
This was an internal challenge by a contributor to related tests. Keep
it separate from the independent comparison. No waiting time measured.

## Experiment R37

**Does earlier notice of overlapping work reduce the cost of integration?**
Two contributors edit a parser. One changes how a quoted field ends.
The other changes how the parser resumes after a short read. Their edits
can merge cleanly and still disagree on a quote at the end of a buffer.
If they learn of each other's work early, they might agree on a test
before either has to rewrite code. They might also interrupt each other
to discuss two edits that were already compatible.

### Compare two ways of working

Use isolated copies of a synthetic project with a common starting revision.
In one run, discover overlap at integration. In the other, offer an early
notice showing the affected code and the two intentions. The recipient
chooses when to inspect or incorporate the other change. Keep the public
acceptance cases, review budget and build conditions equal. Use equivalent
fresh tasks and reverse the order on the next pair to limit rehearsal effects.

| Case | Independent check |
|---|---|
| Separate functions in one file | Both behaviours survive. Count interruptions that led to no useful action. |
| Coupled edits to the parser | At every read cut, output and errors agree with a complete-input reference. |
| Source and generated output in different files | Regenerating from the integrated tree changes no bytes. A path-only warning may miss the dependency. |
| A peer disconnects during review | A repeated notice counts once. A new revision remains visible. No edit appears in a busy workspace without permission. |

### Read the history carefully

Record the work item, revision, attempt and event identity. Distinguish
when an overlap was detectable, when a notice arrived, when someone acted
on it, when the work was ready and when integration was verified. Preserve
the reason for a deferral when known. Delivery cannot establish that a
person saw a message. A gap between edits cannot establish time spent waiting.

For each pair compare time from readiness to verified integration, active
rework, avoidable interruptions, missed conflicts and defects found after
integration. Record waiting for review, build and a decision separately.
Use intervals from one clock or report only the known event order. Retain
unfinished cases and missing evidence. A missing receipt is an unknown.
Independent attempts to disprove the same claim are valuable review work.

**Example.** A notice arrives at minute 2, a build ends at minute 12,
the receiving contributor opens the change at minute 13 and verifies the
result at minute 16. With readiness at minute 10, integration took six
minutes from readiness. The eleven minutes between delivery and inspection
do not measure wasted effort. Only the comparison can show whether the
notice helped.

### Decide what to change

Reject a quicker result that drops work, weakens review, leaves stale
generated files or changes a workspace without permission. If early notice
helps only on coupled edits, test narrower signals. If interruptions dominate,
try delivery at a chosen stopping point. Record contrary cases before
recommending the practice elsewhere.

**Status.** Proposed on 13 December 2026. The example is illustrative.
Start with synthetic records and a manual comparison. No telemetry or
live trial has been introduced. Compare practices across work items.
Keep identities, private content and raw conversations out of the record.
