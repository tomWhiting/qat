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
[336 bytes](../../lodestone/crates/lodestone-search/src/evidence.rs). Discard on scope change.
A longer query cannot establish a miss for a shorter one. Resuming at the
forward byte cursor lost a match at zero after one byte of a two-byte
query. The [oracle](../../lodestone/crates/lodestone-search/src/evidence/tests.rs) caught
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

## Experiment R33

**Is the next input position enough to resume after fan-out?** The
[model](../../research/resume.rs) consumes four events with zero to three
outputs each. A page can end after the first output of the same event.
Advancing to the next input skips the second output. Reopening the first
input without an ordinal repeats the first output.

```sh
work=$(mktemp -d)
rustc --edition 2024 --test research/resume.rs -o "$work/resume"
"$work/resume" --nocapture
```

On the R31 host, three tests passed. All 82,944 traces matched unfused
iterators after each page or yield. Test both ordered limits drawn from
0, 1, 2, 3, 5, 13, page sizes 1, 2, 8 and work grants 1, 3, 8.
One unit pays for a read or emission. EOF is known. Compare reads,
output identity, next position, ordinal and both counters. Removing one
counter increment produced [1,0] instead of [1,1]. Reject stale plans,
generations, reordered limits, lost counters and skipped or repeated
ordinals before new demand.

Share the stop check while preserving the two logical stages. A limit can
end inside an event. Only the host can acknowledge completed events.
The model checks against an exact cursor retained in memory. It does
not authenticate a token or model durable recovery, real message delivery,
unbounded inputs or bytes retained by a generator.

## Experiment R34

**Can ordered Thompson execution preserve empty iteration priority?**
The [native oracle](../../lodestone/crates/lodestone-regex/tests/oracle.rs)
directly enumerates ordered paths for small expressions. The independent
[Python comparison](../../research/regex.py) runs an optimised
[Rust driver](../../research/regex.rs) and compares every anchored start
including EOF, the earliest start and the latest start. Both use all
31 binary words over a and b through length four. Each pattern/input pair
counts once, regardless of the number of starts.

```sh
cargo test --locked --release -p lodestone-regex
python3 -IB research/regex.py
```

