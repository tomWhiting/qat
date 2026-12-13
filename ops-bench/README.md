# Ops Bench

*Design for review · 13 December 2026* · [North Star](NORTH_STAR.md) ·
[Data model](MODEL.md) · [Prior art](PRIOR_ART.md) · [Open cases](#current-progress)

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

## Replay the Chronicle

With the same binary and the [two historical revisions](MODEL.md#chronicle-replay)
available locally, choose a new output directory. Keep its four HTML files
together. The command refuses an existing directory.

```sh
target/debug/ops-bench --chronicle target/chronicle
python3 -IB ops-bench/tests/chronicle.py target/chronicle
```

Open **target/chronicle/index.html**. D41 stays selected. Choose **Earlier
revision** to return to the in-memory trial. The link to D42 disappears.
Switch to the compiler perspective and move forward. The flat probe
nearly ties its portable counterpart and still loses to the paired walk
on nested input. Inspect the original row and the condition for reopening
the decision.

Each page contains only the excerpts from its selected revision.
The narrative is authored. The terminal figures come from the pinned
table. The two perspectives share one R52 observation per workload.
The pages show repository history and cannot establish who knew what.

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
| [Chronicle](src/chronicle.rs) | Read five blobs across two fixed trees. Resolve D41's follow-up within each tree. Keep revision and perspective independently navigable. | Later evidence in the earlier account, duplicate observations or a lost counterexample |

One Rust package shares workspace checks. It has no package dependencies.
The reader and Lodestone do not depend on it. Split a crate when a second
consumer needs an independently testable contract. Avoid service stubs.

The importer retains up to seven 64 KiB inputs, plus a one-byte overflow
probe per read, allocator capacity and process overhead. It validates the
inputs before emitting HTML. Missing history fails locally. Never silently
switch to the worktree. Discard output on error, since a failed write can
leave a partial file or an incomplete Chronicle directory. This experiment
assumes a trusted local checkout. Git process time and memory are outside
the input bound.

### Review the proposed model

Start with [one decision through four revisions](MODEL.md#a-historical-example-we-can-check-today).
Keep D42 selected while changing the revision. Its text stays fixed while
the work it leads to changes. A useful interface should make both visible.

- [Perspectives](MODEL.md#domains-supply-meaning) connect direction, inquiry,
  observation and work. A task can close while a hypothesis stays open.
- [Frames and the Chronicle](MODEL.md#a-frame-over-shared-records) let
  different observers follow the same investigation through time.
- [Temporal navigation](MODEL.md#time-belongs-in-the-navigation) separates
  what a decision cites from what was available and what arrived later.
- [Document sync](MODEL.md#collect-and-reconcile) uses the existing files
  as authorities. Test missed updates against a complete reconstruction.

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
| B2 · Challenge a claim | [Two claims](PRIOR_ART.md#two-claims-one-comparison) share participants. | Open | Before adopting a schema, round-trip both claims, replay one, reverse the roles and revise the other under review. Closing a task must leave the claim unchanged. |
| B3 · Rebuild a view | [Four revisions](MODEL.md#a-historical-example-we-can-check-today) and the [attempt example](NORTH_STAR.md#let-documents-participate-directly) define the reference. | Open | Before sync, step back to D42 without D43 and add a late correction. Compare a full rebuild after missed and repeated notices for a failure and retry. Hide a private review and check counts and links. |
| B4 · Follow the learning | [Replay check](tests/chronicle.py) follows the links on four generated pages and checks each source range against Git. | Guard | On changes to the [two-cut replay](#replay-the-chronicle), require 1, 0, 1 follow-up links in both perspectives, no early R52 and one later R52 with its losing case and reopening condition. |

The next useful slice is B1. Use the second case to discover what belongs
in a reusable importer. Defer storage selection, executable behaviours,
background workers and transport until their results can be compared
with a local reference.
