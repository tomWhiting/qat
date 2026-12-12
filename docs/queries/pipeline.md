# Pipeline execution

[First combined trace](../queries.md#composition) · [R30](../research/search.md#experiment-r30) · [F6](../../SPEC.md#further-outcomes)

**Proposed product.** A library that can run a plan built in Rust or
compiled from a pipeline expression. The reader is one host. A storage
engine could supply indexed scans, other formulas and a different grammar.
Neither needs the other's record type. No shell evaluation.

## One trace through the system

Illustrative syntax, with the inner filter deliberately opaque to the
outer parser.

```text
events | jq('.messages[] | select(.role == "assistant") | .content') | matches('(?<=id=)[0-9]{4}(?=;)') | limit(5)
```

1. Resolve the source **description** and stage names from a host catalogue.
   Preserve spans for operands and a map through unquoting. Compile embedded
   expressions in their own languages. An invalid pattern or unavailable
   capability fails before opening the source, even under `limit(0)`.
2. Type the ports. This plan goes from records to zero or more values,
   then decoded text to matches. Require an explicit policy for non-string
   results. A predicate retaining one containing record is a different
   stage from one emitting every match.
3. Produce a logical plan with stable stage identities. Select a physical
   plan from available implementations. Keep the reason for every rewrite,
   cost estimate and rejected alternative available to `explain`.
4. A request for one row can stop midway through the first message's
   matches. Resumption continues that cursor, then the next message, then
   the next record. Opening a match uses its source map. Clearing the query
   restores a source anchor even if the last output was computed.
5. After the fifth output, release all upstream state without asking for a
   sixth. This says nothing about errors in unread records. A consumer
   page boundary instead preserves execution state. An exhausted safety
   budget reports incomplete execution.

## Stage contract

| Boundary | Required evidence |
|---|---|
| Registration | Host-owned namespace, version, argument compiler, input and output type constraints, factory and declared capabilities. Unknown stages fail at bind time. No central variant for each extension. |
| Logical properties | Cardinality, order and tie rules, required fields, possible errors, purity, determinism, state, blocking behaviour, resumability and source identity. Unknown properties bar dependent rewrites. |
| Physical properties | Accepted representations, projection and ordering requirements, scratch and retained state, split and merge rules, replay needs. Verify each edge before execution. Compare [DataFusion plan properties](https://docs.rs/datafusion/latest/datafusion/physical_plan/trait.ExecutionPlan.html). |
| Value lifetime | A borrow ends when its source window advances. Pin within a charged budget, copy explicitly or carry a replayable span. Keep raw bytes, decoded spans and computed values distinct. Columns and batches are optional representations. |
| Identity | Source generation, record span, occurrence path and output ordinal. A derived value can have several parents or no precise byte span. A stale generation cannot resume or return a hit. |
| Authority | Host grants input handles and capabilities. No ambient I/O, clock or environment. A stage description alone cannot establish trust. Isolate untrusted execution outside the core. |

A prepared plan is immutable. Each run owns mutable cursors and a common
account for work, retained bytes, output and cancellation. Bound graph
depth, number of stages and argument expansion during preparation. Each
operator charges before doing work, including an input that produces zero
outputs. Resume an explicit stack with events for output, input demand,
yield, end, cancellation and error. A positive grant must progress or name
the missing input. Pause on downstream pressure. Never poll a blocked
source. Preserve the first failing stage, source and emitted prefix.

Start with a linear chain and one ordered cursor. Keep source or sink
fan-out explicit. A later graph can share work only with bounded lag per
consumer and defined cancellation ownership. Persist a resume token only
when the host supplies a stable snapshot and every operator can restore
state. Include plan and catalogue versions, bindings and policy. Otherwise
keep a live cursor or require a fresh query.

## Optimisation gates

| Candidate | Accept when | Rejection trace |
|---|---|---|
| Combine consecutive limits | Same units and order. Keep the minimum. Compare outputs, errors and pulls. | [R30](../research/search.md#experiment-r30) crosses a generator or filter. |
| Project paths once | Decode only requested fields while still validating the complete record. Preserve duplicate policy and missing values. | Bad final sibling after an early hit. |
| Push a predicate into a source | Same null, number, text and error semantics. Retain a residual check for approximate indexes. | Decoded escape absent from raw search, or rejected row would throw. |
| Fuse streaming stages | Same ordering, yield bound, per-stage accounting, provenance and first error. | First jq output succeeds, second fails after a consumer pauses. |
| Replace sort then limit with bounded top-k | Same total order, stable input ordinal for ties, same evaluated keys and errors. Still consume all required input. | Last item wins, equal keys cross partitions, or final key fails. |
| Parallelise a scan | Independent records, bounded reorder queue and deterministic first error. | Slow first partition, fast failure in a later partition. |

Expose actual reads, parse count, stage inputs and outputs, yields,
retention high-water marks and time to first result. Check against direct
calls and the unoptimised plan under identical grants. Distinguish a
semantic limit from display pagination and host safety caps in both reports.

## Delivery

1. [R30](../research/search.md#experiment-r30) tests pull, fan-out and limits.
   Next add a typed builder with an in-memory source, a host-supplied stage,
   a live cursor and plan explanation. Run it without JSON or the reader.
2. Implement the combined trace using adapters outside the three libraries.
   Compare the same plan via the expression frontend. Include mixed quote
   errors, cancelled drafts and expired source return in reader tests.
3. Add bounded reducers, stable ordering, grouping and top-k one at a time.
   Refuse an unbounded barrier before execution unless the host provides
   storage and a cleanup policy. Keep formula languages independently
   compilable. Require an actual second host before sharing an adapter.
