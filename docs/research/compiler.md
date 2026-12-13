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

Use `TEST_ONLY=1` for checks alone. The original twelve checks at
`06f8f20` grew to 15 portable and 19 native in [R51](#experiment-r51). The [Linux experiment](../../.github/workflows/compiler.yml)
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

## Experiment R51

**Does a whole predicate and projection justify runtime code generation?**
[R49](#experiment-r49) paid for a native call on each key. Try one call
per array element. Against the same interpreter, compare a specialised
Rust walk, static assembly with four constant arguments in memory, a
copy of that assembly with constants embedded and a live switch between
Rust and the copy. Keep the interpreter's observable trace at every pull.

### Where execution can switch

The [cursor](../../research/compiler/fused.rs) still resolves the last
decoded root field, opens the array, accounts for logical work and
publishes results. It lends a [window](../../research/compiler/window.rs)
of at most 4,096 validated bytes to a pure probe. A nonzero result packs
object length, selection bit and projection bounds into one word.
Commit the object once and preserve the offset into the original input.
Duplicate fields overwrite independently. On zero, let the existing
interruptible walker take the untouched element. No result or charge
escapes a failed probe. The window extension exists only in scratch builds.

[Portable Rust](../../research/compiler/flat.rs) skips clean string words
eight bytes at a time. [AArch64](../../research/compiler/element.S)
skips 16 with NEON, checking remaining length before the load. The direct
entry loads four words and branches into the same body. The installed
entry uses PC-relative loads from a 544-byte template including padding
and data. Both accept compact flat objects, keys up to eight bytes and
predicate literals up to 16 bytes. Rust also accepts longer keys and
literals. Escapes, nesting, unsupported spacing and a missing delimiter
within the window are examples of exits.

The [trial policy](../../research/compiler/tier.rs) counts 16 KiB of
recognised objects across records for one query. Install on demand at
the next object, including midway through an array. Retire on refusal
or four consecutive native misses. No retries or background worker.
On 39-byte objects the first installation is at object 422. This setting
tests the switch and its cost. It makes no prediction about future demand.

### Rejection cases

- [Cursor tests](../../research/compiler/elements.rs) count installations,
  successful returns and exits across pulls. Promote after one output,
  resolve a duplicate, encounter four escaped keys, retire, resume and
  observe the late type error. Also exhaust a record at the threshold,
  change records and decline unsupported constants once.
- Binding an assistant predicate to a user query returned a source byte
  at 43..44 where the interpreter returned nothing. The failing test now
  requires all element backends to decline mismatched operands. Query
  offsets, root name, limits and cancellation belong to the live cursor.
- Sweep truncations across string lengths 0 through 64 with quotes,
  backslashes and multibyte text. Test object lengths 4,095–4,097. The
  [guard-page test](../../research/compiler/bounds.c) puts every prefix
  of one object and its delimiter against inaccessible memory. Both
  native entries must return without reading across the supplied end.
  This is a finite check. No general memory safety proof follows.
- [Differential checks](../../research/compiler/check.rs) include
  cancellation before publication, exact work remainders, source and
  computed null, limits and diagnostic offsets. Scanning can change
  the number of callbacks. No wall-time bound on installation is claimed.

### Measurements

Use the [R49 commands](#reproduce-r49-and-r50) on this driver. The timed revision
`d25c744` used the same M5 Pro, toolchain, flags and 27 rotating samples
as R49. No concurrent project build. SHA-256 prefixes `44be62a1baac`
for time and `13bc3cb14104` for heap. Linux Arm64 could not resolve the
stack guard symbol with native objects appended after the runtime
libraries. The driver now supplies a static archive before those libraries.
Stack protection remains enabled. The timings precede this link change.

All 305 query and batch allocation
probes recorded zero Rust heap requests. The per-run cursor remains
80 bytes. A live JIT copy additionally occupies one 16 KiB mapping here.
Direct assembly needs no new executable mapping. These measurements
exclude retained input, stack high water and process footprint.

Batch µs, median. Start after common query compilation and record
validation. Include lowering, binding, first use, installation where
applicable, exhaustion and release. Each batch repeats the 54-byte hit.

| Records | Interpreter | Flat Rust | Static ARM64 | JIT from start | Tiered |
|---:|---:|---:|---:|---:|---:|
| 1 | 0.245 | 0.080 | 0.076 | 4.143 | 0.078 |
| 16 | 3.82 | 1.19 | 1.08 | 5.29 | 1.11 |
| 64 | 15.33 | 4.82 | 4.35 | 8.11 | 4.70 |
| 256 | 62.07 | 19.16 | 17.44 | 22.04 | 18.66 |
| 512 | 124.05 | 38.33 | 35.18 | 39.74 | 41.75 |
| 1,024 | 246.85 | 78.75 | 69.66 | 74.64 | 75.56 |
| 4,096 | 972.31 | 309.10 | 276.81 | 281.02 | 272.75 |

The switch made the 512 batch slower than staying in Rust. At 4,096
the tiered and direct ranges overlap (244–285 and 243–291 µs).
No reliable native promotion threshold against the static entry emerged.

Warm µs per record, complete traversal after validation. Packed is the
R49 Rust control in this build. Text contains 32 hits with 512-byte
strings. Nested contains 128 hits projecting an object.

| Input | Interpreter | Packed | Flat Rust | Static ARM64 | JIT |
|---|---:|---:|---:|---:|---:|
| 128 hits | 20.62 | 14.37 | 6.73 | 5.71 | 5.67 |
| Last only | 12.59 | 12.84 | 5.71 | 4.91 | 4.89 |
| 128 rejects | 12.40 | 12.40 | 5.62 | 4.79 | 4.79 |
| Alternating escapes | 24.52 | 18.27 | 14.55 | 13.94 | 14.04 |
| Text | 36.07 | 26.82 | 10.14 | 9.44 | 9.42 |
| Nested | 22.38 | 15.98 | 18.75 | 17.84 | 17.86 |
| Two hits around 64 KiB | 92.71 | 92.73 | 92.66 | 92.53 | 92.49 |

On 128 hits the static range was 5.52–6.12 µs versus 6.51–7.17 in
flat Rust. First pull was 3.48 versus 3.53 µs. Including validation,
first-truthy membership changed from 15.06 µs in the interpreter to
14.81 with static assembly. With only the last hit it went from 22.55
to 14.80 µs. These are in-memory decisions, excluding terminal I/O.

**Decision.** Prefer the single-pass algorithm. Keep both forms of
assembly experimental. The direct entry captures nearly all the benefit
without installation. A failed speculation still costs a partial scan,
especially on nested input. Test early refusal and the portable cursor
in the actual filtering caller before any rollout. Revisit runtime
compilation when the generated control flow itself can remove work that
a static body with data operands must perform.
