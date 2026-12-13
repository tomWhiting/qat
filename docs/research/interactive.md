# Interactive performance and verification

[Research index](../research.md)

## Navigation, search and table experiments

Start from `08fe966` on 2026-12-12. A cold first screen must remain
independent of total input size. Reuse may save work only after observing
the corresponding bytes. Pin the existing release separately and run
each comparison with identical input, observable answers and key order.
Treat a divergent byte, truncated match, stale selection or blocked quit
as a rejection. Preserve byte copy, idle blocking and portable execution.

Host for R15–R22 was Apple M5 Pro, macOS Darwin 25.6 arm64, rustc
1.100.1, LLVM 23.1.5. The machine was shared. No cache flush or core
pinning. Kernel results use resident generated data and exclude disk,
syntax and terminal delivery. Use the commands in each driver from the
repository root. R20 measures the public terminal path separately.

## Experiment R20

[Interactive driver](../../research/interactive.py), release builds against
`08fe966e2a3d`. Four alternating rounds per 8 MiB fixture, 35 rows by
70 columns, truecolour, no configuration. Measure from key write through
a fresh status with expected top row. Verify all 34 body rows, selection
and gutter independently. An intentionally wrong row failed. Each
direction includes 108 extensions and 108 deletions. Each file has 32
number resolutions, 16 hits per direction, four first and eight repeated
jumps per destination. For fewer than 100 observations p99 is the maximum.

```sh
python3 -IB research/interactive.py "$before" target/release/qat > "$d/paired.jsonl"
```

First integration with rank and edit reuse only (binary SHA-256 prefix
`156c0a87d52d`). On 16-byte lines, median repeated far jump 108.370 →
0.175 ms, gutter 19.432 → 0.083 ms, forward extension 5.424 → 0.042 ms.
The first forward search stayed near 5.4 ms. Shared load pushed one
baseline reverse edit to 185 ms. Interpret medians separately from tails.

To isolate endpoint filtering on Apple Silicon, build a disposable source
copy with `filter::WIDTH` fixed to 8 and compare with the default 16.
Early paired builds `9fac5e52c268` and `d79ec9c7364a` gave median next hit
0.476 → 0.421 ms on 64-byte lines and 0.458 → 0.428 ms on 16-byte lines.
Previous hits improved 0.470 → 0.439 and 0.460 → 0.434 ms. First reverse
search improved 2.679 → 2.374 and 2.719 → 2.485 ms. First forward search
was nearly tied on 16-byte lines. These are PTY delivery times on one
Apple host. Linux builds retain a portable path.

### Paired release results

The baseline release SHA-256 starts with `37c991fcd0bc`. The comparison
build `83279caa2ac6` grew from 502,576 to 535,648 bytes. Both used locked
release builds, native Apple CPU, fat LTO and one codegen unit. Input
SHA-256 prefixes for 64 and 16-byte lines were `8c059f4bf8f0` and
`3a6cbf94cf8d`. The driver records full digests. Load averages at launch
were 12.52, 13.22 and 12.90. Each cell gives p50 / p99 in ms.

| Action | 64 B baseline | 64 B candidate | 16 B baseline | 16 B candidate |
|---|---:|---:|---:|---:|
| First forward | 8.367 / 14.787 | 4.478 / 10.894 | 6.837 / 46.212 | 3.718 / 16.204 |
| Extend forward | 8.290 / 76.322 | 0.089 / 0.893 | 7.519 / 78.907 | 0.091 / 1.138 |
| Delete forward | 8.266 / 19.542 | 0.096 / 1.287 | 7.546 / 63.014 | 0.087 / 2.252 |
| First reverse | 8.979 / 12.964 | 4.601 / 7.810 | 8.210 / 43.440 | 2.185 / 4.977 |
| Extend reverse | 10.131 / 27.011 | 0.104 / 1.113 | 8.903 / 71.514 | 0.070 / 0.220 |
| Next hit | 1.692 / 7.295 | 0.713 / 2.430 | 1.143 / 1.953 | 0.566 / 1.423 |
| Previous hit | 1.530 / 6.208 | 0.809 / 3.628 | 1.028 / 2.343 | 0.467 / 1.547 |
| Show number | 14.031 / 90.235 | 0.144 / 15.754 | 22.542 / 60.828 | 0.083 / 9.838 |
| First far jump | 40.545 / 163.492 | 4.537 / 20.580 | 123.711 / 155.117 | 2.961 / 6.224 |
| Repeat far jump | 41.730 / 127.322 | 0.273 / 0.945 | 125.350 / 280.543 | 0.189 / 0.517 |

