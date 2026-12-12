# JSON Lines

[Research index](../research.md) · [R13 protocol](runtime.md#reproduce-r13)

For [R26](#experiment-r26), the default driver compares source views and
measures the new table's exact line count. Set `QAT_PAIR_TABLE=1` to compare
counts across two binaries that both support JSONL tables.

## Experiment R25

Can a jump to the last screen of JSON Lines skip all earlier records?
The [public PTY driver](../../research/jsonl.py) compares the release from
`8e79285` (`882dff1bb5c3`) to the record-aware build (`20e17ad0a8f1`).
Use the R13 host, compiler settings and ordinary terminal access.

```sh
python3 -IB research/jsonl.py "$tables" target/release/qat
QAT_MIB=1024 QAT_ROUNDS=1 python3 -IB research/jsonl.py target/release/qat
```

Generate a 256 MiB prefix of 4,194,304 complete 64-byte records or one
giant string-valued record, followed by 34 unique records without a final
LF. The 35 × 80 reader starts at byte zero. Time `G` through the settled
file status. Verify every last-page row and require colour on each.
Three alternating pairs, warm generated files, no cache flush. Medians in
ms. CPU includes both processes for the jump. Footprint is the sum of end
samples and can double-count shared pages.

| Prefix | Old plain | Old styled | New styled | CPU old → new | Footprint MiB old → new |
|---|---:|---:|---:|---:|---:|
| Many records | 0.284 | 1647.304 | 0.412 | 1431.85 → 0.31 | 2.157 → 2.157 |
| One record | 0.303 | 446.152 | 0.575 | 376.39 → 0.44 | 2.266 → 2.266 |

The old reader already displayed a useful provisional suffix quickly.
The new reader delivered settled highlighting on the first observed frame.
At 1 GiB, one candidate run per shape took 0.703 and 0.557 ms respectively,
with footprint 2.172 and 2.313 MiB. Both jumps land **after** the giant
prefix. They do not establish constant time within a record, for validation,
absolute numbering or for an arbitrary query. The input digests begin
`a1cd63bfb2ff` and `5cb1869ac868` at 256 MiB, `369e2ea2f407` and
`afe4ceacc3fe` at 1 GiB.

The [PTY regression](../../tests/pager.py) rejected provisional plain output
after an unmatched comment opener. A separate ordinary JSON control
requires the multiline comment style. The [continuation test](../../src/pager/syntax.rs)
checks a string split over 16 windows after 40,000 earlier records,
including interruption by a different seek. [Fragment tests](../../src/highlight.rs)
vary cut sizes. These checks cover highlighting, not structural validity.

### Release comparison

Repeat R24 with the same pre-table-styling comparator (`4d86558`) and
`20e17ad0a8f1`. On the 68 MiB Rust input at 30 rows/s, three paired runs
gave 0.512% → 0.594% of one core, 2.125 → 2.125 MiB combined footprint
and 3.234 → 3.266 MiB RSS. The [original R13](runtime.md#experiment-r13) measured
1.33%, 2.08 MiB and 3.13 MiB separately. Both current binaries showed
one owner thread and one renderer thread and zero median idle CPU.
The open pipe had 3.079 MiB footprint in both. Median terminal bytes
per row key remained 148.5 and 63.7. On the CSV traces the new build
used 187 and 192 bytes per horizontal move, matching R24.

Unpaced CPU ms per 1,000 pages rose 139.27 → 174.38 on the small file
and 108.61 → 129.70 on the large one in the three-run sample. Repeat the
[R20](interactive.md#experiment-r20) isolated `--pages` comparison. Over 12 pairs the
median paired differences were +1.04 ms (−37.72 to +26.25) and −0.96 ms
(−18.26 to +4.28). Seven and six pairs cost more CPU respectively.
No consistent page regression established.

`just check` passed 243 tests with no skips. `just release-pty` ran the
three public terminal scripts on macOS. The [Linux jobs for the table
build](https://github.com/tomWhiting/qat/actions/runs/49009516447) passed
on x86-64 and Arm64.

## Experiment R26

How much of an 8 GB JSONL file must a reader touch? Compare three
different questions on the R13 host, Apple M5 Pro, macOS 26.6.2,
rustc 1.100.1. Use the release profile with native Apple Silicon tuning
and a 35 × 80 private PTY. The [driver](../../research/records.py) reads
an existing input without writing it. Count LF and locate the final
start independently before timing. Check file identity, size and mtime
afterwards. The private corpus had about 3.51 million records, final LF
and a longest record of 6.23 MB. No corpus, trace or path is published.
Repeat on a local file of similar shape. Absolute timings will vary.

```sh
python3 -IB research/records.py "$before" target/release/qat "$input"
QAT_PAIR_TABLE=1 python3 -IB research/records.py "$centred" "$directional" "$input"
```

Three alternating runs per build, warm reads, no cache flush. First view
includes process creation. Time to the status write includes the PTY
observer. Source `G` paints the last screen, table `G` selects just the
last record. Do not compare the two as equivalent work. Medians below
include both processes for CPU and the point-in-time memory sums. Shared
pages can count twice.

| Build and action | First view ms | G ms | G CPU ms | Footprint MiB after G | RSS MiB after G |
|---|---:|---:|---:|---:|---:|
| Source at `b2607ff`, SHA-256 `20e17ad0a8f1` | 7.69 | 0.432 | 0.299 | 2.25 | 3.34 |
| Source at `042e4dde4f25` | 8.26 | 0.441 | 0.305 | 2.25 | 3.42 |
| JSONL table at `042e4dde4f25` | 5.67 | 0.145 | 0.087 | 2.22 | 3.30 |

The table opened in 4.97–6.45 ms. Resolving the final number with `n`
took 1.66–2.03 s, median 1.85 s with 0.79 s CPU. The result had to
equal the independent count. The executable grew from 535,680 to 568,736
bytes. These samples establish neither a tail-latency percentile nor a
source-mode speedup.

**Cache placement.** The [raw window test](../../crates/qat-source/src/pages.rs)
first failed on the fourth 16 KiB window. Centring the 64 KiB buffer with
extra context for piece boundaries made a sequential scan reload overlapping
bytes. Isolate this one change with three alternating table pairs before
the schema rollover fix. Build the centred comparator with the previous
`b2607ff` version of `pages.rs` in an otherwise identical disposable tree.

| Placement and binary digest prefix | Line number ms, median (range) | CPU ms | Footprint MiB after count |
|---|---:|---:|---:|
| Centred `56a38beb26da` | 2352 (2255–2508) | 1413 | 2.19 |
| Directional `9a835af86a1d` | 1525 (1447–1555) | 687 | 2.20 |

Keep the same allocation and verification policy. Specialise the requested
interval. Rerun before attributing differences between independent sessions
to a code change.

**Full pass.** Run the [standalone grammar driver](../../research/validate.rs)
on the same input. This visits every value and discards emitted spans.
It excludes key alignment, rendering and value materialisation.

```sh
work=$(mktemp -d)
rustc --edition 2024 -O -C target-cpu=native --crate-type rlib --crate-name lodestone_json lodestone/crates/lodestone-json/src/lib.rs --out-dir "$work"
rustc --edition 2024 -O -C target-cpu=native -C lto=fat --extern lodestone_json="$work/liblodestone_json.rlib" research/validate.rs -o "$work/validate"
python3 -IB research/json_oracle.py "$work/validate"
/usr/bin/time -l "$work/validate" < "$input"
```

The four-line F3 control produced one syntax error. Both full runs counted
the expected records with zero syntax or depth errors. Wall times were
12.63 and 10.80 s. Only the second run had full system counters, with
10.22 s user, 0.44 s system, 1.52 MiB maximum RSS and 1.06 MiB peak
footprint. These are results from one parser. Independent verification of
every private record remains outside this comparison.

**Correctness.** Use [JSON Lines](https://jsonlines.org/) framing and
[RFC 8259](https://www.rfc-editor.org/rfc/rfc8259) token grammar.
[Split tests](../../lodestone/crates/lodestone-json/src/tests.rs) caught an excluded closing
bracket. [Terminal tests](../../tests/records.py) caught old keys permanently
exhausting the schema. Compare valid and damaged samples with strict UTF-8
decoding followed by the Python JSON reader. The [differential
driver](../../research/json_oracle.py) classified 5,247 valid and 60,293
invalid inputs identically. Cases include prefixes, deletions and
single-byte insertions and replacements excluding LF on four seeds.
Compare acceptance independently in each group. Include source return, escaped
duplicate names, live history eviction and a late syntax error. On macOS
`just check` ran 247 tests with no skips. `just release-pty` passed all four
suites. The installed binary passed the JSONL suite. All 11 existing Kani
harnesses and five Verus checks passed within their [existing scope](interactive.md#verification-scope).
They do not verify the new grammar. No mutation run for this change.

Both GNU/Linux targets passed all-target workspace compilation checks
and release cross-linking with rustc 1.100.1. The local Zig 0.17.1 driver
rejected the Cortex-A53 erratum flag. Use Rust LLD with the original
target flags and Zig's glibc 2.17 startup objects and libraries for both
architectures. Native Linux execution remains unverified for this build.

## Experiment R29

**Can a fast scroll change the view or show a plain continuation?**
The [source fixture](../../tests/pager.py) takes one step across a display
cut in the second record. In the prior release three rows retained the
string colour and the fourth lost it. Coming back from below could show
a plain row and shift the anchor after recovery. A four-arrow burst could
move just once. The [table fixture](../../tests/table.py) crosses an 8 MiB
record during a scan. The Escape byte of the first arrow returned to
source. Fixing only that transition still dropped the next two moves.
The [formatted fixture](../../tests/pretty.py) also failed at the first
`p` on the prior release. See [D24](../decisions.md#2026-12-13--d24--jsonl-presentation).

Same macOS M5 Pro and private 8,008,175,324-byte input as [R26](#experiment-r26).
Release builds with `cargo build --release --locked`, rustc 1.100.1.
Prior SHA-256 prefix `042e4dde4f25`, candidate `5960d1739159` from
`b732d7c` plus this pager change. Ordinary controlling PTY. Warm reads,
no cache flush, concurrent work uncontrolled. File identity, size and
mtime checked before and after. No content or path retained.

```sh
python3 -IB research/record_scroll.py target/release/qat "$input"
QAT_MIN_BYTES=6200000 python3 -IB research/record_scroll.py target/release/qat "$input"
QAT_ROUNDS=2 python3 -IB research/records.py "$before" target/release/qat "$input"
```

[Replay](../../research/record_scroll.py) at 80 × 9. Source and pretty
each take 224 down then 224 up arrows with no pacing. Check all 448
addressed frames for a nonempty text row lacking truecolour SGR, reject
provisional styling and compare the entire first and final body. Both
records passed in both views. For the table begin six rows before the long
record, send nine down then three up, reject a switch to source and check
both target offsets by LF. The return target is the long record itself.
CPU and footprint sum owner and renderer. Footprint is sampled after
movement. One run per combination, including observer latency.

| Record bytes including LF | View | Wall ms | CPU ms | Footprint MiB |
|---:|---|---:|---:|---:|
| 561,541 | Source | 114.18 | 114.76 | 2.25 |
| 561,541 | Pretty | 120.41 | 122.05 | 2.25 |
| 561,541 | Table | 3.17 | 2.92 | 2.16 |
| 6,228,991 | Source | 86.18 | 88.31 | 2.25 |
| 6,228,991 | Pretty | 108.26 | 99.18 | 2.25 |
| 6,228,991 | Table | 22.79 | 18.33 | 2.16 |

A repeat on the installed binary at 561,541 bytes took 245.85 ms wall
and 114.90 ms CPU for source, 112.43 ms wall and 115.75 ms CPU for
pretty and 3.00 ms wall and 2.89 ms CPU for the table. All frame checks
still passed. The spread in wall time rules out a latency guarantee.

The source traces cross display cuts in the record's prefix. Only the
table must validate the whole record. A colour-presence check cannot
establish the right style for every token. The synthetic cut fixture
compares exact styled rows. Physical trackpad timing and terminal
compositor latency remain unmeasured.

Two alternating R26 runs at 80 × 35 gave source `G` in 0.36–0.56 ms
before and 0.42–0.53 ms after. Candidate table `G` took 0.086–0.101 ms.
Exact numbering took 1.45–1.48 s for 3,510,753 records. The sample is
too small to rank builds. Reopen if settled rows diverge under another
input partition, wide characters, a different terminal or concurrent load.
