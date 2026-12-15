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

## Experiment R63

**Can an immediate reversal compare fewer decoded keys safely?** The
[scratch prototype](../../research/reversal.py) keeps one earlier key
start alongside the current occurrence. After Ctrl-N, Ctrl-P still
validates from byte zero through EOF. Only name comparisons use the
half-open interval between starts. A hit wins because every later
eligible start was considered. A miss schedules the original full
search on a fresh grant before offering to wrap. A detected generation
change also restores the original bounds. The experiment covers one
regular JSON operand. JSONL, filtered views, edits and wraps do not
take this shortcut.

Run `python3 -IB research/reversal.py` from the root. An optional commit
containing the F2 member search selects a clean archive instead of
overlaying working Rust sources. The historical comparison disables
both cached-head comparison and held-pair checking in both arms.
Narrowing replaces the scanner, which would otherwise remove held
checks only in the hint arm. The resident and rename trials keep both
checks when present.
2026-12-14, shared Darwin 25.6 arm64, rustc 1.100.1, Python 3.14.10.
Base `f32e086` plus concurrent changes including the F2 reader, Rust
source digest `4978ffeac6e99a47`. One serial offline locked debug
build (`bd45e73101010c38`). Drive the pager key dispatcher and search
grant through selection without drawing. Count bytes offered to the
validator, eligible names, lookups of UTF-16 query units, replay
checks and file fills separately. Fills include positioning the answer.
The extra start and fallback flag increased the observed sizes of
`Search` from 1,304 to 1,312 bytes and the key cursor from 1,208 to
1,216 bytes. These are type sizes in this build.

