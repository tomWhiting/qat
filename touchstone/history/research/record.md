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

## Cold send and publication

2026-12-20. How much of a send or an answer waits for Git? On an Apple
M5 Pro, macOS 26.6.2 arm64, Apple Git 2.50.1, Rust 1.100.1, release
defaults, ordinary caches and concurrent development, run from Touchstone.

```sh
cargo build --release --offline --locked -p touchstone-tools
python3 -IB history/research/record.py --cold target/release/ts
python3 -IB history/research/record.py --cold --plain target/release/ts
```

The [offline peer](cold.py) starts a new stdio client on a packed history
with two real messages and 14 or 2,046 seeded 256-byte messages. Send ends
when the peer decodes the prompt. Answer starts at the peer's reply without
deltas and ends at the client's answer item. The driver checks every input
revision, role and body, then both new commits and checkout cleanliness.
It accepts several binaries and prints their digests.

One traced trial per size. Each cell gives ms and Git launches in parentheses.
The PATH counter adds overhead and includes concurrent writes.

| Build | 16 send | 16 answer | 2,048 send | 2,048 answer |
| --- | ---: | ---: | ---: | ---: |
| adbf3ef | 1,382 (106) | 327 (22) | 134,436 (10,330) | 348 (22) |
| Direct reader experiment | 61.7 (0) | 7.1 (0) | 183.5 (0) | 7.4 (0) |
| Batched context alone | 499 (19) | 10.1 (1) | 833 (18) | 19.7 (0) |
| Batched session and context | 135 (9) | 6.8 (0) | 238 (6) | 5.6 (1) |

An ordinary cold resume uses five foreground calls for configuration, refs,
creation pins, object verification and one cat-file pipe. Four prompt-side
commands started before receipt at 16 and one at 2,048. Another started
during the longer trial’s answer window. Including both
writes the count was 35 at either length. The [caller test](../../tools/tests/publication.py)
holds Git after five calls on cold resume and from the start on a continued
turn. Delivery and display must still finish before the test releases Git.
New checkout creation, recovery, replay, old unindexed histories and explicit
selection of assignment inputs are separate paths.

Untraced send times in ms, three paired runs. The original took 1,109 and
120,152 ms in a separate untraced run. The intermediate version still made
13 additional calls to open the checkout and find owner, system and route.

| Build | 16 | 2,048 |
| --- | --- | --- |
| Direct reader with publication gate | 53, 60, 61 | 190, 207, 205 |
| Batched session and context | 100, 101, 107 | 209, 326, 265 |

Median sends rose by 41 and 60 ms against the direct reader. The short
history shows a consistent startup cost. The longer one varied by run,
including one 119 ms gap. Answers took 5–10 ms, and shutdown including
both commits took 363–977 ms from send. Peak child RSS from wait4 was
11.2 and 24.2 MiB at most for the batch version, versus 11.2 and 14.1 MiB
direct. Rechecking the message commit, root, dated directories and blob
IDs separately on warm caches took 10–12 and 39–61 ms. Checking only the
root and blob let a substituted directory redirect the last reply to an
unrelated but valid blob. The regression now requires refusal before send.
Cold work and provider input still scale with
the bytes of history. The process count stays fixed.

The discarded reader implemented Git packs, deltas, inflation and object
hashing locally. The first zero-launch trial also mistook a successful pipe
write for provider receipt. Claude could still be draining startup events.
A FIFO fixed the ordering by delaying publication. Neither maintaining a
second Git reader nor holding a writer until a provider event was needed
for responsiveness. Keep Git's object checks and let publication run behind
the turn. Reconsider if cold startup dominates measured interactive use.

Release SHA-256 prefixes in traced order were `542072f6a2de`, `c8fd9e031c2c`,
`e9b89ba89f33` and `bdf1ce663be3`. The gated rebuild was `7135126e77f6`.
Only the chosen implementation is retained in source.

## Returning to a comment · 21 December 2026

