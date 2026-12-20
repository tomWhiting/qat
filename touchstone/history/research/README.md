# 2026-12-19 · Cost of pinning a save

See the [integrated Roost measurements](record.md) for automatic recording.

How much time does a complete 4 KiB editor replacement take with and
without a durable pin? Does a longer history make a single read expensive?

Run from `touchstone/` on macOS or Linux. The [driver](cost.py) seeds
private repositories under `target/` with Git fast-import. The [release
caller](../examples/cost.rs) exercises the public library. The optional
last command evaluates the same installed Apple Git without its launcher.

```sh
cargo build --offline --locked --release -p touchstone-history --example cost
python3 -IB history/research/cost.py
PATH="/Library/Developer/CommandLineTools/usr/bin:$PATH" python3 -IB history/research/cost.py
```

The seed contains one commit and reservation per message, 64 messages per
day, a nine-byte first message and 256 bytes each thereafter. Five saves
replace the first file. Off measures writing and renaming it. On adds
capture through publication and checkout installation. Each round also
reads the pin, forks a fresh worker and writes a new message there.
The caller checks the working file, bodies, branch origin and absence of
worker files. Git independently checks the final main body and commit count.
Setup and verification are excluded from individual latency samples.
Off runs first at 16 messages and last at 2,048.

## Result

Base `21cfa401acaee326de696ef7ee996e44ccf1eb11` with the uncommitted
history implementation. macOS 26.6.2 arm64, Apple Git 2.50.1, Rust 1.100.1
release defaults. Normal filesystem caches and concurrent development.
Times in milliseconds are median (min–max), five samples per cell.

| Operation | 16 messages | 2,048 messages |
|---|---:|---:|
| Replacement alone | 0.10 (0.09–0.17) | 0.12 (0.10–0.19) |
| Replacement and capture | 129 (126–132) | 141 (132–172) |
| Pinned read | 23.7 (23.3–25.4) | 23.9 (23.7–26.1) |
| Branch without checkout | 16.3 (16.2–16.5) | 16.8 (16.6–16.8) |
| Worker message | 90.7 (89.3–91.6) | 94.2 (93.1–101.6) |

With `/usr/bin/git`, peak RSS reported by `wait4` was 1,760 KiB off
at both sizes and 5,184 / 7,840 KiB on. This is a high-water mark for
the measured job, not a sum of simultaneous allocations. Total user and
system CPU for all five rounds including verification and worker work was
1.35 / 1.46 seconds on and 2.0 / 2.2 ms for replacements alone. Markdown
checkout bytes were identical on and off at 7,936 / 528,128. Allocated
file blocks across checkout and Git increased by 286,720 bytes at each
size, including the five worker branches and their messages.

An open handle waiting on stdin for one second produced the same seven
voluntary context switches as opening and immediately closing at each
size. CPU including startup was 22.6 / 25.7 ms versus 22.8 / 24.0 ms.
The library starts no timer or background worker. This small observation
cannot establish system-wide wakeups or daemon behaviour.

A final repeat after restricting the driver to its disposable directory
and tightening recovery checks gave capture medians of 141 / 149 ms
and read medians of 26 / 27 ms. At 2,048 messages the save range was
139–183 ms, replacement alone took 0.094 ms at median, a branch took
18 ms and a worker message took 105 ms. Peak RSS was 5,184 / 7,808 KiB
with capture. The one-second wait added one voluntary switch on the small
fixture and none on the large one. Treat the timings as local observations.

## Decision and counterexamples

- The initial recorder repeated the old lookup and several Git checks.
  Capture medians were 157 / 195 ms and read medians 30 / 31 ms.
  Combining the type and body lookup and avoiding redundant reads reduced
  these to 104 / 120 ms and 16 / 16 ms. That version could publish the
  wrong text when a valid compressed object replaced another under its
  existing ID. The [damaged-object regression](../tests/history.rs) failed.
  Retain readback, rehashing and Git syncing despite their measured cost
  in the final table.
- With the same binary and Apple Git selected directly through PATH,
  capture medians were 52 / 98 ms, pinned reads 8 / 10 ms, forks 6 / 7 ms
  and worker messages 33 / 40 ms. Keep executable selection with the host.
  Separate runs cannot isolate competing load. The size effect includes
  copying and updating indexes, ref layout and filesystem cache state.
- Keep Git as the single store for explicit saves, off the UI thread.
  This comparison predates the linked assignment worktrees in D87.
  The [ordinary test](../interruption.rs) guards the number of Git calls
  on these paths (3 read, 15 capture, 2 fork, 11 worker message, 2 metadata
  read). Run the comparison for latency and memory changes. Before enabling
  automatic recording, measure queue growth and tails at the intended save
  rate with a real daemon and the target history size. Investigate the
  full-index work if growth exceeds the host budget. These short runs do
  not establish throughput, crash resistance on power loss or a need for
  a second store.

Release binary SHA-256 values in measurement order

```text
1348073255a78e5ab4d56735508c7fba8553d15a50a04dd93ad2d32656c3e743  initial
c2df93a8efc7db629d1ebc0539d946bed70483b8dde61100747cbc145b956fa4  fewer Git calls
f08113663ac03b60797103b6c5786e657076d8319b412099364d2c622155406a  verified reads and writes
01cda735b1ffcbb5e937fca968adf116e28cda79b3e9ec80a650266c508829ba  final repeat
```
