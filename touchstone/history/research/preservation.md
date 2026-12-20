# 2026-12-19 · What must happen before a prompt leaves?

**Historical comparison.** [D87](../../../docs/decisions.md) retired this
design. The figures and commands below describe D86. The current client
writes Markdown automatically and commits asynchronously. The current
`--growth` check waits for queued commits and inspects all replies.

The host needs the exact bytes and their owner. It can choose a filename,
copy a Git index, create a checkout and prepare an editable version later.
We tested the distinction by withholding the original from the next resume
page, holding the Git index lock, and removing the recording itself.

## Competing costs

A small [storage probe](publication.py) compares nine warm 4 KiB writes.
Apple Git runs one persistent bare fast-import with `core.fsync=all`,
checkpoint and progress per record. Check each reachable body with
`git show` outside the timer. File publication syncs a new file, renames
it and syncs its directory. Append syncs an already open file.

| Storage operation | Minimum ms | Median ms | Maximum ms |
| --- | ---: | ---: | ---: |
| Importer checkpoint | 4.621 | 5.415 | 23.639 |
| File publication | 0.170 | 0.194 | 0.219 |
| File append | 0.039 | 0.058 | 0.078 |

These test different guarantees. Python fsync and Rust sync_all can issue
different operations on macOS. Import progress alone cannot establish
verified publication, exclusion of another writer or power-loss survival.
One file per event avoids framing but adds names to allocate, order, enumerate
and publish durably. A persistent importer still requires recovery for
unpublished work and produces packs at checkpoints. Retain an ordered file
per conversation with a locked writer, framed bytes and a synced prefix.

## Reproduction

Run from qat on macOS. The comparison used the uncommitted implementation
on `21cfa401ac`, Apple Git 2.50.1, Rust 1.100.1, macOS 26.6.2 arm64.
The [prior release](record.md) was saved before changing the writer.
Supply that executable as the last argument or omit it to time just off
and the candidate. The [driver](record.py) uses private disposable projects
under the checkout, local stdio peers, ordinary filesystem caches and no
model credentials. The storage probe uses the Touchstone build directory.

```sh
(cd roost && cargo build --offline --locked --release -p roost)
python3 -IB touchstone/history/research/publication.py
python3 -IB touchstone/history/research/record.py --submit target/preservation/roost
python3 -IB touchstone/history/research/record.py --growth
python3 -IB touchstone/history/research/record.py --small
```

Measure from the connected project socket sending a request to receipt
of the decoded turn by the peer, on the same monotonic clock. This includes
the storage barrier when enabled. It excludes CLI launch, connect, initial
thread setup and reply generation. CLI acceptance alone can precede durable
submission. Each of seven warm sends starts with the preceding turn fully
published. After the answer becomes visible, time a separate `messages`
call and independently inspect Markdown. Off has no export.

## Through the release client

| Mode | Socket to decoded request, median (range) ms | Subsequent messages call, median ms | Host RSS KiB |
| --- | ---: | ---: | ---: |
| Off | 0.095 (0.086–0.171) | — | 6,976 |
| Git first | 179.086 (162.958–198.486) | 425.773 | 7,792 |
| Recording first | 4.355 (3.561–5.830) | 732.894 | 7,840 |

The request reached the local peer about 41 times sooner at median.
Demanding a full export after every turn gives up that advantage. The
Git-first writer can already be publishing the response while the CLI
checks it. The new writer pays for publication when asked, including
verification, cursor and identity lookups. RSS is one post-turn sample
excluding subprocesses. The 48 KiB difference cannot establish a trend.

In a separate run, one warm-up and 32 ordinary turns produced a 22,764
byte recording and no checkout. First and last groups of eight had
3.576 and 4.828 ms medians. Overall median 3.723 ms, maximum 14.444 ms.
31 of 32 were under 10 ms. The first keep took 606 ms including initial
repository creation. Exactly one Markdown file existed afterwards.
Single-digit warm submission is a useful target, with no upper bound
established here.

With 16 and 128 seeded Git messages, three CLI sends each took 16 ms
at median to see the answer, including process launch and polling.
Through full materialisation, the medians were 654 and 658 ms. The
[earlier comparison](record.md) recorded 222 and 621 ms for 16. Only
the socket comparison above directly pairs the two binaries in this
round. One idle second showed no change in the host CPU counter at
0.01 s precision. These samples cannot establish idle wakeup frequency.

Release SHA-256

```text
8f6fbefdb783867d3f990a614200eede42e67eeb0f48f654ce716a6f341dff81  Git first
98a4c002c0c78cf80bfa0baab771995c19fab5b74aa0178672f2cc8ee366f5fb  Recording first
```

## Rejection cases

- [Release exercise](../../../roost/tests/touchstone.py) receives one reply,
  stops with no checkout, resumes without the reply and recovers it. A
  provider-only design cannot meet this case. The same native tool ID
  appears in an in-progress snapshot and later a completed result.
- A held Git index prevents publication. The peer still receives a synced
  prompt. Replacing the recording blocks a new send and leaves a draft.
  The [history tests](../tests/history.rs) check competing writers, owner
  mismatch, valid prefixes, damaged bytes, and torn tails. A queue test
  forces refusal independently of machine speed.
- The terminal fixture sends 70 notifications for six identities, keeps one,
  kills its isolated host and replays just four. Verify the retained tail,
  interruption event and absence of duplicate delivery. Replaying the
  provider page alone would lose omitted items.
- Keep isolated indexes and recovery for edits. A competing staged file
  and an editor replacement during publication are the counterexamples.
  Retain macOS notifications for idle editor saves on a separate worker.
  No new provider operation or dependency is involved.

## Limits

The implementation simplifies the delivery path and adds a framed file,
a publication cursor and a backup obligation. It increases total code.
The file grows with observations, including repeat deliveries. A keep
scans the unexported suffix, twice for user echoes when correlating a
submission. A full export still pays Git cost per new event. Repeated
identical observations at the tail can require rechecking. Checkout and
editor safeguards stay in force during export. Do not extrapolate these
small runs to a full day, many active sessions, cold media or power cuts.