A first implementation opened every comment and inspected each member. In a
[private two-turn check](comments.py) both answers read `answer to same`.
Select the final four bytes of the first, with zero or five extra comments on
those exact words in the second. Reopen through `ts --stdio`; assert just the
first binding is returned and no extra turn was sent. The two clients below
read the same repository. From `qat/touchstone` on macOS:

```sh
cargo build --release --offline --locked -p touchstone-tools
python3 -IB history/research/comments.py target/release/ts
```

The driver also accepts two executable paths in order. `qat` `0de533d` plus
working changes, macOS 26.6.2 arm64, Apple Git 2.50.1, Rust 1.100.1. A shell
wrapper counts Git invocations; `/usr/bin/time -l` reports peak RSS (not
aggregate memory). Elapsed includes process startup and instrumentation.
One observation per cell, ordinary caches and concurrent development, no
live inference. Release binaries identified by SHA-256 prefix:

| Lookup | Unrelated comments | Git invocations | Wall ms | Peak RSS bytes |
| --- | ---: | ---: | ---: | ---: |
| All comments `176cafaab326` | 0 | 21 | 221.7 | 7,094,272 |
| By source `feca31088a0b` | 0 | 22 | 237.2 | 7,094,272 |
| All comments `176cafaab326` | 5 | 41 | 506.4 | 7,159,808 |
| By source `feca31088a0b` | 5 | 22 | 264.3 | 7,094,272 |

A repeat after the custom-launcher change, with the same inputs and
instrumentation, gave the same counts (21/41 before, 22/22 after). With
five unrelated comments the control took 491.8 ms at 7,176,192 bytes and
`a8db538c8ab9` took 336.7 ms at 7,077,888 bytes. The invocation count is
the useful comparison, not a latency guarantee.

Spend one extra Git call on a range to exclude unrelated turns. Still verify
ordered source identities and ranges from the candidate commits. More than
32 passage events on the first message revert to paging all comments to
avoid losing an older result. This is not a constant-time claim: Git still
walks history, and neither a heavily annotated turn nor tail latency was
measured. The [continuation check](../../tools/tests/references.rs) covers
correctness with 33 newer passage events. Only the selected implementation
is retained in the source tree.

## Finding words after an edit · 21 December 2026

**Question.** Can a reader find words that occur only in the edited file
without opening every candidate, recording that edit or fetching all the
messages in the session? Exact selection lookup above is a separate operation.

[Driver](comments.py), same machine and checkout as the preceding measurement
(`0de533d` plus working changes, macOS 26.6.2 arm64, Apple Git 2.50.1,
Rust 1.100.1). From `qat/touchstone`:

```sh
cargo build --offline --locked --release -p touchstone-tools
python3 -IB history/research/comments.py --search target/release/ts
```

Alternatively pass a reference executable before the candidate. Both read
one disposable history. Two turns use the same wording; one comment on the
first answer has a changed working file containing `amber lantern`. Add
comments on the second answer up to one full page. Assert the same binding,
label and excerpt, without a third launcher call. Each call starts a fresh
worker. A shell wrapper counts Git invocations and adds to their cost.
`/usr/bin/time -l` reports peak RSS for the command, not aggregate memory
of all children. Ordinary caches, concurrent development. One repeat below;
release SHA-256 prefixes identify binaries, not reproducible build hashes.

| Reader | Comments | Git invocations | Wall ms | Peak RSS bytes |
| --- | ---: | ---: | ---: | ---: |
| Per member `13eddb8831b6` | 1 | 15 | 162.8 | 7,176,192 |
| Verified batch `7f01dc58eccb` | 1 | 15 | 172.3 | 7,290,880 |
| Per member | 6 | 75 | 779.0 | 7,307,264 |
| Verified batch | 6 | 15 | 166.6 | 7,356,416 |
| Per member | 32 | 387 | 4,023.0 | 7,454,720 |
| Verified batch | 32 | 15 | 190.9 | 7,503,872 |