On the [R31 host](build.md#experiment-r31), Python 3.14.10 and rustc
1.100.1 with edition 2024 and `-O`, using the Lodestone matcher introduced
with this driver at `7883de3`, the final comparisons agreed on 54,250 native cases
and 530,968 Python cases. The corpora overlap.

1. Deduplicating solely by instruction and position skipped an empty exit
   for `(?:|b)*(?<!a)` at 1 in `abb`. Expected 1..2, got 1..3.
2. A direct loop-exit fix passed the first corpus. The wider grammar found
   935 disagreements including `((b?)+|a)*` in `ba`. Expected 0..1.
3. Tracking ancestors reduced that count to eight. On `aabb`,
   `(?:(?:b|a??)*|a)*?b` should reach 0..4. Closing the outer cycle first
   let a lower-priority alternative win at 0..3.
4. At a byte boundary the iterations entered since the last consumption
   form a suffix of active unbounded loops. Include its depth in the
   visited key for zero-width operations. A fresh iteration exits without
   repeating. Consuming a byte clears all freshness. All eight now agree.

Finite repetition follows ordered expansion. On `baa` the pattern
`(?:a?|b){1,3}a` returns 0..2 here and 0..3 in Python. Keep this case
in the [Rust tests](../../lodestone/crates/lodestone-regex/tests/budget.rs)
and exclude finite multi-iteration counts from the Python profile.
This comparison covers complete inputs and a small alphabet. Additional
tests exercise every byte in classes, compile limits, 32 nested loops around a star, single-step grants,
sticky exhaustion and a 10,000-byte miss. No streaming, speed, worst-case
complexity or general compatibility claim follows.

### Verification scope after the move

At `7883de3` on macOS arm64, `just check` passed 274 tests with zero
skipped, including the pager integration. The 19 regex tests also passed
in release. The standalone example returned 5..9 for the documented
input and distinct outcomes for miss, variable width and hard exhaustion.
`just release-pty` passed all six suites with controlling-device access.
The optimised reader measured 585,280 bytes both before and after the
move. Both the file digest and the instruction dump changed. Equal length
does not establish identical code or runtime costs.

`just kani` verified 11 existing harnesses including the literal filter
cost model and the endpoint word selection with lengths 1 through 3.
`just verus` and `just verified` covered line classification, decimal
formatting and colour cube indexing plus generated functions. These checks
provide no formal guarantee for regex. The workspace passed
`cargo +stable check --locked --workspace --all-targets` with both
`--target aarch64-unknown-linux-gnu` and `--target x86_64-unknown-linux-gnu`.
Native Linux execution and a fresh mutation run remain unverified here.

## Experiment R35

**What can go wrong at a log boundary?** Run the [host models](../../research/replay.rs)
with `rustc --edition 2024 --test research/replay.rs -o "$work/replay"`
and `"$work/replay"` in a scratch directory created as in R33.

- An inclusive page from 0 returns [0,2]. Adding the count reads 2 again.
  Advancing past the last position agreed with direct traversal for every
  subset of eight consecutive positions and page sizes 1 through 8.
  Prefer the backend continuation when available.
- Subscribe after 4. Commit 5 before the snapshot. Both history and the
  queue contain 5. Filtering by the original 4 duplicates it. Filtering
  numbered live entries by the actual history head preserved all eight
  numbered events for 45 pairs of subscription and snapshot cuts. An
  additional test preserves an unnumbered notification.

These are synthetic counterexamples on the R31 host. They assume one
ordered domain, a complete snapshot and lossless buffered handoff. A real
host must test gaps, overflow, queue loss, attempt identity and recovery
using its own public operations. No live system was exercised.

## Experiment R38

**Can a pending match survive arbitrary reads without holding its text?**
On the R31 host, rustc 1.100.1, base `1c763d9` plus D30, run the
[driver](../../research/regex_stream.rs) with a fresh scratch directory.

```sh
work=$(mktemp -d)
rustc -O --edition=2024 --crate-type rlib --crate-name lodestone_regex lodestone/crates/lodestone-regex/src/lib.rs -o "$work/liblodestone_regex.rlib"
rustc -O --edition=2024 --extern lodestone_regex="$work/liblodestone_regex.rlib" research/regex_stream.rs -o "$work/stream"
"$work/stream"
```

The closed reference first verified a miss on 512 KiB of `a`. Three
warm in-memory traversals per order, 16 KiB offers and 65,536 steps
per grant gave the following observations on battery under uncontrolled
load. Driver binary SHA-256 was
`f8b9e651a59b78a51ec1c507c04dd6bdd2418f89fc20b64c908aa849a0920363`.

| Pattern | Order | Total ms | Longest grant µs | Peak input bytes held between calls |
|---|---|---:|---:|---:|
| `a+b` | Forward | 10.24–10.61 | 372 | 1 |
| `a+b` | Backward | 10.21–10.25 | 285 | 1 |
| `(?<=aaa)a+(?=bbb$)` | Forward | 32.60–32.81 | 362 | 4 |
| `(?<=aaa)a+(?=bbb$)` | Backward | 32.54–32.94 | 377 | 4 |

The grant gives the caller an opportunity to cancel. Actual latency also
includes scheduling, reads and rendering. Input counts exclude allocator
capacity, program and VM scratch. The three-byte lookahead fails on its
first byte here. A [separate test](../../lodestone/crates/lodestone-regex/tests/stream.rs)
holds six bytes waiting for an end anchor. Use this grant for the first
pager trial. Reconsider it on long pauses or excessive scheduling work.

### Pager integration

On the same host, `6d28fe1` plus D31, the new [PTY trace](../../tests/search.py)
failed on the prior release at the first mode assertion. It looked for
literal parentheses. The first implementation then failed reverse wrap
because it excluded the accepted start after resetting the origin. The
corrected trace covers both wraps, repeated previous across two 66,000-byte
failing runs, EOF on a wrapped row, cancellation during a sparse 1 GiB
scan, expired lookbehind and negative lookahead on a live pipe.

`just check` passed 279 tests with zero skipped. `just release-pty` passed
all six suites with device access. The locked release was 601,840 bytes
(SHA-256 `8662b4d851db2cd2c0eb7ff53468fd0f744fd214752803aae2c709338866ff24`).
All 21 redirected CLI cases passed against that executable. `just verus`
checked the five existing obligations. These do not prove the matcher.
Both R34 Linux targets passed the same cross-check. Native Linux execution,
Kani, mutations and end-to-end search latency remain unmeasured for D31.

## Experiment R39

**When should a reader retain JSON structure?** Run
`sh research/json_select.sh` at the repository root. The [build script](../../research/json_select.sh)
compiles the previous projection from `b98a786` and the D32 working tree
with rustc 1.100.1, edition 2024, `-O`, on the [R31 host](build.md#experiment-r31).
The [driver](../../research/json_select.rs) binary SHA-256 was
`76d94803360357197aba430f1bd4b056d09e087f1ae0ac8798d7d56c15f166b9`.

Select `messages`, each child, then `content` in one generated record.
The sparse and dense records each have 2,048 entries. Half the selected
keys use a Unicode escape. The giant record has a single entry with
1 MiB of unrelated string data. Compare all ordered spans and their
number spellings before timing. Warm each operation once. Alternate the
order across six runs on resident bytes with uncontrolled competing load.
The table gives median microseconds with minimum and maximum in parentheses.

| Source bytes / hits | Validate then walk | Select during validation | Validate once, walk eight times | Select eight times | Select once, visit saved spans eight times |
|---|---:|---:|---:|---:|---:|
| 150,496 / 16 | 423 (414–455) | 272 (264–314) | 1,714 (1,620–1,971) | 2,343 (2,137–2,419) | 273 (268–348) |
| 155,576 / 2,048 | 462 (454–509) | 309 (297–322) | 1,972 (1,883–2,048) | 2,475 (2,417–2,765) | 317 (311–337) |
| 1,048,613 / 1 | 1,972 (1,954–2,238) | 1,245 (1,224–1,291) | 8,181 (7,232–9,451) | 10,136 (9,960–10,629) | 1,254 (1,229–1,355) |

A single known path favoured the selector. Revalidating eight times
lost to walking a borrowed value. Saving the answer wins for an identical
path on an immutable source. This measures visiting spans, excluding
replay I/O, result rendering, changing paths and jq execution. The old
and new top-level projections took median 270/244, 284/261 and 1,305/1,247
µs respectively. Those short runs do not establish a general speedup.

The top-level scanner grew from 1,096 to 1,104 bytes. The selector
occupied 1,208 bytes plus the borrowed path and a capped vector of
16-byte ranges. Both paths returned vectors with capacities of 16, 2,048
and 4 respectively. These are type sizes and requested output storage,
excluding allocator overhead and process footprint. The driver holds
the full input for both paths. A selector can also use 16 KiB reads
and seek back for results. The direct walk borrows the entire input.

[Tests](../../lodestone/crates/lodestone-json/tests/nested.rs) cover
1,555 paths of length zero through four on a mixed tree, every two-way
split of hand-labelled cases, byte-at-a-time feeds, malformed suffixes,
output and depth exhaustion. Comparing a key's raw interior directly to
decoded text confused a newline with a literal backslash followed by
`n`. The fast equality path now requires an escape-free interior.
[Two equal decoded IDs](../../tests/selection.rs) retain different
source spellings and yield two matches in one retained record.

The follow-up field test uses two direct callers. One walks children
and applies a predicate. The other selects in three-byte chunks and
maps each occurrence to its original record offset. Run
`cargo test --locked --test selection`. In separate scratch copies,
removing the field filter, matching raw token bytes and decoding the
string twice each failed the new assertion. These controls exercise
the library boundary. Worker execution and pipeline resume remain open.

`just check` passed 288 tests with zero skipped. All six `just release-pty`
suites and 21 CLI tests passed against the 601,840-byte release.
`just verus` passed five existing obligations outside JSON. Both R34
Linux targets passed the cross-check. Native Linux execution, Kani
and mutations were not run for D32.

## Experiment R40

Can a compiler treat a predicate as a Boolean, specialise from the first
record or overwrite a value after its last local read? Compare compact
output lines **and** exit status with hand-written answers. Run
`python3 -IB research/query_cases.py` from the root. The
[driver](../../research/query_cases.py) adds eight synthetic cases to
R28 at `4968fdf` on macOS arm64, Python 3.14.10, jq 1.7.1-apple,
jaq 3.1.2, ripgrep 16.0.0 with PCRE2 10.45.

Both tools passed all eight new cases on 2026-12-13.

| Tempting shortcut | Counterexample |
|---|---|
| Emit a selected input once | `select((true,true))` emits it twice. A predicate can also succeed once and then fail with status 5. |
| Infer one output type from a sample | Selecting assistant content emits `null`, `7`, `"ok"`, then fails on the numeric message with status 5. No later message appears. |
| Commit to the first matching key | A later `\u0072ole` overrides `role` in either direction. Only the second message qualifies. |
| Conflate absence, null and suppression | Optional access on a missing field yields null. On a number it yields nothing. A presence test retains explicit null and false. |
| Consume an input on first use | Two comma arms visit the same array in order. Updating the first element yields `[7,2]` in one arm and leaves `[1,2]` for the next. |

Keep these cases for the [compiler comparison](../queries/jq.md#compiler-experiments).
The update is a future ownership test beyond initial selection. Process
output establishes neither suspension behaviour nor error location.
[R42](#experiment-r42) subsequently exercises the Lodestone selection subset. Allocation and speed remain unmeasured. R28's arithmetic
disagreement still stands.

## Experiment R42

Can the same filter be replayed without losing order, spellings or errors?
On macOS arm64, Python 3.14.10, jq 1.7.1-apple and jaq 3.1.2, start from
`9a0c664` with the [selection interpreter](../../lodestone/crates/lodestone-jq/src/lib.rs)
and [comparison](../../research/query_order.py) in this change.

```sh
cargo build --locked -p lodestone-jq --example filter
python3 -IB research/query_order.py target/debug/examples/filter
cargo test --locked -p lodestone-jq
cargo test --locked --test selection
```

All three engines agreed on the decoded scalar outputs, order and status
for all 49 ordered pairs of seven hand-labelled messages. The driver also
checks the exact raw spellings from Lodestone. The [direct walk](../../tests/selection.rs)
compares the jq cursor with an independent field traversal on one mixed
array. Two equal IDs with different source spellings, a missing field and
a third hit precede the same type error. Nothing after that error appears.

| Probe | Observations |
|---|---|
| Iterate `{"b":1,"a":2,"\u0062":3}` | jq and jaq both emit 3, 2. The first decoded key retains its place and its last value wins. Iterating `{"a":2,"b":3}` yields 2, 3. Sorting keys to identify input would conflate two different answers. |
| Sort two items with the same key | Both external tools preserve the original 20, 10 order. |
| Iterate `[1,1.0,1e0,-0]` | jq emits `1, 1.0, 1, -0`. jaq emits `1, 1.0, 1e0, 0`. Lodestone preserves all four source tokens. |

The external object and sort observations are candidates for future
compatibility. The library rejected object iteration at this revision.
[D56](../decisions.md#2026-12-14--d56--object-iteration-in-jq) records the later implementation. These
cases establish neither broad jq compatibility nor a cross-platform
[cache or replay protocol](../queries/pipeline.md#determinism-and-identity).

## Experiment R43

**Can a host address a result by hashing each emitted token in turn?**
Test the [selection interpreter](../../lodestone/crates/lodestone-jq/src/lib.rs)
at `1021538` with a [disposable Rust host](../../research/identity.rs).
Use BLAKE3 1.8.7 in the host only. The [incremental API](https://docs.rs/blake3/1.8.7/blake3/struct.Hasher.html#method.update)
accepts multiple writes. Their boundaries carry no meaning in the digest.

On macOS arm64 with rustc 1.100.1, run from the root with dependencies
available in the local Cargo cache. Keep the host and lockfile outside Git.

```sh
work=$(mktemp -d)
mkdir "$work/src"
cp research/identity.rs "$work/src/main.rs"
cat > "$work/Cargo.toml" <<EOF_HOST
[package]
name = "identity-probe"
version = "0.0.0"
edition = "2024"
publish = false

[dependencies]
blake3 = { version = "=1.8.7", features = ["pure"] }
lodestone-jq = { path = "$PWD/lodestone/crates/lodestone-jq" }
lodestone-json = { path = "$PWD/lodestone/crates/lodestone-json" }
EOF_HOST
cargo run --offline -j 1 --manifest-path "$work/Cargo.toml"
```

**Result, 2026-12-13.** All six pairs gave identical bytes to the
unframed hasher. Each pair separated under the experimental encoding.
Two full 32-byte digest vectors are pinned in the driver.

| Cases | What the host must retain |
|---|---|
| `.[]` on `[1,23]` and `[12,3]` both feed `123` | Value boundaries |
| `.` on `1` and ` 1` | Source offsets when observable |
| `.x` on `{}` and `{"x":null}` | Synthetic vs source null |
| One output, then end, consumer stop or type error, compared pairwise | Terminal outcome and error location |

The test starts with a versioned result tag, then writes typed events with
little-endian 64-bit offsets and lengths. It retains only incremental hash
state alongside the cursor. An unchanged selected field at the same offset
also produced the same trace digest after an unrelated field changed.
The source digests differed. Keep the source binding separately.

This experiment only encodes outcomes in the table. It establishes no
production format, full cache key, cross-host agreement or performance
result. Before reusing results, test [the request contract](../queries/pipeline.md#determinism-and-identity)
and verify that changing one observable dependency invalidates reuse.

## Experiment R44

**Does a short emitted value imply frequent cancellation checks?**
At `1021538` use the R43 machine and scratch manifest. The
[probe](../../research/query_cancel.rs) calls the public cursor on
validated records with a callback that counts checks and never cancels.

```sh
mkdir -p "$work/src/bin"
cp research/query_cancel.rs "$work/src/bin/query_cancel.rs"
cargo run --offline --locked -j 1 --manifest-path "$work/Cargo.toml" --bin query_cancel
```

**No.** For each of 4,095, 4,096, 4,097, 16,384 and 65,536 bytes of
variable data the counts on 2026-12-13 stayed the same.

| Shape | Checks during first pull | Total through exhaustion |
|---|---:|---:|
| Array with one long string | 2 | 3 |
| Array with zero then spaces before the closing bracket | 2 | 3 |
| Field after a long skipped string | 3 | 3 |
| Rejected equality on an escaped string | 2 | 2 |
| Three nested arrays around one long string | 4 | 5 |

[Child traversal](../../lodestone/crates/lodestone-json/src/value.rs)
can scan padding, keys, escapes and nested contents between calls into
the [evaluator](../../lodestone/crates/lodestone-jq/src/run.rs). String
equality can inspect an entire token again. Host validation precedes the
first pull. Counts alone establish neither elapsed latency nor a maximum
interval. Calling the callback repeatedly before a scan would raise
the count without reducing the longest interval.

**Follow-up on 2026-12-13.** On the same machine, the five long
[caller cases](../../lodestone/crates/lodestone-jq/tests/cancellation.rs)
failed against a clean source copy of `f9a9e9f`. An identity query also
returned a value when the caller requested cancellation just after entry.
With [D37](../decisions.md#2026-12-13--d37--cancellation-inside-json-scans),
rerun the driver above. For 65,536 bytes the total check counts were
21, 21, 22, 20 and 57 in the same order as the table. These are
observations, not prescribed totals.

```sh
cargo test --locked -p lodestone-json --test cancel_walk --test interrupt
cargo test --locked -p lodestone-jq --test cancellation
```

[Traversal](../../lodestone/crates/lodestone-json/tests/cancel_walk.rs)
compares every child span and each call's checks with a separate
quote-and-depth walk. The tests move padding, punctuation and two-byte
escape steps over the boundary, cancel at each observed check and confirm
that later calls are silent. [Validation and comparison](../../lodestone/crates/lodestone-json/tests/interrupt.rs)
include a bad suffix after a full block, trailing whitespace, split
scalars and split surrogate pairs. Traversal bounds cursor advance,
excluding a peek at the delimiter under the cursor. No wall-time bound
follows. A reader still has to reject a stale generation at publication.

## Experiment R55

**Can a scoped regex repeat by source start alone?** On 2026-12-14
at `d215f30` plus the [probe](../../research/comment_scope.rs), all
three tests passed on macOS arm64 with rustc 1.100.1. Run from the root
with a fresh unoptimised library, independent of Cargo's build layout.

```sh
work=$(mktemp -d)
rustc --edition=2024 --crate-type rlib --crate-name lodestone_regex lodestone/crates/lodestone-regex/src/lib.rs -o "$work/liblodestone_regex.rlib"
rustc --edition=2024 --test --extern lodestone_regex="$work/liblodestone_regex.rlib" research/comment_scope.rs -o "$work/comment_scope"
"$work/comment_scope"
```

The input `/*abc*//*def*/` has two hand-labelled comment intervals,
[0,7) and [7,14). Compare matching inside each closed interval with
matching the whole file and rejecting spans no one comment contains.
The probe checks 13 labelled pattern pairs in both directions, seven
ownership cases and a competing pair at the shared boundary.

- `c.*` gives [4,7) locally. The file matcher prefers [4,14), so a
  containment filter loses the local hit. File lookahead in
  `\*/(?=/\*)` sees the next opener and accepts [5,7). Local lookahead
  cannot see it.
- At 7, `$` sees the left end, `^` the right start, and `^|$` sees
  both. With `q*`, 16 owner hits reduce to 15 distinct empty spans.
- For `$|/\*d`, local forward order is [7,7), [7,10), [14,14).
  Keeping only the first hit per start loses [7,10) going forward
  and [7,7) going backward. Comparing both endpoints preserves the
  reverse order and still merges coincident empty hits.

**Follow-up.** [D47](../decisions.md#2026-12-14--d47--regex-within-comments)
adopts isolated assertion context and strict (start, end) order.
The [pager trace](../../tests/search.py) distinguishes a true comment
end from an input cut. R55 itself uses complete slices with unrestricted
grants. It exercises neither lexical recovery nor reader interaction,
cancellation, resource cost or throughput.

## Experiment R56

**Can a code lexer alone identify comment hits in Markdown?**
On 2026-12-14 at `f11a6e2` plus the [standalone reference](../../research/fence_scope.rs),
five tests passed with rustc 1.100.1 on macOS arm64, including one
expected refusal. Run at the repository root.

```sh
out=$(mktemp -d)
rustc --edition=2024 --test research/fence_scope.rs -o "$out/fence_scope"
"$out/fence_scope"
```

Append `/*fn*/` to the [Markdown fixture](../design.md#hand-labelled-traces-for-the-first-reference).
Only [12,14) belongs to a Rust comment. Whole-file lexing adds [33,35)
and makes it the first reverse result. Another fixture rejects a short
run, the wrong marker and a late word as closers. Adjacent fences reset
an unterminated block. The reference covers literal occurrences in simple
Rust block comments inside closed, unindented fences on complete LF lines.
The original probe declined to classify `~~ ~~` inside a four-tilde fence.
The scanner at `54856d0` counted markers on both sides of spaces.
After [D49](../decisions.md#2026-12-14--d49--contiguous-fence-closers),
the same command passes five tests with an explicit fifth comparison.
After `~~~~rust\n/* fn\n`, a line of `~~ ~~` or `~~~~ ~` stays inside
the block until a genuine closing line at 21 or 22 respectively.
A longer uninterrupted run followed only by spaces closes at 15.

**Caller follow-up.** The [pager](../../tests/search.py) initially reported
`comments unavailable` on both the fixture and a live Markdown stream.
With [D48](../decisions.md#2026-12-14--d48--comments-in-markdown-fences),
`~~~rust\n/*\n` followed by 16,385 tildes leaves `~|$` pending. Appending
LF produces [11,11). Appending `!\n` produces [11,12). A longer ambiguous
line can exhaust live history. Outside an open comment, holding the same
marker prefix needlessly prevented reaching a later `/*ok*/`. The scanner
now advances there. These are correctness checks, with no timing claim.

## Experiment R61

**Can an abandoned alternative leave a capture in the winning match?**
On 2026-12-14 at `f32e086` plus the [capture profile](../queries/regex.md#capture-byte-spans)
and [driver](../../research/regex.rs), macOS arm64, Python 3.14.10 and
rustc 1.100.1 (`-O`, edition 2024), run from the repository root.

```sh
python3 -IB research/regex.py
python3 -IB research/regex.py --captures
cargo test --locked -p lodestone-regex --test capture --test groups
```

The [comparison](../../research/regex.py) turns each `(?:` in
[R34](#experiment-r34) into `(` and checks all spans at every anchored
start, then forward and reverse. Each capture cursor gets 10,000 steps.
Of 530,968 pattern and input pairs, 208 differed in group two only.
All whole matches agreed. Finite multi-iteration counts, named syntax,
streaming and speed are outside this comparison.

Take [`(((?<=b)|ab)*|a)+b`](../../lodestone/crates/lodestone-regex/tests/capture.rs)
on `bab` at 1. The lookbehind succeeds at 1. That empty iteration exits
and the suffix needs `b` where the input has `a`. Trying `ab` leaves
nothing for the suffix. The winning branch consumes `a`, then the outer
group takes an empty turn at 2. Both matchers return `1..3` with group
one at `2..2`. Python reports group two at `1..1`. Lodestone discards it.

In every difference the outer repetitions consumed only `a` bytes,
at least one. The inner `ab` could never participate. The lookbehind
could succeed only before the first `a`, where the empty turn would
exit too soon. Keep the winning path's registers. The driver checks this
condition and pins the exact differing inputs and outputs by digest.
Revisit on any change to those rows or a contrary winning path.

## Experiment R67

Can a JSON filter distinguish neighbouring integers after shifting the
decimal point, even when the exponent cannot fit in a machine integer?

Run from the repository root with Python 3.11+ and the debug example.
On macOS arm64 at `f32e086` plus the working comparison implementation,
the following checked 11,282 comparisons in 270 successful invocations.

```sh
cargo build --locked --offline -j1 -p lodestone-jq --example filter
python3 -IB research/decimal_filter.py target/debug/examples/filter
```

The [reference](../../research/decimal_filter.py) compares integer
coefficients aligned to a common scale with arbitrary precision
integers. It bounds multiplication by the width of the two spellings.
The [implementation](../../lodestone/crates/lodestone-jq/src/number.rs)
instead subtracts exponent digits with a signed carry. The reference
requires exactly the expected row numbers in order for both equality
and inequality. It retains signed zero, neighbours of 2^53, negative
scales, changes to the last digit and carries across powers of ten
through 10^1000.

A proposed split at the last 18 exponent digits would reject
`1e1000000000000000000` against `10e999999999999999999` even though they
denote the same number. Carry can also change the high part while
preserving the digit count. Keep both cases in the [comparison
tests](../../lodestone/crates/lodestone-jq/tests/compare.rs).

The [jq subset](../queries/jq.md) records where another engine loses
this distinction. This checks literal comparison only. Arithmetic,
ordering, throughput and compatibility outside the tested subset
remain separate questions.
