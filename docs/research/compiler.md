# Compiling a suspended selection

## Experiment R49

**Where does specialisation pay?** The [selection reference](../queries/jq.md)
already compiles to an instruction array and resumes one generator at a
time. Compare first output, all outputs and the reader's first truthy
decision on the same records. Reject a candidate if it changes a prefix,
source origin, first error or remaining work at any pull.

```jq
.messages[] | select(.role == "assistant") | .content
```

The [driver](../../research/compiler/run.sh) exposes a [lowering pass](../../research/compiler/lower.rs)
inside a temporary copy of the interpreter. Match exactly field, iterate,
select-string-equality, field. Borrow names, literal and diagnostic offsets
from the compiled instructions. Decline every other program. No parser
fork, executable mapping or new dependency reaches the reader.

### Proof obligations

- The [shape model](../../research/compiler/shapes.rs) tracks possible
  values, output bounds and possible failure independently. A passing
  comparison proves the receiver of the final lookup is an object.
  It says nothing about presence or type of a different key. For the same
  key, both slots must be filled. Absence becomes null at access.
- The model widens to unknown on step exhaustion or more than four output
  shapes at a site. It runs on small, trusted, owned descriptions. Nested
  shapes and cloning costs lack a global bound. Iteration loses length,
  failure loses position and the model decoder covers only the fixture
  alphabet. No inferred fact from a sample is installed into compiled code.
- [Checks](../../research/compiler/check.rs) cross all 343 ordered triples
  from seven field choices with the owned evaluator, real interpreter and
  packed cursor. A raw-first observation of `"role":"assistant","ro\u006ce":null`
  predicts an output that disappears under last-decoded-key semantics.
  This is finite evidence for the narrowing rule, with a counterexample
  to trusting observed layouts.
- The [fused cursor](../../research/compiler/fused.rs) saves the latest two
  values in one walk. Charge the second object lookup only after the test
  passes. Deleting that charge in a scratch build left 32 extra units at
  the first suspension even though the output was correct.
- With a [key guard](../../research/compiler/keys.rs), pack up to eight
  unescaped bytes and compare against two padded identifiers. Validated
  raw strings contain no literal zero. Long or escaped keys resume decoded
  comparison **at this member**. One trace emits 0, encounters a duplicate
  with an escaped name, emits 2, rejects a reversed duplicate, then fails
  on a scalar at query byte 14. No replay of the first output or its cost.
- At `61d7222` a scratch mutant routing every key to decoded comparison
  passed all twelve checks. Even the direct machine-code test still ran.
  Observe masks returned through the cursor on each pull, in order
  `[1,2]`, `[2,1]`, `[1,2]`. The escaped keys take the decoded path.
  The mutant now fails on the first empty trace. Require a positive
  execution witness on eligible cases and keep refusal cases separate.
- Compare bytes, spans, synthetic null, terminal outcome and work at each
  pull. Sweep small work caps, exact and one-less large charges, input
  and output limits. Cancel at each reached check on selected cases,
  including a long rejection and a large gap after publication. Check
  termination without another callback. Poll counts can differ. This
  measures neither elapsed cancellation latency nor publication races.

### A native control

