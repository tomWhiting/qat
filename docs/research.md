# Research · 2026-12-12

The first question is how little an interactive reader must know to answer
one request correctly. Measurements from other systems do not establish
performance here. The experiments below distinguish models from executable
measurements. Start with [R13](#experiment-r13) for the runtime baseline,
[R12](#experiment-r12) for reverse scrolling and [R10](#experiment-r10)
for streaming presentation. [R20](#experiment-r20) covers interactive
search and jumps. [R22](#experiment-r22) covers tables. [R23](#experiment-r23)
measures startup, footprint and allocation requests. [R24](#experiment-r24)
covers pinned tables. [R25](#experiment-r25) tests extreme JSONL inputs.
[R26](#experiment-r26) separates projection, counting and validation.
[R27](#experiment-r27) compares NEON and assembly for fixed assertions.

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

## Experiment R15

[Rank driver](../research/rank.rs), five medians on 1 MiB of 64-byte
lines. Times in µs per trace include checking the answers. Each query
trace starts with the prefix indexed and the two recent slots empty.

| Strategy | Build | 37 byte ranks | 37 line starts | 32 alternating line starts |
|---|---:|---:|---:|---:|
| Scalar replay | 0 | 2252 | 9230 | 11910 |
| Blocked replay | 0 | 158 | 437 | 561 |
| Sparse blocked | 12.79 | 1.17 | 3.96 | 4.00 |
| Grouped | 20.04 | 0.63 | 4.67 | 4.33 |
| Paired | 15.63 | 0.75 | 3.75 | 3.42 |
| Paired + two exact starts | 15.63 | 0.75 | 3.71 | 0.42 |

On 8 MiB, three repetitions gave 15.83, 9.58 and 8.08 µs for 37 line
starts with sparse, grouped and paired plus recent. Worst logical replay
was 32,704, 16,320 and 16,320 bytes respectively. Two recent starts cut
alternating replay from 523,264 to 32,704 bytes. Physical reads can include
lookahead. Scalar replay won on nine bytes. Dense LF, long gaps and the
unterminated case agreed with the reference. Large offsets use synthetic
prefixes. Changing the binary search from strict to inclusive failed the
equal-rank long-line case.

Use the [4,088-byte paired grid](../crates/qat-index/src/lib.rs). The
initial 256-byte spacing doubles at capacity. Widen 1,008 packed absolute
counts to 504 full words before 32-bit overflow. Cached line starts require
an exact ordinal. Equal counts alone can identify an interior point.

## Experiment R16

[Edit driver](../research/refine.rs), 512 KiB, seven alternating pairs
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
[336 bytes](../crates/qat-search/src/evidence.rs). Discard on scope change.
A longer query cannot establish a miss for a shorter one. Resuming at the
forward byte cursor lost a match at zero after one byte of a two-byte
query. The [oracle](../crates/qat-search/src/evidence/tests.rs) caught
that mutation. Eight forward misses took a median 2.741 → 0.333 ms,
reverse 2.690 → 0.320 ms. Immediate reverse hits cost 279 → 400 ns per
trace. Queries beyond 32 bytes resume full scans. This threshold costs
reuse only. Keep the ordinary scan for rolling sources.

## Experiment R17

[Record driver](../research/records.rs). For each dialect, 19,531 inputs,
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

[Classification driver and commands](../research/classify.rs). Warm,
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
[safe models](../research/classify/model.rs), including the 64-bit packed
word from four arbitrary u16 masks. Reduction used unwind 9 and had one
unreachable check. Intrinsics, registers, loads and assembly remain outside
that proof.

## Experiment R19

Initial filter SHA-256 prefix `01413d8d`, before separating the work budget
and measuring endpoint loads in tests. [Matcher driver and commands](../research/matcher.rs). Two invocations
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

## Experiment R20

[Interactive driver](../research/interactive.py), release builds against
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

Repeat the [R13 protocol](#reproduce-r13) with the same pair. In three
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

## Experiment R21

[Mask substitutions and commands](../research/punctuation.rs). Does the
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

[Table driver](../research/tables.py). Does retaining visible spans save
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

## Experiment R23

Does opening a large file impose a startup or memory cost before the first
action? Does navigation allocate after the first frame? Compare the R20
baseline with the installed release on the same Apple host. The [driver](../research/residency.py)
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
[allocation probe](../research/allocations.rs) and [R19 counters](../research/matcher/heap.rs).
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
The [cancellation case](../tests/pager.py) caught publication of a numbered
jump destination to the next key before lexical replay settled. A [multiline cell](../tests/table.py)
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

Run `cargo mutants -p qat-index -p qat-table -p qat-search -j 2` for the
three affected libraries. The first run had 30 misses and 16 timeouts.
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
remain unverified. See the [Linux workflow](../.github/workflows/linux.yml).

## Experiment R24

Compare default table presentation with `4d86558` on the R13 machine
on 2026-12-13. Save that release as `$before`. Run
`python3 -IB research/runtime.py "$before" target/release/qat` and
`python3 -IB research/tables.py "$before" target/release/qat`.
SHA-256 prefixes `2b15effcf7aa` and `882dff1bb5c3`. The latter includes
automatic detection, the first-row rule, padded separators and pinned
labels. Both use the explicit dialect in the table trace.

- [R13](#experiment-r13), three alternating pairs. All samples with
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
  three suites with ordinary device access. The [table test](../tests/table.py)
  rejected the previous source-first display. A six-row terminal,
  single-cell resize, extension overrides, quoted multiline heading,
  100,000-byte header continuation and live eviction exercise position
  preservation. The [Linux run for 4d86558](https://github.com/tomWhiting/qat/actions/runs/49008485639)
  passed both native architectures, superseding the earlier cross-link-only
  evidence for that revision.

## Experiment R25

Can a jump to the last screen of JSON Lines skip all earlier records?
The [public PTY driver](../research/jsonl.py) compares the release from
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

The [PTY regression](../tests/pager.py) rejected provisional plain output
after an unmatched comment opener. A separate ordinary JSON control
requires the multiline comment style. The [continuation test](../src/pager/syntax.rs)
checks a string split over 16 windows after 40,000 earlier records,
including interruption by a different seek. [Fragment tests](../src/highlight.rs)
vary cut sizes. These checks cover highlighting, not structural validity.

### Release comparison

Repeat R24 with the same pre-table-styling comparator (`4d86558`) and
`20e17ad0a8f1`. On the 68 MiB Rust input at 30 rows/s, three paired runs
gave 0.512% → 0.594% of one core, 2.125 → 2.125 MiB combined footprint
and 3.234 → 3.266 MiB RSS. The [original R13](#experiment-r13) measured
1.33%, 2.08 MiB and 3.13 MiB separately. Both current binaries showed
one owner thread and one renderer thread and zero median idle CPU.
The open pipe had 3.079 MiB footprint in both. Median terminal bytes
per row key remained 148.5 and 63.7. On the CSV traces the new build
used 187 and 192 bytes per horizontal move, matching R24.

Unpaced CPU ms per 1,000 pages rose 139.27 → 174.38 on the small file
and 108.61 → 129.70 on the large one in the three-run sample. Repeat the
[R20](#experiment-r20) isolated `--pages` comparison. Over 12 pairs the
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
and a 35 × 80 private PTY. The [driver](../research/records.py) reads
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

**Cache placement.** The [raw window test](../crates/qat-source/src/pages.rs)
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

**Full pass.** Run the [standalone grammar driver](../research/validate.rs)
on the same input. This visits every value and discards emitted spans.
It excludes key alignment, rendering and value materialisation.

```sh
work=$(mktemp -d)
rustc --edition 2024 -O -C target-cpu=native --crate-type rlib --crate-name qat_json crates/qat-json/src/lib.rs --out-dir "$work"
rustc --edition 2024 -O -C target-cpu=native -C lto=fat --extern qat_json="$work/libqat_json.rlib" research/validate.rs -o "$work/validate"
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
[Split tests](../crates/qat-json/src/tests.rs) caught an excluded closing
bracket. [Terminal tests](../tests/records.py) caught old keys permanently
exhausting the schema. Compare valid and damaged samples with strict UTF-8
decoding followed by the Python JSON reader. The [differential
driver](../research/json_oracle.py) classified 5,247 valid and 60,293
invalid inputs identically. Cases include prefixes, deletions and
single-byte insertions and replacements excluding LF on four seeds.
Compare acceptance independently in each group. Include source return, escaped
duplicate names, live history eviction and a late syntax error. On macOS
`just check` ran 247 tests with no skips. `just release-pty` passed all four
suites. The installed binary passed the JSONL suite. All 11 existing Kani
harnesses and five Verus checks passed within their [existing scope](#verification-scope).
They do not verify the new grammar. No mutation run for this change.

Both GNU/Linux targets passed all-target workspace compilation checks
and release cross-linking with rustc 1.100.1. The local Zig 0.17.1 driver
rejected the Cortex-A53 erratum flag. Use Rust LLD with the original
target flags and Zig's glibc 2.17 startup objects and libraries for both
architectures. Native Linux execution remains unverified for this build.

## Experiment R27

Can a fixed assertion pair cheaply reject candidate starts? For
`(?<=id=)[0-9]{4}(?=;)`, compare a scalar eight-byte window with a NEON
mask for two punctuation positions followed by identical scalar
verification. Emit the start of the four digits. A 23-byte input covers
16 candidate starts. Test every tail length from zero through 64 at
48 start positions. Compare all offsets with the scalar reference before
timing. The [standalone experiment](../research/assertions.rs) has no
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

## Transferable engineering lessons

For each proposal record the observable answer, cheapest reference,
counterexample, caller measurement, decision and condition for reopening.
Use the same tests against the replacement and the current implementation.

| Question | Falsifier and evidence | Transfer rule |
|---|---|---|
| Can work be skipped? | A distant LF changes an absolute number without changing the last record. A quoted CSV newline defeats a JSONL restart. [R25](#experiment-r25), [R26](#experiment-r26) | Name the fact needed for each answer. Publish independent results separately. Require a verified restart for context-dependent work. |
| Can a parser feed multiple hosts? | Valid fields before trailing garbage must disappear. A duplicate key, decimal spelling or escape can be lost in a map. [Record tests](../tests/records.py) | Keep byte identity, committed values and host policy separate. Differential tests must check errors, output order and cancellation as well as successful values. |
| Which layer should change? | A fast count still reread most of its input. [R26](#experiment-r26) | Count requested and transferred bytes at the caller. Try eliminating redundant work before accelerating a loop. |
| Should a CPU-specific path ship? | Dense candidates change the gain. Intrinsics match assembly here. [R21](#experiment-r21), [R27](#experiment-r27) | Test sparse, dense, adversarial and short inputs. Require equal outputs on every seam, a portable fallback and a repeatable caller win. |
| Can a result be reused? | Eviction invalidates an otherwise correct source span. An undecided suffix can change a negative assertion. [Session](session.md#implementation-status) | Carry input identity, validity interval and completion state. Test expiry, replacement, short reads and interruption at the public boundary. |

Apply these criteria to the [query library experiments](design.md#query-library-experiments).

## Next comparisons

| Hypothesis | Comparator and rejection condition |
|---|---|
| Terminal writes account for much of the supervisor cost | Profile [R14](#experiment-r14) by operation. Isolate row preparation, frame indexing and delivery on varied pages. Reject lost typeahead, delayed cancellation, changed frames or impaired restoration. |
| Block summaries improve random access | Compare against replay under the same budget, cold and warm. Reject on any divergent position, token or error. Record bytes read, rescanned and retained, including after eviction. |
| Long runs can justify vector classification | [R21](#experiment-r21) rejected unconditional and delayed CSV masks. Require a win on ordinary records and wide fields, with no tail overreads or incorrect quoting. [SIMD JSON scanning](https://arxiv.org/pdf/1902.08318) suggests a candidate stage for punctuation discovery. Validation remains necessary. |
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
