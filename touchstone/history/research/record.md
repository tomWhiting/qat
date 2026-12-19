# 2026-12-19 · Automatic recording in Roost

This measures the Git-first reference. See the [subsequent comparison](preservation.md).

How long until someone can read the answer, and how long until all the
observed events are in Git? Does either time rise with history length?

## Reproduce

Use qat `21cfa401ac` with the working Touchstone changes. The [driver](record.py)
uses the release CLI, an isolated host, a local stdio Codex peer and disposable
histories under Roost's build directory. Run from qat.

```sh
(cd roost && cargo build --release --offline --locked -p roost)
python3 -IB touchstone/history/research/record.py
python3 -IB touchstone/history/research/record.py --indexed
```

macOS 26.6.2 arm64, Apple Git 2.50.1, Rust 1.100.1. Three warm turns per
cell, ordinary filesystem caches and concurrent development. No live
inference. The comparison uses 16 or 2,048 imported 256-byte messages,
one commit and one path reservation each. The host reopens before timing.
The off control uses the same peer and prompts without a repository.

**Visible** runs from CLI send through a ready poll and verifying the answer
with show. **Settled** includes a messages request, which drains the writer,
checks for editor changes and lists the latest originals. Off has no drain.
The peer acknowledges, echoes the prompt and sends a completed reply.
Verify the final tracked file count, recent contents and clean checkout
with Git. Setup and the independent checks are outside the timers.

## Results

Milliseconds, median (min–max). Host RSS is one post-turn sample in KiB.
It excludes subprocesses and does not measure peak memory.

| Messages | Release | Visible | Settled | RSS |
|---|---|---:|---:|---:|
| 16 | Before | 296 (290–298) | 944 (928–948) | 7,696 |
| 16 | After | 222 (184–232) | 621 (585–661) | 7,680 |
| 2,048 | Before | 249 (229–255) | 983 (974–992) | 7,744 |
| 2,048 | After | 232 (223–234) | 648 (628–763) | 7,664 |

The off medians were 17 / 16 ms before and 16 / 17 ms
afterwards. Settling took about one third less time at both sizes.
The spread is too large to infer a consistent improvement in time to
first visible answer. A durable send still delays the provider request.

The new release used 1,000 / 18,296 KiB on disk before seeding assignments.
Adding observation refs for every imported message in a separate 2,048
message run used 26,488 KiB, with 191 ms visible, 578 ms settled and
7,696 KiB host RSS. This extra run checks a fuller index. Its timing
cannot isolate the effect of those refs. In one idle second the host CPU
counter advanced by 0.00–0.01 s at displayed precision. This cannot
establish wakeup frequency.

After the turn measurements, import 16 or 1,025 assignment receipts.
Listing the latest 16 via the CLI took 15 (15–16) and 33 (33–34) ms.
The fuller index run took 32 (32–32) ms. Opening the oldest ID still
returned its original bytes. The previous all-branches lookup rejected
more than 1,024 names. The caller now requests one bounded page in a
single Git process. Git still sorts matching refs.

## Decision

Keep the isolated checkout and verified readback. [Crash and cost tests](../interruption.rs)
exercise staging and recovery and guard the Git process count for a page
and a missing indexed observation. Cache only an opened checkout per
slot, publish the lookup with the event and skip repeated checkout scans
between save boundaries. Older histories without the index marker use
a log search on misses. Back up all refs.

These are short local comparisons. Full-index copies, file checks, Git
startup and the serial writer remain costs. Revisit the publication path
before a wider rollout if durable-send delay is unacceptable. Measure
burst tails and queue pressure separately before making throughput claims.
The [terminal test](../../../roost/tests/touchstone.py) covers process loss
with a provider replay page. A reply killed before publication and absent
from that page cannot be recovered by Git.

The final release adds a locked one-byte marker on recorder open. A
repeat of `--indexed` measured 221 ms visible (195–227), 619 ms settled
(584–632), 34 ms per page, 7,792 KiB host RSS and 26,488 KiB on disk.
The host CPU counter stayed at 0.07 s over one idle second. The first
write and orderly drain are outside the warm timers. The terminal fixture
also forces 70 rapid completions into the 64-entry recorder, kills the
host and supplies only four on replay. The previous release silently
opened the partial history. The final release reports the interruption,
records it in Git and never resends the prompt.

Release SHA-256 in order

```text
15544d5964a4bed1f25e4064f68a1523300aa654bb5fc5e23e96b8508ff43a25
d577c99c07a0caeb6b95a39e2331fbcebcb8bdc378120096578378f0219cbe26
8f6fbefdb783867d3f990a614200eede42e67eeb0f48f654ce716a6f341dff81
```
