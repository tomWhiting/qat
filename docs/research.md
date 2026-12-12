# Research · 2026-12-12

The first question is how little an interactive reader must know to answer
one request correctly. Measurements from other systems do not establish
performance here. The experiments below distinguish models from executable
measurements. Start with [R13](#experiment-r13) for the runtime baseline,
[R12](#experiment-r12) for reverse scrolling and [R10](#experiment-r10)
for streaming presentation.

## Separate answers that have different lower bounds

A seekable file can supply its last few LF-delimited lines by scanning
backwards until enough boundaries are found. One enormous line can still
force a full scan. Exact absolute line numbers require knowing the count
of earlier LFs. Change one unseen ordinary byte to LF and the visible suffix
is identical while every line number changes. Similarly, changing an unseen
opener can place the whole suffix inside a comment. A cold jump to the end
cannot promise exact numbers and lexical context at constant cost.

Treat these as independent facts. A missing absolute count need not delay
a byte-anchored view. Unknown lexical context prevents claiming a token
match. A CSV suffix might not even start at a record boundary.

### Competing indexes

For 1 GiB with one LF per 64 bytes, storing a 64-bit offset per LF costs
128 MiB. One 16-bit count per 32 KiB block costs 64 KiB. Even an all-LF block
fits. One 64-bit cumulative count per 256 blocks adds 1 KiB, excluding a
sentinel and bookkeeping. Binary search the cumulative counts, inspect up
to 256 block counts, then scan one block to locate the requested LF. Include
a nonempty unterminated tail once when counting lines. These costs assume
complete coverage. The table scales with file size and cannot be a fixed
working-memory guarantee.

Compare sequential replay, sparse restart points, that two-level table and
a tree of summaries under the **same byte cap**. Allocate pages on demand.
Eviction can lose acceleration. It cannot turn an unknown count into zero.
At exhaustion coarsen groups or replay. A rope's editable storage has little
value here. Its aggregation strategy may still earn its cost. Compare the
[Xi state cache](https://xi-editor.io/docs/rope_science_11.html) and
[viewport invalidation](https://xi-editor.io/docs/rope_science_12.html).

Start with positioned reads into owned buffers. A viewer that never writes
can still open files another process modifies. Require an explicit immutability
argument for a borrowed mapping, including truncation. See the
[file mapping safety discussion](https://docs.rs/memmap2/latest/memmap2/struct.MmapOptions.html#safety).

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

Run [the model](../research/framing.py) from the project root with assertions enabled.

```sh
python3 research/framing.py
```

## Experiment R2

**When does a pipe produce terminal output, and what state remains?**
[Private PTY harness](../research/terminal.py), Darwin 25.6.0 arm64, Python
3.14.10, less 668, [baseline](baseline.md) debug binary. To reproduce at
that source fingerprint run

```sh
target=$(mktemp -d)
cargo build --offline --locked --jobs 1 --target-dir "$target"
python3 research/terminal.py "$target/debug/kat"
```

One fresh 5×40 PTY per observation. The child reads a distinct pipe and
writes to its controlling terminal. The session leader remains alive for
readback. Withhold EOF after observing an empty input queue via FIONREAD.
Capture output for up to 500 ms or until the alternate screen, noncanonical
input and document text appear together. Then close the writer. Send q only
after interactive entry. This window measures observed progress. Zero bytes
is a finite observation and cannot establish indefinite blocking.

| Input held open | kat -l rust | kat --plain | less -FR |
|---|---|---|---|
| `fn a() {}` | Silent | Silent | Silent |
| Same plus LF | Silent | One line | Silent |
| Six complete lines | Silent | Six lines | Alternate screen with document text |

With EOF supplied immediately, less used the normal buffer for four complete
lines and switched buffers for five, six and five without the final LF.
Both kat modes stayed in the normal buffer. The design now trials H−1 as
the short-output threshold. This leaves room for a shell prompt. A wait for
EOF on every pipe would withhold useful output even after the reader has
already consumed it.

**Control.** Each less run left an immediate local-flag difference of
`0x20000000`. Turning off ICANON and restoring it in the session leader
with no reader reproduced precisely the same difference. Darwin calls this
[PENDIN](https://raw.githubusercontent.com/apple-oss-distributions/xnu/main/bsd/sys/termios.h).
The next canonical input line was read exactly and the complete attributes
then matched in all 22 trials, including the control. Both kat modes also
matched immediately. Retain both comparisons. Do not mask the bit globally
or inject test input into a real session.

Output bytes and termios are observable here. This probe cannot establish
screen appearance, application rendering latency, live quit before EOF,
job control, crash recovery or Linux behaviour. The parent retains a pipe
reader to observe consumption, so this setup cannot prove producer release.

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

Run [the model](../research/literal.py) from the project root with assertions enabled.

```sh
python3 research/literal.py
```

## Experiment R4

**How much text has to be scanned for a line jump?** For
[N1 and Q3](../SPEC.md), compare the byte distance from a valid restart to
each physical line start. Give each index the same maximum payload, total
length and line count. Reject any restart after its target or with the wrong
LF count. The independent reference enumerates starts directly from bytes.
An intentionally misplaced restart inside a line must fail that check.

Run [the model](../research/positions.py) with `python3 research/positions.py`.
Python 3.14.10, all starts in each 1 MiB fixture, one query per start,
nearest-rank p99. The script reports two caps, 256 and 4,096 bytes.
The table shows **p99 / maximum forward bytes** at the larger cap.

| Fixture | Replay from zero | Sample by line | Sample by byte | Grouped counts |
|---|---:|---:|---:|---:|
| 16,384 lines of 64 bytes | 1,038,080 / 1,048,512 | 1,984 / 1,984 | 2,025 / 2,045 | 637 / 643 |
| 8,192 LFs, a long run of text, 8,192 LFs | 1,048,412 / 1,048,575 | 31 / 1,032,223 | 2,025 / 2,045 | 637 / 643 |
| One long line and a one-byte unterminated tail | 1,048,575 / 1,048,575 | 0 / 0 | 1,535 / 1,535 | 485 / 485 |
| All LF | 1,038,090 / 1,048,575 | 2,027 / 2,047 | 2,012 / 2,045 | 637 / 643 |

The line table uses 64-bit byte offsets at a regular line stride. The byte
table uses 64-bit cumulative LF counts at a regular byte stride. A group
holds a 64-bit starting count and sixteen 16-bit block counts. At 4,096
bytes, 102 groups fit, yielding 1,632 blocks of at most 643 bytes. At 256
bytes, six groups fit and the maximum observed scan rises to 10,923 bytes.
For a given budget, reject this layout when a block can contain more LFs
than the counter represents.

**Result.** Equal line counts and equal file sizes can conceal radically
different tails. In the gap fixture the line table must cross the long run
for 31 targets, below one percent of all queries. Sampling by byte bounds
that work. With only two lines, one eight-byte offset answers both jumps
exactly. Neither result justifies a universal choice.

This is a distance model for complete indexes. It excludes construction,
lookup instructions, cache behaviour, allocator overhead, storage I/O and
lexical replay. The oracle and Python object storage are outside the modelled
payload. No implementation speed or physical memory claim follows.
[R6](#experiment-r6) covers first use and eviction.

## Experiment R5

**Can a reader skip bytes inside a nested comment without storing a table
for every depth?** [Rust block comments](https://doc.rust-lang.org/reference/comments.html)
can nest. Given a known open comment, treat each nonoverlapping opener as
+1 and closer as −1. For each possible incoming unmatched byte (none,
`/`, `*`), summarise a block by its outgoing unmatched byte, net change
and lowest prefix sum, including zero.

For adjoining blocks use the first output byte state to select the second
summary. If changes are x and y and minima are a and b, the combined change
is x+y and the minimum is min(a, x+b). For entry depth d > 0 the whole
block stays in the comment exactly when d plus that minimum stays positive.
Otherwise descend or replay to find the first exit and resume the actual
language rules there. For example, at depth one, `*//*` exits before a new
opener even though the net change is zero. A cut between `*` and `/` can
hide an exit if the pending byte is forgotten.

Run [the model](../research/comments.py) with `python3 research/comments.py`.
Python 3.14.10, every string of length zero through eight over slash, star
and x. Composition agreed with a direct summary at all 83,653 cuts including
empty sides. For all three incoming byte states and depths 1–5, all 147,615
skip decisions and continuing states agreed with an independent whole-string
tokenizer. Dropping the minimum produced 2,916 unsafe skips. Dropping the
pending byte at depth one changed 5,429 cut decisions. Eight additional
cases straddled an exit at depths 255, 256, 257 and 65,536.

The model uses exact integers. A native implementation needs checked depth
and signed range bounds. This establishes a candidate shortcut **inside an
already identified comment**. It cannot classify an unknown suffix, handle
strings in code or establish a complete Rust lexer. [R7](#experiment-r7)
counts qualifying blocks on ordinary source.

### A limit on streaming Markdown

For the [Markdown link recogniser](../src/markdown.rs), consider an opening
bracket and an arbitrarily long label over a and b. A later `](u)` makes a
link. A newline instead leaves the opener literal. Until the suffix arrives
the first character's final display is unknown. With B bits of total
retained state there are more possible labels of length B+1 than states.
Two prefixes must collide. Given the same completion, the reader cannot
reproduce both exact labels from that state alone.

This argument assumes no replay, external storage or readable output history.
It limits a proposed unfragmented parser, independent of the current carry
size. Keep literal progress, retained source and settled classifications
separate. A bounded reader can expose an incomplete answer honestly.

## Experiment R6

**What does an exact line jump cost before the index exists?** Run
[cold.py](../research/cold.py) with `python3 -B research/cold.py`.
Start each trace with length only. Charge LF counting in pieces of at most
4 KiB and the second scan to select a line inside the final piece. Reuse
only completed prefix counts and exact previously visited starts. An
independent enumeration supplies the queries and checks the answers. All
511 inputs of zero to eight bytes over x and LF also ran with three cache
splits, forward and backward, including the first unavailable line.

The following are total logical bytes scanned on R4 fixtures. The first
column has no index. The other columns have 256 bytes of modelled payload.
A regular byte grid needs eight bytes per rank. A recent start needs
sixteen for its ordinal and offset. The mixed case reserves two recent
slots and 28 ranks. Order is implicit in the model. Python overhead, index
lookups, wall time and rendering are excluded.

| Requests | Replay | Grid | Mixed | Recent only |
|---|---:|---:|---:|---:|
| Uniform, 32 alternating last and middle | 25,295,872 | 1,892,352 | 1,074,068 | 1,580,992 |
| Uniform, 37 scattered | 19,543,872 | 1,775,104 | 1,798,572 | 4,833,344 |
| Gap, 32 alternating | 17,039,344 | 1,770,480 | 1,064,247 | 1,064,959 |
| Gap, 37 scattered | 19,029,981 | 1,736,669 | 1,776,730 | 7,436,515 |

The mixed case evicted 34 starts on each scattered trace. The first cold
jump to ordinal 16,383 on uniform input cost 1,051,896 bytes with that
split. Finding just the last four LF lines backwards took 257 bytes there,
five in the gap case and the entire MiB on the two-line fixture. No line
total or syntax follows from a suffix scan. A cache accelerates revisits
without solving the cold prefix problem. No eviction policy won every trace.

## Experiment R7

**Is R5 worth computing eagerly?** Run [comment_corpus.py](../research/comment_corpus.py)
with `python3 -B research/comment_corpus.py` from the project root.
Requires cached, lockfile-verified proptest 1.12.0 and regex-syntax 0.8.12
source archives. The script reads the [baseline fixture](baseline.md) and checks the
original source digest before measuring. Across 133 files and 2,593,572 bytes, manual classification
identified 15 non-nested block comments among 41 opener spellings. All nine
local spellings were string content. Compare R5 with the labelled ends.

| Aligned block bytes | Whole blocks skippable / available | Bytes skipped in one full traversal | Eager state-byte steps |
|---:|---:|---:|---:|
| 256 | 55 / 10,067 | 14,080 | 7,731,456 |
| 1,024 | 8 / 2,471 | 8,192 | 7,590,912 |
| 4,096 | 0 / 575 | 0 | 7,065,600 |
| 16,384 | 0 / 121 | 0 | 5,947,392 |

The last column models three passes per full block for all pending-byte
states. Tails and metadata are excluded. This specific corpus gives no
reason to pay that cost at 4 KiB. It says little about generated source
with huge comments. The labels supply context, so this is an opportunity
count, not validation of a general Rust lexer.

## Experiment R8

**Which process can restore the terminal?** Run
[ownership.py](../research/ownership.py) with `python3 -B research/ownership.py`.
Five fresh private PTY sessions on Darwin 25.6.0 arm64, Python 3.14.10.
The observer checked process status, screen commands and terminal attributes.

- After a cooperative restore request the observer stopped the owner,
  verified the stop, changed echo and resized from 5×40 to 9×60. The resumed
  owner re-entered at height nine and restored the new settings on exit 0.
- Killing a detached renderer left a surviving owner that reaped it,
  emitted the leave command, restored attributes and exited 1.
- Killing the sole owner or killing the supervisor after reaping its worker
  left canonical mode off in both cases.
- Closing the output descriptor prevented the leave command. Restoration
  through the input descriptor still succeeded and the model exited 2.

The successful cases compared all settings after a canonical sentinel as
in R2. The stop request was simulated before a real stop. Actual signal
handlers, worker survival after owner loss, blocked writes, screen appearance,
Linux and the cost of process separation remain integration checks.

## Experiment R9

**Can a live prefix stay in scrollback without being published twice?**
Run [promotion.py](../research/promotion.py) with `python3 -B research/promotion.py`.
The model compares streaming, immediate paging and promotion over 1,686
arrival traces each. Seven ASCII fixtures include blank lines, a literal q,
wraps and unfinished tails. A producer requires a visible prefix before
continuing. Vary read cuts on both sides of that pause and change height
from five to two, five or seven at fixed width three. Cap the probe at
eight bytes to force exhaustion.

All three delivered the prefix. Streaming never offered navigation.
Immediate paging always took the screen. Promotion agreed with a separate
whole-prefix row counter in all traces. In 1,481 transitions, deliberately
restarting normal output at byte zero after a refused promotion duplicated
the prefix. Resume at the first unpublished byte only after verified
rollback. This models source order, not a PTY, Unicode width, hidden markup,
actual scheduling or post-entry history. Exercise those on the public path.

## Experiment R10

**What changed in the streaming path?** Compare the [baseline](baseline.md)
and the first numbered reader on Darwin arm64, Rust 1.100.1, one build job,
release profile and native CPU flags. Before Git history, identify the tested
candidate by its production input digest. Run from the workspace root.

```sh
LC_ALL=C shasum -a 256 Cargo.toml Cargo.lock rust-toolchain.toml clippy.toml justfile .cargo/config.toml .cargo/mutants.toml src/*.rs src/markdown/*.rs crates/*/Cargo.toml crates/*/src/*.rs | shasum -a 256
# 43979dafc9d4a4de23392ba310a2d9032f0842f7b972f501de4036f8a337b031
old=$(mktemp -d)
tar -xzf research/fixtures/kat-0.1.0.tar.gz -C "$old"
(cd "$old" && cargo build --offline --release --locked -j1)
cargo build --offline --release --locked -j1
for i in 1 2 3; do
    python3 -B research/render.py "$old/target/release/kat" target/release/qat
done
```

[Generator and comparison](../research/render.py) check output digests,
then alternate order over six pairs per run with stdout directed to the null
device. Report the range of the three process-time medians.
The copy and ordinary styled bytes matched. The giant Rust comment has an
independent expected colour run. The old executable failed that comparison.

| Workload | Median process ms, old → new | Median peak RSS bytes, old → new |
|---|---:|---:|
| Copy 5 MiB | 2.57–2.88 → 2.69–2.83 | 1,589,248 → 1,589,248 |
| Colour 262,144 short Rust lines | 68.24–69.96 → 70.22–73.12 | 1,622,016 → 1,605,632 |
| Colour one 8 MiB comment | 14.59–15.48 → 7.22–7.72 | 1,622,016 → 1,605,632 |

Shared machine and warm inputs. Short-line styling was 0.4–5.8% slower
within pairs of medians. Profile this path on an idle host before attributing
the difference. The last pair performs different lexical work. RSS includes shared pages. Neither allocation counts,
interactive latency nor the incremental cost of numbering was measured.

## Experiment R11

Does the terminal owner keep doing work while a static page is open?
On Darwin 25.6 arm64, build with `cargo build --release --locked`. Run
`python3 -IB research/idle.py target/release/qat` or pass both binaries
to the [probe](../research/idle.py) in order. In a private 5 × 80 PTY,
wait for the first frame of `src/main.rs`, sample the owner's task counters
across two seconds without input, then quit and check restoration.

| Release binary (SHA-256 prefix) | Unix calls | Context switches | Final resident bytes |
|---|---:|---:|---:|
| Concrete device, 50 ms timeout (`7d590391ce502681`) | 312 | 49 | 1,818,624 |
| Signal wakeup and configuration (`14b1e20a95c0d042`) | 0 | 0 | 1,818,624 |

One paired observation under sandboxed descriptor fallback. Counters cover
only the supervisor. Scheduling affects switch counts. The sample excludes
renderer work, kernel socket memory, startup cost and input latency.

## Experiment R12

Can reverse paging reproduce exact styled rows within 64 saved lexer states?
On Darwin 25.6 arm64 build with `cargo build --release --locked`. Run
`python3 -IB research/scroll.py target/release/qat` or pass multiple binaries
to the [probe](../research/scroll.py). In a 35 × 80 PTY jump into 105,000
Rust functions, then page down four times and back four times. Repeat five
times per starting line. Compare every row including SGR on each return.

| Policy and release SHA-256 prefix | Exact returns | Median µs at line 35 / 5,000 / 100,000 | Owner RSS (KiB) |
|---|---:|---:|---:|
| FIFO `14b1e20a95c0d042` | 0/15 | 64 / 59 / 60 | 1776 |
| Recent and widening grid `fbbba275c0374c86` | 15/15 | 114 / 145 / 397 | 1808 |
| Add local grid `f877d15f472d8ae6` | 15/15 | 113 / 106 / 118 | 1792–1808 |

One paired run. Times include keyboard delivery and Python frame collection
through status output, excluding the jump. The FIFO omits styling on return
and does less work. RSS samples exclude the renderer. The local grid reduces
repeated replay when the viewport exceeds recent capacity. The separate
[PTY suite](../tests/pager.py) covers off-screen openers, nested comments,
Markdown fences and raw strings.

## Experiment R13

**What does the installed reader cost at rest and under input?** The reference
is the 2026-12-12 release after [D10](decisions.md#2026-12-12--d10--syntax-on-reverse-navigation).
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

Run the [probe](../research/runtime.py) from the repository root on macOS.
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
- The [small input](../research/fixtures/r13-main.rs.gz) freezes the measured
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
  comes from `wait4`. Check the [CLI tests](../tests/cli.rs) separately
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

The [North Star review](design.md#north-star-review) prompted a separate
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
the same [PTY model](../tests/pager.py) for this comparison. Alternate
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

**Correctness.** The [frame tests](../crates/qat-view/src/screen.rs)
compare 4,096 screen pairs with a simple terminal model. The PTY oracle
rejects a stale tail and a scrolled status row. The [matcher tests](../crates/qat-search/src/tests.rs)
compare both directions against a scalar reference across every partition
of binary inputs through five bytes and patterns through four. The
[search PTY](../tests/search.py) exercises a sparse 1 GiB cancellation,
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
| Vector classification beats the simplest scan | Compare scalar Rust, compiler output, NEON intrinsics and only then assembly on identical inputs. Reject on tail overread, incorrect carry, or no repeatable end-to-end gain. [SIMD JSON scanning](https://arxiv.org/pdf/1902.08318) suggests a candidate stage for punctuation discovery. Validation remains necessary. |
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