The first comparison (`10f0062e5483` batch) also went from 387 to 15 on a
full page, 4,725.1 to 237.8 ms. One comment doesn't justify batching on
its own. No general memory saving or tail-latency claim. The old reader used
`description` for each binding and member, `read` for each original and
`matches` for working bytes. Only the selected implementation remains.
[Single-pin comparisons](../tests/history.rs) exercise duplicate IDs, edited
versions, invalid UTF-8 boundaries and a substituted object. Batches verify
at most 64 supplied IDs at a time. Extra members need more batches; ordinary
non-creation commits can use the single-pin path. Continuations may revisit
newer metadata to check the cursor belongs to this branch. No standing index,
working-copy watcher or implicit search on a keypress.

### After checking working-file identity

An independent review rejected the 15-process version. A cherry-picked
binding could be read by ID while an unrelated file occupied the same path
on this branch. A file removed from Git but left on disk also appeared in
lookup although `read-note` could not open it. Check each note's creation
and tracked path against the local tip in a batch, independently of verifying
the pinned bytes. Mark missing or ambiguous working files unavailable, not
absent matches. Also count actual comment bindings before paginating: a
plain Bind with description `Comment` is not a comment or a valid cursor.
An ordinary multi-file amend falls back to the named single-pin reads if its
diff doesn't describe one creation. The [public cases](../../tools/tests/references/search.rs)
exercise these distinctions and check that lookup does not commit drafts.

Repeat with the same driver after the checks, including the additional
Git calls. The earlier numbers above describe the experiment, not the
selected reader.

| Reader | Comments | Git invocations | Wall ms | Peak RSS bytes |
| --- | ---: | ---: | ---: | ---: |
| Per member `13eddb8831b6` | 1 | 15 | 181.5 | 7,159,808 |
| Checked batch `9a6046b6373c` | 1 | 18 | 224.1 | 7,258,112 |
| Per member | 6 | 75 | 1,044.7 | 7,356,416 |
| Checked batch | 6 | 18 | 232.0 | 7,405,568 |
| Per member | 32 | 387 | 4,073.4 | 7,421,952 |
| Checked batch | 32 | 18 | 241.8 | 7,618,560 |

Trade-off: three more calls for one comment, and slightly higher peak
memory in this run. Keep the identity checks. The rapid case is not a
reason to trust a path that has been deleted, reused or inherited elsewhere.

### Timed return across builds · 21 December 2026

Same host as above, private histories and offline launcher. Two manual
extensions of the [terminal regression](../../../roost/tests/touchstone_keep.py)
used actual elapsed time, not an adjusted system clock. Repeat the ordinary
cases from `qat` with `python3 -IB roost/tests/touchstone_keep.py touchstone/target/release/ts`
after building both release binaries. Do not add long sleeps to the suite.

- **Across worker releases.** With `ts --stdio` (`a8db538c8ab9`), put three
  comments on one four-byte selection and keep two edit revisions. At
  1,500 seconds send another turn and replace the first file externally.
  At 3,601 seconds use `9a6046b6373c` on that history. `find-comments`
  for `Where did` and `thyme` each found just the first binding, by original
  and working words respectively, without moving HEAD. `open` retained
  the original. `revise` refused the stale first revision but accepted the
  unrelated second one. `note-copy` kept the refused draft. Three distinct
  files matched exactly, including the external file's two trailing spaces
  and newline. Only the two explicit turns called the launcher.
- **Attached editor.** With intermediate binaries (`fbeb32b1b05c` Roost,
  `e2abc2067a43` worker), leave a note and chat draft open for 900 seconds,
  add another turn and an external edit, then wait 1,320 seconds. Both
  quiet intervals emitted zero PTY bytes. This measures neither CPU nor
  wakeups. Save refused, explicit copy retained the draft, the original
  and external text survived and the independent chat draft reappeared.
  This build predated the working-file preview. A separate short cold
  restart with Roost `d039a60363c0` and worker `9a6046b6373c` verified
  read-only preview, original, edit, discard and the Longhand label.

