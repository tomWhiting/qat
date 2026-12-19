# 2026-12-20 · Large native replies

Does a large reply need a separate storage path? Can the client receive
every update without one provider frame exhausting the bridge line budget?

## Reproduce

Run from Touchstone on macOS 26.6.2 arm64 with Rust 1.100.1 and Apple Git
2.50.1. Use the same [driver](reply.py) with each release binary. The
offline peer holds after the first delta until the client reads it. It
then repeats the answer in a single provider frame, twice for Claude
(assistant block and result). The driver checks the deltas, dated Markdown,
Git bytes, and maximum bridge line including LF. Add `--max-mib 16` to
test the experimental memory target independently of the bridge limit.

```sh
cargo build --offline --locked --release -p touchstone-tools
for peer in codex claude; do
    python3 -IB history/research/reply.py --provider "$peer" target/release/ts 1 4 60
done
```

One run per cell under concurrent development. Each cell gives peak
physical footprint in KiB for the server / inference child, followed by
milliseconds from send to the canonical item. These are separate lifetime
peaks, excluding the peer, Git and Roost. Timings include startup and
scheduling noise. The Linux driver reads peak RSS instead.

| Peer | MiB | 93a7ad3 | Disk experiment | Split previews |
|---|---:|---:|---:|---:|
| Codex | 1 | 5,504 / 4,768 · 463 | 1,552 / 1,888 · 458 | 5,360 / 4,752 · 309 |
| Codex | 4 | 11,968 / 11,952 · 475 | 1,520 / 2,112 · 504 | 11,984 / 11,920 · 348 |
| Codex | 60 | 188,240 / 188,320 · 1,228 | 1,536 / 2,256 · 1,262 | 188,240 / 188,304 · 1,072 |
| Claude | 1 | 3,824 / 5,728 · 713 | 1,488 / 2,032 · 392 | 5,456 / 6,176 · 328 |
| Claude | 4 | 11,968 / 16,016 · 447 | 1,488 / 2,160 · 440 | 11,968 / 16,080 · 374 |
| Claude | 60 | 189,312 / 251,056 · 1,446 | 1,504 / 2,480 · 1,212 | 188,256 / 249,856 · 1,344 |

The 60 MiB Claude preview produced a 62,929,994-byte line on 93a7ad3,
beyond the bridge's 16 MiB. With split previews the largest lines in
the same exercise were 4,166 bytes on Codex and 4,172 on Claude.
The [stream test](../../tools/tests/stream.py) also sends JSON escapes
and surrogate pairs across decoder boundaries. Both old peers produced
a 162,083-byte unsplit line in that smaller case.

## Alternative retained as evidence

The disk experiment put large frames in an unlinked file, located text
using Lodestone JSON selectors and decoded it in pieces into a private
draft. The server posted a separate dated copy, then hashed the draft
and verified the blob through a pipe. Refreshing the prepared index's
stat data kept the next Git scan small without staging concurrent edits.
This took roughly 780 added lines including tests. It bounded this single
large reply case. It left cold context, edits, other provider traffic and
replay outside the measurement.

The selected change keeps the ordinary recording path. At 1 MiB both
original processes peaked below 6 MiB. At 60 MiB the cost of holding a
complete provider frame is still high. These are synthetic sizes. They
establish no universal provider limit. Reopen if replies routinely exceed
a few MiB. Binary SHA-256 prefixes were `310f7c80e5b0` for the reference,
`cdeb7815a258` for the experiment and `a631ec83102b` for split previews.
