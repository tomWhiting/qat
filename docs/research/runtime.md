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

## Experiment R68

**Can a second application keep controls fixed without increasing the
pager's frame budget?** On 2026-12-16 compare `cfb441b72436` with the
[D65](../decisions.md#2026-12-16--d65--independent-reader-libraries) working
tree. Apple M5 Pro, Darwin 25.6.0 arm64, rustc 1.100.1, Python 3.14.10,
native CPU, fat LTO, one codegen unit. Shared host, initial one-minute
load 7.28. Build each with `cargo build --release --locked -p qat` and
keep the first as `target/local/qat-base`. Both 767,264 bytes, SHA-256
prefixes `43b364158b71` and `8ac5cb26cfce`.

```sh
mkdir -p target/local/tmp
export TMPDIR="$PWD/target/local/tmp"
python3 -IB research/runtime.py target/local/qat-base target/release/qat > target/local/runtime.jsonl
rustc --edition=2024 -O -C target-cpu=native --crate-name qat_view --crate-type lib crates/qat-view/src/lib.rs -o target/local/libqat_view.rlib
rustc --edition=2024 -O -C target-cpu=native research/regions.rs --extern qat_view=target/local/libqat_view.rlib -o target/local/regions
target/local/regions
```

Three alternating rounds of the [R13 trace](#reproduce-r13). CPU sums the
owner and renderer. Footprint is sampled at the end of each interval.

| Trace | Before CPU ms, median (range) | After CPU ms, median (range) | Median footprint MiB, before → after |
|---|---:|---:|---:|
| Small Rust, 30 rows/s | 9.51 (9.49–9.61) | 9.07 (8.31–9.36) | 2.157 → 2.172 |
| 68 MiB Rust, 30 rows/s | 12.29 (11.50–14.84) | 11.96 (10.96–14.27) | 2.141 → 2.157 |
| Small Rust, 1,000 page moves | 143.33 (125.83–146.20) | 135.67 (123.40–151.65) | 2.172 → 2.188 |
| 68 MiB Rust, 1,000 page moves | 181.81 (147.13–218.28) | 176.89 (176.02–211.98) | 2.157 → 2.172 |

Both idle processes recorded zero CPU, system calls and switches for files
and an open pipe. Pipe footprint stayed at 3.11 MiB. Row traffic stayed
at 8,910 and 3,823 PTY bytes. Nine redirected copies per binary took a
median 15.79 and 15.64 ms wall time with 1.58 MiB peak RSS. File footprint
rose about 16 KiB. The spread and sample count limit speed comparisons.
These runs omit first paint and terminal emulator latency.

The [frame driver](../../research/regions.rs) counts bytes into a writer.
It compares API choices in one build. Each complete frame has numbered
rows one column short of the right edge, three fixed rows and a draft.
Move up one line, append one character to the draft, then repeat unchanged.
The [image tests](../../crates/qat-view/src/screen/regions.rs) separately
replay terminal commands against the intended rows.

| Columns × rows | Pager 16 KiB, scroll / type / repeat | Region 16 KiB | Region 32 KiB |
|---|---:|---:|---:|
| 80 × 35 | 2,799 / 19 / 19 | 98 / 19 / 0 | 98 / 19 / 0 |
| 160 × 50 | 7,829 / 19 / 19 | 178 / 19 / 0 | 178 / 19 / 0 |
| 240 × 80 | 19,450 / 19,451 / 19,451 | 19,446 / 19,447 / 19,447 | 258 / 19 / 0 |

Budgets apply per image, with two images per screen. Going from 16 to
32 KiB costs 32 KiB extra inline. Beyond capacity the fallback still
streams a full frame. The driver measures neither layout work nor time.

The [foreground regression](../../kks-reader/tests/owner_pty.py) uses
`python3 -IB kks-reader/tests/owner_pty.py --exe target/release/kks-reader frames`
after building the release reader. With the viewport extraction in place,
the previous event loop traced 29 frames for five commands before quit.
The new loop traced five with the same commands and restored the original
top. This isolates input with the offline producer stopped. During playback,
word deadlines and new audio can independently require a redraw.

**Large offsets.** Run the [sparse driver](../../research/sparse.py) in
the same environment against each binary. A plain 8,500,000,000-byte
file starts with one 60 MiB physical line. A sparse gap separates it from
10,000 short tail lines. Check the initial page, 30 single-row moves each
way, the last page and the return to the first. Both builds produced the
same 63 body images (combined SHA-256
`39c0a793b38647921a844daa33226754bd045f9333497dac9faba096e6e4a1e9`).
This checks navigation at large offsets. It does not measure cold startup,
read the gap sequentially or exercise JSON parsing.

```sh
python3 -IB research/sparse.py target/local/qat-base --require-device
python3 -IB research/sparse.py target/release/qat --require-device
```

## Experiment R69

**What work can a terminal host omit without changing its final screen?**
On 2026-12-16 compare the R68 working tree with
[D66](../decisions.md#2026-12-16--d66--publication-input-and-retention)
over `cfb441b72436`. Same M5 Pro, Darwin 25.6.0 arm64, rustc 1.100.1,
Python 3.14.10, native CPU and release profile as R68. The first binary
is saved as `target/local/qat-first` (SHA-256 prefix `8ac5cb26cfce`,
767,264 bytes). The first D66 candidate is `e81fada3c56a`, 767,328 bytes.
See the final check below for the parked-rank correction. Shared
machine. One-minute load at launch was 5.08 for bursts and 5.15 for R13.

```sh
mkdir -p target/local/tmp
export TMPDIR="$PWD/target/local/tmp" CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release -p qat
python3 -IB research/bursts.py target/local/qat-first target/release/qat > target/local/bursts.jsonl
python3 -IB research/runtime.py target/local/qat-first target/release/qat > target/local/runtime.jsonl
rustc --edition=2024 -O -C target-cpu=native --crate-name qat_view --crate-type lib crates/qat-view/src/lib.rs -o target/local/libqat_view.rlib
rustc --edition=2024 -O -C target-cpu=native research/rows.rs --extern qat_view=target/local/libqat_view.rlib -o target/local/rows
target/local/rows
cargo test --locked --release --manifest-path kks-reader/Cargo.toml -j1 --lib render::cache_tests -- --nocapture --test-threads=1
```

**Input.** The [burst driver](../../research/bursts.py) alternates binaries
over four rounds. Each round uses a generated 8 MiB file of 64-byte lines
(SHA-256 prefix `8c059f4bf8f0`). At 70 × 35, time from a single PTY write
to the expected first row and complete status, then check all 34 body
rows. Each burst moves down 32 rows, up 32 and toggles the number gutter.
The final toggle distinguishes the answer from earlier screens. Count
new status addresses as paints. CPU sums both processes across 160 trials.
Elapsed times include the fixture and scheduler, exclude the emulator and
are in milliseconds. Each pair shows R68 → D66.

| Input | Paints | Median | p95 | p99 | Worst | CPU ms |
|---|---:|---:|---:|---:|---:|---:|
| One j or k | 160 → 160 | 0.060 → 0.068 | 0.100 → 2.665 | 0.111 → 11.986 | 0.141 → 12.258 | 9.54 → 11.55 |
| j/k burst | 10,400 → 800 | 3.299 → 1.791 | 3.796 → 2.437 | 4.204 → 2.740 | 4.278 → 2.840 | 509.86 → 321.51 |
| CSI arrow burst | 10,400 → 1,920 | 6.492 → 5.080 | 8.287 → 6.792 | 71.339 → 7.531 | 120.794 → 11.225 | 1,072.58 → 913.17 |

Separate 80 × 35 launches through first complete status took 4.71–5.77
and 4.51–5.08 ms respectively, including fixture setup. Both processes
together at first screen with 16 operands referencing the same file
measured 3,504 and 2,544 KiB. These are summed Darwin footprint samples.
They do not separate shared pages, peak allocations or retained capacity.

**Negative results.** Single-key tails worsened in this pair. A j/k-only
prototype (`026c798904ab`) reduced burst median from 2.535 to 1.636 ms but
raised burst p99 from 4.318 to 19.314 ms. A later build with arrows, before
direct pager rows (`298f75bbf15f`), took 1.509 ms median, p99 14.427 ms,
805 paints against 10,400. Paired directly against that build, D66 took
1.738 vs 1.622 ms median for j/k and 4.900 vs 4.789 for arrows. Its worst
samples reached 60.45 and 64.74 ms. Tail direction varies across runs.
The extra readiness probe costs a syscall on eligible single steps.
Input delivery still has one acknowledgement per byte.

**Rendering.** The [row driver](../../research/rows.rs) alternates the
two APIs inside the same build for eight pairs of 4,000 one-row reversals
on 34 printable lines and a status. A reused vector receives 380,301 bytes
per run. Median time per frame went from 2,906 ns for addressed output
to 2,132 ns for direct row boundaries. This isolates the paint and comparison
loop. The [model test](../../crates/qat-view/src/screen/regions.rs)
checks the resulting screen independently across 6,144 transitions,
including blank rows and fixed controls. At 80 rows the default image
holds 65 payloads of 239 bytes and fails before finishing 68. An abandoned
or failed deferred frame sends zero bytes. Both streaming paths can start
writing on overflow.

**R13 compatibility.** Three alternating rounds with the R13 inputs,
settings and device checks. Both builds recorded zero CPU, system calls
and context switches during idle samples, including the open pipe. Row
output remained 8,910 and 3,823 bytes. Median CPU in ms, summed across
owner and renderer, with ranges in parentheses, was as follows.

| Trace | R68 | D66 |
|---|---:|---:|
| Small Rust, 60 rows at 30 Hz | 10.70 (9.13–10.80) | 9.57 (9.35–10.31) |
| 68 MiB Rust, 60 rows at 30 Hz | 8.77 (8.51–9.52) | 8.85 (8.75–8.90) |
| Small Rust, 1,000 page moves | 125.35 (123.83–128.37) | 128.99 (118.14–187.24) |
| 68 MiB Rust, 1,000 page moves | 110.38 (109.69–125.66) | 108.77 (106.00–110.58) |

Small-file page wall median worsened from 156.19 to 236.18 ms. Large-file
page median was 114.49 and 109.69 ms. Median copy wall time over nine
samples was 15.64 and 15.55 ms. Idle small and large file footprint stayed
at 2.172 and 2.157 MiB. Pipe footprint was 3.11 and 2.11 MiB. The live
ring reservation is still 1 MiB in both. The small sample size and spread
preclude a general latency claim.

**Layout.** The [listener trace](../../kks-reader/src/render/cache_tests.rs)
compares a zero retention budget to 8 MiB on the same virtual clock.
After one cold paint, issue ten commands including a click, view motion,
help and height resize. For 8 and 1,024 blocks it counted 128 and 16,384
item builds with zero retention. Both warm counts fell to zero with
3,584 and 458,752 bytes of retained vector capacity. A single release run
on the larger input took 5.85 ms and 5.29 µs respectively into a sink.
Use the counts as the regression check. This excludes device, playback and
cold layout costs. An oversized layout can be rebuilt every call. Timing
and token lookups can still walk the document.

**Proof scope.** `just verus` and `just verified` cover the production
[viewport](../../crates/qat-view/src/viewport.rs) upper bound, anchor
lookup, location, page bottom and signed scroll. The ordered lookup
contracts assume nondecreasing starts. Each iteration leaves at most half
the previous search interval. These proofs do not establish correctness of
terminal I/O, layout construction, caching or the whole pager.

**Repeats and rejection case.** Run the same burst command five more
times and pool all 800 observations per input and binary. Use
`python3 -IB research/runtime.py --pages target/local/qat-first target/release/qat`
for twelve alternating page rounds. One-minute load ranged from 12.95
to 14.74. On the same two binaries the median j/k burst went from 3.885
to 2.602 ms (52,000 to 4,000 paints). CSI arrows went from 7.996 to
7.281 ms (52,000 to 9,659 paints). Single-key median went from 0.098 to
0.104 ms and p99 from 0.176 to 2.766 ms. All single-key samples over
0.45 ms came from one candidate session. Small and large page wall
medians went from 231.38 to 235.45 ms and 160.28 to 159.41 ms.
Candidate maxima reached 1,455 and 823 ms vs 294 and 221 ms. The
cause of these outliers is unresolved.

The [parked-rank test](../../tests/pager.py) failed on `e81fada3c56a`.
Jump to line 42, leave the first file, join its first two lines while
preserving size and mtime, return and jump to line 42 again. The new
bytes were visible but the cached jump still landed on the old row 42.
When releasing file pages, the pager now keeps an index only for the
current file. The correct target is the original row 43. This covers
return from eviction, with no guarantee of a snapshot during writes.

**Final check after the rank fix.** The corrected executable
`78e9a4aa2cde` is 767,328 bytes. `just release-pty` passed, including
the new rejection case and all three example hosts. The R68 sparse
driver again produced the same SHA-256 over all 63 screens. This was
the 8.5 GB synthetic sparse fixture with a 60 MiB line. No private
session file was used.

Against R68, the same burst command at load 10.70 gave the following
results over 160 trials per case. The 16-operand opening median was
3,504 → 2,528 KiB. First-status samples spanned 5.71–10.99 and
5.74–10.58 ms respectively.

| Input | Paints | Median ms | p95 ms | p99 ms | Worst ms | CPU ms |
|---|---:|---:|---:|---:|---:|---:|
| Single | 160 → 160 | 0.080 → 0.105 | 0.128 → 1.034 | 0.140 → 1.342 | 0.176 → 1.937 | 10.91 → 15.53 |
| j/k burst | 10,400 → 804 | 3.552 → 2.463 | 4.509 → 12.179 | 5.285 → 22.736 | 5.332 → 28.205 | 597.55 → 435.82 |
| CSI arrows | 10,400 → 1,940 | 7.595 → 6.985 | 10.706 → 88.473 | 61.287 → 122.603 | 102.987 → 138.576 | 1,266.03 → 1,264.55 |

Twelve final page rounds at load 11.68 gave median wall times of
217.77 → 186.86 ms for small files and 136.11 → 131.86 ms for large
ones. Median CPU times were 145.51 → 144.86 and 126.80 → 127.18 ms.
The robust result is fewer intermediate paints. Isolated key latency
and upper percentiles remain open. Before changing the input protocol,
measure queue readiness, key acknowledgement and the actual terminal
separately on an otherwise idle machine.

**Downstream check.** A separate Cargo workspace under
`target/local/consumer` used the four path dependencies plus
`lodestone-search`, with [the combined test](../../tests/primitives.rs)
as its only target. A fresh offline build passed the split search and
wide-character click test. `cargo tree --edges normal,build` listed five
leaves. The terminal examples use a development dependency on the view.
The package manifests still inherit shared workspace settings. This
checks use from another project with the checkout available, not copying
a source directory in isolation.

## Experiment R70

**What does the library extraction cost in the QAT executable?** On
2026-12-16 the final release added 64 bytes (0.0083%). A single file
cost about the same to display. The larger gains came from opening
several files and reading live input. Repeated file switches exposed
an allocation cost that single-file scrolling did not.

| Release | SHA-256 prefix | File bytes | KiB |
|---|---|---:|---:|
| Original at `cfb441b72436` | `43b364158b71` | 767,264 | 749.28 |
| First extraction, R68 | `8ac5cb26cfce` | 767,264 | 749.28 |
| Final with parked-rank fix, R69 | `78e9a4aa2cde` | 767,328 | 749.34 |

### Physical memory

All sizes below are **median MiB**. Footprint sums Darwin physical
footprint samples of the owner and renderer. Summed peaks add each
process's lifetime high water mark. Peaks can occur at different times
and shared pages can count twice. The copy test measures peak resident
set size (RSS) for one process. Do not use these sums as private memory
or multiply them by a proposed number of views in a shared host.

| Workload | Measure | Runs per build | Original | Extraction | Final |
|---|---|---:|---:|---:|---:|
| 32 KiB open | Summed peaks | 12 | 2.149 | 2.180 | 2.165 |
| 32 KiB after paging | Summed peaks | 12 | 2.165 | 2.196 | 2.180 |
| 4 GiB sparse open | Summed peaks | 12 | 2.141 | 2.172 | 2.157 |
| 4 GiB sparse after paging | Summed peaks | 12 | 2.165 | 2.188 | 2.172 |
| Small Rust idle | Footprint | 3 | 2.141 | 2.172 | 2.157 |
| Small Rust rows | Footprint | 3 | 2.141 | 2.172 | 2.172 |
| Small Rust pages | Footprint | 3 | 2.157 | 2.188 | 2.188 |
| 68 MiB Rust idle | Footprint | 3 | 2.157 | 2.157 | 2.172 |
| 68 MiB Rust rows | Footprint | 3 | 2.157 | 2.157 | 2.172 |
| 68 MiB Rust pages | Footprint | 3 | 2.172 | 2.188 | 2.188 |
| 1,300-byte pipe | Footprint | 3 | 3.110 | 3.125 | 2.110 |
| 68 MiB redirected copy | Peak RSS | 9 | 1.578 | 1.578 | 1.562 |
| 8 MiB forward, 64 B lines | Footprint | 4 | 2.211 | 2.219 | 2.211 |
| 8 MiB forward, 16 B lines | Footprint | 4 | 2.196 | 2.204 | 2.196 |
| 8 MiB reverse, 64 B lines | Footprint | 4 | 2.188 | 2.219 | 2.211 |
| 8 MiB reverse, 16 B lines | Footprint | 4 | 2.180 | 2.211 | 2.188 |
| 8 MiB hits, 64 B lines | Footprint | 4 | 2.204 | 2.219 | 2.204 |
| 8 MiB hits, 16 B lines | Footprint | 4 | 2.211 | 2.204 | 2.204 |
| 8 MiB jumps, 64 B lines | Footprint | 4 | 2.204 | 2.219 | 2.196 |
| 8 MiB jumps, 16 B lines | Footprint | 4 | 2.196 | 2.204 | 2.188 |
| CSV, 131,072 rows | Footprint | 4 | 2.149 | 2.157 | 2.094 |
| CSV, 8 MiB field | Footprint | 4 | 2.141 | 2.157 | 2.094 |
| 1 file, opened | Footprint | 6 | 2.141 | 2.165 | 2.141 |
| 4 files, opened | Footprint | 6 | 2.368 | 2.407 | 2.219 |
| 8 files, opened | Footprint | 6 | 2.719 | 2.750 | 2.313 |
| 16 files, opened | Footprint | 6 | 3.368 | 3.407 | 2.461 |
| Pipe after 4 KiB | Footprint | 6 | 3.094 | 3.110 | 2.102 |
| Pipe after 256 KiB | Footprint | 6 | 3.329 | 3.344 | 2.336 |
| Pipe after 512 KiB | Footprint | 6 | 3.579 | 3.594 | 2.586 |
| Pipe after 960 KiB | Footprint | 6 | 4.016 | 4.032 | 3.024 |
| 256 switches | Footprint | 3 | 3.438 | 3.469 | 2.766 |
| 4,096 switches | Footprint | 3 | 3.438 | 3.469 | 2.907 |
| 4,096 pages in one file | Footprint | 1 | 2.172 | 2.235 | 2.204 |
| 8.5 GB sparse | Summed peaks | 1 | 2.219 | 2.266 | 2.141 |

The 32 KiB and sparse 4 GiB files shared a 512-line Rust prefix. On the
final build, summed peaks after three page round trips differed by 8 KiB.
The historical [R23](interactive.md#experiment-r23) result was 2,212,344
bytes for both sizes. This run measured 2,286,072 and 2,277,880 bytes.
The older measurement predates the extraction baseline. The 8.5 GB
sparse file had a 60 MiB first line. All three releases returned the
same 63 screens as R68. This trace navigates across the sparse gap.
It does not parse an 8.5 GB transcript.

Idle CPU, system calls and context switches were zero in every R13
idle sample. For the 68 MiB Rust file after paging, the RSS sums were
3.547, 3.562 and 3.500 MiB respectively. The pipe retained its 1 MiB
ring capacity. The measured footprint advantage persisted as the
producer fed data in 4 KiB steps through 960 KiB.

### Rust heap requests

Only the original and final source snapshots were available to instrument.
Before inserting the R23 counters, each locked rebuild matched its
saved release byte for byte outside the Mach-O UUID and code signature.
The allocation probes counted successful Rust allocations and reallocations
across both processes between key samples. They exclude startup, native
library allocations and actions outside each trace.

| Trace | Original | Final |
|---|---:|---:|
| 32 row moves, 32 page moves, 16 gutter toggles | 0 | 0 |
| Open prompt, extend r to row, 32 CSV column moves | 0 | 0 |
| First search character, positive control | 5 calls, 112 B | 5 calls, 112 B |
| 4,096 page moves within one file | 0 | 0 |
| 4,096 switches between first and last files | 0 | 4,096 calls, 256 MiB cumulative |

For the last trace, the renderer requested one 64 KiB buffer per
switch. Its live Rust heap ended at the starting value in both builds.
The final release's physical footprint still rose during switching.
It ended 543 KiB below the original at the median, down from the
928 KiB opening advantage in the six-run file test. Before adopting
parking for frequent switches, compare a reusable buffer under the
same memory budget. Retest the parked-rank case and verify every
returned screen.

### Reproduction

Apple M5 Pro, Darwin 25.6.0 arm64, Python 3.14.10, rustc 1.100.1,
locked native release builds with fat LTO, one codegen unit and stripping.
Same 35 × 80 private PTY for memory traces, 35 × 70 for search.
Serial workloads, no cache flush. Initial one-minute load was 8.38 for
R13, 6.39 for R23 and 7.12 for switching. Reuse the three binaries
in the table order. All fixtures were generated in the worktree.

- Run `python3 -IB research/runtime.py target/local/qat-base target/local/qat-first target/release/qat`
  for idle, 60 row moves, 1,000 page moves, live input and copy. Use
  [residency.py](../../research/residency.py) for startup and Rust calls.
  The local R23 adapter rotates all six orders twice, copies Lodestone
  crates and the Ops Bench workspace member into probe builds, and checks
  CSV on both instrumented builds. Ordinary and instrumented runs are separate.
- Search and CSV rows reuse the same saved releases from the preceding
  [interactive](../../research/interactive.py) and [table](../../research/tables.py)
  trials. The search fixture's empty prompt check included the current
  shortcut hints. Both drivers validated expected content.
- For file scaling, use 1, 4, 8 and 16 separate 64 KiB files of 4,096
  numbered lines each. Check the opening page, jump to the end, then
  restore the exact first page. For switching, perform 2,048 consecutive
  G/g round trips, checking the last row and the whole first screen.
  For the single-file control, page down 2,048 times then back up through
  80,000 Rust lines. Validate every visible line and its styling.
- Run the [sparse trace](../../research/sparse.py) with process snapshots
  after each validated frame. The checksum must agree with R68.

## Experiment R71

**Can a jump to a parked file reuse the previous buffer?** On 2026-12-16
the [command test](../../src/pager/interaction/switches.rs) counted 32
allocation requests on 32 alternating G/g jumps before transfer and zero
after it. The initial draw is a positive control. The test counts Rust heap
requests on its own thread from key handling through drawing, including
the first switch. It uses short plain rows and a preallocated output vector.
It excludes the terminal owner, wider line growth and native allocations.
The [source test](../../crates/qat-source/src/pages.rs) checks pointer
identity, range invalidation, both pipe states and a truncated recipient.
The [PTY test](../../tests/pager.py) checks rank after an offscreen rewrite and rows spanning both files after a jump.

Run `just bench-switches` on macOS with ordinary terminal access. For this
comparison pass the original R70 executable and the pre-fix locked rebuild
as arguments, in that order. The recipe appends the working release. The
[driver](../../research/switches.py) rotates the order across three rounds
on 16 separate 64 KiB text files. Each round validates 2,048 G/g pairs
on a 35 × 80 PTY, checking all body rows on both ends, exit and restoration.
All nine runs emitted 3,299,328 bytes each across the switch frames.

| Release SHA-256 prefix | Open MiB | After 4,096 switches (MiB) | CPU ms | p50 µs | p99 µs |
|---|---:|---:|---:|---:|---:|
| Original `43b364158b71` | 3.407 | 3.469 | 259.24 | 71.75 | 118.54 |
| Park and allocate `f390587a5ce9` | 2.454 | 2.704 | 279.01 | 77.08 | 133.42 |
| Transfer `8640b41ba39c` | 2.454 | 2.501 | 274.62 | 76.08 | 125.71 |

Medians of three round statistics. Memory is summed Darwin physical
footprint of owner and renderer, sampled after opening and before quit.
CPU sums both processes. Latency includes the PTY and Python screen model.
The original and transfer p50 ranges overlap (68–103 and 71–80 µs).
A separate candidate-only run at load 9.73 produced p50s of 148–157 µs,
with a worst switch of 7.68 ms. All three rounds grew by 48 KiB from
opening to the final sample. No speed claim.

This trace measures memory and timing separately from the
short allocation guard. It does not measure allocations over 4,096 keys
or explain R69 arrow delays.

Darwin 25.6.0 arm64, rustc 1.100.1, Python 3.14.10, native locked releases,
working tree over `cfb441b72436`, no cache flush, initial one-minute load
24.95. The pre-fix rebuild matches R70 outside its Mach-O UUID and signature.
The transfer build is 767,328 bytes. Recheck across short operands where a
single screen needs multiple caches before extending the policy to scrolling.