These are checks of retention and identity, not human recall. See the
[field notes](../../NOTES.md#21-december-2026--remembering-the-words-not-the-endpoints).

## Standalone notes and selection boundaries

22 December 2026, macOS arm64, `fe87295` plus working changes. From `qat`:

- `just check-touchstone`: [private request](../../tools/tests/references.rs)
  rejected `new-note` before implementation. Invalid, blank, oversized or
  selection-bearing requests leave the tip alone. Save and revise in fresh
  processes. Read the original by binding, the current contents via edit,
  and check the fake launcher saw only the initial turn. The
  [retry test](../../tools/tests/pipes.rs) compares the entire selected
  receipt before and after retry when both subjects resemble fields. The
  [storage test](../tests/history.rs) checks rejection before any publication.
- `just check-roost`: exercise the [editor](../../../roost/terminal/ui/note/safety.rs)
  while a drag is in flight and between bytes of a character. Recover the
  original via undo. Check the full label reaches the history filter rather
  than only the first word.
- Build and run [the private-terminal case](../../../roost/tests/touchstone_keep.py)
  with `python3 -IB roost/tests/touchstone_keep.py touchstone/target/release/ts`.
  Compare Git tips around discard, preserve an unrelated composer, save the
  highlighted word with a second line beginning `/new`, reopen after host
  replacement and compare both revision IDs through `longhand text`.
  The tests use synthetic providers and private files, not live inference.

## Reading a version and recovering a listing · 22 December 2026

Question: can the reader tell which bytes are pinned, on disk, or saved
as the editor baseline without a read accidentally becoming a write?
Dirty tree at `fe87295`, macOS 26.6.2 arm64. Private homes, no external
provider or installation. From `qat`:

```sh
just check-touchstone
just check-roost
python3 -IB roost/tests/touchstone_keep.py touchstone/target/release/ts
```

- [Standalone preview](../../tools/tests/references/search.rs) initially
  refused a real `new-note` binding with “Choose a whole local Markdown
  note or comment”. The same `read-note` now accepts this case. Repeated
  external changes, including trailing spaces and newlines, were visible
  without moving HEAD. An ordinary group, a message, a bare revision, a
  malformed single-member comment and a missing file stayed ineligible.
- [Two failure injections](../../tools/tests/references/interrupted.rs)
  let Git publish the document, then refused only the next `update-ref`
  (exit 73). The tip was the reported note, not the unpublished binding.
  A new worker reopened the original. Plain `keep REV` failed: it needs
  `REV:PATH`. `keep REV:PATH` and `longhand bind REV` each restored one
  listing in separate trials without changing the tree. Neither a later
  writer nor a changed working file displaced the pinned bytes. A stale
  `revise` failed. This is a refused update, not a power-loss test.
- The [release terminal](../../../roost/tests/touchstone_keep.py) failed
  after the focused tests passed. Even a 180-column terminal ended the
  diagnostic at “saved but not list”. The child helper turned the first
  line into a 64-scalar label. Keep the sanitized reference diagnostic
  within the existing first-KiB read instead. The same rejection through
  the real host now leaves typing intact. F4 and Ctrl-S don't resubmit;
  F5 copied the reported ID and an explicit bind listed the original.
  No diagnostic is adopted as a write base. A completely missing reply
  still requires independent inspection, not automatic recovery.
- [Editor safety cases](../../../roost/terminal/ui/note/safety.rs) include
  a stale footer click before repaint, wrapped selection, a pending save,
  conflict, an absent first baseline and the 128 KiB limit. The reader
  borrowed the existing buffers and preserved undo. This is not a
  whole-process peak-memory measurement. The release test also switched
  original → working file → original after replacing its private host.
- An independent review identified two transitions not covered by the
  first run. A press at the old preview's **Esc back** position cancelled
  the opening editor before its first paint. In a private PTY, F3 in the
  working preview launched the simulated dictation helper and reported
  “Dictated into slot 1”. Compare the current editor footer with the one
  actually painted before dispatching mouse input. Don't apply F3 or F4
  to hidden chat controls from private note previews. The normal chat
  controls and previously started jobs are separate from this guard.