The reader has since learned to [compare its cached head](#comparing-the-head-during-validation).
The default and paired arms now switch that comparison off in the
scratch copy, for full and hint alike, so they still describe a reader
that trusts its page. Read them as a historical reconstruction on later
sources. A rerun at source digest `350027d080c84b68` (debug
`5d95aa3d15c20c4e`, exit 0) reproduced every counter in this
experiment. `Search` again measured 1,304 and 1,312 bytes. The key
cursor measured 1,224 bytes with and without the hint. Without the
switch the same command exits 1 at the first stale-page control,
because the full search no longer returns byte 9. The release pair
was not rebuilt. Its timings say nothing about the later reader.

On the [R58 late fixtures](interactive.md#warm-json-repeats), settle
`id`, then repeat the pair Ctrl-N, Ctrl-P twice. The final Ctrl-P always
selected the literal key at 1,048,553 after the escaped key at 1,048,563.

| Final Ctrl-P | Eligible names | Unit lookups | Validation bytes | Grants | Replay checks | Fill bytes |
|---|---:|---:|---:|---:|---:|---:|
| Empty, either | 1 | 2 | 1,048,577 | 17 | 18 | 1,081,369 |
| Nested, full | 91,460 | 132,109 | 1,048,577 | 17 | 18 | 1,081,369 |
| Nested, hint | 1 | 2 | 1,048,577 | 17 | 18 | 1,081,369 |

### A page can survive a complete scan

Select bytes 2, 9 and 16 of `{"id":0,"id":1,"id":2}` plus one space.
Change byte 10 to `x` before Ctrl-P. Preserve length and mtime, then
inject coincident inode change times at open and every check. Both
the full and restricted search returned stale byte 9 when the first
page remained cached. This held at 23 bytes and with trailing padding
to 65,537 bytes. Moving the padding before the object displaced that
page and both found the earlier key. Validating through EOF does not
establish that the validator saw fresh bytes.

Discarding the reader's cached page before the reversal gave the right
answer in all three placements. On the 65,537-byte early case a full
fresh scan used 2 grants, 3 checks and 131,073 fill bytes. The hint
missed, retried and reached byte 2 using 4 grants, 6 checks and
196,610 fill bytes. With a visible stamp change the original scan
resumed directly. Changing the byte after the final feed but before
publication required a second pass and published only byte 2.

Remove the literal predecessor in the nested fixture instead. A full
fresh miss used 17 grants, 18 checks and 1,048,577 fill bytes. The
hint used 34 grants, 36 checks and 2,097,154 fill bytes, increasing
unit lookups from 132,109 to 132,111. No name comparisons were saved.

Inserting a neighbour and corrupting the last byte separately produced
the new key and invalid JSON respectively. Removing the sole predecessor
offered wrap only after both passes. Escape after one 65,536-byte
grant published nothing. The escaped duplicate control visited
2, 9, 21, 9, 2 with just one hint. No snapshot guarantee follows for
overlapping writes or for other actions that retain cached pages.

### Paired caller

```sh
work=$(mktemp -d)
python3 -IB research/reversal.py --build "$work/pair"
python3 -IB research/reversal.py --measure "$work/pair" > "$work/pairs.jsonl"
```

Two offline release builds, one job at a time, native flags. The same
working snapshot (`c4a1c66efc8b59a1`, later than the counter build)
produced full `27b59d3f2a6e0e80` and hint `280bae307c73f90b`. Both
carry the R58 first-recovery signal. Neither has work counters or a
writer gate. Both passed the [D54 rewrite controls](interactive.md#reversing-after-a-rewrite)
and both invalid suffix placements with `--require-device`. A further
test selected `id` in a filtered JSONL view showing rows 1 and 3.
After Ctrl-N, changing `weep` on row 2 to `keep` admitted it without
changing any `id`. Ctrl-P reached row 2 at byte 35 in both releases.

At 10:39 UTC, alternate full and hint order over six paired rounds
per shape, 24 fresh sessions in all. Other project work was held.
One-minute host load was 18.96 at both ends. Use the [R58 warm
procedure](interactive.md#warm-json-repeats) after recovery, requiring
the escaped and literal highlights in order. Medians in ms, with
ranges for each key and the sum. CPU covers both keys together.

| Fixture | Ctrl-N | Ctrl-P | Frame sum | Owner CPU | Renderer CPU | Total CPU |
|---|---:|---:|---:|---:|---:|---:|
| Empty, full | 3.56 (2.89–9.36) | 3.47 (2.97–18.29) | 7.03 (5.87–27.64) | 0.27 | 5.90 | 6.19 |
| Empty, hint | 3.54 (2.92–4.96) | 3.31 (3.00–3.86) | 6.63 (6.10–8.82) | 0.25 | 5.70 | 5.95 |
| Nested, full | 4.17 (3.66–4.95) | 4.46 (3.88–5.17) | 8.74 (7.54–9.35) | 0.26 | 7.60 | 7.86 |
| Nested, hint | 4.77 (3.93–5.83) | 4.19 (3.79–8.38) | 8.95 (7.81–13.92) | 0.30 | 7.17 | 7.48 |

Subtract full from hint within each round. Nested Ctrl-P improved
in five of six pairs, median −0.30 ms (−0.63 to +4.01). Yet the
empty control, with no comparisons saved, gave −0.40 ms. Nested
frame sums changed by +0.30 ms (−0.99 to +5.34), total CPU by
−0.15 ms (−1.02 to +0.48), with lower CPU in three pairs. Every
pair of keys wrote 212 terminal bytes. Across all end samples the
two processes summed to 3,620,864–3,702,784 bytes RSS and
2,277,880–2,327,032 bytes footprint. No peak or allocation inference.

**Keep full search.** The comparison reduction failed to show a
consistent caller gain and the lost neighbour can double validation.
Reopen if the miss can stay within one pass and the caller beats
the empty control. Page freshness is a separate question.

### Resident-page control at the terminal

Run `python3 -IB research/reversal.py --resident` with ordinary PTY
access. Same host and tools, later working tree on `f32e086`, source
digest `7a3f42684d448e30`, serial offline debug probe
`f6394516e47535e9`. No reversal hint. Use the 23-byte document above
in monochrome. After `/ Ctrl-K id Ctrl-N Ctrl-N`, check exactly one
highlight at byte 16. Overwrite one byte in place, restore mtime and
require the real ctime to advance. Then press Ctrl-P. Each cell below
is a separate session. Only the last three rows mask ctime at open
and subsequent checks. This simulates a collision, with real file I/O.

| Policy | Byte 10 becomes `x` | Final space becomes `!` |
|---|---|---|
| Observe ctime | Revised row, highlight 2 | Invalid JSON, no highlight |
| Keep page | Old row, highlight 9 | Old row, highlight 9 |
| Discard page | Revised row, highlight 2 | Invalid JSON, **highlight 16 remains** |
| Compare and refresh page | Revised row, highlight 2 | Invalid JSON, no highlight |

With equal stamps [Pages](../../crates/qat-source/src/pages.rs)
keeps its generation and `prepare` can satisfy the entire scan
from the old page. Evicting the bytes alone leaves the generation
unchanged. [The pager](../../src/pager/interaction.rs) then retains
the prior selection on a diagnostic. Checking only the status would
miss that second failure.

The smallest repair tested compared the resident head against the
open descriptor when a new whole-document key scan started. It
replaced differing chunks and advanced the generation once before the
existing [replay checks](../../src/pager/search/job.rs). Equal bytes
left the generation alone. That probe used one 16 KiB scratch buffer
and up to four reads covering 64 KiB, **in addition** to the first
validation grant. The driver still applies it to sources that lack
the repair below.

### Comparing the head during validation

The reader now does this itself. A new whole-document key scan of a
regular strict JSON file notes the cached head once, at its first
grant. It reads those windows through a compared path in
[Pages](../../crates/qat-source/src/pages.rs). The comparison is the
validation read, inside the same 64 KiB grant. A differing window
replaces the cached bytes. The first one advances the generation
once, so the replay check restarts the scan and [D54](../decisions.md#2026-12-14--d54--refresh-the-displayed-selection)
clears the selection. JSONL, filtered views and pipes take the old
path. There is no reversal hint.

Rerun `--resident` on 2026-12-14 at source digest `350027d080c84b68`,
serial offline debug probe `01f9d39b84ba91d7`, exit 0. The scratch
copy now only masks ctime. The two middle rows break the repaired
reader on purpose: ignore the head, or drop it without comparing. The
last column rewrites byte 10 with the same `d`, which advances ctime
and changes no byte. Twelve separate sessions.

| Policy | Byte 10 becomes `x` | Final space becomes `!` | Byte 10 rewritten as `d` |
|---|---|---|---|
| Observe ctime | Revised row, highlight 2 | Invalid JSON, no highlight | Same row, highlight 9 |
| Keep page | Old row, highlight 9 | Old row, highlight 9 | Same row, highlight 9 |
| Discard page | Revised row, highlight 2 | Invalid JSON, **highlight 16 remains** | Same row, highlight 9 |
| Reader as built | Revised row, highlight 2 | Invalid JSON, no highlight | Same row, highlight 9 |

With an unchanged file each cached window below the head costs one
positioned read of that window into a fixed 16 KiB buffer and two
metadata checks. That is at most four reads and 64 KiB per scan start,
where the trusting reader read nothing. Grants do not change. A [unit
test](../../src/pager/search/job.rs) on 65,559 bytes settles the scan
in two grants whether or not the head differs, and a second scan of
equal bytes leaves the generation alone. A changed head adds one pass.
On the 23-byte document the counter build without the historical
switch (debug `fea150c7573c367a`) used 2 grants and 4 replay checks
and offered the 23 bytes twice. Trusting the page took 1 grant and 2
checks. These costs follow from the code and those counters. No time
or syscall measurements.

Only the head cached when the scan starts is compared. That is at
most the first 64 KiB, and only while the cached page starts the file.
Later bytes are read fresh and validated. They claim no generation.
Displaced pages, writes racing the scan and other readers of a cached
page are not covered. The cancellation, Escape, JSONL, wrap and suffix
controls of the default command now run with the comparison switched
off. They no longer exercise this path.

### Invalid JSON beyond the compared head

Pad the same object with spaces to 65,542 bytes and select the key at
16. Change the final space at 65,541 to `!`, with length, mtime and
the masked ctime all equal. The head compares equal, so the generation
stays. The scan then reads the tail fresh and reports invalid JSON.
At source digest `350027d080c84b68` (debug `f5dd5565a0fd2fa3`) the
reader as built, with only ctime masked, did this. Each line is
checked on the reconstructed screen in its own step.

| After the rewrite | Screen | Status |
|---|---|---|
| Ctrl-P in the open prompt | **Highlight 16 remains** | `invalid JSON` |
| Then Enter | **Highlight 16 remains** | `invalid JSON`, `byte 16`, `^K value` |
| Then Ctrl-K | **Value `2` at 20 selected** | |
| Accepted key, new draft `id`, Escape | **Highlight 16 restored** | `key match`, `byte 16`, `^K value` |

With the real ctime every one of these was already empty.

A key is only selected after its document validated through EOF.
Invalid JSON in that file therefore proves a rewrite, whatever the
stamps say. [The search](../../src/pager/search.rs) now reports that
for the file of the validated key, and marks a saved selection behind
an open draft. [The pager](../../src/pager/interaction.rs) treats
either as it treats a changed generation. It drops the selection and
cached line counts. Escape restores the position and keeps the query.
No extra read, stamp check or wakeup. The two flags grew `Search` by
8 bytes in the counter build, to 1,312 bytes, or 1,320 with the hint.
That build (debug `83deb2086d8624fd`, exit 0) otherwise repeated every
historical counter.

Rerun `--resident` at source digest `0bc723c8c09c37cc`, debug probe
`2fd5852511675dd4`, exit 0. All four rows above show no highlight.
Ctrl-K selects nothing. Escape leaves the idle status and a repeat
of the kept query reports invalid JSON again. In the first table the
discarded page no longer leaves highlight 16 on the diagnostic. These
controls keep their selection:

- rewriting the final space with a space keeps key 9, its value and a
  saved key 16 on Escape
- after the file is valid again, a new search selects key 2 and a
  following miss at the start keeps it, across a yielding grant
- an ordinary miss keeps key 2 and its value
- invalid JSON found in a second file keeps key 16 in the first, also
  when a draft meets it there before Escape.

Seven single changes to the repair each made the command exit 1:
ignoring the report in the grant or on Escape, never marking the
draft, refuting keys in any file, marking any draft, refuting on a
miss, and never clearing the report. Restoring the two reader files
to their earlier text reproduced the bold rows with the final driver
(debug `6f76145e1c724124`). The public search and JSONL suites passed
on an unpatched scratch build of the same sources (debug
`102a3ac588a1f759`, `--require-device`).

A rewrite beyond the compared head that leaves valid JSON is still
unseen when the stamps collide. The next scan answers from the fresh
bytes. Nothing releases an earlier selection, value or line count.
A text match is not a validated key and keeps its highlight beside
the diagnostic. JSONL and filtered views skip malformed records and
never take this path. Expanded values, tables and live input were not
driven here. No timings.

### Valid key renamed beyond the compared head

On 15 December a separate scratch probe at `5b0d71a` used the
[resident driver](../../research/reversal.py)'s production branch
on Darwin 25.6.0. Debug binary `0592a73e8315fb74`, source digest
`0bc723c8c09c37cc`, 80 × 5 PTY with the device precheck. The original
probe preceded the `--rename` assertions below.

Construct `b'{"a":0,'.ljust(65540) + b'"id":2} '`. Search for the key
`id` and wait for the highlight at 65,541 and the settled prompt.
At the edit point in each case write `x` at 65,542 and restore mtime.
Both versions validate. Only the probe's `compare` arm masks ctime.

| Edit point | Result with ctime masked |
|---|---|
| While the original prompt is open | Ctrl-P reported wrap and kept `ix` highlighted. After Enter, Ctrl-K selected `2` at 65,545. |
| After accepting the key and opening a second prompt | A draft search for `id` found no match. Escape restored `ix` as a key match at 65,541. Ctrl-K still reached `2`. |
| After expanding the value, using `{"z":2}` in place of `2` | After reversing with `[`, Ctrl-K returned to `ix` as a key match. |

With ctime visible the selection cleared. A fresh search on the edited
file missed. A backwards miss on an unchanged file kept the selection.
No ordinary filesystem stamp collision or concurrent rewrite was shown.

The first driver edited on a scanning frame and mistook intermediate
status rows for completed actions. The corrected run on the same binary
waited for the expected selection and direction-specific boundary.
The trace contains 86 settled observations across 14 foreground PTYs.
All exited 0 with empty stderr, restored settings and no process left
in the group.

### Rechecking a held member in one traversal

Run `python3 -IB research/reversal.py --rename --expect-fixed` from the
root with a controlling terminal. Fixed behaviour is the default.
For the historical failure use `--rename --expect-stale 5b0d71a`.
The first version selected its expectations by looking for a line of
Rust source. Removing the repair made the test accept the old failure.
The same broken binary failed under the new default.

On the 15 December working sources (digest `886c54f0afeb8f29`) the
17 foreground sessions passed. In the extra restoration case a draft
search for `z` moved away from the accepted line. After the rename,
Escape returned to the line now containing `"ix":2` without highlighting
it. Repeating found the next `id` key at 65,569, skipping an intervening
string value. The original query and key mode both mattered.

A scratch counter measured bytes entering the JSON grammar. On a
65,554-byte document, separate validators for zero, one and two held
members processed 65,554, 131,108 and 196,662 bytes respectively in two
grants each. The [shared observer](../../lodestone/crates/lodestone-json/src/keys.rs)
kept all three at 65,554. This counts parsing work at the grammar
boundary. It establishes neither equal CPU cost nor a speedup.
