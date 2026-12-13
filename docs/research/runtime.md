# Runtime baseline and rendering

[Research index](../research.md)

## Experiment R13

**What does the installed reader cost at rest and under input?** The reference
is the 2026-12-12 release after [D10](../decisions.md#2026-12-12--d10--syntax-on-reverse-navigation).
Medians of three runs in a private 35 × 80 PTY with truecolour and ordinary
device access. Each percentage uses one logical core as 100%. Add the
supervisor and renderer CPU times before dividing by elapsed time.

| Input and action | CPU % (range) | CPU ms | Footprint MiB | RSS MiB |
|---|---:|---:|---:|---:|
| Both regular files, idle 2 s each | 0 (0–0) | 0 | 2.08 | 3.13 |
| Small Rust, 30 rows/s | 0.89 (0.81–0.89) | 17.78 | 2.08 | 3.13 |
| 68 MiB Rust, 30 rows/s | 1.33 (1.29–1.39) | 26.68 | 2.08 | 3.13 |
| Small Rust, 1,000 page moves | 78.76 (76.54–81.94) | 154.07 | 2.08 | 3.14 |
| 68 MiB Rust, 1,000 page moves | 84.00 (80.30–84.08) | 283.02 | 2.08 | 3.13 |
| Open pipe, idle 1 s | 0 (0–0) | 0 | 3.02 | 4.03 |

Both single-threaded processes recorded zero CPU ticks, Unix calls and context
switches in every idle interval. For the two unpaced traces the supervisor
used a median 60% and 64% of combined CPU time respectively. Investigate frame
delivery and terminal writes before changing the lexer. These counters cannot
attribute the cost to individual operations.

**Redirected copy.** Nine runs from the 68 MiB file to `/dev/null` took a
median 21.51 ms wall time (19.27–27.56), 18.56 ms CPU (88.17% of a core)
and 1.56 MiB peak RSS.
This path uses one process. It includes startup and exit. Interactive samples
start after the first frame. They charge CPU only to the two reader processes.

### Reproduce R13

Run the [probe](../../research/runtime.py) from the repository root on macOS.
Supply a second executable to alternate the order of the two builds by round.
Save the JSON lines outside the checkout. The header identifies each binary
and workload by SHA-256. The remaining records contain individual samples
and per-case medians. A failed run can leave a partial file.

```sh
cargo build --release --locked
results=$(mktemp -d)
python3 -IB research/runtime.py target/release/qat > "$results/runtime.jsonl"
```

- Apple M5 Pro, 15 cores, 48 GiB, Darwin 25.6.0 arm64, Python 3.14.10,
  rustc 1.100.1, native CPU, fat LTO, one codegen unit. The checkout had
  no commit. Release size 469,456 bytes. Binary SHA-256
  `f877d15f472d8ae635769c3396354b3d6c2f2c44a1e2a2daf5c548261bf1afb0`.
- The [small input](../../research/fixtures/r13-main.rs.gz) freezes the measured
  13,243 bytes of `src/main.rs`. The large file repeats one 34-byte Rust
  line 2,097,152 times. Use automatic paging, the default number key and
  numbers off. After idle, send 30 `j` then 30 `k` at 30 Hz. Then send four
  spaces and four `b` keys 125 times, awaiting each frame. Require the
  original styled rows on return. For stdin, force Rust and immediate paging,
  supply 1,300 bytes and leave the writer open.
- The probe recreates the original configuration in a temporary home.
  It requires both terminal opens. It converts Darwin task ticks with the
  Mach timebase. Footprint and RSS are sums of end-of-interval readings
  from `proc_pid_rusage`. RSS can count shared pages twice. Copy peak RSS
  comes from `wait4`. Check the [CLI tests](../../tests/cli.rs) separately
  for byte fidelity.
- Host load and cache state varied. Equal footprints on these two inputs
  establish neither a maximum nor a growth bound. Unpaced CPU varies with
  delivery speed. Compare CPU time for equal work alongside wall time.
  Repeat on the same host under comparable load before attributing a change.

**Repeatability check.** The saved probe ran the same binary again on
2026-12-12. Idle CPU remained zero. The two regular files measured 2.06
and 2.05 MiB, paced scrolling used 0.55% and 0.87% of a core, and median
copy time was 14.41 ms. Host load was lower. Keep the original reference
above and compare builds in the same run when evaluating a change.

### Terminal output per row

The [North Star review](../design.md#north-star-review) prompted a separate
measurement on the same release. The probe captures a full session with
30 `j` and 30 `k` keys and subtracts a first-frame-and-quit session on
the same input. It waits for each frame and verifies the return page.
All three rounds produced identical byte counts on each input.

| 35 × 80 PTY | Extra bytes for 60 moves | Mean bytes per key |
|---|---:|---:|
| Small Rust | 197,490 | 3,291.5 |
| Repeated Rust line, 68 MiB | 527,263 | 8,787.7 |

The second input repeats identical rows. Only the position display needs
to change visually, yet the R13 pager cleared and repainted
the viewport. This is a useful control for measuring redundant output.
The inputs differ in style density as well as size. PTY bytes include
terminal controls and say nothing about emulator paint time. See [R14](#experiment-r14) for the differential renderer and its oracle.

## Experiment R14

**Can the pager send less while keeping the same styled rows?** On
2026-12-12, compare the saved R13 executable with the search and frame
changes using the [R13 protocol](#reproduce-r13). Same machine, toolchain,
flags, corpus hashes, dimensions and device access. Both executables use
the same [PTY model](../../tests/pager.py) for this comparison. Alternate
order by round. These traces measure navigation with search available.
They do not include an active query.

```sh
results=$(mktemp -d)
cp "$HOME/.local/bin/qat" "$results/before"  # Save R13 before updating
cargo build --release --locked
python3 -IB research/runtime.py "$results/before" target/release/qat > "$results/paired.jsonl"
```

The installed build has since changed. Use a saved copy with the R13
digest for the historical comparison. The candidate has no commit,
502,560 bytes, SHA-256
`2927e1c4f6f9a718499a50bac70e7caebf6445730262b0e3a9fb79d5b646e188`.
Load averages at launch were 5.50, 8.41 and 9.13. Medians and ranges
cover three samples per interactive case for each executable. CPU time
sums the owner and renderer. The first column identifies the equal work.

| Trace | R13 CPU ms (range) | R14 CPU ms (range) | Wall ms before → after |
|---|---:|---:|---:|
| Small Rust, 60 rows at 30 Hz | 14.37 (10.09–15.15) | 11.08 (10.92–11.09) | 2,005 → 2,003 |
| 68 MiB Rust, 60 rows at 30 Hz | 22.44 (22.09–23.00) | 11.83 (11.45–12.32) | 2,002 → 2,002 |
| Small Rust, 1,000 page moves | 148.33 (132.83–165.92) | 155.01 (142.13–156.59) | 198.54 → 203.24 |
| 68 MiB Rust, 1,000 page moves | 258.52 (256.24–264.25) | 137.95 (137.43–139.51) | 351.50 → 163.29 |

| 60 row moves | Bytes before → after | Mean bytes/key before → after | CPU % of one core before → after |
|---|---:|---:|---:|
| Small Rust | 197,490 → 8,910 | 3,291.5 → 148.5 | 0.72 → 0.55 |
| 68 MiB Rust | 527,263 → 3,823 | 8,787.7 → 63.7 | 1.12 → 0.59 |

The second file repeats identical lines, so status alone can change. The
first exercises shifted styled rows. Neither measures emulator paint time.
Both builds had zero idle CPU ticks, syscalls and context switches on both
files and the open pipe. Median idle footprint went from 2.06 to 2.11 MiB
on the small file, 2.08 to 2.11 MiB on the large file and 3.02 to 3.06 MiB
on the pipe. Candidate idle RSS sums were 3.17, 3.16 and 4.11 MiB.
Nine redirected copies per build measured median wall time 17.19 → 18.75 ms,
CPU 14.95 → 16.20 ms (ranges 14.43–16.99 and 14.49–19.13) and unchanged
1.56 MiB peak RSS. The copy and small page medians increased. Host and
cache variation and overlapping samples preclude a general speed claim.

**Rejected first pass.** Always replacing changed rows separately used
202.49 ms CPU against 174.15 ms in its own paired small-page run. The
first build had SHA-256
`339058a6a223f7d37299e5f16501688a22daee5fbffb240cb57b77f8a370c4ff`.
The final build compares the encoded costs, avoids a second source lookup
on complete lines and looks up exact lexer cuts directly. The two runs
had different host loads. Do not attribute the difference to one change.

**Correctness.** The [frame tests](../../crates/qat-view/src/screen.rs)
compare 4,096 screen pairs with a simple terminal model. The PTY oracle
rejects a stale tail and a scrolled status row. The [matcher tests](../../lodestone/crates/lodestone-search/src/tests.rs)
compare both directions against a scalar reference across every partition
of binary inputs through five bytes and patterns through four. The
[search PTY](../../tests/search.py) exercises a sparse 1 GiB cancellation,
long comments, hidden punctuation, overlapping hits, resized selections,
pipe expiry and an explicitly raised source budget. The Markdown link
regression uses an unmatched 16 KiB label run and differential examples.
Skipping rejected link openers leaves emphasis recognition active.

The macOS arm64 release passed both PTY scripts with `--require-device`
and 19 CLI tests. These repeat coverage in `just check` (191 passed,
zero skipped). Verus reported three source and two style checks. Kani
passed all seven existing bounded harnesses during integration, before
the final renderer refinements. Neither proves the search or terminal
protocol. Linux and mutation testing were not run for this comparison.

## Next comparisons

| Hypothesis | Comparator and rejection condition |
|---|---|
| Terminal writes account for much of the supervisor cost | Profile [R14](#experiment-r14) by operation. Isolate row preparation, frame indexing and delivery on varied pages. Reject lost typeahead, delayed cancellation, changed frames or impaired restoration. |
| Block summaries improve random access | Compare against replay under the same budget, cold and warm. Reject on any divergent position, token or error. Record bytes read, rescanned and retained, including after eviction. |
| Long runs can justify vector classification | [R21](tables.md#experiment-r21) rejected unconditional and delayed CSV masks. Require a win on ordinary records and wide fields, with no tail overreads or incorrect quoting. [SIMD JSON scanning](https://arxiv.org/pdf/1902.08318) suggests a candidate stage for punctuation discovery. Validation remains necessary. |
| A small interactive query engine suffices | Test literal scans before a bounded Thompson machine. Account for compilation, state growth, output and cancellation. Compare against a simple matcher on short exhaustive cases. [RE2](https://github.com/google/re2#readme) provides a useful resource policy to study. |
| A shared position model reaches columnar data | Map one selected cell through raw, projected and filtered views. Test missing columns, nulls and dictionaries. [Arrow IPC](https://arrow.apache.org/docs/format/Columnar.html#ipc-file-format) distinguishes stream access from file access. Treat both explicitly. |

Use a fixed corpus manifest with sizes, hashes, generators and seeds. Include
short files, delayed pipes, dense LF, one giant line, mixed Unicode, nested
comments, unmatched Markdown delimiters, minified JSON and multiline CSV.
Measure first visible output separately from fully resolved context. Replay
the same key trace for each candidate. Record bytes written, writes, p50 and
p99 input-to-write latency, worst replay bytes and the query responsible,
peak private memory, retained bytes, allocations and binary size. Collect
cycles, cache and branch counters where available.

Pin compiler, CPU, flags, OS, terminal dimensions and cache protocol.
Interleave baseline and candidate runs, preserve raw samples, report sample
count and variability. Never label an uncontrolled cache cold. Defer performance
claims under competing builds. Require correctness and a reproducible gain
on the target action before accepting additional complexity.

## Experiment R48

**What does linking the jq interpreter cost when no filter is active?**
Use the [R13 driver and inputs](#reproduce-r13) unchanged. Compare the
installed release at `96b2f6c` with `73897f0` including the JSONL filter,
search defaults, key bindings and help. Both built with
`cargo build --release --locked`, native CPU and fat LTO. Run
`python3 -IB research/runtime.py "$before" "$after"` on Apple M5 Pro,
Darwin 25.6 arm64, rustc 1.100.1, Python 3.14.10. Shared host, initial
one-minute load 7.65, no cache flush or affinity. Three alternating
rounds on 2026-12-13. SHA-256 prefixes `428a154620f1` and `3f1d574085a2`.

| Workload | Before CPU ms, median (range) | After CPU ms, median (range) | Median footprint MiB, before → after |
|---|---:|---:|---:|
| Small Rust, 30 rows/s | 9.26 (8.72–9.61) | 8.99 (8.86–9.81) | 2.14 → 2.13 |
| 68 MiB Rust, 30 rows/s | 10.33 (10.06–10.57) | 10.72 (9.56–10.78) | 2.14 → 2.11 |
| Small Rust, 1,000 page moves | 153.85 (131.06–160.24) | 131.88 (126.07–152.52) | 2.14 → 2.14 |
| 68 MiB Rust, 1,000 page moves | 114.34 (112.81–126.39) | 114.52 (113.07–128.10) | 2.14 → 2.13 |

The executable grew from 601,856 to 651,440 bytes. File and pipe idle
samples recorded zero CPU, calls and switches across both processes.
Pipe footprint moved from 3.08 to 3.06 MiB. Median RSS on the large row
trace stayed at 3.36 MiB. Terminal traffic stayed at 8,910 and 3,823 bytes
for the small and large row traces. Nine copies per binary took 17.06 ms
(15.58–18.04) and 16.66 ms (15.96–18.28) wall time with 1.59 MiB peak RSS.

The CPU ranges overlap. No speed claim. Repeat if another runtime enters
the reader. Active filtering, startup latency and peak heap during a query
require separate workloads.

**Position regression.** At `73897f0` the filter hint clipped the line
number on an 80-column terminal with a ten-digit length. The
[resize case](../../tests/pretty.py) reproduced the cut at 75 columns on
200,035 bytes. Display the hint only when the entire position still fits.
On the same host, `QAT_ROUNDS=1 python3 -IB research/jsonl.py "$before" target/release/qat`
passed the [R25](jsonl.md#experiment-r25) opening and tail checks with
`428a154620f1` and the corrected `f6f28f5cbc23` on both 256 MiB prefixes.
One pair checks output only. R48 timings above precede the hint fix.
