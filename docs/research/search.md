# Search and pattern matching

[Research index](../research.md) · [R15–R22 test conditions](interactive.md#navigation-search-and-table-experiments) · [R27 host](jsonl.md#experiment-r26)

## Experiment R3

**Who owns a literal match that crosses a block cut?** For a nonempty
m-byte query give each block [lo, hi) every start it contains. Inspect up
to m−1 bytes past hi, clipped at EOF. Any owned start is at most hi−1, so
no candidate needs more right context. Keep the same ownership when walking
blocks backwards. Without the extra context even `a|a` misses `aa`.

Python 3.14.10, assertions enabled. Checked every nonempty binary-alphabet
text of length 1–7, every query of length 1–4 and every partition into
nonempty blocks. All 327,660 combinations agreed with a direct start-by-start
oracle in both orders, including overlaps. Removing the right context caused
88,608 combinations to disagree in the forward direction. The model stores
all starts for comparison. A production cursor can retain one candidate
and query state. This result says nothing about regex, eviction or the cost
of rescanning a large overlap. Compare a streaming prefix matcher when
query length approaches block length.

Run [the model](../../research/literal.py) from the project root with assertions enabled.

```sh
python3 research/literal.py
```

## Experiment R16

[Edit driver](../../research/refine.rs), 512 KiB, seven alternating pairs
with the original KMP scanner before R19 integration. The workload counts
bytes consumed through a hit, independently of bytes offered or read.
Rebuilding on the current tree uses the same filter on both paths.

| Edit trace | Fresh forward → reuse | Fresh backward → reuse |
|---|---:|---:|
| Eight misses | 4,194,304 → 524,288 | 4,194,304 → 524,288 |
| Far hit | 4,193,828 → 524,260 | 4,193,854 → 524,267 |
| Seven interrupted edits then finish | 982,984 → 524,253 | 982,984 → 524,260 |
| Delete and branch | 2,097,218 → 655,426 | 2,097,246 → 655,433 |
| Immediate hits | 36 → 36 | 36 → 36 |

Store exact prefix bytes and one excluded-start boundary per length in
[336 bytes](../../crates/qat-search/src/evidence.rs). Discard on scope change.
A longer query cannot establish a miss for a shorter one. Resuming at the
forward byte cursor lost a match at zero after one byte of a two-byte
query. The [oracle](../../crates/qat-search/src/evidence/tests.rs) caught
that mutation. Eight forward misses took a median 2.741 → 0.333 ms,
reverse 2.690 → 0.320 ms. Immediate reverse hits cost 279 → 400 ns per
trace. Queries beyond 32 bytes resume full scans. This threshold costs
reuse only. Keep the ordinary scan for rolling sources.

## Experiment R19

Initial filter SHA-256 prefix `01413d8d`, before separating the work budget
and measuring endpoint loads in tests. [Matcher driver and commands](../../research/matcher.rs). Two invocations
of nine rotating rounds, 512 KiB, normally 16 KiB cuts. Pooled median
µs per first hit or exhaustion, forward / backward.

| Input | Pinned KMP | Guarded NEON |
|---|---:|---:|
| Eight-byte miss | 231.21 / 248.19 | 25.53 / 24.40 |
| Far hit | 258.55 / 246.90 | 25.67 / 24.41 |
| Window seam | 7.67 / 9.08 | 0.79 / 0.75 |
| status=500 over status=200 | 334.97 / 281.02 | 38.25 / 41.63 |
| 512-byte dense false candidates | 367.99 / 368.26 | 421.08 / 381.81 |

On the status trace, safe word and lane filters took 62.43 / 65.54 and
62.71 / 60.58 µs. Two-Way with a membership word took 67.28 / 53.78 µs.
It won on an absent 64-byte run of ff, 6.06 / 5.79 against 26.33 / 24.75,
at 64 extra bytes and 339 versus 82 ns preparation. Unguarded NEON cost
5,182 / 4,992 µs on dense failures. Charging at least eight bytes per
failed comparison also bounds work for strided short false positives.
Dense cases still cost up to 14% over KMP here. Revisit the guard if
representative workloads spend substantial time on rejected candidates.

A scan retained 40 bytes. A pattern retained 96 bytes plus four allocations
totalling 80, 144 and 1,179,648 bytes at lengths 1, 8 and 65,536. All 360
scan probes requested zero allocations. Exhaustive short partitions,
random ranges, overlaps, seams, long queries and false candidates used an
independent byte oracle. Removing proper-border recovery or the incoming
partial-match pass failed the cursor tests.

## Experiment R27

Can a fixed assertion pair cheaply reject candidate starts? For
`(?<=id=)[0-9]{4}(?=;)`, compare a scalar eight-byte window with a NEON
mask for two punctuation positions followed by identical scalar
verification. Emit the start of the four digits. A 23-byte input covers
16 candidate starts. Test every tail length from zero through 64 at
48 start positions. Compare all offsets with the scalar reference before
timing. The [standalone experiment](../../research/assertions.rs) has no
production dependency. Use the R26 host.

```sh
work=$(mktemp -d)
rustc --edition 2024 -O -C target-cpu=native research/assertions.rs -o "$work/assertions"
"$work/assertions"
```

Median microseconds per warm MiB, seven rotating trials of 32 scans.
The false case places `xx=abcd;` every eight bytes.

| Input | Scalar | NEON intrinsics | Hand assembly |
|---|---:|---:|---:|
| One hit per 1,009 bytes | 267.68 | 23.53 | 23.51 |
| One hit per eight bytes | 441.53 | 201.37 | 204.27 |
| Dense false candidates | 277.28 | 63.64 | 64.41 |

The filter helps this pattern. Intrinsics and assembly overlap on every
shape. Retain the portable reference and revisit code generation only
after a real matcher can extract mandatory tests safely. This experiment
excludes compilation, cross-chunk state, general assertions and the pager.

## Experiment R28

Which results can an independent matcher and a jq subset use as reference
answers? Run `python3 -IB research/query_cases.py` from the repository root.
The [driver](../../research/query_cases.py) uses synthetic inputs and local
research tools only. On macOS arm64, Python 3.14.10 matched the 12 hand-labelled
byte cases by testing every possible start, including the final boundary.
ripgrep 16.0.0 with PCRE2 10.45 agreed on the eight cases where non-overlap
and output of nonempty matches suffice. Comparing only printed hits would
miss a second `aba` in `ababa` and empty matches at EOF.

jq 1.7.1-apple and jaq 3.1.2 agreed on eight cases including output order,
last duplicate lookup, missing versus null, optional access and a produced
value before a type error. For input `{"v":9007199254740993}` both preserved
the original integer. In `[.v,.v+0]` jq returned 9007199254740992 for the
second element and jaq returned 9007199254740993. Keep the discrepancy
visible across versions. Never use one evaluator as an unconditional oracle.

Both filters also decoded the escaped digit in the [composition
trace](../queries.md#composition). The driver checks the decoded match
against a hand-labelled source slice. Automatic provenance tracking
remains a design task.

These closed examples establish expectations for the [library design](../queries.md).
They exercise no qat implementation, live boundaries, time guarantees
or general compatibility. Add failing cases before extending the subset.

## Experiment R30

**Which operations can a pipeline combine without changing demand?**
The [standalone Rust model](../../research/pipeline.rs) compares a pull
executor against direct iterators. A host supplies a filter and a
generator emitting two occurrences per record. The planner sees opaque
factories and limits. Test the minimum of three adjacent limits.

```sh
work=$(mktemp -d)
rustc --edition 2024 --test research/pipeline.rs -o "$work/pipeline"
"$work/pipeline" --nocapture
```

On macOS Arm64, rustc 1.100.1, two tests passed. All 23,328 traces agreed
on ordered record and occurrence IDs, error and source demand including
EOF. Five records, six failure placements including none, three limits
each in 0–5, six consumer cutoffs and grants of 1, 2 or 8 source requests.
Moving a limit of one before expansion produces two results. Moving it
before the odd-record filter can turn a failure on the second request
into a clean empty result after one request.

Keep unknown stages opaque. Require the same input demand and failure
behaviour before adopting a rewrite. The model grants source requests
only. It has no byte accounting, typed binder, jq, regex, runtime speed
claim or production executor. Next compare direct and planned execution
of the [combined trace](../queries.md#composition) with per-stage charging.
