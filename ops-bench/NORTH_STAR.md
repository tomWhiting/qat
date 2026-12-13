# Ops Bench · North Star

*13 December 2026 · Design proposal. No service, schema or integration has been adopted.*

[Try the local review and inspect the proposed design](README.md)

**Can someone who missed the original discussion discover why a system
works this way, challenge the evidence and decide what to try next?**

Imagine selecting a line of code. Alongside its history, see the goal it
serves, the alternatives tried, the input that broke the obvious solution
and the observation that would justify changing it. Select a point on a
performance chart and make the same journey in reverse, down to the
source bytes, build and command that produced the measurement.

Ops Bench would be a separate project in this repository, alongside
[qat](../NORTH_STAR.md) and [Lodestone](../lodestone/NORTH_STAR.md).
A checkout must remain useful without the bench. Reading a file, building
qat and reproducing a published experiment should require no account,
running service or new reader dependency.

## First investigation

**Why does JSONL filtering use the portable paired walk when an ARM64
experiment ran faster?** Start with the existing record at
[`5c870c6`](https://github.com/tomWhiting/qat/tree/5c870c6). The links below
lead to the working documents. Each experiment has its own measured revision.

1. Read [F5](../SPEC.md#further-outcomes). A record stays once even when
   several values qualify. That changes how much work a caller demands.
2. Compare the [compiler trial](../docs/research/compiler.md#experiment-r51)
   with the [terminal experiment](../docs/research/membership.md#experiment-r52).
   Separate a warm loop over validated input from time to the first kept
   page. Find a case where the fast path declined an input.
3. Follow [D42](../docs/decisions.md#2026-12-13--d42--paired-selection-for-membership)
   into the [reader](../src/pager/records/filtered.rs) and
   [caller tests](../tests/records.py). Identify the remaining
   [F5 gap](../docs/design.md#current-progress) and propose a measurement
   that could reverse the decision.

Give a new contributor this question with and without the proposed view.
Can they find the losing case, reproduce a public comparison, distinguish
a missing result from a failed one and suggest an independent challenge?
Record wrong conclusions, missing inputs, time and upkeep alongside
[the handoff trial](../docs/research/collaboration.md#experiment-r36).
A faster answer that generalises the wrong measurement fails.

## Outcomes under review

- **B1 · Trace a decision.** Follow a comparison to its exact inputs and
  caller, find a losing case and identify what could change the decision.
- **B2 · Challenge a claim.** Keep independent claims, review history and
  alternative interpretations intact across replay, moves and revisions.
- **B3 · Rebuild a view.** Recover the same permitted evidence from a
  fixed source snapshot and attempt history after missed or repeated events.

## A small model with room to grow

The [prior art and worked comparison](PRIOR_ART.md) explore whether a
relationship could itself be an item that binds participants in named
roles. The test is whether two claims about the same evidence can survive
independent review.

Try two composable concepts before designing a catalogue of record types.

- **Item.** Give a piece of work or knowledge a stable identity. A project
  can contain a plan, a task, a smaller task and a single failing example.
  Apply the same operations at every depth. A goal, concept, paper, claim,
  experiment, run, observation, decision or lesson can have its own view
  and validation rules without needing a separate storage model.
- **Relationship.** Give a connection a meaning, direction, origin and
  scope. Allow the connection itself to be referenced, qualified or
  challenged. An observation may support a claim on one architecture and
  contradict it on another. Organise specific relationships under broader
  ones where that inference is sound.

A hierarchy is one way to explore the graph. A task can appear in a
project plan and a cross-project investigation under the same identity.
A move or rename should preserve the links. Reject cycles in containment.
Allow a cycle of investigation, observation and further investigation.
Traverse deep structures incrementally with explicit resource limits.

For example, the R52 flat-array result supports D42 for a particular
reader workload. A review can challenge that relationship by asking
whether the result transfers to nested records. The original timing stays
intact. The review can contain subtasks, each with its own evidence.

Keep vocabulary, templates, views and depth flexible. Be strict about
identity, provenance, authority, visibility and what counts as evidence.
An item can change over time. A citation must still identify the version
that was assessed. Whether runs need a distinct immutable record, whether
containment has one owner, and which relations compose are open questions.

## Let documents participate directly

Read headings, links, ledger identifiers, tables, source syntax and test
definitions before asking anyone to label them twice. Optional Markdown
front matter could supply stable IDs, aliases, concepts or explicit links.
A template can guide a new investigation. Existing prose must remain
readable and useful without migration.

At `5c870c6` the decision ledger had 43 headings and a subject index
ending at D39. A useful first check can show the four missing entries
and cite both locations. Choosing the right subjects requires judgement.
Distinguish extracted facts, inferred links and accepted interpretations.
Let contributors correct a suggestion at its source and keep the reason
for declining it. Re-indexing unchanged inputs should yield the same view.

| Authority | What belongs there |
|---|---|
| Repository at a revision | Intent, specifications, plans, decisions, source, fixtures and reproducible methods |
| Originating build, test or experiment record | Attempts, inputs, outputs, measurements, failures and retained artefacts |
| Review or communication system | Discussion, audience and permission to share particular findings |
| Rebuildable views | Indexes, charts, suggested relationships and concise briefings |

Resolve a source reference to the repository, immutable revision, path,
content identity and byte range. A symbol or heading can help find it
again. Show a moved, ambiguous or missing target explicitly. Keep the
original citation available alongside any proposed successor. Let the
source browser own file history and comparison. Move the branch between
opening a decision and following a citation. The cited bytes must stay
fixed even when the current location changes.

Private communications stay private by default. With permission, link
a review message to the exact source span it questions, the experiment
it prompted and the decision it informed.
Keep the message under its original access rules. A separately approved
finding can survive in the ledger even if the discussion becomes
unavailable. Check that a public view reveals no private link or count.

An edit in the bench should produce a reviewable patch against the
revision displayed. If the file has advanced, show the conflicting
changes. Refresh from the accepted revision. Replaying a notification
must neither duplicate a run nor overwrite a newer edit. Preserve access
restrictions through links, search results, aggregates and generated
briefings.

The screen can combine refresh notifications. A history of attempts needs
the underlying records. Import a failed run and its successful retry,
then deliver the same refresh twice. Both attempts should appear once.
Compare the incremental view with reconstruction at the same revision
and run history.

## What the bench should make possible

- **Explore performance.** Choose measures, dimensions, filters and
  revisions interactively. Compare distributions, outliers and trade-offs
  across workloads and architectures. Expose build flags, units, sample
  counts and missing data. Warn when the measurements answer different
  questions. Keep [R13](../docs/research/runtime.md#experiment-r13) intact.
- **Plan from evidence.** Follow philosophy and goals into capabilities,
  work and unresolved cases. Cross a capability with revision, platform,
  build and verification method. Preserve failures, skipped checks,
  incomplete runs, stale evidence and infrastructure blocks. Show which
  change invalidated a cache entry or increased time to useful feedback.
- **Learn across projects.** Connect terms to papers, worked examples,
  source and counterexamples. Record when a lesson transfers, what would
  disprove it and what the receiving project still needs to measure.
  A change to an assumption should identify affected decisions and the
  smallest relevant checks. A source edit alone cannot refute a claim.
- **Study the practice itself.** Measure the cost of collecting this
  information. Compare independent review, rework and missed defects.
  [Delivery and inspection](../docs/research/collaboration.md#experiment-r37)
  are separate events. Avoid inferring individual productivity from
  activity counts.

## A proving ground

Start with a read-only view rebuilt from one pinned checkout and local
run records. Expose the same questions and access rules through a web
application, then evaluate a CLI, a messaging service and an MCP interface
for agents. A bounded briefing should link every conclusion back to the
evidence and make omissions visible.

Compare Haematite with the local reference for storage and analysis.
Try Lodestone for search and transformations, a durable workflow engine
for reproducible runs and LuaD for deterministic derived metrics. Compare builds
on identical declared inputs. Keep execution separately authorised
from browsing. Each integration should earn its place independently.

Begin with ordinary accessible web rendering. Test shared source spans,
virtualised views and WebAssembly against it on large documents. Measure
first useful display, selection fidelity, memory and input latency before
choosing a renderer. Use the bench's own development as a second case.
If answering the first question still requires a private conversation or
maintaining a second project ledger, revisit the design.
