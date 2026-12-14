# Pipeline execution

[First combined trace](../queries.md#composition) · [R30](../research/search.md#experiment-r30) · [F6](../../SPEC.md#further-outcomes)

The [Rust builder](../../lodestone/crates/lodestone-pipeline/src/lib.rs)
runs typed serial plans. An opt-in [ordered merge](#ordered-commit) lets a
host evaluate records apart and still deliver the serial answer. It starts
no thread. The [example](../../lodestone/README.md#try-a-pipeline)
composes jq and regex. The expression frontend, optimiser and reader
integration are design targets. No shell evaluation.

## Serial execution

Build from `source::<Input, Error>()`, append compiled stages with `then`
and place `limit` at the exact point it counts values. Rust checks the
ports. Reject empty stage names or more than 16 operators including the
source. `explain` visits the logical order, names, versions and limits.
This is also the only physical order today.

- A run borrows an immutable slice of values or source errors. It keeps
  the active stage cursors and logical counts inline. Each positive grant
  pays for at most that many source requests and host steps, including
  discarded inputs, completion steps and failures. Known EOF and limit
  checks are free. Initialising a stage transfers the previous item in
  constant time. Hosts must defer all evaluation to a charged step.
- `Yield` preserves state and remaining caps. `Output` carries the record
  and final ordinal. A limit releases earlier cursors on its last item.
  A downstream generator can still drain that item. The next demand
  reaching a closed limit reports its stage index. Ties resolve downstream
  first. Dropping the run abandons demand.
- A safety output cap refuses the first excess candidate. A semantic
  limit suppresses upstream demand for it. `passed()` counts values before
  downstream refusal. An error records stage, record and the number of
  already published outputs from that record. Cancellation is sticky
  within a step and checked before publication. End, limit and failure
  release state. Further pulls return `Closed` without callbacks.
- The engine allocates no queue. It trusts host steps to bound their own
  storage, work and interruption intervals. A grant counts calls, not
  elapsed time. [R46](../research/pipeline.md#experiment-r46) tests these
  distinctions against a separate iterator implementation.

The [example host](../../examples/pipeline/host.rs) caps the run at 65,536
work units and 4,096 published hits. It validates each requested record
before selection, applies the [per-record jq caps](jq.md) and keeps one
decoded string within the 1 MiB record cap. A [sparse map](../../examples/pipeline/index.rs)
retains a decoder snapshot per interval of up to 4,096 source bytes.
Each hit endpoint replays at most one interval. Each search attempt
uses grants of 1,024 regex steps and a cap of 1,048,576. The next search
starts one byte after the previous start, including for empty matches.
Reuse matcher scratch within one selected string on renewed demand.
Exit 5 reports a data or language error. Exit 6 marks an incomplete run.

## Ordered commit

A host with its own workers can evaluate the records of a limit-free plan
in any order and still give the consumer the serial trace. The
[merge](../../lodestone/crates/lodestone-pipeline/src/ordered.rs) is a
single-threaded state machine. The host owns scheduling. qat has no
parallel runtime and does not use this path yet.

- `plan.merge::<W>(input, limits, storage, caps)` borrows the plan and
  the input and commits units in record order. `W` records may run ahead
  of the commit point. Each may keep `storage.len() / W` units waiting.
  The caller supplies the storage. The engine still allocates nothing.
- `merge.worker(record)` issues the one worker for a record inside the
  window. A second request is refused before anything is built. A worker
  evaluates one charged unit per `tick`. Its stop callback is asked
  before the unit and inside the stage's step, never about publication.
  A worker asked to stop hands over one last unit that carries the place.
- A unit carries its record, sequence, stage, effect, whether the
  stage's count rose and the run number of its merge. A host can neither
  build nor copy one. A unit of another plan, input or run is refused as
  `Foreign`. A unit no evaluation of the plan could produce is refused as
  `Shape`. Neither changes an account. Run numbers come from one
  process-wide counter that never wraps. A process that has spent them
  all is refused a merge.
- `pull` returns the serial step for the same grant sequence, or
  `Wait { record }` naming the record whose next unit is missing. The
  next pull resumes the same grant, so a wait never moves a yield. A
  starved pull performs no cancellation check. The caller owns that wait.
- A lost worker is not replaced. The pull that needs its record keeps
  waiting. The host calls `merge.cancel()`, which ends the run, discards
  and counts the waiting units and charges nothing more. Later pulls
  report `Closed` with no position. A retry is a new merge with a new
  run number.
- Limits count when a value commits, so they follow every host stage.
  A plan containing a limit is refused before any work. Caps, the first
  error and cancellation apply at commit with the serial precedence:
  yield, then cancellation, then work, and before publication
  cancellation, then the output cap.
- `wanted()` and `room(record)` are the demand controls. An offer
  refused as `Full` is returned to the host and succeeds after a commit.
  After any terminal result `wanted()` is empty, every offer is refused
  as `Closed` and waiting units are dropped.

**Logical and physical work are separate accounts.** `reads()`,
`passed()` and `remaining()` report what the serial run would have paid.
`physical()` reports units accepted from workers, records opened, the
most units waiting and units discarded unused at the end. Speculation is
never charged to the answer and is never free. Every unit a worker made
was accepted or handed back. Every accepted unit was charged or
discarded and counted. Accepted units exceed charged units by at most
the storage length. The merge needs the next unit to name its stage, so
even a host that works only on demand may evaluate one unit and open one
record that are never charged.

Five [example](../../lodestone/README.md#try-a-pipeline) records under
`limit(1)`, with a malformed fourth record that the serial run never
reads:

| Host | Charged | Reads | Accepted | Opened | Discarded | Paused | Handed back |
|---|---:|---:|---:|---:|---:|---:|---:|
| Serial run | 5 | 1 | | | | | |
| On demand, one unit of room | 5 | 1 | 5 | 1 | 0 | 0 | 0 |
| Everything first, room for all | 5 | 1 | 29 | 5 | 24 | 0 | 0 |
| Everything first, one unit of room each | 5 | 1 | 10 | 5 | 5 | 10 | 5 |

**A consumer that stays away.** Workers fill the window and are pushed
back. Nothing is charged and an idle host makes nothing more. With no
pull at all and then a stop, the same records with room for every unit
cost the answer nothing: 29 units were made and discarded. With one unit
of room each, 5 waited and were discarded and 5 more were paused in the
workers' hands and handed back.

**Cancellation.** The consumer's stop is asked at every commit with the
serial precedence, and is reported exactly as the serial run reports a
stop raised between pulls or as a value is published. A worker's stop is
reported in record order, where the serial run reports a stop raised at
the same poll: at that stage, record and ordinal, uncharged before a
unit and charged inside a step. The consumer's own request and the work
cap keep their places ahead of it. Stopping one worker therefore ends
the run at that record. A stop that reaches a record the serial run
never reads is never reported.

**Retained memory.** A worker pushed back by a full share keeps its
stage state. For the example that is the decoded text and matcher
scratch of one record, the same bytes the serial run holds at that
point. A window of `W` holds exactly `W` records of it. A worker stopped
inside its step has released its state before the host drops it. The
merge's own terminal result frees only its store. A host that stops only
the consumer must drop the workers to release theirs.
[R62](../research/pipeline.md#retained-scratch) has the figures.

A stage must treat each input independently for its records to be
evaluated apart. The types cannot check that. A limit between two host
stages, a budget on what the window retains, a non-deterministic stage
and any speed claim are outside this contract. No timing has run.

```sh
cargo test --locked -p lodestone-pipeline
cargo test --locked -p qat --test pipeline_schedule
```

The [schedule sweep](../../lodestone/crates/lodestone-pipeline/tests/schedules.rs)
compares 1,286,352 traces with `Run::pull`, pull by pull, on the step or
error, reads, logical counts and remaining caps. It covers five inputs,
twelve plan shapes, demands of 0, 1, 2 and all, grants of 1, 2 and 64,
every completion order of up to five records at windows 1, 2 and all,
seeded unit interleavings, storage shares of one, two and ample units,
exact and exhausted caps, every cancellation poll, and each tight cap
against every poll. Four wrong policies are rejected by name: commit in
arrival order, earliest-arriving failure first, physical counts reported
as the answer's, and a limit counted on arrival. The first three agree
with the serial trace when nothing speculates, so one schedule is not
evidence. The [edge cases](../../lodestone/crates/lodestone-pipeline/tests/merge.rs)
cover refusals, foreign units, single issue, a lost worker, a stopped
worker, a blocked consumer, back-pressure, release at the end and a
failure waiting its turn. The [example sweep](../../tests/pipeline_schedule.rs) binds the jq
and regex stages from the expression and compares 18,124 merged traces
with the typed serial plan. It blocks the consumer before every pull and
then resumes or stops, and it stops one worker at every poll of every
unit, before the unit and inside jq and matcher steps. [R62](../research/pipeline.md#experiment-r62)
records the conditions and the mutants.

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

## Host cases

| Host | Contract to preserve | Counterexample to run |
|---|---|---|
| Reader | A generation and byte range can expire. A cancelled draft cannot replace the accepted match. | Evict a byte needed by negative lookbehind while paused. |
| Storage | Pin snapshot, evaluator version and logical stage identities. Keep a pending record and output ordinal. | Page after two outputs of `limit(3) \| limit(4)`. Both counts are two. Only one further output may pass. |
| Workflow history | Read a bounded prefix under a recorded head without executing commands. Distinguish durable entries from live-only notifications. | Commit during replay after subscribing. Forward each numbered entry once per attempt and retain unnumbered items. |
| Message log | Preserve partition, epoch and backend continuation. Reading is passive. The host alone can acknowledge work. | A page contains positions 0 and 2. Advancing by two requests 2 again. A page ending inside an event cannot settle the event. |

The [replay models](../research/search.md#experiment-r35) exercise both log cases.
Separate query progress from source progress and durable acknowledgement.
An input can emit zero values or several. At a page break preserve the next
ordinal or the actual suspended generator. Replaying to an ordinal requires
a deterministic versioned evaluator and charged work. A semantic limit can
end the query midway through an event. A temporarily empty live read waits
for a signal. Only a closed snapshot can certify exhaustion. For an exact
total, count all qualifying rows even when retaining only the first page.

## Optimisation gates

| Candidate | Accept when | Rejection trace |
|---|---|---|
| Combine consecutive limits | Same units and order. Share the stop check. Preserve [both logical counters](../research/search.md#experiment-r33), outputs, errors and pulls. | [R30](../research/search.md#experiment-r30) crosses a generator or filter. |
| Project paths once | Decode only requested fields while still validating the complete record. Preserve duplicate policy and missing values. | Bad final sibling after an early hit. |
| Push a predicate into a source | Same null, number, text and error semantics. Retain a residual check for approximate indexes. | Decoded escape absent from raw search, or rejected row would throw. |
| Fuse streaming stages | Same ordering, yield bound, per-stage accounting, provenance and first error. | First jq output succeeds, second fails after a consumer pauses. |
| Replace sort then limit with bounded top-k | Same total order, stable input ordinal for ties, same evaluated keys and errors. Still consume all required input. | Last item wins, equal keys cross partitions, or final key fails. |
| Parallelise a scan | Independent records, bounded reorder queue and deterministic first error. Use the [ordered merge](#ordered-commit) and keep physical work in its own account. | Slow first partition, fast failure in a later partition. The [sweep](../../lodestone/crates/lodestone-pipeline/tests/schedules.rs) rejects both early answers. |

Expose actual reads, parse count, stage inputs and outputs, yields,
retention high-water marks and time to first result. Check against direct
calls and the unoptimised plan under identical grants. Distinguish a
semantic limit from display pagination and host safety caps in both reports.

## Delivery

1. [R47](../research/pipeline.md#experiment-r47) compares first output,
   completion and scratch allocations with direct calls. Measure
   cancellation latency and account for the entire retained input and
   stack. Worker order now varies against the serial trace in the
   [ordered merge](#ordered-commit), for synthetic stages and for the
   example's jq and regex stages. Before a host adds workers, give each
   worker a retention budget, decide how a lost worker is retried and
   measure what speculation costs against what it saves.
2. Lower the example expression to the same typed plan. Reject bad quoting
   and unknown stages before source access. Exercise cancelled drafts and
   expired source return when connecting the reader.
3. Add bounded reducers, stable ordering, grouping and top-k one at a time.
   Refuse an unbounded barrier before execution unless the host provides
   storage and a cleanup policy. Keep formula languages independently
   compilable. Require an actual second host before sharing an adapter.

## Determinism and identity

**Target contract.** For the same immutable inputs, evaluator semantics,
declared limits and pull sequence, preserve each result, its origin and
the first observable error. Include an end marker. A consumer stopping
after one output need never observe a subsequent error. Record a stop
separately from successful exhaustion. The [selection reference](jq.md)
implements the first single-record cases. No persistent cache exists yet.

1. **Declare inputs.** Pin the ordered source snapshot, record framing,
   exact query bytes, language and builtin versions, bindings and imported
   content. A clock, random stream or environment lookup must be supplied
   as an explicit replayable input or excluded from reusable evaluation.
   A live subscription needs a recorded frontier before it can describe
   a closed input.
2. **Preserve order.** Give each source occurrence an ordinal, including
   equal values. Preserve the generator's emission order within that
   occurrence. Bound any parallel reorder buffer. Commit results and
   errors in serial order even when a later partition finishes first.
   Use original ordinals to break ties for stable sorts. Require a
   declared ordering for sources with no intrinsic sequence. Distinguish
   set membership from an emission stream. Two equal IDs can keep one
   record and still produce two matches with distinct origins. A set of
   pending identities promises no historical order.
3. **Account consistently.** Specify work units and error precedence in
   the evaluator version. A query's explicit limit defines its answer.
   Input, work and output safety caps can interrupt evaluation. A faster
   implementation must still charge the agreed logical work. A scheduling
   quantum only suspends a cursor.
4. **Challenge reuse.** Vary worker count, hash seeds, input cuts, pause
   points and execution strategy. Compare the ordered trace including error
   positions and logical charges. The [ordered merge](#ordered-commit)
   covers worker order, window, storage and pause points for one and two
   host stages. Hash seeds, input cuts and fused stages remain.
   Challenge a cache hit by changing one
   dependency at a time. [R42](../research/search.md#experiment-r42)
   shows why object reordering can invalidate a result.

### Completion and reuse

With three work units, `.[]` exhausts `[]` cleanly and stops with a work
error on `[ ]`. Both produce zero values. Traversal charges one instruction
plus each opened container's raw byte length. Even a caller interested only
in decoded values can distinguish the two. Bind exact input bytes, caps
and accounting version before reuse. An index must preserve the original
charge or decline that execution path. Compare remaining work at each pull.

Keep clean end and a deterministic language error after an ordered prefix
distinct. Either can describe a completed evaluation for the requested
contract. A safety cap, cancellation, deadline, unavailable history or early
consumer stop describes an incomplete attempt. A trace of that attempt can
have a digest for diagnostics. Never replay it as a complete answer.
Check the current caps before serving a cached answer. Preserve the
synthetic vs source value tag even when the caller omits exact spans.
See the [regression](../../lodestone/crates/lodestone-jq/tests/selection.rs).

### What gets an address?

| Identity | Required distinction |
|---|---|
| Source | Bind immutable bytes and record boundaries. Two spellings of the same decoded string can have different spans. |
| Evaluation request | Bind the declared inputs above, duplicate and number policies, semantic limits, safety caps, accounting version and requested output contract. Keep execution strategy out only once equivalence is demonstrated. |
| Result | Encode ordered, length-delimited typed values, multiplicity and terminal outcome. Include origins when the caller can inspect them. A page cursor also needs the snapshot and next emission position. |
| Native artifact | Include code generator, target, ABI, CPU features and stencil set. A different artifact may implement the same evaluation. |

Keep hashing with the host. [R43](../research/search.md#experiment-r43)
uses BLAKE3 over a versioned sequence of length-delimited events. A host
can reuse an existing immutable source digest when the byte and framing
contracts agree. Opening a reader must never require hashing the entire
document. For a live input, identify the committed prefix separately.

Test the encoding on independent hosts before promising reuse. Canonical encoding of
an envelope must preserve order inside observable inputs. Sorting JSON
members before execution can change iteration. The [JSON Canonicalization
Scheme](https://www.rfc-editor.org/rfc/rfc8785#section-3.1) also excludes
duplicate names. Keep an optional canonical value export separate from
source identity.
