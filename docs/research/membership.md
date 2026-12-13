# Selection through the reader

## Experiment R52

Can a validated JSONL filter avoid a second object walk without guessing
the shape of the next record? Compare the [R51](compiler.md#experiment-r51)
kernels with the [reader](../../src/pager/records/filtered.rs). Stop at
the first truthy output. Never ask for a later error. Keep the public
instruction cursor as the reference.

**Result.** Share the traversal and carry the unused scan interval into
equality. A separate flat probe helped dense rejections, but portable
Rust and static ARM64 probes were almost tied at the terminal. Either
could lose on irregular input. Ship the shared walk alone.

### Terminal comparison

2026-12-13, Apple M5 Pro, macOS 26.6.2 arm64, rustc 1.100.1. Baseline
`b445a78` against this revision, release, fat LTO, one codegen unit,
native CPU. Fresh PTY per sample, seven rows, warm generated file,
no concurrent project build, other machine load uncontrolled. Six
rounds rotating all six binaries, 288 sessions. SHA-256 prefixes in
command order below were `eddf364ea960`, `8eb8a7b019ba`, `ae2098ce2929`,
`660d412297a2`, `c5770d6b6c22`, `32140bc0fb13`.

```sh
# Save the b445a78 release as $d/base before rebuilding. Use a fresh scratch directory.
cargo build --release --locked --offline -j1
cp target/release/qat "$d/carry"
sh research/compiler/reader.sh "$d/probes"
python3 -IB research/membership.py "$d/base" "$d/carry" \
  "$d/probes/short" "$d/probes/shared" "$d/probes/rust" "$d/probes/rest" > "$d/pty.jsonl"
```

The [driver](../../research/membership.py) types the query before timing.
Reject complete lines filling up to 2 MiB, then admit eight targets.
Check the first target byte and wait for the scan indicator to clear.
Every sample saw 519 terminal bytes from Enter through settlement.
The first selected frame and settled page differed by at most 0.026 ms.
Exit and cleanup follow measurement. The [private builds](../../research/compiler/reader.sh)
lower and bind on each eligible record. No executable pages are installed
at runtime. The probe can accept one complete element including its
delimiter within 128 bytes. Failure leaves the generator untouched.

Median ms from Enter to settled page. Parentheses give summed owner and
renderer CPU ms. The last four columns isolate the choice of probe.
Short starts a new interval after refusal. Shared reserves the entire
offer and hands the remaining 3,968 bytes to the paired walk. Rust uses
the same handoff with a portable flat probe. Rest retires the static
probe for the rest of this array after one refusal.

| Rejected prefix | Baseline | Paired | Short | Shared | Rust | Rest |
|---|---:|---:|---:|---:|---:|---:|
| One object per line | 137.95 (36.73) | 79.77 (23.70) | 78.80 | 78.95 | 79.64 | 80.23 |
| 128 flat objects per line | 113.39 (29.49) | 26.86 (13.54) | 23.96 | 24.33 | 24.35 | 23.87 |
| Nested, false projection | 128.57 (34.81) | 26.73 (13.60) | 34.50 | 28.01 | 28.79 | 26.48 |
| Escaped duplicate key | 81.19 (23.62) | 19.24 (11.79) | 27.22 | 20.09 | 20.26 | 19.76 |
| One escaped then 127 flat | 111.25 (29.25) | 26.62 (13.77) | 24.18 | 23.73 | 23.71 | 26.57 |
| 8 KiB string | 7.87 (6.70) | 6.67 (5.97) | 6.71 | 6.69 | 6.58 | 6.53 |
| Escape after 4,000 bytes | 8.58 (7.11) | 6.75 (5.95) | 7.18 | 7.05 | 7.06 | 7.19 |
| Unrelated field query | 185.08 (49.15) | 177.08 (41.44) | 179.17 | 178.40 | 176.78 | 179.39 |

Flat array wall ranges were 109.70–118.68 ms at baseline, 25.54–29.33
paired, 22.68–25.50 shared and 22.78–24.68 Rust. No discarded outliers.
Paired nested reached 150.96 ms once with 14.81 ms CPU. The field
control reached 310.28 ms. These medians establish no tail guarantee.
Across groups, median sampled summed RSS was 3.28–3.36 MiB and physical
footprint 2.15–2.19 MiB. These are snapshots. A one-frame cursor is
112 bytes versus 2,632 for the full cursor. The query is 3,088 bytes.
Type sizes do not establish stack high water.

**What failed.** Refusing after scanning the first 4 KiB of a long object
forced a restart. In a three-round pilot the 8 KiB case took 8.64 ms
against 8.06 at baseline. Checking for a closing brace first still took
8.45. The paired walker continues at the checkpoint. In a five-round
ablation, starting a fresh check for every predicate took 41.08 ms on
flat arrays versus 26.33 when reusing the interval. The busy reader
[checks for input](../../src/pager/interaction.rs) every 32 callbacks.
Callback count can affect the caller even when kernel time hardly moves.
There was no syscall trace. Keep the final cancellation check before
publication and both original lookup charges on a match.

### Validation and real records

```sh
MODE=native sh research/compiler/run.sh "$d/compiler" > "$d/compiler.log"
"$d/compiler/time" --membership < "$sample" > "$d/member.log"
# Use /dev/null for synthetic cases alone.
```

The [driver](../../research/compiler/member.rs) rotates nine warm engines,
including validation each time. Exclude plan preparation, mapping,
file access and terminal I/O. Each record must agree with the reference
before timing. The native experiment ran 20 tests including guard-page
bounds, failed probes, logical charges, suspension and the exact interval
handoff. [Reader tests](../../lodestone/crates/lodestone-jq/src/membership.rs)
compare origins, errors and remaining work per pull. Disabling the paired
path and deleting the second object charge in separate scratch copies
both failed tests. [PTY coverage](../../tests/records.py) includes a late
type error after a decisive zero and one before it.

The optional read-only sample used complete lines within the first
32 MiB of one private log. Extract message objects with content arrays
outside the timer. Revalidate each object for
`.content[]|select(.type=="text")|.text`. All engines agreed on 6,642
objects, 9,239,246 bytes, 1,555 hits and zero errors. The static probe
completed 1,060 elements and declined 5,583, excluding end probes.
A 128-byte offer completed 512 and declined 6,131. No extrapolation
to the full file or to a different distribution.

| Median | Interpreter | Paired | Static R51 | Installed R51 | Shared ARM64 | Shared Rust |
|---|---:|---:|---:|---:|---:|---:|
| 128 objects, last hit, µs | 23.30 | 20.09 | 14.99 | 15.03 | 14.99 | 15.82 |
| First hit of 128, µs | 14.76 | 14.68 | 14.57 | 14.57 | 14.67 | 14.72 |
| Private sample, ms | 31.47 | 26.36 | 30.93 | 30.88 | 26.60 | 26.71 |

Sample ranges were 26.12–26.60 ms paired and 26.52–26.69 shared ARM64.
The portable walk avoids a second parser, model of the next record,
per-machine code and promotion policy. Reopen the flat path on evidence
of a repeatable caller gain over this baseline across mixed inputs.

### Transfer to a tiered VM

Start with a metered numeric loop. Compare dispatch, a prelinked loop
taking operands as data, and installed code for that same loop. Record
the actual entry, the first unexecuted instruction on exit, live registers,
fuel returned and points charged. Reject one operation in the middle,
then resume at that operation with exactly the remaining fuel. Include
one changed operand after a long homogeneous prefix and the inverse
order. Disable native entry once. An equivalence check that still passes
without the entry witness cannot establish coverage of the tier.
Measure preparation through teardown separately from warm execution.
No VM performance follows from these JSON measurements.

## Experiment R54

**What should reset at a record boundary?** At `2bf1231` every admitted
regex miss returned to the event loop. Resetting anchors and assertion
history is necessary. Discarding unused scheduling time cost a poll,
source verification and another binding of the filter per short row.
Return the remaining machine steps to the caller and carry them across
records. Keep the same 65,536 steps, 256 candidates and 64 KiB of row
discovery per turn. Preserve the separate jq cancellation checks.

On 2026-12-13, Apple M5 Pro, macOS 26.6.2, rustc 1.100.1, native release
with fat LTO and one codegen unit. Save the baseline outside the tree
before building the change. SHA-256 prefixes in order were
`a7ec4ca4fa36` and `f2473227ac85`.

```sh
cargo build --release --locked --offline -j1
cp target/release/qat "$d/shared"
python3 -IB research/membership.py --search "$d/per-row" "$d/shared" > "$d/search.jsonl"
```

Six alternating pairs per case, 48 fresh 80×7 PTYs. Warm generated
file, no competing project build, other load uncontrolled. Apply `.v`
and enable regex before timing. Send Z and wait for the exact preview
byte and selected value. Check Escape against the original frame. Eight
targets follow zero or up to 2 MiB of whole records. The sparse case
places Z in each of 31 hidden records per kept miss.

| Input | Per-row wall ms median (range) | Shared wall ms median (range) | Combined CPU ms medians, before → after | Terminal bytes each |
|---|---:|---:|---:|---:|
| First row | 0.103 (0.085–0.186) | 0.112 (0.081–0.192) | 0.086 → 0.095 | 54 |
| Dense 10-byte rows | 2581 (2405–3791) | 524 (480–849) | 655 → 150 | 407 |
| Sparse | 291 (276–435) | 297 (253–348) | 72.8 → 72.5 | 619 |
| 8192-byte strings | 31.2 (30.3–31.6) | 29.4 (29.3–29.9) | 28.4 → 27.9 | 407 |

First hit and the driver's settled status are the same preview frame.
Median combined owner and renderer footprint sampled there ranged from
2.15 to 2.22 MiB, RSS from 3.31 to 3.38 MiB. Neither measures peak or
allocation traffic. Keep the shared grant for the dense case. No clear
gain for sparse or immediate hits. Revisit if event latency regresses on
expensive assertions. This trial excludes Linux timing, cold storage,
private inputs and time from a cancellation request to rollback.
