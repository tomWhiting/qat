# Ops Bench · A project through time

*Design for review · 13 December 2026* · [Working prototype](README.md) ·
[North Star](NORTH_STAR.md) · [Relationship alternatives](PRIOR_ART.md) ·
[Project knowledge and governance](GOVERNANCE.md)

Select a task. **Why are we doing this, what result would change our
minds, and what did we have to go on when we planned it?** Selecting a
measurement should work in reverse. Which claims depend on this result?
Which decisions and tasks would need another look if it were withdrawn?

Keep the selected record and historical context as the user switches
between a document, a plan, an evidence table and a change history.
Each view asks a different question of the same records.

## A small core

Try three concepts. The examples are logical records, independent of
storage format.

| Concept | What it names | What stays fixed |
|---|---|---|
| Item | A thing worth referring to independently, such as a principle, metric, decision or task | Origin and stable ID across moves, renames and revisions |
| Version | A particular statement about that item, with kind, payload, parent versions, provenance and any role bindings | The content, bindings and source references as recorded |
| Basis | The precise inputs available to a saved view, decision or comparison | Source revisions, attempt and review versions, extraction rules and any gaps in coverage |

A relationship can itself be an item. Its version binds named roles.
This lets a review challenge the interpretation of a result while leaving
the result intact. A citation to an exact passage needs only a source
locator until someone needs to discuss that passage independently.

For example, a comparison could bind the following roles. A review
can cite the comparison independently of the experiment.

```text
probe comparison
  baseline     paired walk
  candidate    shared ARM64 probe
  workload     128 flat objects per line
  observation  R52 at d961d9c, line 55, Paired and Shared columns
  metric       elapsed time to settled page
  informs      D42
```

Switch the metric to CPU time. R52 publishes CPU figures for Baseline
and Paired only. Keep the selected pair and show “CPU time unavailable
for Shared”. Offer the pair with data as an explicit change. Quietly
switching implementations would answer a different question.

