# Ops Bench · What makes a relationship distinct?

*13 December 2026 · Design questions for the [North Star](NORTH_STAR.md).
The examples below are proposed tests. No representation has been selected.*

## What to borrow

A **source browser** can resolve a moving branch to a fixed revision on
the first directory read. Let it own workspace state, history and file
comparison. The bench adds the reason a particular passage matters. Keep
the citation to the original bytes even when a better location is found.
Test following a link after a branch advances before relying on a shared
viewer. Large-file navigation and submitting a patch are separate trials.

An **experimental ontology service** lets a node carry arbitrary data.
One relationship can join several nodes and designate which receive
information. Named views can ask each child to render its own card.
Examples include a Markdown plan and a status board. The same engineering
record could also appear in a graph or supply a point in a chart.

**Storing a connection and interpreting it are separate operations.**
For example, a project offers one reviewer and a team offers two. Both
offers can stand. Asking who should review a particular task can expose
a conflict. A rule might select the team. Retain both offers, the rule
version and the reason for the selection so a later review can challenge
the interpretation.

## Two claims, one comparison

The ontology service identifies one kind of relationship by the set of
participants. A second write with the same participants updates the first.
That works for a single shared connection. It loses information if several
independent assertions use the same participants.

Consider the [R52 terminal measurements](../docs/research/membership.md#experiment-r52).
Bind the following roles once for each of two example assertions.

| Role | Participant |
|---|---|
| Baseline | Reader using independent walks |
| Candidate | Reader using the portable paired walk |
| Workload | Rejected prefix of 128 flat objects per line |
| Environment | Apple M5 Pro, native release build |
| Evidence | R52 settled-page samples for that prefix |
| Decision informed | [D42](../docs/decisions.md#2026-12-13--d42--paired-selection-for-membership) |

- **A** reports a lower median time to a settled page, from 113.39 to
  26.86 ms.
- **B** reports lower combined owner and renderer CPU time, from
  29.49 to 13.54 ms.

A reviewer questions whether summed CPU time predicts energy use. Attach
the question to B. It should leave A, the original samples and the
measured CPU result intact. Neither assertion establishes a result for
another workload.

Claims can also differ in kind. In the
[R51 kernel trial](../docs/research/compiler.md#experiment-r51), static
ARM64 took 5.71 µs against flat Rust's 6.73 µs per validated record on
the warm 128-hit case. A reviewer might judge the assembly more costly
to maintain. Both claims concern the same implementations. Only the
timing comes from the experiment. Each needs its own grounds for revision.

**Could a relationship be an item with named roles?** Give A and B their
own identities. A review could then cite a specific version of B in the
same way it cites a version of a document. A later qualification could
refer to the review itself. Compare that representation with a distinct
relationship type using the same examples.

**What can nest?** A comparison across workloads could contain a
comparison per workload, each with its own baseline, candidate and
evidence. Keep that grouping separate from a hierarchy of meanings.
For example, “reproduces” could be a more specific kind of “supports”.
Grouping three supporting comparisons together cannot establish that
anyone independently reproduced the result. Make each such inference
explicit and test it against a counterexample.

## What must survive a round trip

Start with the labelled example above. Try representing each assertion
as its own node with role links in the ontology service. Reconstruct the
example from those records alone and compare it with the original.

1. Replay A twice and import B once. Expect two assertions. Revise B and
   check that the review still resolves to the version it examined.
2. Reorder the named bindings. The comparison should stay the same.
   Exchange the baseline and candidate values. The direction of the
   comparison must change even though the participant set is identical.
3. Move the review between plans. A move can generate several notices.
   A reader of a committed revision should see one complete placement.
   Drop or repeat a notice and compare the refreshed view with a rebuild.
4. Keep conflicting interpretations visible until a rule or reviewer
   resolves them. Show which inputs and authority produced the answer.

## Where to impose rules

Keep containment, participation and inheritance distinct. A subtask may
belong to a plan and participate in several investigations. Reject a
containment loop. Allow a lesson to inspire another experiment that
revisits the lesson. Bound traversal in both cases. A project should
declare which conventions descend, what a child can override and which
requirements are fixed. Moving work must never silently grant access.

Keep presentation separate from policy. A board groups tasks by status.
A rule can require evidence before a status changes. Ordinary records
should remain readable without executing either. If computed properties
earn a place, try explicitly enabled LuaD functions with declared inputs,
bounded execution and replayable results. First establish what can be
represented and recovered with passive data alone.
