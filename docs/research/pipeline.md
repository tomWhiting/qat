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