The [claims example](README.md#challenge-two-claims-about-one-row) asks
a different question of that same workload. Claims A and B both compare
**Baseline with Paired** at `5c870c6`. A uses elapsed time and B uses
summed CPU time. The probe comparison above uses **Paired with Shared**
at `d961d9c`. A matching row label alone cannot identify the comparison.

Distinguish a **reference** to a task that follows it in the selected
project history from a **citation** to the version assessed. Preserve the
resolved versions when saving a view. Reordering named roles changes
nothing. Swapping candidate and baseline reverses a comparison. Preserve
order and repeats when a role explicitly calls for a sequence.

Content digests can identify reusable bytes. Two attempts that produce
identical bytes still have separate origin IDs. A retry is a new attempt.
A duplicate delivery of one version has no effect. Conflicting payloads
under the same immutable key require investigation.

In the [review simulation](examples/claims/conflict.rs), two reviewers
can disagree about the interpretation of B. Keep each ruling with its
author and the exact versions it accepts and opposes. Reversing delivery
must leave both rulings visible. One reviewer sending opposite answers
under the same key creates a replay conflict. Changing either input
leaves the old ruling attached to the earlier pair. None of these events
measures energy use.

**What if a reviewer changes their mind?** For one fixed question and
input pair, the simulation gives each reviewer an original ruling and
one possible amendment naming their own original. With the amendment
delivered first, the new view must wait for its parent. Once both arrive,
the original view still shows a split and the revised view shows agreement.
A repeated original cannot undo the amendment. Two different bodies for
the same amendment are both visible as conflicts. Neither substitutes
for a missing parent or decides which interpretation to adopt.

**Which ledger issued the ruling?** A ruling and its parent name their
issuing ledger. Each ledger resolves local question, reading and reviewer
IDs independently. A foreign parent is refused before it can occupy the
local amendment's key. Check each reading, including its answer and
grounds, against the issuing ledger's records. Resolve reviewer authority
from that ledger's designations for this projection. The simulation
trusts the local records and the origin label on the ruling. It does
not authenticate the sender or model when a withdrawal takes effect.

## Domains supply meaning

Use domains to offer starting perspectives on the same entities. Each
can suggest vocabulary, roles and views. Define required fields where
an operation needs them, such as units for a comparison. Allow projects
to introduce concepts. Keep identity, provenance, access and replay rules
common. A kind describes what a record is. A role describes what it
contributes in one relationship.

| Perspective | Example vocabulary | What the UI should answer |
|---|---|---|
| Direction | Philosophy, value, principle, intention, outcome | What matters here? Which outcomes put competing values in tension? |
| Inquiry | Question, hypothesis, claim, counterexample | What would disprove this, and over which inputs? |
| Observation | Field report, review finding, measurement, experiment, attempt | What was observed, under which conditions and with what uncertainty? |
| Work | Project, plan, design, decision, task, change, verification | What was chosen, what remains open, and what shipped? |

A hypothesis can be a claim proposed for testing. Evidence is a role an
observation plays for a particular claim. A lesson is a reviewed claim
with transfer conditions and a counterexample. Start there before adding
more kinds. A principle can motivate work without being measurable.
An intention can have several imperfect measures. These domains are
ways into the same work. A bug report can start an inquiry before anyone
has written down the principle at stake.

Projects, plans and tasks can nest at any depth. Try one primary outline
per project and let other plans reference the same work. Reject loops in
containment and allow feedback elsewhere. Bound traversal and show an
incomplete answer on exhaustion. Moving a task changes its placement.
It cannot prove a hypothesis, change ownership of evidence or grant access.

### What are we reviewing?

Opening the review tool answers **how** we are working. It should also
be possible to tell **what** we are working on. Consider a walkthrough of
the Ablative philosophy. The reviewer points to a sentence about local
authority. Halfway through, they notice that the review toolbar obscures
the sentence. The wording belongs in the philosophy discussion. The
obstruction belongs in the Ops Bench discussion. Using the same tool
doesn't make either discussion part of the other.

Try a focus as an ordinary item with versioned relationships. It might
be a question, an endeavour or a project. A focus can be a whole in its
own right and part of several larger wholes. Browse up to the organisation,
down to a paragraph or across to related work by principle or capability.
Distinguish containment, topical membership and evidence. Only containment
needs an acyclic hierarchy. Keep the route used to arrive separate from
the identity of the destination.

**First trial.** Pause on the sentence with an unsent answer. Switch to
the toolbar review, report the obstruction and explicitly cite that step.
Return through the principle instead of the original outline. Recover
the same draft, step and cited revision. Each focus has its own conversation
and history. Moving a placement must leave the original link intact.
Count shared evidence once in a combined view. Recheck access at both ends
before showing a link, preview or count. A person who can see only the
toolbar review must learn nothing private about the philosophy discussion.

The [synthetic trial](tests/focus.ts) gives one viewer two walks with
colliding local IDs and two occurrences of the same bytes. The [reader](ui/focus.ts)
returns to the earlier occurrence by a new route. Rechecking access
retires outstanding reads and sends. Hide the first of two cited items.
The surviving link keeps its identity and the visible result must match
a fresh history without the hidden link. Export just the citation fields.
An earlier version copied private answer text carried on the input object.

This trial assumes complete histories, trusted routes, source-assigned
link IDs and one saved answer per pin. Next, try two different bases
for one pin, plus a delayed acknowledgement during a switch. A choice
between answers needs the viewer and exact basis before restoring either.
The [work plan](ROADMAP.md#then-follow-the-same-review-across-the-bench)
carries this trial through the five views.
The [review room](CAPABILITIES.md#project-records-and-evidence) still
uses a shared feed. A separate archive and browser origin can isolate a
trial. Design slots within one room share that room's conversations.

### A frame over shared records

Try a [region](NORTH_STAR.md#change-the-frame-of-reference) as a set of
item identities resolved at a basis. Save its definition with the basis
to replay it. Run the same definition at a later basis to compare members.
An intersection should count R52 once even if two paths reach it.
Inspect adjacent records through named relationships and make the traversal
limit visible. A region boundary confers neither authority nor inheritance.

Hold the basis and R52 fixed. In the filtering region, show the caller,
workloads and outstanding work. Intersect it with compiler research and
show the same probe's exits. If a change of scope excludes the selection,
explain that change without silently choosing a replacement. Reapply
visibility before computing any set, difference or count.

The [Chronicle](NORTH_STAR.md#the-chronicle) can use this same frame.
Build entries from versioned references. A generated account should
identify its inputs and method. Preserve an authored correction separately
so regeneration cannot erase it. Compare two accounts against the cited
versions and unresolved questions, allowing differences in emphasis.

## Walk one decision

An illustrative interpretation of the [qat principle](https://github.com/tomWhiting/qat/blob/d961d9c427236c66fa5205e6e59e38431658ff73/NORTH_STAR.md#L226)
and [F5 and Q3](https://github.com/tomWhiting/qat/blob/d961d9c427236c66fa5205e6e59e38431658ff73/SPEC.md#L77-L96)
follows. The hypothesis and proposed task are examples. The timings and
decision come from the cited record.

| From | Relationship | To |
|---|---|---|
| Require measured evidence for optimisation | constrains | Choosing how the reader filters JSONL |
| Make the first useful page available quickly | motivates | Test whether adding a static ARM64 probe helps across workloads |
| Hypothesis | tested by | R52 paired walk versus the shared ARM64 probe |
| [Flat prefix](https://github.com/tomWhiting/qat/blob/d961d9c427236c66fa5205e6e59e38431658ff73/docs/research/membership.md#L55) | supports a narrower claim | Median settled time fell from 26.86 to 24.33 ms on 128 flat objects per line |
| [Nested prefix](https://github.com/tomWhiting/qat/blob/d961d9c427236c66fa5205e6e59e38431658ff73/docs/research/membership.md#L56) | challenges a general speedup | The same comparison rose from 26.73 to 28.01 ms |
| [D42](https://github.com/tomWhiting/qat/blob/d961d9c427236c66fa5205e6e59e38431658ff73/docs/decisions.md#L629-L640) | selects | Portable paired selection, leaving probes experimental |
| D42 reopening condition | suggests | Plan a mixed workload trial, then vary the first escaped key while checking cancellation and refusal cost |

Give the metric a version defining start and stop events, units, direction
and aggregation. Here it is the median elapsed milliseconds from Enter to
the settled page, lower preferred. Bind the implementation, workload,
environment, sample population and method to the comparison. R51 kernel
µs per validated record and R52 summed CPU ms answer different questions.
A chart must show that difference before offering a comparison.

**What would change this decision?** Show supporting and challenging
observations grouped by scope, the alternatives, the reopening condition
and linked work. Mark a task complete and leave its hypothesis unchanged.
Withdraw the nested row in a temporary view. Highlight the claim that
lost its cited counterexample and invite review of D42. A missing
counterexample alone cannot establish a general speedup.

## Time belongs in the navigation

Give the user three choices on the same selection.

| View | Answer |
|---|---|
| As cited | Follow the exact versions explicitly used by the selected decision. |
| Available then | Resolve records within the saved basis, including uncited material. If the basis was never captured, show the known sources and mark the rest unknown. |
| Compared with… | Select a second basis. Separate changed content, moved citations, later evidence and changed interpretation. |

Keep **when something applied** separate from **when it entered the
record**. Preserve origin history and local receipt separately. A late
correction can apply to an earlier run. The old decision still cites the
original. A later view can show the correction beside it. No timestamp
proves that a person read something.

Suppose a measurement and a review are recorded on Monday. The local
team receives the measurement, saves a decision on Tuesday and receives
the review on Wednesday. A correction on Thursday applies to Monday’s
measurement. Replay Tuesday’s view with the original reading alone.
Inspect Monday’s result with Thursday’s information and show the
correction alongside the original.

At capture, pin each source by revision and each independent origin by
an exact set of versions or a cursor guaranteeing a complete prefix.
An observed maximum with holes cannot stand for a prefix. Capture the
extraction and rule versions too. A basis describes available inputs,
never an access grant. Apply current permissions before revealing links,
differences, counts or exports. Keep private material out of public files.

### Reopen a saved selection

Try [reopening a saved selection](examples/claims/history.rs) after
restoring a backup. The origin, positions, record count and final review
can all match while the first review has changed. The example keeps the
captured records in memory and compares the entire prefix before reuse.

The [restart example](examples/claims/restart.rs) records a pinned cell
and two ordered records per origin in a private plaintext receipt. Its
two attempts are independent so the first can change while the second
stays identical. The in-memory example separately checks a retry's link
to the failed attempt.

The [caller](tests/restart.py) closes the writer and gives a fresh reader
the receipt and independently supplied history. Changing only the first
private review invalidates the selection even after revocation. Changing
only access to revoked leaves two attempts and one public review visible.

The example trusts the supplied receipt and simulates access. Its exact
comparison cannot detect someone replacing both inputs together. Keep
private identifiers, counts and digests out of shared links. See the
[B3 row](README.md#current-progress) for the next check.

**Cut each history before applying current access.** The restart caller
appends a third public review repeating the first private review's text.
After revocation, only the second review remains visible. Filtering first
would admit the third and disclose its copied text. The caller also
rejects a changed second review when its old text moves to third.
The saved boundary belongs to each origin independently. A new attempt
must leave the review boundary where it was.

### Carry the basis across a service boundary

Before wiring a [review step](REVIEW.md#what-changed-the-plan) to a
service, resolve the same citation in process, over the exchange and
from a caller in a different checkout with different local settings.
Hold the request and permissions fixed. Compare the resolved revision,
source span and bytes in each reply. A missing revision must produce
an explicit failure even if the receiver has a newer copy at the same
path. The [station trial](liminal/test-exchange.md) performs these checks
for a curated public catalogue, then hands its actual reply to Lodestone.
A [second trial](liminal/check.py) uses independent stores for a linked
and an unlinked history. The client receives a simulated change of access
before a stale reply. Live invalidation and individual grants remain open.

### A historical example we can check today

| Select this revision | Expected difference |
|---|---|
| [d25c744](https://github.com/tomWhiting/qat/blob/d25c744780d0a67554465450e1157b628b103216/docs/research/compiler.md#L277) | R51 records 6.73 and 5.71 µs for the flat Rust and static ARM64 kernels. D42 is absent. |
| [b445a78](https://github.com/tomWhiting/qat/commit/b445a78649ce0338b29e8b7d16abd333b9e44b29) | The report identifies the timed revision and explains a later Linux link change. The same row moves to line 282. Count no additional measurement. |
| [d961d9c](https://github.com/tomWhiting/qat/blob/d961d9c427236c66fa5205e6e59e38431658ff73/docs/design.md#L31) | R52 and D42 appear together. F5 still lists searching visible records as outstanding. |
| [5c870c6](https://github.com/tomWhiting/qat/blob/5c870c675ed8697b26386eee324e684e7cea610f/docs/design.md#L54) | D42 moves from line 629 to 631 with identical text. R54 joins R52 in the same file. D43 now covers search and F5 has a different open case. |

These snapshots establish repository contents. They cannot reconstruct a
missing external review history. The [static review](README.md#try-the-review)
shows the last snapshot. The [history example](examples/claims/history.rs)
checks D43's absence and arrival across the last two snapshots. The
[Chronicle](README.md#replay-the-chronicle) takes a different path through
the first and third snapshots.

The [D42 handoff](../docs/research/collaboration.md#following-d42)
shows why the distinction matters. The source at `5c870c6` registers a
terminal check. The suite summary in that tree covers `3e89f5b`. Neither
establishes that the check ran at `5c870c6` or that it took the paired
branch. Keep the executable revision with any later run.

### Chronicle replay

Keep D41 selected and move from
[d961d9c](https://github.com/tomWhiting/qat/blob/d961d9c427236c66fa5205e6e59e38431658ff73/docs/decisions.md#L615-L640)
back to [d25c744](https://github.com/tomWhiting/qat/blob/d25c744780d0a67554465450e1157b628b103216/docs/decisions.md#L615-L624)
and forward again. The original paragraph is byte-identical. Only the
later revision includes the follow-up link to D42. Direct Git reads give
link counts of **1, 0, 1**. Reusing the later links by paragraph content
alone gives **1, 1, 1**. Resolve each link in the selected basis, even
when the displayed passage can be reused.

| Perspective | Earlier account at R51 | Later account at D42 |
|---|---|---|
| Reader | The first truthy result was measured in memory. Terminal benefit remained open. | The paired walk cut the flat prefix median from 113.39 to 26.86 ms. |
| Compiler | Static ARM64 nearly matched the installed kernel on 128 hits. Tiering lost to flat Rust at 512 records. | Static and Rust probes took 24.33 and 24.35 ms on that prefix, with overlapping ranges. |

Check both later accounts against [R52](https://github.com/tomWhiting/qat/blob/d961d9c427236c66fa5205e6e59e38431658ff73/docs/research/membership.md#L45-L66).
Count it once across regions. Keep the nested loss from 26.73 to 28.01 ms
and the requirement to demonstrate a mixed caller win including refusal
and cancellation costs. Neither earlier account can cite R52. Its arrival
in the same commit as D42 leaves the order of deliberation unknown.

## Collect and reconcile

1. **Start from an explicit scope.** Choose repositories, refs and allowed
   paths. Index a pinned tree on first use. Keep uncommitted work in a
   labelled local overlay. Offer earlier revisions on demand and show
   the history covered. Never infer deletion from a missing object.
2. **Extract from existing documents.** Use headings, ledger IDs, links,
   tables and source spans. One file can describe several items. One
   item can have several sources. Keep a locator with repository, revision,
   path, blob and half-open byte range. Store each occurrence separately
   from the item version. Inserting two lines above D42 changes its
   location alone. Reuse parsing for unchanged bytes and resolve relative
   links again when their context changes.
3. **Match conservatively.** Prefer scoped IDs such as qat's D42.
   Optional front matter can identify a document and its aliases. Use
   section IDs for records inside it. Suggest ambiguous moves, splits
   and merges for review. A copied ID is a conflict. Reusing an old path
   must never silently revive its former item.
4. **Refresh on change.** On opening, reconnecting or receiving a change
   hint, resolve the new head and reconcile against the last complete
   snapshot. Diff the trees, reparse changed documents and check incoming
   references to moved or removed targets. Follow parent relationships
   across branches and merges. Keep concurrent versions distinct until
   resolved. Preserve older citations through history rewrites and report
   unavailable bytes if retention fails.
5. **Publish together.** Recompute affected links and views in staging.
   Publish a complete basis atomically. Keep the previous one visibly
   stale on failure. Compare the result to a full rebuild after a dropped
   notice, a duplicate and an interrupted import.
6. **Return edits to their owner.** Propose a patch against the displayed
   revision. Show conflicts and re-import accepted changes. Keep extracted
   facts, inferred associations and authored judgements distinct. Retain
   reviewed corrections at an authoritative source so rebuilding the index
   never erases them.

The first design test is the four revisions above, followed by a synthetic
late correction. Keep the [progress cases](README.md#current-progress)
open until a caller demonstrates the answers. No schema, storage engine
or automatic synchroniser is adopted here.
