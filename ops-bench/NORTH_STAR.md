# Ops Bench · North Star

*13 December 2026 · Design proposal.* The [local review room](README.md#review-five-designs)
is a working prototype. Shared services, storage and integrations remain open.

[Capabilities](CAPABILITIES.md) · [Local review](README.md) · [Two strands](#two-strands-of-one-project) ·
[Frames of reference](#change-the-frame-of-reference) · [Chronicle](#the-chronicle) ·
[Design philosophy](WORKSPACE.md) · [Review North Star](REVIEW.md)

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

## Two strands of one project

**Implementation** brings [qat](../README.md) and
[Lodestone](../lodestone/README.md) together around useful behaviour.
The reader supplies real constraints. The libraries should still make
sense to other callers.

**Learning and discovery** connects Ops Bench, experiments and engineering
practice. Ask a question worth answering, keep the losing cases
and make the answer available to the next investigation. An observation
from ordinary use, a review or a failed build can teach as much as a
planned experiment.

The strands meet at a question. Implementation exposes a constraint.
Discovery investigates it and returns evidence, uncertainty and a way to
challenge the result. The next change gives us a chance to test what we
learned. A useful result can be a reason to leave the implementation alone.
Keep [coordination](../CONTRIBUTING.md#two-strands-one-integration-point)
light enough that one investigation can serve both strands.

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
- **B4 · Follow the learning.** Reconstruct how a question changed from
  the evidence available at each step. Let a reader challenge the account
  and explore it from another perspective.
- **B5 · Keep your place.** Explore a relationship, inspect its source
  alongside it and return with focus, selection, history and drafts intact.
  Share the exact evidence across visual, spoken and programmatic views.

## The workspace belongs to the person using it

Beauty can make a tool easier to understand. A recognisable silhouette
can bring someone back to familiar territory. A fine line can show which
claim depends on which observation. A well judged transition can explain
where a panel went and how to recover it. Give the work the screen.
Let controls appear within reach and get out of the way again.

Make it possible to see the whole, act locally and recover the detail
without having to remember the route. Give equal design care to someone
following a graph, reading a passage, listening, dictating, navigating by
keyboard or querying through an agent. Preserve the evidence, uncertainty
and ability to act in each form. Let people switch between them mid-task.

Treat each subject as a whole worth exploring and a part of larger
wholes. Change scale or frame of reference without losing the subject.
Let someone hear a result and immediately locate the passage, plotted
mark and source cells it describes. The [workspace proposal](WORKSPACE.md)
tests these principles on a single investigation.

Make review an optional part of an Ops Bench workspace. A service should
be able to offer a view for review, name the elements that can be cited
and say which view settings may travel with a link. Let someone point to
several elements, write or dictate beside the last one and follow the
conversation through revisions. Keep drafts private. Show the audience
before posting and check access again when opening a citation.

## A small model with room to grow

The [prior art and worked comparison](PRIOR_ART.md) explore whether a
relationship could itself be an item that binds participants in named
roles. The test is whether two claims about the same evidence can survive
independent review.

Start with [identity, version and basis](MODEL.md#a-small-core). An item
has a history. A saved view records which versions were available to it.
Two uses of that model matter immediately.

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

For example, R52 supports a narrower claim about the benefit of a probe
on flat arrays. Its nested case challenges a broader claim. D42 weighs
both. A review can challenge that interpretation while leaving the
original timings intact.

Keep vocabulary, templates, views and depth flexible. Be strict about
identity, provenance, authority, visibility and what counts as evidence.
An item can change over time. A citation must still identify the version
that was assessed. Whether runs need a distinct immutable record, whether
containment has one owner, and which relations compose are open questions.

## Change the frame of reference

Keep R52 selected. A reader engineer asks how quickly the first useful
page appears. A compiler engineer asks when a specialised probe must
give up. A planner asks what would reopen D42. Each should be able to
follow the others' reasoning without importing a second copy of R52.

- A **region** groups related work. JSONL filtering, compiler research
  and portability overlap. Explore what they share, what lies outside
  one region and which connections cross its boundary. Explore whether
  topology helps here. Start with neighbourhoods, intersections and
  connectedness. Leave distance and coordinates optional.
- A **perspective** picks the question in focus. Begin with direction,
  inquiry, observation and work. Keep these open to new vocabulary.
  The same field report can record an observation, challenge a premise
  and prompt a task.
- A **frame of reference** captures the focus, region, perspective,
  assumptions and [historical basis](MODEL.md#time-belongs-in-the-navigation).
  Share it so another observer can revisit the question. Respect their
  current access. Distinguish what was available, what was examined
  and what someone concluded.

Try saving a region or a frame as an item when it deserves a name,
history or review. Switching perspectives should preserve the selected
evidence. Changing the time or assumptions should expose what changed.
The [model](MODEL.md#a-frame-over-shared-records) gives a small test
using explicit membership and reproducible queries.

## The Chronicle

History records what changed. The ledger records what was decided and
why. **The Chronicle follows how understanding developed.** Keep the
false starts, surprises, open disagreements and questions that became
more useful than the ones we started with.

For example, [R51](../docs/research/compiler.md#experiment-r51) asked
whether generating native code repaid its cost. Static assembly captured
most of the benefit in the kernel. [R52](../docs/research/membership.md#experiment-r52)
asked how much work the reader needed at all. A shared walk avoided
repeated work. A probe helped some flat inputs and lost on others.
[D42](../docs/decisions.md#2026-12-13--d42--paired-selection-for-membership)
kept the portable walk and specified what would warrant another look.

Assemble a first account from cited records. Allow deliberate entries
for an insight or a change of mind that the records alone cannot show.
Label generated summaries, authored recollections and reviewed findings.
Keep supporting passages and contrary evidence within reach. Sequence
alone cannot establish cause. Preserve gaps and later corrections.

Test the same account from the reader and compiler perspectives. Step
back to R51. R52 cannot yet explain the result. Move forward to D42.
Both accounts should recover the losing case and the reopening condition.
If maintaining the Chronicle means entering every event twice, redesign it.

## Let documents participate directly

[Project knowledge and governance](GOVERNANCE.md) asks how to keep
superseded documents recoverable while giving each task only the
guidance that applies. It proposes a parallel trial with Haematite,
generated skills and independent stewardship. The authority assignments
below remain in effect during the trial.

Read headings, links, ledger identifiers, tables, source syntax and test
definitions before asking anyone to label them twice. Optional Markdown
front matter could supply stable IDs, aliases, concepts or explicit links.
A template can guide a new investigation. Existing prose must remain
readable and useful without migration.

At `5c870c6` the decision ledger had 43 headings and a subject index
ending at D39. The [progress check](../tests/progress.py) now compares
the subject index with the headings. It reports D40–D43 missing on that
ledger. Choosing the right subjects requires judgement.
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
