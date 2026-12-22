# 2026-12-20 · Output kept as files

How much memory does a Shell call need when its command prints far more
than fits in memory, and what does it cost to read a small part back?
See [D97](../../../docs/decisions.md#2026-12-20--d97--command-output-is-a-file-read-by-position)
for the design and the [tool contract](../../tools/README.md#output-of-any-size).

## Reproduce

Before is qat `adbf3ef`. After is that revision with the working changes
of D97. Both are release builds of `ts`. Run from `touchstone/`.

```sh
cargo build --release --offline --locked -p touchstone-tools
history/research/output.sh target/release/ts 16777216 268435456 1073741824
```

The [driver](output.sh) uses a disposable home and history per size under
`target/output-research/`. The command is
`yes 'the quick brown fox jumps over the lazy dog' | head -c SIZE`, so the
output is text and compresses well. Peak is `/usr/bin/time -l`, the largest
resident size of any process in the tree, covering `ts`, Bash, the command
and Git. The driver compares the range and the whole read with the same
bytes generated again. macOS 26.6.2 arm64 (Mac17,9, 48 GiB), Apple Git
2.50.1, Rust 1.100.1. No live inference.

## Results

Peak memory of one Shell call, with wall time from a quiet run and from a
run beside other builds (load average 18 to 21).

| Printed | Build | Peak | Quiet | Loaded | Receipt |
|---|---|---:|---:|---:|---:|
| 16 MiB | Before | 137.2 MiB | 0.54 s | 1.03 s | 17,159,220 bytes |
| 16 MiB | After | 5.1 MiB | 0.51 s | 0.85 s | 26,849 bytes |
| 256 MiB | Before | 2,091.3 MiB | 4.45 s | 9.07 s | 274,536,965 bytes |
| 256 MiB | After | 5.0 MiB | 1.11 s | 2.04 s | 26,876 bytes |
| 1 GiB | Before | 6,547.0 MiB | 21.63 s | 29.14 s | 1,098,145,751 bytes |
| 1 GiB | After | 5.0 MiB | 3.36 s | 4.38 s | 26,859 bytes |

The quiet run of the earlier build peaked at 135.2, 2,088.0 and 6,912.3 MiB.
At 1 GiB the output is 206 times the peak. The peak does not grow with size.

Reading one hundred bytes from the middle of the recording, loaded run.
Before, no range could be read. Follow of the result loaded all of it.

| Recorded | Build | Route | Time | Peak |
|---|---|---|---:|---:|
| 256 MiB | Before | Follow the result | 9.17 s | 1,576.2 MiB |
| 1 GiB | Before | Follow the result | 35.12 s | 5,650.1 MiB |
| 256 MiB | After | `ts read`, plain copy | 0.07 s | 4.4 MiB |
| 1 GiB | After | `ts read`, plain copy | 0.04 s | 4.4 MiB |
| 1 GiB | After | Follow the range, recorded | 0.23 s | 5.0 MiB |
| 1 GiB | After | `ts read`, from Git | 0.30 s | 7.7 MiB |

All 1 GiB into a pipe took 2.50 s at 4.5 MiB from the plain copy and 2.49 s
at 10.2 MiB from Git. The checksum matched in each case. The Git directory
grew by 1,055,692 KiB for 1 GiB, which is the plain copy plus a small pack.

Twenty calls printing five bytes took 12.19, 9.04 and 14.02 s before and
9.48, 10.56 and 12.01 s after, alternating builds under the same load.
The difference is inside the noise. Short text adds no Git process.
An earlier form that committed every output took 12.43 s against 9.50 s
in one pair, which is why short text stays with its event.

## Limits

One host and one run per cell. Wall times moved by a factor of two with
load, so only the memory figures and the order of magnitude of the times
are established. The output compresses to almost nothing. Random bytes
would cost Git about as much disk again and more time to deflate, which
was not measured. Reading from Git at an offset inflates everything before
it. Many small calls in one long history were not measured. Linux was not run.

## Receipt size at the provider boundary

2026-12-21, Darwin arm64, Rust 1.100.1, qat `0de533d` with the working
receipt changes. How many bytes enter the next Responses request when
the caller chooses a different receipt for the same command?

From `touchstone/`, using the isolated pipe-only transport:

```sh
cargo test --offline --locked -p touchstone-tools --profile responses-fixture \
  --features responses-fixture --test responses receipt_choice -- --nocapture
```

The [test](../../tools/tests/responses.rs) pairs equal-length call IDs in
one response, reads the next request from the simulated peer and counts the
serialized `function_call_output` item including JSON quoting and call ID.

| Identical command | Default | Requested | Bytes with option |
| --- | ---: | --- | ---: |
| `printf hello` | 1,365 | `brief: true` | 413 |
| `printf '%49152s' X; printf warned >&2` | 26,500 | `refs_only: true` | 618 |

On cold reopen the peer binds the second result and requests stderr bytes
`1..4`, receiving `arn`. The [CLI cases](../../tools/tests/output.rs) also
remove plain copies before reading exact bytes. Totals depend on the
checkout path and output. These are per-item bytes, not tokens, speed,
whole-request size or billing. They exclude the tool schema and follow-up
reads. The large example is mostly spaces. Short reference-only calls
need a Git output commit where an inline receipt ordinarily would not.
