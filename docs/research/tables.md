# CSV and TSV tables

[Research index](../research.md) · [R15–R22 test conditions](interactive.md#navigation-search-and-table-experiments) · [R13 protocol](runtime.md#reproduce-r13)

<a name="experiment-r1"></a>

## Experiment R1 · Can record counts compose across arbitrary cuts?

[CSV quoting rules](https://www.rfc-editor.org/rfc/rfc4180#section-2) make a
raw newline count insufficient. [ParPaRaw](https://arxiv.org/pdf/1905.13415)
describes composing finite-state transitions for parallel parsing. Here the
question is whether a cached block can also answer a record-count query
without retaining a per-record index.

For every possible entry state q, store the exit state and the number of
completed record terminators. If A(q) = (r, n) and B(r) = (t, m), then
AB(q) = (t, n + m). Both parenthesisations follow the same state path and
add the same counts. The empty block is identity. Apply EOF exactly once.
Use checked arithmetic in a native implementation. Locate an error by
replaying the first block whose transition enters the absorbing error state.

The model accepts LF and CRLF, doubled quotes and quoted line breaks.
Empty input has no records. A blank line has one. Bare CR outside quotes
and data after a closing quote are invalid. This is a framing subset with
one ordinary character. It imposes no common field count or header policy.

**Executed with Python 3.14.10.** Of 19,531 strings of length zero through
six, 3,570 were valid. Counts and validity agreed with an independent
regular grammar. Both groupings agreed with direct scanning from all seven
states for 513,916 ordered cut pairs, including empty blocks. No mismatches.
The result covers this finite corpus. It establishes no speed advantage,
native parser conformance or general solution for nested languages.

A concrete cost argues against applying the technique indiscriminately.
Seven 16-bit counts and seven byte-sized exits take at least 21 bytes in
that layout per 32 KiB, or 672 KiB per GiB before alignment. A sequential
pass can store a single known entry state and count per block instead.
Measure when independent construction pays for the extra space and work.

Run [the model](../../research/framing.py) from the project root with assertions enabled.

```sh
python3 research/framing.py
```

## Experiment R17

[Record driver](../../research/records.rs). For each dialect, 19,531 inputs,
513,916 ordered cut pairs, both associations and seven possible entry
states agreed on transitions and counts. Production fields, byte spans
and first errors agreed with an independent grammar. Treating a quoted
LF as a record separator failed the one-byte continuation case.

After the first byte, every surviving entry except the quoted state
agrees with the record-start transition. The first class and two routes
therefore encode all seven routes. The summaries still require replay to
locate an error or reconstruct a field. A known entry, seven entries and
two representatives use 192, 1,152 and 384 KiB per GiB at 32 KiB cuts.
The scanner, field and decoder each occupy 24 bytes.

Ten warm rotating rounds on the initial scanner (source SHA-256 prefix
`774c382795e3`), about 4 MiB per input, median ns/byte. Peak
RSS for the mixed harness including fixture creation was 14,319,616 bytes.

| Input | Whole-slice grammar | Incremental fields | Known entry | Seven routes | Two routes |
|---|---:|---:|---:|---:|---:|
| Narrow | 0.560 | 1.159 | 1.661 | 5.386 | 2.104 |
| Quoted | 0.347 | 0.673 | 1.662 | 3.877 | 1.645 |
| TSV | 0.335 | 0.521 | 1.715 | 4.113 | 1.690 |
| Wide | 0.236 | 0.237 | 0.478 | 1.835 | 0.890 |
| Late error | 0.435 | 0.608 | 1.732 | 5.916 | 2.144 |

Replacing two inner loops with slice position searches removed non-progress
mutations. On a repeat of the same protocol, the current scanner gave
1.184, 0.737, 0.495, 0.265 and 0.612 ns/byte in table order. Both dialect
checks passed again. Use incremental framing for borrowed windows and live intake. The
simple grammar is competitive when the complete input is already present.
Independent summaries cost more on every input. No parallel-build
speedup was measured.

```sh
d=$(mktemp -d)
rustc --edition 2024 --crate-name qat_table --crate-type rlib -O -Ctarget-cpu=native -Ccodegen-units=1 -Cembed-bitcode=yes -o "$d/libqat_table.rlib" crates/qat-table/src/lib.rs
rustc --edition 2024 -O -Ctarget-cpu=native -Ccodegen-units=1 -Clto=fat -Cpanic=abort --extern qat_table="$d/libqat_table.rlib" research/records.rs -o "$d/records"
"$d/records" check
"$d/records" bench 10
```

## Experiment R18

[Classification driver and commands](../../research/classify.rs). Warm,
aligned 32 KiB repeating a 49-byte CSV pair, ten interleaved samples of
256 calls. Median ns per call with observed range.

| Kernel | LF count | Raw punctuation mask |
|---|---:|---:|
| Scalar, vectorisation off | 4309 (4288–6824) | 12149 (11453–13112) |
| Iterator | 3728 (3698–4537) | 12372 (11636–14075) |
| Blocked safe Rust | 252 (250–261) | 1440 (1429–1474) |
| NEON | 242 (241–243) | 628 (625–648) |
| Handwritten assembly | 253 (252–256) | 628 (625–665) |

LLVM emitted four vector CMEQ/SUB pairs per 64 bytes for safe rank.
Flush after 255 blocks to avoid byte overflow. NEON and assembly mask
generation use a low-nibble table and pairwise addition. A punctuation
mask cannot validate quoted fields. Keep assembly in the experiment,
use safe rank, and require an end-to-end table gain before adopting masks.
Whole harness peak RSS was 4,456,448–4,489,216 bytes with fixtures and
two mask buffers.

Five standalone tests in debug and optimised builds exercise every
octet and lane, alignments 0–63, lengths 0–257, overflow boundaries and
guarded memory. Changing the last ADDP from 16 to 8 bytes duplicated bit
zero at bit 32 and failed the lane oracle. Kani 0.68.0 verified four
[safe models](../../research/classify/model.rs), including the 64-bit packed
word from four arbitrary u16 masks. Reduction used unwind 9 and had one
unreachable check. Intrinsics, registers, loads and assembly remain outside
that proof.

## Experiment R21

[Mask substitutions and commands](../../research/punctuation.rs). Does the
R18 punctuation win survive the actual CSV and TSV state machine? Generate
a temporary copy of the current scanner with a second entry point. Compare
field spans, residual input, errors including sticky failure and EOF across
cuts. Altering the quoted predicate failed at offset 63. Page-edge probes
also exercised the loads. The generator rejects changed scan expressions.

Three processes of 18 rotating warm rounds each. About 512 KiB per input,
16 KiB cuts and 4,096 fields per batch unless specified. Pooled median
ns/byte. Cached variants add a 16-byte cache per read. Delayed variants
start classification after 16 ordinary bytes, retaining no cache across
fields. LLVM also vectorised the scalar-source mask builder.

| Input | Current | Scalar mask source | Blocked | NEON | Delayed blocked | Delayed NEON |
|---|---:|---:|---:|---:|---:|---:|
| Narrow | 1.179 | 1.714 | 1.534 | 1.474 | 1.394 | 1.286 |
| Empty fields | 2.119 | 3.047 | 2.886 | 2.806 | 2.720 | 2.398 |
| R18 CSV | 0.697 | 1.015 | 0.821 | 0.767 | 0.741 | 0.696 |
| TSV | 0.498 | 0.670 | 0.506 | 0.430 | 0.496 | 0.489 |
| 1 KiB bare | 0.360 | 0.246 | 0.065 | 0.029 | 0.067 | 0.031 |
| Dense quoted punctuation | 0.250 | 0.858 | 0.508 | 0.456 | 0.260 | 0.257 |
| Doubled quotes | 0.378 | 1.473 | 1.373 | 1.311 | 0.373 | 0.372 |
| One field per batch | 1.358 | 8.891 | 5.373 | 3.869 | 1.597 | 1.461 |

With both vectorisation passes disabled on both final compiles, bare
fields cost 0.364 versus 0.449 ns/byte for current versus scalar masks.
Different inlining affects tiny reads. At 31 bytes there is no full mask
to classify. Mixed harness peak RSS ranged from 2,244,608 to 2,768,896
bytes. Keep the current scanner. Even delayed NEON regressed narrow rows,
empty fields and single-field restarts. A gain on a synthetic long field
alone cannot establish a benefit to the interactive reader.

## Experiment R22

[Table driver](../../research/tables.py). Does retaining visible spans save
work when moving horizontally? Compare the first table-capable release
`36cfc327a5d4` with `83279caa2ac6`. The former reframed and shifted
the view on each key. The latter moves the highlight in place until a
column falls outside the viewport. Both verify field coordinates,
selection and every row on a 35 × 80 PTY. An 8 MiB file of 131,072
records and a single record containing an 8 MiB quoted field both
include embedded LF. Run four alternating pairs, 24 horizontal moves
per session plus end and start. Time from key write through fresh status.
CPU covers the navigation trace. RSS and footprint are end samples.

To reproduce the earlier **strategy** without that development binary,
copy the workspace sources to a temporary directory. In the copy, remove
the horizontal move shortcut at the end of `Grid::navigate` and set
`self.left = self.column` in `Window::size`. Build both with
`cargo build --locked --release`. Use the copy as the first argument.
This restores the original per-key framing and left-edge selection with
the current parser and toolchain.

```sh
python3 -IB research/tables.py "$first_table_build" target/release/qat
```

| Input | Method | Column p50 / max ms | Median bytes/key | CPU ms | RSS / footprint MiB |
|---|---|---:|---:|---:|---:|
| Many rows | Reframe | 0.064 / 0.176 | 1696 | 8.61 | 3.09 / 2.09 |
| Many rows | Reuse | 0.043 / 0.220 | 137 | 8.39 | 3.09 / 2.08 |
| Single row | Reframe | 4.691 / 12.777 | 170 | 98.94 | 3.08 / 2.09 |
| Single row | Reuse | 0.048 / 0.229 | 142 | 12.09 | 3.12 / 2.11 |

The maximum column latency on the many-row fixture increased slightly. On the single
row, the first complete display still awaited the closing quote and took
a median 7.32 ms after launching the process. Jumping to the end still
requires verifying the tail. Retain visible spans and replay from a known
record boundary when a requested column lies outside them.

## Experiment R24

Compare default table presentation with `4d86558` on the R13 machine
on 2026-12-13. Save that release as `$before`. Run
`python3 -IB research/runtime.py "$before" target/release/qat` and
`python3 -IB research/tables.py "$before" target/release/qat`.
SHA-256 prefixes `2b15effcf7aa` and `882dff1bb5c3`. The latter includes
automatic detection, the first-row rule, padded separators and pinned
labels. Both use the explicit dialect in the table trace.

- [R13](runtime.md#experiment-r13), three alternating pairs. All samples with
  thread counts showed one owner thread and one renderer thread. Median
  idle CPU was zero for both files and stdin. At 30 rows/s the large
  Rust file used 0.552% → 0.521% of one core and 2.125 → 2.110 MiB combined
  footprint. The pipe used 3.079 → 3.063 MiB. Unpaced CPU ms per 1,000
  pages changed 153.60 → 147.23 on the small file and 117.86 → 130.31
  on the large one. The signs differ. Preserve the page comparison.
- [R22](#experiment-r22), four alternating pairs. Median horizontal
  latency in ms was 0.066 → 0.061 on 131,072 rows and 0.047 → 0.044 on
  the single wide record. Median bytes per move increased 137 → 187
  and 142 → 192. Median trace CPU was 9.91 → 9.74 ms and 11.86 → 12.43 ms.
  End footprint was 2.102 → 2.094 and 2.094 → 2.094 MiB. The additional
  50 bytes/key buy visual separation. No reliable latency win claimed.
- `just check` passed 241 tests on macOS and `just release-pty` ran all
  three suites with ordinary device access. The [table test](../../tests/table.py)
  rejected the previous source-first display. A six-row terminal,
  single-cell resize, extension overrides, quoted multiline heading,
  100,000-byte header continuation and live eviction exercise position
  preservation. The [Linux run for 4d86558](https://github.com/tomWhiting/qat/actions/runs/49008485639)
  passed both native architectures, superseding the earlier cross-link-only
  evidence for that revision.

## Experiment R65

[Wide-cell driver](../../research/wide_cells.py). When does keeping
visible spans save a file read? Extend [R22](#experiment-r22) across
three viewport boundaries each way. Use a 35 × 80 controlling PTY, a
single 13-field CSV row, no pinned header row and the first column
either pinned or free. Field two contains a doubled quote, comma and
embedded CRLF. Move right 12 times and left 12 times. Of the 24 moves,
18 stay in the visible group and six need a new group in either layout.

On 2026-12-14, macOS 26.6.2 arm64, rustc 1.100.1, shared host.
A scratch Git archive at `f32e086053c8` built with `cargo build --offline
--locked -j1 --bin qat` (debug SHA-256 prefix `c6463ac5f5e61155`).
Run from the repository root with ordinary terminal access.

```sh
work=$(mktemp -d)
python3 -IB research/wide_cells.py --build "$work/probe" f32e086
python3 -IB research/wide_cells.py "$work/probe/target/debug/qat"
```

The control forces framing on every horizontal move in the same binary.
It keeps the viewport placement and file cache unchanged. All 12 runs
matched the expected visible cells, highlight and raw source spans at
open and after each key. Python CSV checked the decoded fixture. Check
each contiguous scanner advance and each successful file fill against
the expected 16 KiB windows and 64 KiB cache. Opening covers the entire
row, so all movement reads revisit bytes. Exclude opening from totals.

| Row bytes | Scanner bytes, 18 hits reuse / control | Scan fill bytes, 18 hits reuse / control | Scanner bytes, 6 misses each | Scan fill bytes, 6 misses each |
|---:|---:|---:|---:|---:|
| 65,536 | 0 / 1,179,648 | 0 / 0 | 393,216 | 0 |
| 65,537 | 0 / 1,179,666 | 0 / 1,179,666 | 393,222 | 393,222 |
| 262,147 | 0 / 4,718,646 | 0 / 4,718,646 | 1,572,882 | 1,572,882 |

**Painting adds reads even on a hit.** At 65,536 bytes the row fits
and paint needs no further fills. For either larger size the following
additional bytes went through `read_exact_at` during paint. Pinning
column one repeatedly brings the beginning of the file back into view
alongside fields near the end.

| Column one | Paint fills, 18 hits reuse / control | Paint fills, 6 misses each |
|---|---:|---:|
| Pinned | 1,180,218 / 1,180,218 | 393,398 |
| Free | 393,486 / 1,179,918 | 393,261 |

An initial probe charged the next batch's one-byte tail to an interim
paint. Marking each batch start fixed that attribution. The checks
rejected forced scans labelled as reuse, a dropped crossing and shifted
fill offsets at unchanged lengths. A thirteenth run extended column five
to `262110..262114` while keeping its highlight. The span check required
`262110..262113` and rejected it.

These are logical file transfers. Scanner consumption includes cache
hits and cannot be added to the read totals. The trace excludes physical
disk traffic, terminal bytes, latency and memory costs. This one
immutable regular file says little about multiple rows, edits or live
input. Before retaining more spans, compare an equally bounded set of
visible previews and separate hit latency from crossing latency.

### Four visible previews

Keep at most four decoded 128-byte prefixes of the first visible row,
with exact field descriptors. Discard them on every reframe. Paint the
prefix again at the current width. Check the file generation at each
paint and refuse an observed change. The candidate includes that extra
metadata check. This scratch change keeps the same number of spans and
adds no row index.

```sh
python3 -IB research/wide_cells.py --build "$work/prototype" --preview f32e086
python3 -IB research/wide_cells.py --preview "$work/prototype/target/debug/qat"
python3 -IB research/wide_cells.py --build "$work/control" --release f32e086
python3 -IB research/wide_cells.py --build "$work/candidate" --release --preview f32e086
python3 -IB research/wide_cells.py "$work/control/target/release/qat" \
  --time "$work/candidate/target/release/qat" > "$work/wide.jsonl"
```

The debug candidate (`ce3119f3b78bacfa`) repeated the 13 checks. With
span reuse, all 18 hits in each run now had zero paint fills. The six
misses cost exactly as before. Three additional PTYs checked moving
column eight from slot two to slot four and back by unpinning and
repinning the first column, narrowing a selected value with a wide
character and combining mark from 80 to 36 columns and back, and
overwriting a delimiter with unchanged length and restored mtime. On
a confirmed ctime change the candidate exited 1 before publishing
column two. Equal metadata can still hide a rewrite. This refusal
does not establish transparent recovery.

The two release builds omit all trace writes. Compare the archive
unchanged (`5d265ff9bef9a1e6`) with previews (`71138bea49b60791`).
After the same three transition checks on the release candidate, run
six alternating pairs per case, 72 fresh sessions. All answers matched.
Measure each key through the first fresh cell status containing the
source hint. Report the median of the six session means within each
class. For paired changes subtract the control mean within each pair.
CPU sums owner and renderer across the 24 moves, excluding opening
and shutdown. One-minute load went from 19.41 to 17.26. No cache
flush, affinity control or adjustment for host load.

| Bytes | Column one | Hit µs | Paired hit change µs, median (range) | Crossing µs | Trace CPU ms |
|---:|---|---:|---:|---:|---:|
| 65,536 | Pinned | 130.26 → 130.91 | +23.86 (−40.40 to +49.06) | 156.13 → 172.97 | 2.29 → 2.37 |
| 65,536 | Free | 98.91 → 92.53 | −4.92 (−28.67 to +29.30) | 123.06 → 132.39 | 2.03 → 2.09 |
| 65,537 | Pinned | 103.00 → 76.82 | −24.71 (−54.03 to +28.93) | 169.57 → 149.50 | 2.44 → 1.95 |
| 65,537 | Free | 80.07 → 92.03 | −4.02 (−52.03 to +52.82) | 148.72 → 149.99 | 2.01 → 2.23 |
| 262,147 | Pinned | 83.44 → 69.02 | −11.49 (−45.67 to +0.14) | 273.49 → 243.44 | 2.67 → 2.29 |
| 262,147 | Free | 68.98 → 87.28 | +10.23 (−19.52 to +33.01) | 221.62 → 272.03 | 2.19 → 2.53 |

For the largest pinned row, five of six hit means improved, with a
paired renderer CPU change of −0.212 ms (−0.370 to +0.106) and owner
change of −0.122 ms (−0.488 to +0.107). Unpinning left only two of
six hit means better. Paired total CPU changes spanned both signs in
every case. Combined end RSS ranged from 3,424,256 to 3,473,408 bytes
for the control and 3,391,488 to 3,440,640 with previews. Footprint
ranged from 2,228,728 to 2,277,880 and 2,212,344 to 2,261,496 bytes.
These end samples cannot resolve allocation peaks or the small fixed
storage change.

For the two larger files the 24 answer waits read 5,117 and 5,161 PTY
bytes pinned, 4,466 and 4,510 free, in both arms. At exactly 65,536
they varied between 5,215 and 5,279 pinned and 4,564 and 4,628 free.
[Job::step](../../src/pager/table/scan.rs) can yield after four windows
with the row visible and the EOF check still outstanding. These waits
establish first answer only. The traces do not explain the variation.

Keep the existing span cache. The prototype removed repeat reads on
hits but left the crossings intact. Before adopting it, measure repeated
pinned hits away from crossings and separate first answer from completed
EOF handling at 65,535, 65,536 and 65,537 bytes. Check source changes
and live expiry independently before reusing previews outside this case.