On 16-byte lines, median summed CPU per complete trace in ms changed
from 320.55 to 6.88 for forward editing, 360.35 to 5.64 for reverse,
93.64 to 6.20 for hits and gutters, and 552.89 to 4.04 for jumps.
End-of-trace footprint ranged from 2.16 to 2.18 MiB across both builds.
RSS rose by 32–88 KiB. These snapshots include both processes and can
double-count shared pages. Peak private allocation remains unmeasured.

Repeat the [R13 protocol](runtime.md#reproduce-r13) with the same pair. In three
runs, median CPU was zero at idle for both files and the pipe. The large
Rust file took 0.56% → 0.58% of one core at 30 rows/s. Its end footprint
was 2.11 → 2.09 MiB and RSS 3.20 → 3.20 MiB. Pipe footprint was 3.05 MiB
in both builds. Output remained 148.5 and 63.7 bytes/key. Nine redirected
copies took median 17.53 → 17.04 ms wall and 15.62 → 15.59 ms CPU.

Investigate the unpaced page trace separately. The initial three medians
for 1,000 page moves rose from 159.58 to 176.10 ms CPU on the small file
and 114.02 to 132.94 on the large one. Run
`python3 -IB research/runtime.py --pages "$before" target/release/qat`
to isolate 12 alternating pairs. Median **paired differences** were
+0.42 ms (−36.47 to +21.43) and +2.56 ms (−16.07 to +6.44).
Seven and nine of twelve pairs respectively cost more CPU. No claim
of faster page scrolling. Keep this trace alongside the search wins.

## Experiment R23

Does opening a large file impose a startup or memory cost before the first
action? Does navigation allocate after the first frame? Compare the R20
baseline with the installed release on the same Apple host. The [driver](../../research/residency.py)
uses two Rust files with identical 512-line prefixes, extended with zeros
to 32 KiB and a sparse 4 GiB. It verifies the style and contents of 34
visible rows on a 35 × 80 terminal, including after three page round trips.

```sh
base=$(mktemp -d)
git archive 08fe966e2a3d | tar -xf - -C "$base"
(cd "$base" && cargo build --release --locked --target-dir target)
cargo build --release --locked --target-dir target
python3 -IB research/residency.py "$base" . > "$base/residency.jsonl"
```

Twelve alternating pairs per file using uninstrumented releases. Time
from before PTY setup and process launch through receipt and validation
of the first styled frame. Includes Python overhead. No cache flush.

| First frame, median / maximum ms | 32 KiB | Sparse 4 GiB |
|---|---:|---:|
| Baseline `37c991fcd0bc` | 4.936 / 13.850 | 5.096 / 5.252 |
| Installed `2b15effcf7aa` | 5.130 / 7.518 | 4.942 / 5.687 |

On both files the median sum of owner and renderer high water marks
rose by 16 KiB, from 2,195,960 to 2,212,344 bytes. The medians were the
same at first display and after paging. Darwin's lifetime maximum physical
footprint is per process. Peaks need not coincide and shared pages may
count twice. These samples support keeping startup independent of file
length for this prefix. They say little about a giant first record or
cold storage.

For the second pass, the driver builds disposable copies with the
[allocation probe](../../research/allocations.rs) and [R19 counters](../../research/matcher/heap.rs).
Sample both processes before each key. Require the complete key sequence,
an allocation-free log write and a positive first-query control. Both
builds made zero Rust allocation or reallocation requests over 32 row
moves, 32 page moves, 16 gutter toggles, opening the prompt and extending
`r` to `row`. Typing the first `r` made five renderer requests for 112
bytes total. The new table view made zero requests over 32 horizontal
moves between visible columns. These counts exclude startup, native
library allocations, resize and growth beyond the initial scratch space.
Keep lazy query allocation. Reassess growth on changing line lengths.

## Verification scope

For the R23 build on macOS arm64, `just check` ran 241 tests with none skipped.
`just release-pty` ran all three public terminal scripts with ordinary
device access. The 21 CLI tests also passed against the release binary.
The [cancellation case](../../tests/pager.py) caught publication of a numbered
jump destination to the next key before lexical replay settled. A [multiline cell](../../tests/table.py)
caught lost inverse highlighting when CRLF extended the selected range
past painted bytes. Redirected output retained opaque input bytes.

The measured release preceded the addition of proof harnesses. The installed
release SHA-256 starts with `2b15effcf7aa`. Its Mach-O instruction section
matched the measured binary byte for byte in the `otool -s __TEXT __text`
dump, excluding the filename. Both binaries passed the release checks.

`just prove` completed all 11 workspace Kani harnesses and five Verus checks.
Verus verified three source and two style functions. Kani 0.68.0 verified
the seven existing highlighting and colour harnesses and four new properties.

- Any pair of 32-bit ranks survives reuse of any packed index slot.
- The portable filter selects precisely the matching endpoint lanes in
  an arbitrary ten-byte slice for needle lengths one through three
  (unwind 9). This property excludes NEON.
- Given the previous verification allowance and an in-range next start,
  one rejected comparison either preserves the linear bound or transfers
  the remaining interval to KMP. The caller must advance through starts.
- In any nonfailed CSV or TSV scanner state with ordered offsets and a
  previously consumed byte for pending CR, offering two arbitrary bytes
  together or singly gives the same first event, remaining length,
  continuation and EOF result (unwind 4). The initial four-byte whole-trace
  attempt was stopped during symbolic unwinding. R17 checks whole traces
  independently. The local proof does not establish the grammar itself.

The proof runs include unreachable checks and tool warnings about unsupported
constructs. No proof covers terminal ownership or real instruction loads.
The separate R18 models remain outside the workspace count.

The original command was `cargo mutants -p qat-index -p qat-table -p qat-search -j 2`.
Use `lodestone-search` for the renamed package today. The first run had 30 misses and 16 timeouts.
After adding progress checks, bounded verification and coverage for cache
and decoder behaviour, 435 mutations yielded 399 caught, 27 unviable,
nine missed and zero timeouts. The subsequent search-only run
(`cargo mutants -p qat-search -j 2`) counted endpoint loads and fallback
bytes and caught all 168 runnable changes, with eight unviable.
`cargo mutants -p qat-index -p qat-table -j 2` caught 239 of 259, with
19 unviable and one miss. Neither rerun timed out. The surviving mutation
replaces the old binary-search interval width with the sum of its endpoints
in a debug assertion. Since `lo >= 0`, every valid step also satisfies
the weaker bound. It cannot change the release result. The full workspace
mutation suite did not run.

All 22 optimised search tests also passed on macOS arm64 in a disposable
build with `filter::WIDTH` fixed to eight. This exercises portable dispatch
on a NEON host. Direct tests of NEON still run in that build.

The locked workspace including test targets checked for x86-64 and Arm64
GNU/Linux with rustc 1.100.1. Both release ELFs linked on macOS. The x86
Zig linker ignored a deprecated optimisation setting. Arm64 used the
Rust LLD driver with Zig startup objects and libraries, retaining the
Cortex-A53 workaround. Native Linux execution and hosted workflow runs
remain unverified. See the [Linux workflow](../../.github/workflows/linux.yml).

## Experiment R45

**Which part of the normal suite rewards reducing overhead?** On
2026-12-13 two single-threaded workspace runs at `1021538` spent 11.64
of 19.50 seconds and 9.92 of 13.87 seconds in the one nextest case
covering six PTY fixtures. The slowest other test in the first run took
0.63 seconds. The Rust differential tests check answers. The sparse
1 GiB search and table fixtures check cancellation at visible transitions.
Retain those cases. Investigate the shared harness first.

Run from the root on macOS arm64, Python 3.14.10, rustc 1.100.1. Use
the same debug reader for both sets (SHA-256 prefix `4ca2cc26c20b312a`).
The [driver](../../research/pty_waits.py) prints fixture, empty 50 ms
waits, seconds in those waits, elapsed seconds and maximum RSS for the
Python process and its children. Keep timing outside the test assertions.

```sh
cargo build --locked -p qat
work=$(mktemp -d)
git archive 1021538 tests | tar -x -C "$work"
for dir in "$work/tests" tests; do
  for fixture in pager search table records pretty detail; do
    python3 -IB research/pty_waits.py "$dir/$fixture.py" target/debug/qat || exit 1
  done
done
```

| Harness | Empty waits | Time in empty waits | Sum of fixture times | Largest harness / child RSS in bytes |
|---|---:|---:|---:|---:|
| Timed status checks | 135 | 7.22 s | 9.37 s | 57,229,312 / 3,899,392 |
| Child state notifications | 0 | 0 s | 2.78 s | 59,621,376 / 3,915,776 |

One before/after pair on a shared host. These are harness observations,
with no claim about reader performance, Linux timings or memory savings.
The parent holds the PTY slave open, so child exit need not make the
master readable. Wake on SIGCHLD and still check child status, output,
process group and terminal restoration independently. An intentionally
wrong expected exit for `--version` failed. R41 still samples FIFO
occupancy because consuming a prefix can produce no output or state signal.
Revisit on a missed event or if setup dominates again.

## Experiment R57

**How much does a JSON key edit replay?** From byte zero in a regular
`.json` file, press `/`, Ctrl-K, then settle `i`, `d`, Ctrl-N and Ctrl-P
in order. Pad `{"id":"id","\u0069d":2}` with trailing spaces. The
independent labels are a miss, [2,4), [12,19), [2,4). Both spellings
count. The value at [7,9) never does.

```sh
python3 -IB research/key_replay.py 54856d0
```

The [driver](../../research/key_replay.py) instruments a temporary Git
archive, excluding working-tree changes. It dispatches keys through
`Pager::key`, steps `Search::tick` and applies returned hits with
`select_hit`. It counts [document grants and slices offered to
validation](../../src/pager/search/keys.rs) separately from successful
[`read_exact_at` cache fills](../../crates/qat-source/src/pages.rs),
including fills to locate a selection. Each trial opens a fresh file
cache. File reads here measure bytes requested from the OS. Physical
disk traffic is unknown.

| File bytes | Four settled actions | Grants | Slices | Validation bytes | Cache fill bytes |
|---:|---|---:|---:|---:|---:|
| 65,535 | All labels matched | 4 | 16 | 262,140 | 65,535 |
| 65,536 | All labels matched | 4 | 16 | 262,144 | 65,536 |
| 65,537 | All labels matched | 8 | 20 | 262,148 | 327,684 |

Every action began again at zero. At 65,537 bytes each first grant
offered four 16 KiB slices and returned pending. The second offered
one byte and settled. Across all four actions the file reads alternated
65,536 and 1 bytes four times, then read 65,536 once more. The source
explains how this can happen. The last byte displaces the entire
64 KiB window and locating an early hit can bring the beginning back
immediately. The trial counted fills across both operations together.

- **Invalid suffix.** Replace only the final space with `!`. Both
  `i` and `id` returned pending then invalid JSON, with no hit or miss
  published. Total 131,074 validation bytes in four grants. Stopping
  one byte early would satisfy every valid answer and fail both here.
  Equal file length cannot establish that validation is reusable.
- **Abandonment.** Settle `i`, press `d`, then send Backspace after
  exactly one grant. The two settled misses cost 131,074 bytes in
  four grants. The abandoned `id` added 65,536 bytes in one grant
  without publishing a hit. Combined validation was 196,610 bytes
  while cache fills totalled 131,074 bytes.

One serial run on 2026-12-14, shared macOS arm64 host, Darwin 25.6,
Python 3.14.10, rustc 1.100.1. One offline locked debug build with
`-j1` and the repository's native CPU flags, executable SHA-256 prefix
`2b527f0f42648394`. No cache flush. The driver schedules edits directly,
outside terminal input and painting. No latency, throughput, live
source or JSONL claim. Before choosing a cache or an index, [vary hit
placement](../design.md#next-work) and measure the release caller.
