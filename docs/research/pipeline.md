# Pipeline experiments

[Research index](../research.md) · [Execution contract](../queries/pipeline.md) · [Run the example](../../lodestone/README.md#try-a-pipeline)

## Experiment R46

**Can an ordered cursor stop after one hit without changing the next
answer or retaining a finished producer?** Compare the executor with
[serial iterators](../../research/ordered_pull.rs) and a direct JSON walk.
Build on the [limit](search.md#experiment-r30) and [resume](search.md#experiment-r33)
models. macOS 26.6.2 arm64, rustc 1.100.1, debug tests, base `75f6ac1`
with the typed executor, bounded decoder and example in this change.

```sh
cargo test --locked -p lodestone-pipeline
cargo test --locked -p lodestone-json --test decode_steps
cargo test --locked -p qat --test selection
```

| Challenge | Observation |
|---|---|
| Ten source and limit cases × four consumer demands × grants 1, 2 and 64 | [120 traces](../../lodestone/crates/lodestone-pipeline/tests/ordered.rs) agreed on ordered rows, source request counts, limit counters, first failure and work. Source positions are inferred from a closed slice and the read count. |
| Same counts at two limits | After three rows, bounds 3 then 4 stop at the first limit. Reversing them or using 3 twice stops at the second. Stopping the consumer after two rows leaves both counters at two. |
| [Drop witness](../../lodestone/crates/lodestone-pipeline/tests/retention.rs) | In the draft, one upstream cursor stayed alive after the last allowed item, both at the sink and before a two-output stage. Both assertions failed. Releasing upstream state as the item passes leaves zero live witnesses and preserves both downstream outputs. The abandonment control passes. |
| [Nested selection](../../tests/selection.rs) | A direct walk and the pipeline agree on three matches followed by a type error, including duplicate fields, a missing field and escaped keys. A malformed next record stays unread. |
| [Decode cuts](../../lodestone/crates/lodestone-json/tests/decode_steps.rs) | The initial example refused a string spanning two intervals. With decoder snapshots, decoded `4094..4098` maps to source `4095..4104`. A lone surrogate with one byte left in a grant initially failed one step early. It now fails when its six bytes fit. A match splitting one escaped scalar has no exact spelling and fails. |

The [example](../../examples/pipeline/main.rs) compiled invalid jq and regex
arguments separately under limit zero and exited 3 before validation. Valid
expressions under zero reported zero reads. Raising the bound past a valid
prefix exposed the malformed record and exited 5.

**Transfer.** A read counter can prove that no further demand reached a
producer. It cannot prove that a resource was released. Observe the
resource at the last permitted output, before asking for another result.
Dropping a cursor need not free the caller's backing slice.

These cases cover serial suspension. They establish no speedup, heap
peak, scheduling latency, parallel ordering or durable resume. Measure
first output and exhaustion separately before fusing stages.

## Experiment R47

**Does the executor allocate per output?** [Run the same stages](../../research/pipeline_cost.rs)
in a direct loop and in the typed executor with grants of 1 and 64. Assert
record, ordinal and both byte ranges against fixture arithmetic before
timing. Compare stopping at one result with draining the same inputs.
The direct loop omits the executor's global accounting. All workloads
fit the caps. [R46](#experiment-r46) covers failure and suspension.

```sh
work=$(mktemp -d)
sh research/compare_pipeline.sh "$work/trial"
```

The [driver](../../research/compare_pipeline.sh) extracts `84b2b1d` from
local Git, exposing the two example stages to the harness. Compare fresh
streams there with scratch reuse in this change. Both use the same
[rustc build](../../research/pipeline_cost.sh), 1.100.1, optimisation 3,
one codegen unit, panic abort, macOS 26.6.2 arm64. Four paired runs
alternate execution order. Within each process rotate direct, grant 1 and
grant 64 over nine rounds. Single thread, warm compiled programs and
in-memory records. No concurrent project build during timing. Other
machine load uncontrolled. Input preparation, printing and compilation
are outside the measurement. Traces and binaries stay under `$work`.

The 64 short records each contain one plain and one escaped ID. The
sparse record puts 65,536 filler bytes between two plain IDs. The dense
record repeats the short pair 128 times. The byte counts include JSON
framing. Median µs per evaluation across 36 samples at grant 64, fresh
then reused, with min–max for complete traversal.

| Case | Input bytes | First | All, fresh | All, reuse | Direct all, reuse |
|---|---:|---:|---:|---:|---:|
| Short | 2,240 | 0.640 → 0.676 | 73.52 (70.79–89.08) | 64.37 (61.42–79.61) | 63.54 |
| Sparse | 65,566 | 132.07 → 128.36 | 1,102 (1,020–1,274) | 1,137 (1,054–1,220) | 1,102 |
| Dense | 2,702 | 10.01 → 9.58 | 698.49 (658–754) | 653.31 (631–706) | 656.26 |

A separate [allocation probe](../../research/matcher/heap.rs) counts
successful allocations and reallocations, requested bytes including
replacements, and peak additional live requested bytes. Each operation
released all scratch. The direct and both typed callers agreed exactly.

| Complete run | Calls | Total requested bytes | Peak, either build |
|---|---:|---:|---:|
| Short | 1,344 → 640 | 140,096 → 63,296 | 989 |
| Sparse | 24 → 13 | 69,512 → 68,312 | 67,416 |
| Dense | 2,053 → 10 | 218,216 → 3,656 | 3,656 |

The inline run grew from 3,496 to 3,504 bytes. The probe excludes stack
high water, allocator overhead, transient copies inside realloc, the
already resident input and compiled programs. These figures describe
scratch, not process footprint. SHA-256 prefixes for timing and heap
binaries were `d6d1a0100c25` and `9b2ec1588f2b` fresh, `a6056fdee803`
and `7b1d8b1433df` reused. The measured checkout used `pub(super)`
for three example types, simplified to `pub` inside the private module
after linting.

**Decision.** Reuse within one selected value. The draft rebuilt regex
scratch on every occurrence, including in the direct loop. Reuse removes
most calls on dense input. First-result allocations stayed identical.
First-result timing changed direction across runs and sparse traversal
lost 3% in this sample. No general latency win established. Dense mapping
still replays an interval for each endpoint. Compare that work separately
before changing the index. Do not extrapolate these figures to pager
keys, parallel execution, larger records or long-lived scratch pools.