The [AArch64 stencil](../../research/compiler/stencil.S) is a small
[copy-and-patch](https://arxiv.org/abs/2011.13127) experiment. Its eight
instructions take a register and return a two-bit mask. The only holes
are two data words. The [shim](../../research/compiler/native.c) copies
48 bytes to a private writable page, patches, changes to read/execute
and synchronises the instruction cache. A [single owner](../../research/compiler/native.rs)
releases the mapping. Refusal fails the requested native experiment.
The portable run needs no executable mapping. No branch patching, runtime
helper calls from generated code, shared code cache or hardened application
deployment is tested.

### Reproduce R49 and R50

```sh
work=$(mktemp -d)
MODE=portable sh research/compiler/run.sh "$work/portable"
# On AArch64 macOS or Linux with executable memory permitted
MODE=native sh research/compiler/run.sh "$work/native" > "$work/log"
"$work/native/time" >> "$work/log"
"$work/native/time" >> "$work/log"
```

Use `TEST_ONLY=1` for just the twelve checks. The [Linux experiment](../../.github/workflows/compiler.yml)
runs those checks for changes to the driver directory or by manual dispatch.
Run from the checkout root. Output lines give case, mode, engine and
nanoseconds per operation. The separate heap build prints three integers
instead, for allocation calls, total requested bytes and peak incremental
live bytes. Keep logs and binaries outside Git.

Base `996d228` plus this driver, Apple M5 Pro, macOS 26.6.2 arm64,
rustc 1.100.1, edition 2024, optimisation 3, one codegen unit, Apple
clang 21.0.0 at O2. Timing and heap SHA-256 prefixes `378cca88b805`
and `bab51547a4d4`. Three warm processes, nine rotating rounds each,
single thread, resident input, a relaxed cancellation flag, no concurrent
project build, other machine load uncontrolled. Medians across 27 batch
averages. No terminal, source I/O, serialisation or output retention.

### Results

Complete evaluation on a validated record, µs. Parentheses give min–max
for the reference and fused decoded walk. The small variant caps the same
interpreter at four operations to probe fixed storage costs. Packed
and native add alternative key guards to the fused walk.

| Record | Bytes | Reference | Small | Fused | Packed Rust | Native |
|---|---:|---:|---:|---:|---:|---:|
| One hit | 54 | 0.242 (0.233–0.274) | 0.187 | 0.138 (0.133–0.164) | 0.137 | 0.139 |
| 128 hits | 5,134 | 21.67 (20.36–28.29) | 21.11 | 15.45 (14.57–17.42) | 14.73 | 14.91 |
| Only last hits | 4,499 | 12.80 (11.48–14.57) | 12.43 | 13.13 (11.80–14.75) | 12.79 | 12.91 |
| 128 rejects | 4,494 | 12.88 (11.75–14.70) | 12.51 | 13.28 (12.34–15.12) | 13.10 | 13.05 |
| 128 hits, alternating escaped keys | 5,774 | 24.59 (23.76–28.84) | 23.83 | 18.40 (17.77–20.30) | 18.55 | 18.77 |
| Two hits around 64 KiB reject | 65,659 | 94.08 (92.68–105.13) | 94.29 | 94.81 (92.53–154.02) | 95.63 | 96.63 |

Demand changes the result. Each pair is reference → fused decoded, µs.
Membership includes validation and stops at the first truthy result, as
in [the reader](../../src/pager/records/filtered.rs). This models that
decision in memory. It excludes paging and rendering.

| Case | First pull after validation | Validate and exhaust | Validate and decide membership |
|---|---:|---:|---:|
| One hit | 0.241 → 0.139 | 0.384 → 0.282 | 0.390 → 0.285 |
| 128 hits | 3.80 → 3.67 | 32.68 → 26.18 | 15.03 → 15.15 |
| Only last hits | 12.87 → 13.06 | 23.38 → 23.66 | 23.46 → 23.46 |
| 128 rejects | 12.85 → 13.26 | 23.08 → 23.97 | 23.36 → 24.11 |

All measured query paths released scratch with zero Rust heap allocations.
Inline cursor sizes were 2,632, 232 and 80 bytes for reference, small and
fused. The reference query is 3,080 bytes. The 88-byte plan borrows the
query text. Packed constants add 16 bytes. Native code occupies a separate
16 KiB mapping per live instance here. A single borrowed result can still
pin the entire backing record. These sizes exclude stack high water,
page residency and allocator overhead.

Compilation took 83.6 ns, lowering 3.1 ns, packing 6.1 ns. Installing and
releasing without a call took 2.17 µs (1.71–16.42). Using only that median
and the 103 ns warm saving over the reference predicts about 21 records.
Include the first execution and test the prediction. Batch totals below
include lowering where applicable, installation, execution and release
after common compilation and validation, in µs.

| Short records | Reference | Packed Rust | Native |
|---:|---:|---:|---:|
| 1 | 0.245 | 0.145 | 4.30 |
| 16 | 3.83 | 2.15 | 6.30 |
| 64 | 15.40 | 8.75 | 13.74 |
| 256 | 61.73 | 35.09 | 41.13 |

The native median crossed the reference between 16 and 64. At 64 the
ranges overlap (14.04–17.81 and 11.66–16.05). Packed Rust won every
batch median. There is no demonstrated break-even against that control.
Keep the interpreter. Test a smaller continuation for short filters and
fuse when the caller consumes many results. Reopen native work for a
larger hot region with measured dispatch cost after portable fusion.

## Experiment R50

**Does a suspended reader still own the old node?** The [ownership model](../../research/compiler/reuse.rs)
updates the first element of a constructed 512-word array 64 times.
Compare a fresh copy per update with reuse under unique ownership.
An alias may read before the first write and die, or remain suspended
until just after that write. Both must observe zero. The writer ends at
64. The heap probe checks release at return. Same build and rounds as R49.

| Lifetime | Copies | Allocation calls | Peak bytes | Median ns (min–max) |
|---|---:|---:|---:|---:|
| Always copy, unique | 64 | 65 | 8,224 | 3,648 (3,541–4,840) |
| Unique | 0 | 1 | 4,112 | 86 (83–92) |
| Last read before write | 0 | 1 | 4,112 | 89 (86–114) |
| Read after write | 1 | 2 | 8,224 | 149 (139–219) |

One live alias restored the full peak even though only one copy survived
the optimisation. Count suspended arms and captured results at the write.
This is a fixed-size reference-counting model. No update syntax, general
reuse analysis, cyclic graph, interruption during mutation or collector
latency is covered. Keep borrowing source spans for selection. Revisit
when owned constructors have a caller.
