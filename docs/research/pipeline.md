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

## Experiment R62

**Can records be evaluated out of order and still commit the serial
trace, with the work the answer never needed counted apart?** Feed the
opt-in [ordered merge](../queries/pipeline.md#ordered-commit) from workers
under adversarial schedules and compare every pull with `Run::pull`.
Repeat with the example's jq and regex stages bound from the expression.
No thread is started and nothing is timed. macOS 26.6.2 arm64, Apple M5
Pro, rustc 1.100.1, debug tests, base `f32e086` with the merge, both
sweeps and the expression binding in this change.

```sh
cargo test --locked -p lodestone-pipeline
cargo test --locked -p qat --test pipeline_schedule
```

| Challenge | Observation |
|---|---|
| [Worker order](../../lodestone/crates/lodestone-pipeline/tests/schedules.rs) against the serial trace | 1,286,352 traces agreed at every pull on the step or error, reads, logical counts and remaining caps. Five synthetic inputs × twelve plan shapes × demands 0, 1, 2 and all × grants 1, 2 and 64. Every completion order of up to five records at windows 1, 2 and all, seeded unit interleavings and storage shares of one, two and ample units. Exact and exhausted caps, every cancellation poll, and each tight cap against every poll. |
| Wrong policies | Commit in arrival order, earliest-arriving failure first and physical counts reported as the answer's all agree with the serial trace when the host works only on demand. Latest-first completion rejects the first two at the first pull. Evaluating everything first rejects the third at the first read count. A limit counted on arrival fails even on demand, at the third pull. The merge must hold the next unit to name its stage, and that unit is already an arrival. |
| Caps against cancellation | Two mutants of the test-side model survived the first sweep: work cap checked before cancellation, and output cap checked before the publication poll. Varying caps and polls separately never put both at one unit. Sweeping each tight cap against every poll kills both. |
| Units from elsewhere | The first merge took the record count from the caller and accepted any unit of the right value types. A unit of a longer plan named a stage past this plan and raised a limit's counter. A unit of the same plan over another slice, or one kept from an ended run, was accepted when record and sequence lined up. The merge now borrows the plan and input, issues the one worker of each record and stamps a run number on every unit. [Each case](../../lodestone/crates/lodestone-pipeline/tests/merge.rs) is refused with reads, counts, caps and exposure unchanged. Sixteen forged units that no evaluation produces are refused inside the crate. Run numbers end rather than wrap. |
| A lost worker | No second worker is issued. The pull that needs the record waits until the host cancels. Cancelling after one charged read discarded four waiting units of the next record and charged nothing more. |
| [Example stages](../../tests/pipeline_schedule.rs) | 18,124 merged traces equal the typed serial plan at limits 0, 1, 3 and 5, grants 1, 3 and unbounded, one output and all. All 120 completion orders, on-demand, everything-first and seeded hosts, windows 1, 2 and 5, shares 1, 2 and ample, every work cap to one past the spend and output caps 0 to 3. The serial answers are also written out by hand, including source spans `15..19` and `23..32`. |
| Late malformed record | A complete value followed by a stray byte fails at stage 1 with `Syntax(22)`. Evaluated before the first record had offered anything, it was held at no charge and reported after three outputs, where the serial run reports it. Under `limit(1)` it is never reported. |
| Exposure under `limit(1)` | The serial run charges 5 units and 1 read. On demand: 5 accepted, 1 record opened, none discarded. Everything first with room: 29 accepted, 5 opened, 24 discarded. Everything first with one unit of room each: 10 accepted, 5 discarded, 10 offers paused and 5 handed back after the end. The malformed record's failure never entered the merge. On every run, units made equal accepted plus handed back, and accepted equal charged plus discarded. |
| Blocked consumer | Before every pull in turn the consumer stays away while the host keeps working. The window fills, every worker is pushed back and a second pass makes nothing. Reads, counts and caps do not move. Resuming gives the serial trace. A stop with the window full gives the serial stop. With no pull at all, 29 units were made and discarded at no charge. With one unit of room each, 5 waited and 5 were handed back. |
| Stop inside a step | The example's stages ask whether to stop inside a step: 62 polls across the five records, before a unit and inside jq and matcher steps. The first design answered a worker's stop with nothing: its record could only be abandoned and the consumer saw `Closed`. A worker now hands over one last unit carrying the stage and whether the step had begun. One worker was stopped at each of the 62 polls in turn, at four limits, grants 1 and unbounded, three hosts and four window shapes with nobody stopping the consumer: 5,952 runs. Each equals the serial run with the stop raised at the same poll, or the undisturbed trace where the serial run never gets that far. The poll sequence of the serial run does not depend on the grant, which is what makes one poll name one place. The worker is not asked about publication: it asks once less than the serial run at each value. The consumer's stop and the work cap keep their places: a step the worker had begun is discarded when the consumer asks first, and the cap is reached before it when no work is left. |
| Escaped test input | The first draft of the escaped record reached disk already decoded. Both runs agreed with each other. The hand-written span `23..32` failed against `23..27`. |
| Mutants of the merge | 61 single changes to the shipped module in a copy outside the tree, covering commit order, precedence, counts, release, refusals, run numbers, worker issue, unit shape and a worker's stop. The crate's tests reject all 61. Three survived them at first: a failed record that still accepted units, a first unit accepted from a middle stage of a two-stage plan, and a worker's stop reported in a pull whose grant was already spent, which only the example sweep caught. Each has a crate test now. The example sweep alone rejects 32. It never offers out of order, mixes runs or forges a unit, has one limit, and does not sweep caps against stops. |

### Retained scratch

**What does a full window hold, and when is it released?** The
[driver](../../research/pipeline_window.rs) fills each record's share
of the store, so every worker is pushed back just before the step that
finds its first hit. Then the stop reaches every worker inside that
step, or only the consumer hears it. Requested bytes from the
[allocation probe](../../research/matcher/heap.rs), single thread, no
timing. The same host and revision, rustc 1.100.1, optimisation 3, one
codegen unit, panic abort. Binaries stay under `$work`. The driver's
SHA-256 prefix was `9efd800b17e0`. Every figure below is asserted by the
driver, which exits zero. With the engine changed in a copy to keep
stage state after a stop, it fails at its first case with 5,085 bytes
still held.

```sh
work=$(mktemp -d)
build() { rustc --edition 2024 -C opt-level=3 -C codegen-units=1 -C panic=abort -L "$work" "$@"; }
lib() { build --crate-type rlib --crate-name "lodestone_$1" "lodestone/crates/lodestone-$1/src/lib.rs" --out-dir "$work" ${2-}; }
lib json && lib jq "--extern lodestone_json=$work/liblodestone_json.rlib" && lib regex && lib pipeline
externs=$(for part in json jq regex pipeline; do printf -- '--extern lodestone_%s=%s/liblodestone_%s.rlib ' "$part" "$work" "$part"; done)
build research/pipeline_window.rs $externs -o "$work/window" && "$work/window"
```

Eight identical records of two IDs with filler between them. Bytes of
stage state above the store, which costs 80 bytes a unit.

| Filler | Share | Serial run | One worker | Window of 8 | Workers stopped in the step | Only the consumer stopped | Workers dropped |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 4,096 | 5 units | 4,245 | 4,245 | 33,960 | 0 | 33,960 | 0 |
| 65,536 | 20 units | 66,581 | 66,581 | 532,648 | 0 | 532,648 | 0 |

Windows of 1, 2, 4 and 8 hold exactly that multiple of one record. A
worker stopped inside its step had released everything before its last
unit was offered, and that unit was refused for lack of room and held
by the host at no heap cost. The consumer's answer, and handing the
held units back, freed nothing more. When only the consumer heard the
stop, the merge closed and every worker kept its scratch until the host
dropped it. The serial run stopped at the same poll ends at zero.

Charges matched the serial run in all 24 cases. With the consumer also
stopped: stage 0, record 0, nothing read or charged, and every held
stop handed back. With only the workers stopped: stage 2, record 0, one
read and 6 or 21 units, the share plus the step in progress, and seven
of eight held stops handed back.

A window multiplies retained stage state by its width, whatever the
store's size. The store bounds units, not what a worker holds between
them. A host that cannot afford `W` records of scratch needs a narrower
window or stages that release earlier. These figures are requested
bytes for two record sizes. They exclude allocator overhead, stacks,
the resident input and compiled programs.

**Transfer.** One schedule is not evidence: a host that never speculates
hides three wrong commit policies. Vary two budgets together when their
order matters. Put identity in the token a host hands back, not in the
host's discipline. Count speculative work where it is accepted and again
where it is refused. A stop needs a place as much as a failure does.
Releasing a store is not releasing the state of whoever fills it. Keep one expectation that neither implementation
produced.

These cases establish ordering and accounting for a closed slice with a
known record count. They establish no speedup, latency, heap peak or
thread safety. Limits must follow every host stage. Stage independence
and determinism are trusted. What a window retains is measured and
bounded by its width, not budgeted. A lost worker ends the run without
a position. Five short synthetic records stand in for
the example. Measure what speculation costs against what it saves before
a host adds workers.
