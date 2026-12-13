# Ops Bench

*Design for review · 13 December 2026* · [North Star](NORTH_STAR.md) ·
[Prior art](PRIOR_ART.md) · [Open cases](#current-progress)

**Why did the reader keep portable Rust when the ARM64 kernel was faster?**
Try answering from the page. Find a workload where adding the probe
hurts, inspect its original row and follow the decision to the caller.
What evidence would change the answer?

## Try the review

From the repository root, with Rust and Git supporting `--no-lazy-fetch`,
use a clone containing [the cited revision](https://github.com/tomWhiting/qat/tree/5c870c675ed8697b26386eee324e684e7cea610f).

```sh
cargo build --locked -p ops-bench
target/debug/ops-bench > target/ops-bench.html
python3 -IB ops-bench/tests/review.py target/ops-bench.html
```

Open **target/ops-bench.html** in a browser. The file stands alone.
Switch between terminal comparisons, follow a workload to the published
row, or expand any of the seven excerpts. GitHub links are optional.
The snapshot describes the record at `5c870c6`. The measured binaries
have their own provenance. Generating this page runs no benchmarks.

The first cut is deliberately curated. The question, links between
records and commentary are authored here. The numbers, source excerpts
and positions come from Git. The page contains public evidence only.
It cannot yet discover a second investigation or read live run records.

## Design under review

**Start with the question a reviewer needs to answer.** Each view should
state which sources it can read, which conclusions are editorial and
what would make them stale. A local, reproducible answer gives every
future service and renderer a reference to beat.

```text
Repository revision ──► source spans ──────┐
Attempt records ──────► measured results ─┼─► permitted evidence ─► views
Review history ───────► assertions ───────┘            │
                                        claim ◄───────┘
                                          └─► original inputs
```

### What runs today

| Boundary | Responsibility | Failure to expose |
|---|---|---|
| [Source](src/source.rs) | Read seven fixed Git blobs by full commit and path. Preserve zero-based, half-open byte ranges and one-based inclusive display lines. | Missing local history, invalid UTF-8, oversized input or a missing passage |
| [Investigation](src/main.rs) | Choose the F5 goal, R51 and R52 experiments, D42 decision, Rust caller, terminal regression and unresolved F5 case. | A citation no longer resolves at the chosen revision |
| [Measurements](src/chart.rs) | Read hundredths from two published tables. Keep kernel µs per record, elapsed ms and summed CPU ms separate. Compare explicitly named columns. | Shifted columns, duplicate workloads, absent values or numeric overflow |
| [Page](src/page.rs) | Render escaped excerpts, four comparisons and links back to the evidence. One common scale per comparison. | Failed writes or a missing destination in the generated page |

One Rust package shares workspace checks. It has no package dependencies.
The reader and Lodestone do not depend on it. Split a crate when a second
consumer needs an independently testable contract. Avoid service stubs.

The importer retains up to seven 64 KiB inputs, plus a one-byte overflow
probe per read, allocator capacity and process overhead. It validates the
inputs before emitting HTML. Missing history fails locally. Never silently
switch to the worktree. Discard output on error, since a failed write can
leave a partial file. This experiment assumes a trusted local checkout.
Git process time and memory are outside the input bound.

### Proposed record model

Try **one identity for each independently reviewable thing**. An item
can represent a task, a claim or an observation. An assertion is an item
with typed participant roles. Keep the payload open and the following
rules explicit. Test the [separate relationship alternative](PRIOR_ART.md#what-must-survive-a-round-trip)
before settling a schema.

| Question | Proposed answer | Example |
|---|---|---|
| What survives a move? | A stable item ID, independent of title and parent | The same task can appear in a plan and a cross-project investigation. |
| What did the reviewer see? | An immutable version of that item with citations to exact inputs | A comment on CPU time still points at the reviewed version after a correction. |
| What makes this an assertion? | Named roles, a predicate and scope with their own origin | R52 compares a baseline and candidate on one workload. Exchanging those roles reverses the comparison. |
| What counts as the same event? | Origin plus attempt ID and immutable version | Replaying a failed attempt adds nothing. A successful retry gets its own ID. |
| Which facts follow from others? | Only explicit, versioned rules with visible premises | Grouping two runs in a plan cannot establish independent replication. |

For example, the elapsed and CPU comparisons on the same flat prefix
have the same participants. They need different IDs. A challenge to
using CPU time as an energy proxy should target that inference alone.
A payload digest can check content identity. It cannot decide whether
two independent observations occurred.

Keep containment acyclic and traverse with explicit depth, work and
output budgets. Permit cross-links between investigations. Let a project
declare which conventions descend. Compute permissions independently of
placement. No document, link or view should activate code on import.

### Authority and change

1. **Read a fixed snapshot.** Resolve the revision once. Attach repository,
   path, content identity and source range to each citation. A proposed
   new location can be ambiguous. Preserve the original.
2. **Build a view.** Combine the chosen snapshot with permitted attempt
   records and review versions. Apply visibility before traversal,
   aggregation, caching and export. Publish the inputs and extraction
   version with the result. Keep a failed or incomplete run distinguishable
   from absent evidence.
3. **Refresh.** Treat notifications as hints. Compare incremental updates
   to a full rebuild at the same inputs. Never treat a missing notice as
   proof that nothing changed.
4. **Propose an edit.** Produce a patch against the displayed revision.
   If the source moved, show the conflict. Keep the repository authoritative
   for documents and code. The original systems own attempts and discussion.

### Questions for review

- Should a project own one containment tree with additional collections
  as views? Try moving a reviewed task while two plans still refer to it.
- Can a relationship carry its own history and evidence as an ordinary
  item? Compare both representations after role reversal and independent
  review. Count what each needs to reconstruct the same answer.
- Can a second investigation be described by existing headings and links
  plus a few authored bindings? Require a concrete ambiguity before adding
  mandatory front matter or a new document format.

### Current progress

| Outcome | Evidence today | State | Check before advancing |
|---|---|---|---|
| B1 · Trace a decision | [D42 review](tests/review.py) checks published rows, positions and link targets. | Open | Before generalising import, give the [handoff question](NORTH_STAR.md#first-investigation) to a new reviewer and try a second decision without changing the renderer. |
| B2 · Challenge a claim | [Two claims](PRIOR_ART.md#two-claims-one-comparison) share participants. | Open | Before adopting a schema, round-trip both claims, replay one, reverse the roles and revise the other under review. |
| B3 · Rebuild a view | [Snapshot and attempt example](NORTH_STAR.md#let-documents-participate-directly) defines the reference. | Open | Before adding a service, compare a full rebuild with a missed notice and a repeated notice for a failure and retry. Hide one private review and check counts and links. |

The next useful slice is B1. Use the second case to discover what belongs
in a reusable importer. Defer storage selection, executable behaviours,
background workers and transport until their results can be compared
with a local reference.
