# Line counts and navigation

[Research index](../research.md) · [R15–R22 test conditions](interactive.md#navigation-search-and-table-experiments)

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

## Experiment R4

**How much text has to be scanned for a line jump?** For
[N1 and Q3](../../SPEC.md), compare the byte distance from a valid restart to
each physical line start. Give each index the same maximum payload, total
length and line count. Reject any restart after its target or with the wrong
LF count. The independent reference enumerates starts directly from bytes.
An intentionally misplaced restart inside a line must fail that check.

Run [the model](../../research/positions.py) with `python3 research/positions.py`.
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

## Experiment R6

**What does an exact line jump cost before the index exists?** Run
[cold.py](../../research/cold.py) with `python3 -B research/cold.py`.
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

## Experiment R15

[Rank driver](../../research/rank.rs), five medians on 1 MiB of 64-byte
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

Use the [4,088-byte paired grid](../../crates/qat-index/src/lib.rs). The
initial 256-byte spacing doubles at capacity. Widen 1,008 packed absolute
counts to 504 full words before 32-bit overflow. Cached line starts require
an exact ordinal. Equal counts alone can identify an interior point.

## Experiment R59

**Can the same reverse walk serve a counter and a reader?** The
[row iterator](../../src/pager/records/reverse.rs) examined each byte
below the last once. That did not bound the cache traffic. It asked
for a forward window at the row's last byte, then another below it.
Alternating the requests could displace the same bytes repeatedly.

```sh
python3 -IB research/reverse_fills.py 3a32ee7
python3 -IB research/reverse_fills.py "$after_revision"  # or --worktree
python3 -IB research/replay_frames.py "$before" "$after" --only jsonl --rounds 6 > "$work/rows.jsonl"
```

The [driver](../../research/reverse_fills.py) compiles the actual
source cache and row iterator with rustc 1.100.1, edition 2024,
debug, adding a counter after successful `read_exact_at`. Compare
all row spans to an independent forward LF split in reverse order.
Charge exactly file length minus one regardless of read order.
Source SHA-256 prefixes after the change were `a2d98e9f8bceafd7`
for pages and `53ff7208f65eaf8c` for the iterator.

Use 6,240 short rows (131,045 bytes, no final LF) and six mixed
rows (123,394 bytes including final LF, five longer than a window).
After each row, consume nothing, read forwards from its start, or
inspect the last byte then read forwards as in filter evaluation.
Each cell gives **cache fills** in that order. File reads are
separate from the number of charged bytes and from physical disk I/O.

| Rows | Grant | Before | After |
|---|---:|---|---|
| Short | 4,096 | 392 / 6 / 6 | 3 / 3 / 5 |
| Short | 16,384 | 3,121 / 8 / 8 | 3 / 3 / 5 |
| Mixed | 4,096 | 4 / 5 / 7 | 3 / 3 / 6 |
| Mixed | 16,384 | 3 / 7 / 11 | 3 / 3 / 6 |

At 16 KiB the short count fell from 159,698,345 to 180,225 file
bytes. The mixed count with the same number of fills **increased**
from 131,073 to 180,225 bytes. In the last-byte-first order mixed
reads fell from 519,378 to 358,304 bytes. A centred refill requiring
a complete preceding window took seven fills in the short count.
Serving the remaining cached suffix first and leaving a full forward
window above a new cut handled both orders. Halving that headroom
caused 2,338 fills on short rows with forward reads and broke the
[descent test](../../crates/qat-source/src/pages.rs) at the thirteenth
load in a scratch variant.

**Release check.** Use the [R58](interactive.md#experiment-r58)
host, build flags, foreground PTY and completion rule. Compare
the R58 reader (`65cdfc05868a0412`) against the same tree with
the new reverse window (`808bebdf9a928b69`). Six alternating pairs.
Start at `G`, open `?` and Ctrl-K, then time `@` to its highlighted
key in the first record. The intervening 512 KiB of JSONL contains
`@` only in values.

| Record bytes | Median frame ms (range), before → after | Median CPU ms | Terminal bytes |
|---:|---|---|---|
| 32 | 2.63 (2.45–2.82) → 2.32 (2.19–2.49) | 2.18 → 1.94 | 92 both |
| 32,768 | 1.37 (1.23–1.80) → 1.31 (1.19–1.79) | 1.29 → 1.25 | 349 both |

End samples of summed RSS medians ranged from 3,604,480 to
3,653,632 bytes and footprint from 2,294,264 to 2,327,032 bytes.
No peak or allocation inference. The large fill reduction concerns
a count-only caller. The actual reader already consumed the rows.
The long-row timings overlap. [D51](../decisions.md#2026-12-14--d51--backward-source-windows)
keeps the common walk.

With [D52](interactive.md#changing-the-open-file) included, the same
fill counts held (pages `54d479c3cf2898ac`). Six more alternating pairs
against the same D50 executable gave 2.70 (2.61–3.07) → 2.47 (2.21–2.72)
ms for short rows and 1.26 (1.19–1.38) → 1.34 (1.16–1.42) ms for long
ones. Median CPU changed from 2.24 to 2.07 and 1.20 to 1.27 ms. Both
frame ranges overlap. Terminal byte counts held. RSS medians were
3,596,288–3,653,632 bytes and footprint 2,286,072–2,327,032 bytes.
