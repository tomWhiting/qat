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
source or JSONL claim. [R58](#experiment-r58) varies hit placement and
measures the release caller.

## Experiment R58

**Does replay warrant an index?** Compare edits in a strict JSON file
with repeats in a decoded CSV column. Keep validation, file-cache fills
and delivery to the screen separate. Use only generated files.

```sh
python3 -IB research/key_replay.py 3a32ee7 --columns
python3 -IB research/replay_frames.py "$before" --only json > "$work/json.jsonl"
```

2026-12-14, shared Darwin 25.6 arm64, rustc 1.100.1, Python 3.14.10.
Use a clean archive of `3a32ee7` for the baseline. Build each executable
with `cargo build --offline --locked --release -j1 --bin qat` and save
it outside the checkout. Repository native flags, no cache flush or
core pinning. One build or trial at a time. Other work on the host
was uncontrolled. SHA-256 prefixes for the baseline release,
[JSON counter build](../../research/key_replay.py) and [CSV counter
build](../../research/column_replay.py) were `3b1a4e98c4b0395a`,
`c15c686c19100c66` and `2660af2dd3748476`. The combined driver now
includes table navigation for CSV. The counters use debug code in a
temporary archive, with rendering and terminal delivery bypassed.

The [release driver](../../research/replay_frames.py) uses the ordinary
controlling device on a private 5 × 80 monochrome PTY. For each
action require a fresh prompt with the settled result and exact
highlighted spelling or an unhighlighted miss. The prompt alone
accepted the preceding hit on a late repeat in an early probe.
Report the median and range of sums of key-to-frame times per
session, in milliseconds. CPU sums owner and renderer time across
those actions. Exclude startup, positioning and quit. An observable
answer establishes neither idle time nor completed background work.

### JSON key placement

Keep the four [R57](#experiment-r57) actions. The early object keeps
all padding after it. The late object moves all but the final space
before it. Each action still offered the entire file to validation.
The invalid suffix and abandonment controls passed in both placements.
Four fresh release sessions per case. Fill counts cover bytes read by
`read_exact_at` inside the scan and during hit selection respectively.
They exclude drawing and say nothing about physical disk traffic.

| File bytes | Placement | Grants | Scan fills | Selection fills | Frame sum ms (range) | CPU ms |
|---:|---|---:|---:|---:|---:|---:|
| 65,537 | Early | 8 | 131,076 | 196,608 | 2.76 (2.26–3.66) | 1.97 |
| 65,537 | Late | 8 | 262,148 | 98,360 | 2.23 (1.98–2.31) | 2.08 |
| 131,073 | Early | 12 | 393,220 | 196,608 | 3.19 (3.04–3.63) | 2.91 |
| 131,073 | Late | 12 | 524,292 | 98,360 | 3.98 (3.30–4.40) | 3.20 |
| 1,048,577 | Early | 68 | 4,063,236 | 196,608 | 18.24 (16.24–22.04) | 14.86 |
| 1,048,577 | Late | 68 | 4,194,308 | 98,360 | 17.25 (16.96–17.59) | 15.94 |

An early hit brings the opening window back before the next query.
Counting selection alone would miss that saving. At 1 MiB the extra
reads for selection stayed flat while four validations grew to
4,194,308 bytes. Keep validation through EOF. Padding alone cannot
establish a win on ordinary objects or justify caching validity
across revisions. JSONL has a different commit boundary.

### Reverse CSV repeats

The first [D50](../decisions.md#2026-12-14--d50--reverse-column-replay)
trial changed only the pager's interaction, search, fields and table
modules relative to `3a32ee7`. SHA-256 prefixes for that diff, the counter
binary and the release were `1a89e4bac0d0ccb3`, `d7020b8a6d9a8378` and
`65cdfc05868a0412`. The [revision check](#changing-the-open-file)
below supersedes that build.

```sh
python3 -IB research/key_replay.py "$after_revision" --columns
python3 -IB research/replay_frames.py "$before" "$after" --only csv --rounds 6 > "$work/csv.jsonl"
```

The counter build opens the table, goes to the last record, moves
right and searches backwards with Ctrl-F in the `?` prompt. Search
for `z`, repeat Ctrl-P three times, then Ctrl-N. Check every source
span and logical row head against generated labels, with decoded
values checked by Python's CSV reader. Adjacent columns contain
distractors. A quoted LF defeats reverse scanning by physical line.
Counters report consumed scanner and matcher bytes, excluding setup.

| First Ctrl-P | Scanner bytes | Matcher bytes | Grants | Cache fill bytes |
|---|---:|---:|---:|---:|
| 45,124 short rows, from zero | 1,154,560 | 436,186 | 34 | 1,531,198 |
| Same, restart 1,126,376 | 28,184 | 10,550 | 1 | 0 |
| 33 long rows, from zero | 131,661 | 131,249 | 5 | 168,102 |
| Same, restart 115,203 | 16,458 | 16,404 | 1 | 0 |

Zero fills means the file cache already held the needed bytes.
The third Ctrl-P on long rows falls 14 bytes before the restart.
Both scans consumed 123,430 framing bytes and 123,045 matching bytes.
The restart cost an extra turn (five grants versus four). The forward
control on short rows consumed 76 and 32 bytes in both builds.

The release trial uses 16,384 fixed 64-byte rows, a decoy `@` in the
first column and four hits in the second. Same five actions with
`@` as the needle. Place hits in the final four rows, every quarter
from the end or in rows 2–5. Alternate build order for six pairs per
placement. Values below are baseline → candidate.

| Hits | Frame sum ms (range) | CPU ms | Terminal bytes |
|---|---:|---:|---:|
| End | 3.97 (3.85–4.28) → 0.37 (0.25–0.64) | 3.42 → 0.31 | 1,375 → 1,092 |
| Spread | 3.70 (3.50–3.97) → 2.69 (2.48–3.61) | 3.22 → 2.33 | 1,683 → 1,496 |
| Beginning | 1.78 (1.45–2.43) → 1.66 (1.50–1.86) | 1.56 → 1.43 | 1,765 → 1,765 |

The gain was clearest for adjacent hits. The spread case gained
mostly on the first search. The beginning case overlapped. Median
summed RSS ranged from 3,563,520 to 3,588,096 bytes and footprint
from 2,269,688 to 2,294,264 bytes across the six groups. These are
end samples, with no peak or allocation claim. Removing prefix
fallback in scratch gave `start` instead of byte 5 in
[`column_restart`](../../tests/table.py). Keep the single existing
restart and the fallback. No Linux timing.

### Changing the open file

**Can equal size and modification time license reuse?** Overwrite one
byte in place, restore the old mtime and require a different inode
change time. On the [table trace](../../tests/table.py), replacing
byte zero with an opening quote swallowed the rest of a 128 KiB file.
The original reverse scan reported a malformed row. D50 incorrectly
returned the last hit at 131,010. On a 4,644-byte nested JSON file,
both readers kept the first key after the final space became `!`.
At 133,236 bytes both rejected the same corruption. A fill displaced
the stale bytes only on the larger input.

[D52](../decisions.md#2026-12-14--d52--invalidate-structural-replay)
checks change time at the existing grant boundary. The regular-file
[key](../../tests/search.py), [filtered record](../../tests/records.py)
and column PTYs also check a renamed key, removal of a row delimiter,
an overwritten hit, chmod and replacement of a pathname. Searching
from the old start at 21 after replacing LF at 20 would admit a
fragment. Reframing skips the merged malformed row and finds byte
56 on physical line two. A chmod or rename leaves the open file usable.
A separate scratch control advanced mtime by one second and observed
renderer failure and status 1 on JSON and CSV as before.

```sh
python3 -IB research/key_replay.py "$after_revision" --rewrite
```

The driver pauses the real search after one pending grant. An external
writer changes the file before the next grant. Keep original bounds
and discard provisional hits. A scratch variant retained cursor state
while dropping cached bytes. It failed both cases.

| Paused action | One-byte change | Stale result | Fresh result |
|---|---|---|---|
| `id` after 65,536 of 65,537 JSON bytes | First `id` becomes `ix` | [2,4) | [12,19) |
| Reverse `z` after a local CSV miss, before scanning the prefix | Last selected field becomes `z` | [2,3) | [131010,131011) |

Repeat the six CSV pairs above with D50–52 together on `3a32ee7`.
SHA-256 prefixes for `git diff 3a32ee7 -- src/pager crates/qat-source`,
debug counters and release were `96e5d4ebd6dc43b2`, `aca64e1a7b886a4e`
and `11f0318beb5fc245`. Unchanged inputs retained the counts above.
Terminal byte medians were identical to the first comparison.
Summed RSS medians were 3,555,328–3,588,096 bytes and footprint
2,261,496–2,277,880 bytes.

| Hits | Frame sum ms (range), original → D50–52 | CPU ms |
|---|---:|---:|
| End | 3.87 (3.77–3.97) → 0.28 (0.27–0.49) | 3.35 → 0.26 |
| Spread | 3.46 (3.37–3.54) → 2.38 (2.30–2.43) | 3.01 → 2.07 |
| Beginning | 1.11 (1.07–1.14) → 1.05 (0.99–1.25) | 0.97 → 0.91 |

The prefix ranges still overlap. No timing during writes. A change
time can repeat, and an edit inside a grant can race publication.
Continue validating strict JSON through EOF on every query.

**Saved results.** The timed candidate still restored a stale match on
Escape. Accept `id` in `{"id":1}` followed by LF. In a fresh key prompt
type `i`, change the key to `ix` with restored mtime and type `d`.
That search correctly missed. Escape highlighted `ix` as the previous
`id` hit. The [bookmark regression](../../tests/search.py) passes on
release `18eb2c595e6d3255` (reader diff `541ff8d42101936c`) alongside
unchanged and permission-only controls. This last change was untimed.

### Final grant publication

Can a correct entry check still publish old data? The [writer
trial](../../research/publication.py) stops the real key search after
the last JSON offer, before it returns its answer. Type `i`, let it
settle, then append `d`. In the final grant of `id` change one byte
of the 65,537-byte document, restore mtime and require ctime to advance.
The writer and reader synchronise through pipes.

| Change | Entry check alone | [D53](../decisions.md#2026-12-14--d53--check-before-publication) |
|---|---|---|
| First key becomes `ix` | [2,4) | [12,19) |
| Final space becomes `!` | [2,4) | Invalid JSON |
| First of two `ix` keys becomes `id` | Miss | [2,4) |
| Missing closing brace supplied at EOF | Invalid JSON | [2,4) |

All four earlier traces failed the same check. Each corrected search
yielded, replayed exactly 65,537 bytes from zero in two more grants,
then published only the new answer. Across both edits that took 21
descriptor checks before selection (6 grant entries, 12 around fills,
3 publication checks). The [file growth test](../../src/pager/search/job.rs)
also pins the error path and absence of an exit check on pending work.

```sh
python3 -IB research/key_replay.py "$after_revision" --rewrite --publication
python3 -IB research/replay_frames.py "$before" "$after" --only json --rounds 4
```

Use a revision containing D53. To reproduce the entry-only control
in a scratch archive, reduce the body of `Replay::advance` to
`step(&mut self.scan, pages)`. Same host and build recipe as above.
The measured archives used `3a32ee7` with reader diffs
`541ff8d42101936c` → `431c94a833437b7c`. Debug counters
`4256d2fe82a17d00` → `9902babaa74cf399` preceded the test-only
addition. Releases `18eb2c595e6d3255` → `975b614da7e1ecef`.

On unchanged files the four settled actions added four checks,
independent of hit placement. Excluding two checks per cache fill,
the scan counted 4→8 calls at 65,536 bytes, 8→12 at 65,537 and
68→72 at 1,048,577. Abandoning the middle edit at 65,537 took
5→7 across five grants. Offers, fills and selection checks held.

| Bytes and placement | Frame sum ms (median and range), entry only → D53 | CPU ms |
|---|---:|---:|
| 65,537 early | 1.23 (1.16–1.65) → 1.19 (1.17–1.25) | 1.25 → 1.20 |
| 65,537 late | 1.32 (1.26–1.36) → 1.50 (1.33–1.71) | 1.32 → 1.45 |
| 131,073 early | 1.88 (1.87–1.89) → 1.99 (1.89–2.09) | 1.86 → 1.95 |
| 131,073 late | 2.03 (1.96–2.04) → 1.97 (1.83–1.99) | 2.05 → 2.00 |
| 1,048,577 early | 11.84 (11.36–11.92) → 11.84 (11.18–12.18) | 11.06 → 11.16 |
| 1,048,577 late | 12.24 (11.73–12.53) → 12.42 (12.07–12.88) | 11.75 → 11.86 |

Four alternating pairs per row on a shared host. Terminal byte medians
matched. Summed RSS medians were 3,612,672–3,645,440 bytes and footprint
2,253,304–2,294,264. The early 131,073-byte ranges narrowly separated
before rounding. These samples cannot isolate syscall latency. Keep the
check for correctness. The forced final-grant edits cover one regular
JSON operand, with no timing during writes. A repeated stamp or a later
write can still escape detection.

### Cancelling a retry

Can Escape interrupt repeated invalidation before a third scan? Run
`python3 -IB research/publication.py 563c0e2` from a checkout containing
the [driver](../../research/publication.py). It builds an instrumented
debug archive, offline with one job. Same R58 host, 2026-12-14, binary
`8c5767a1b32be008`. Use the ordinary terminal device on a private 5 × 80
PTY. A local socket holds each provisional answer. Release the second
only after the terminal owner confirms forwarding Escape to the renderer.

Pad `\n{"a":1,\n"x":2}` to 65,537 bytes. Accept key `a` at byte 3.
In fresh drafts of `x` and `m`, toggle owner write permission at both
publications. In a third draft of `x`, remove the closing brace after
the first hit and restore it after the parser reports invalid JSON.
Require changed ctime, unchanged size and mtime at each pause.

All three drafts consumed exactly two passes of two grants each. The
caller stayed pending throughout. Escape restored line two without
the old highlight or notice. Repainting could refill the cache. From
the blocking wait to the next prompt the trace recorded no grant,
descriptor check or fill. A fresh `x` hit byte 10 each time. Exit,
terminal restoration and process cleanup passed.

A scratch variant that rejected changes only at generation zero
flashed a highlight, a forward wrap hint or an invalid JSON diagnostic
before restoring the right screen. Check the whole terminal trace.
The miss offered wrap because the starting line was the second one.
The trial covers one regular file and two observed changes. It sets
no latency bound and does not establish progress under continual writes.

### Replaying a JSONL warning

A correct hit can carry a stale warning. The same driver and revision
above also run four JSONL trials. In the extended build
(`b27e2c17f29a5847`) all seven foreground PTYs passed. Pause after
finding key `x` in the second row of `!\n{"x":1}\n`, before the final
file check. For each edit keep length and mtime fixed and require a
changed ctime. All provisional and replayed hits were [4,5).

| First row | Earlier operand | Skipped malformed in preview and after Enter |
|---|---|---|
| `!` unchanged | None | Yes |
| `!` repaired to `0` | None | No |
| `0` broken to `!` | None | Yes |
| `!` repaired to `0` | `!\n` | Yes |

Carry the warning only from settled operands. A scratch variant that
merged `find.scan.skipped` on pending results in `Cursor::Lines` kept
the right hit but showed a stale warning on the repaired preview.
The checks cover forward key search on regular files, without a filter.
They establish neither a common snapshot across files nor a timing bound.
