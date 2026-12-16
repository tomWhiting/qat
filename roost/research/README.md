# Roost checks

Can one host keep 60 conversations active while a terminal remains usable?
Can a large message be searched without retaining its body? For the first
question, require independent replies and a surviving host across detach.
For the second, require the exact late ID, the cross-buffer Unicode match
and no published hit from a malformed record. Timing is descriptive.

## Repeat

From the Roost directory with Rust, Python 3.11+, local sockets and PTYs.
The last command also needs `codex-channels` or a compatible `ROOST_CODEX`.
Each driver keeps any files in the checkout's default target. Successful
runs remove their private fixture directories. The loopback driver supplies a
fresh home, a read-only Codex configuration and a scripted localhost Responses
endpoint. It uses no account. Omit `--tool` to omit the single printf probe.

```sh
mkdir -p target
export TMPDIR="$PWD/target"
cargo test --workspace --locked --offline --quiet
cargo clippy --locked --offline --all-targets -- -D warnings
cargo build --release --locked --offline
python3 -IB tests/smoke.py
python3 -IB research/history.py 60
python3 -IB research/loopback.py 60 --tool
```

From the parent workspace, run `cargo test --locked --offline -p lodestone-json`
for the shared parser and `python3 -IB tests/boundaries.py` for dependency edges.

## Observations on 2026-12-17

Mac arm64, Apple M5 Pro, Darwin 25.6, Rust 1.100.1 release, Python 3.14.10,
Codex 0.177.2, checkout based on `cfb441b72436` with local library and client
changes. Release executables measured 886,032 bytes for Roost and 88,880 for
the optional Swift helper. The Rust release uses only local dependencies.

- [Loopback](loopback.py) held 60 distinct response streams open after
  3.031 s on the final run. Host RSS moved from 2,000 to 2,512 KiB. Its
  direct child moved from 57,536 to 210,912 KiB. These are samples before
  attaching, excluding the view, fixture, grandchildren and later peak memory.
  The terminal typed, switched, scrolled, returned to live output and detached
  while streams updated. Twelve sequential key-to-PTY observations ranged
  from 8.82 to 9.80 ms. An earlier 60-way run saw 7.50 to 18.20 ms.
  The physical display and actual model latency are outside those timings.
- All 60 streams ended with the expected reply and no cross-slot text. A new
  host resumed a saved thread. The test paged eleven turns, branched at the
  first, saved and restored two IDs, reopened the last user message and then
  edited a paged-out message by ID. The earlier draft survived in its slot.
- [History](history.py) streamed one synthetic 60 MiB record through stdin
  with an escaped Unicode match across buffers and the ID after the body.
  The final sample took 0.125 s including generation, pipes and process launch.
  Child maximum RSS was 1,982,464 bytes. This checks normalized JSONL search.
  Codex RPC pages and export still have separate 16 MiB ceilings.
- [Terminal checks](../tests/smoke.py) exercised two private terminals,
  split focus and independent drafts, eight concurrent cold starts, terminal
  restoration, interrupt, steer, stale and pasted approval rejection, saved
  conversations, tool folding, rendering, external history, clipboard, speech
  doubles and the Claude adapter against a scripted CLI.
- Four app tests and 96 shared rendering tests passed. The parent
  lodestone-json suite passed 56 tests including field decoding at different
  buffer cuts. The adapter uses QAT's 16 KiB input windows after the shared
  oversized Markdown test caught a mismatch. Other reproduced failures now
  covered include a disconnected view after `/save`, lost draft when submitting
  a recalled prompt, and the old single-record size rejection in search.

## Open cases

Some 60-way starts logged Codex shell snapshot validation failures. The
missing path was a pending snapshot in the isolated Codex home. The driver
matches the reported thread ID to a live slot before choosing where to run
`printf roost-command-ok`. On one affected run, slot 3 returned the expected
tool output in both the app-server view and the follow-up model request.
The final run had no such error. The cause and effects on environment-dependent
commands remain open. No Codex policy or snapshot setting changed.

The Swift helper built and launched with `--check`. Check real microphone
permission, audio quality, on-device language availability and speech playback
in an interactive user session. Live Claude and paid model calls, sustained
tool workloads, long-context app-server memory and provider rate limits remain
unmeasured. The standalone client checks do not cover the whole QAT workspace.
