# Regex library roadmap

[First contract and incomplete input](../queries.md#regex) · [Reference cases](../research/search.md#experiment-r28)

**Available.** The byte matcher supports fixed-width lookahead and
lookbehind independently and in the [pager](../research/search.md#pager-integration).
Preserve one matching policy across execution strategies. Keep terminal,
pipeline and JSON types outside the library.

## Available independently

[Try the example](../../lodestone/README.md#try-the-matcher). The first
[implementation](../../lodestone/crates/lodestone-regex/src/lib.rs) accepts
complete byte slices and contiguous reads. `Regex::new` returns a program or a pattern byte span
with syntax, unsupported construct, variable width or limit failure.
`find` and `rfind` select the lowest and highest successful start respectively.
`at` restricts the start without slicing away assertion context. All three
use the same branch priority and permit an empty match at EOF. Reverse
search evaluates forwards through the entire domain.

- Classes operate on bytes. Shorthand classes use ASCII. Dot excludes LF.
  In `Regex`, `(...)` and `(?:...)` group without capturing. `^` and `$` are absolute.
  Assertions accept fixed byte widths including equal-width alternatives.
  Nested lookaround, backreferences and variable widths are rejected.
- Finite counts expand in order, including empty iterations. An unbounded
  iteration returning without consuming a byte exits at that priority once
  the minimum is met. A failed suffix can still retry a consuming arm.
  [R34](../research/search.md#experiment-r34) records the counterexamples.
- Compilation permits 4,096 pattern bytes, 32 nested groups, counts and
  assertion widths through 4,096, 16,384 lowering visits and 4,096 instructions
  including accept. Budgets apply independently. Repeated empty groups can
  spend visits without emitting instructions.
- `scan(input, order).with_budget(total)` returns a cursor. `resume(grant)`
  charges VM steps including closure, boundary changes and assertion steps.
  A yield preserves work. Hit, miss and hard exhaustion are final. Drop the
  cursor to cancel. Convenience searches run without a hard step cap.
  Queues and visited tags scale with program size. Pending branches also
  depend on loop depth. The assertion machine has separate reusable scratch.
  The input stays borrowed. A step limit gives no elapsed-time guarantee.

### Capture byte spans

Use [`CaptureRegex::new`](../../lodestone/crates/lodestone-regex/src/capture.rs)
when a caller needs parts of the winning match. The pager still uses
`Regex`. Its program emits no capture tags and its threads carry zero
capture registers.

```rust
use lodestone_regex::{CaptureRegex, Order, Progress};
let re = CaptureRegex::new(br"id=(?<number>\d+)(;)?").unwrap();
let mut cursor = re.scan(b"user id=9021", Order::Forward).with_budget(512);
assert_eq!(cursor.resume(512), Progress::Hit(5..12));
assert_eq!(cursor.get(re.group_index("number").unwrap()), Some(8..12));
assert_eq!(cursor.get(2), None);
```

- Group zero is the whole match. `(...)` and `(?<name>...)` take numbers
  from one in opening order. `(?:...)` reserves no number. Names follow
  `[A-Za-z_][A-Za-z0-9_]*` and must be unique, with case significant.
  Captures inside assertions and backreferences are unsupported. A
  capture may enclose an assertion.
- After `Progress::Hit`, call `get(index)` on the cursor or stream for
  half-open offsets in the original byte domain. An empty capture gives
  `Some(i..i)`. An absent group or invalid index gives `None`. Before
  settlement, after a miss or exhaustion, and on restart all groups give
  `None`. A stream retains offsets. The caller must keep or replay bytes
  needed to read the captured text.
- Repetition keeps each group's last participation on the winning path.
  For `((a)?b)+` on `abb`, the forward match is `0..3`, group one
  is `2..3` and group two is `0..1`. The reverse match is `2..3` and
  group two never participated. Failed paths contribute nothing.
- `GROUP_LIMIT` is eight groups besides group zero, even across alternatives
  and zero-count repeats. Each emitted capture adds two instructions.
  Opening and closing each cost a VM step. A thread carries eight pairs of
  `usize` offsets, copied on a fork. The separate assertion machine carries
  none. A saved winner survives while higher-priority paths can still
  succeed. Names together occupy at most the pattern length in bytes.

The [ordered path oracle](../../lodestone/crates/lodestone-regex/tests/groups.rs)
compares all five spans for 29,760 small pattern and input pairs, including
every anchored start in addition to forward and reverse searches.
[Capture checks](../../lodestone/crates/lodestone-regex/tests/capture.rs)
exercise read cuts, exact step limits, restart, rejection and a capture
longer than retained input. Run both with
`cargo test --locked -p lodestone-regex --test groups --test capture`.
[R61](../research/search.md#experiment-r61) shows where Python retains
an empty capture from an abandoned alternative.

### Iterate over a slice

Both profiles expose [`matches(input, order, overlap)`](../../lodestone/crates/lodestone-regex/src/machine/matches.rs).
Each successful byte boundary contributes one winning span, with the
same anchors, assertion context and branch priority as a fresh search
at that boundary. `Order::At(i)` yields at most one hit.

| Policy on `aa\|a` in `aaa` | Forward | Backward |
|---|---|---|
| `Overlap::Allow` | `0..2`, `1..3`, `2..3` | `2..3`, `1..3`, `0..2` |
| `Overlap::Disallow` | `0..2`, `2..3` | `2..3`, `0..2` |

In disjoint order a forward hit moves the next eligible start to its
end. A reverse hit sets the latest eligible end to its start. A winner
crossing that boundary removes the entire start from consideration,
including any shorter alternatives. Adjacent spans may touch. An empty
hit always advances one boundary in the search direction, ending at
the edge. For example, `a*` on `aaa` with overlap disabled yields
`0..3`, then `3..3` forward and `3..3`, then `2..3` backward.

```rust
use lodestone_regex::{CaptureRegex, Order, Overlap, Progress};
let re = CaptureRegex::new(b"(?<long>aa)|(a)").unwrap();
let mut walk = re.matches(b"aaa", Order::Backward, Overlap::Disallow)
    .with_budget(512);
let mut grant = 256;
assert_eq!(walk.resume_with_grant(&mut grant), Progress::Hit(2..3));
assert_eq!(walk.get(1), None);
assert_eq!(walk.resume_with_grant(&mut grant), Progress::Hit(0..2));
assert_eq!(walk.get(1), Some(0..2));
assert_eq!(walk.resume_with_grant(&mut grant), Progress::Miss);
```

Each `Hit` is delivered once. Read captures before the next `resume`
or `resume_with_grant` call, even if its grant is zero. `Yield` pauses
the current search. `Miss` ends iteration and `Exhausted` ends a search
that ran out of steps. Both are final. When no starts remain, finishing
costs zero steps. Drop the cursor to cancel.

One cursor reuses queues across hits. It borrows the complete slice
and stores no result list. The total step cap spans all calls, including
skipped reverse candidates. Replaying earlier starts or following long
greedy alternatives can take quadratic work in input length for a fixed
program. [Iteration checks](../../lodestone/crates/lodestone-regex/tests/matches.rs)
compare against independent anchored searches and interrupt execution
at every step of selected traces.

### Open input

`stream(order, starts)` shares the compiled program and restricts eligible
starts inclusively. Read from `next_offset()`, initially backed up by the
maximum lookbehind. An unavailable prefix requires replay or explicit
expiry. Call `feed(offset, bytes, eof, grant)` with a true domain end only.
A yield may leave an unread suffix. A request for input consumes the offer
and spends no steps while stalled. Inconsistent offsets, overflow and
conflicting end signals leave state unchanged. A source must stay immutable
and provide stable bytes on replay.

`feed_with_grant(offset, bytes, eof, &mut grant)` deducts only the steps
executed. A caller can carry the remainder across a `restart` for a new
record. The per-domain hard cap stays separate. [R54](../research/membership.md#experiment-r54)
uses this interface to keep one scheduler interval across short records.

`earliest_start()` bounds where a pending match could start. The caller
decides how to retain its display bytes. The stream keeps at most the
left and right assertion widths plus one byte of input between grants.
[Partition tests](../../lodestone/crates/lodestone-regex/tests/stream.rs)
compare exact work and answers. [R38](../research/search.md#experiment-r38)
measures cancellation opportunities.

`restart(order, starts, budget)` starts a separate search on the same
program. It clears history, pending assertions, the prior result and end
marker, retaining scratch capacity. Start feeding at the new offset.
Continue a suspended search with `feed` to preserve its spent work.
[R47](../research/pipeline.md#experiment-r47) measures repeated searches
in the pipeline example.

### Resource accounting

Count the compiled program once, the scratch of each concurrent cursor,
the caller's source and every answer the caller keeps. A step cap bounds
VM work. There is no caller-set byte cap on compilation or scratch.

- Compilation limits pattern length, nesting, lowering visits and emitted
  instructions separately. The syntax tree, growing instruction vector
  and final shared program can coexist during compilation. A program with
  `P` instructions has `P ≤ 4,096`. Cloning a capture program shares code
  and copies its names. A stream shares code without retaining names.
- In each [machine](../../lodestone/crates/lodestone-regex/src/machine.rs),
  the visited table has `P` entries. Each of two frontiers holds at most
  `P` threads since a byte instruction consumes once per position. The
  pending stack holds at most `1 + 34P` threads. One pending branch can
  be added per first visit at a position and empty-loop depth. Depths
  range from zero through 33, counting the innermost atom and 32 enclosing
  groups. Each main capture thread carries 16 extra `usize` offsets.
  Lookaround can use a second machine with no capture registers.
  These are logical lengths. Allocated capacity can exceed length and
  survives restart.
- A slice cursor borrows the entire input. A stream borrows the offer
  during a call and keeps at most the two assertion widths plus one byte
  between calls. A caller retaining the match itself may need the whole
  source. Each hit returns one span and callers can copy up to eight
  subgroup spans. Collecting all hits can take input-sized space.

The [public caller](../../lodestone/crates/lodestone-regex/tests/retained.rs)
uses a test-only allocator on the calling thread. Run
`cargo test --locked -j1 -p lodestone-regex --test retained -- --nocapture`
and repeat with `--release` before `--test`. On macOS arm64, rustc
1.100.1 at `f32e086` plus captures and iteration, debug and release
reported the same requested bytes.

| Case | Peak live heap | Check |
|---|---:|---|
| One-byte hits, 32 then 262,144 bytes | 2,515 | 307 compiled and 2,208 scratch. No further request after the first two hits. |
| One capture over the same two lengths | 2,355 | Cancelling one step before settlement released scratch. |
| 2,046 optional bytes, 4,096 instructions | 885,363 | 196,627 compiled, compilation peak 393,515. Hit in 14,326 steps, exhausted at 14,325. One more instruction refused. |
| Both assertion widths 2,045 | 393,756 | The stream held 4,090 input bytes awaiting EOF, then 4,091 after probing a byte. The latter accounted for part of 336,776 live heap bytes including code. |

For the one-byte hits, the compiled handle, iteration cursor, one
`Progress` and one copied `Option<Range<usize>>` occupy 1,104 inline bytes.
The larger case accounts for 262,144 borrowed + 1,104 inline + 2,515 heap
= 265,763 bytes. This counts source length once and excludes extra caller
storage, allocator overhead, transient copies inside reallocation and
native stack frames. The observations apply to these cases only.

## From pattern to result

1. Parse into a span-carrying syntax tree with an explicit depth limit.
   Resolve scoped flags, escapes, classes and repetition counts. Lower to
   an ordered expression graph. Retain original spans through simplification.
2. Compute nullability, minimum and maximum width, assertion dependencies,
   mandatory literals and a bound on expanded instructions. Check additions
   and products before expansion. An unbounded width differs from overflow.
   Describe required left and right context to the caller.
3. Compile the graph to ordered branches, consumes, assertions and accept.
   Keep the program shareable. Allocate visited sets, queues, deferred
   assertions and optional capture registers in caller-owned scratch. A
   suspended cursor names the program and input generation.
4. Return half-open offsets in the original domain. A region can restrict
   eligible starts without redefining anchors. Support one-shot, resumable
   and iterator calls through the same cursor. Expose overlapping starts
   and successive non-overlapping matches as distinct policies. Keep
   replacement, highlighting and structural scoping with consumers.

## Delivery and rejection cases

| Step | Added capability | Must settle before promotion |
|---|---|---|
| Reference | Exhaustive bounded interpreter, tiny patterns and closed inputs | Hand-labelled traces, nested nullable loops, every input cut, rejection spans and work exhaustion. Never ship this as an unlimited fallback. |
| First pager | Ordered Thompson machine and fixed-width positive and negative assertions in both directions | `ab\|a` across a cut, greedy extension at an open tail, empty EOF, a lookbehind straddling the live floor, repeated previous on long failures. |
| Wider captures | Stream iteration and split, larger budgets, groups inside assertions | Compare the [fixed register copy](#capture-byte-spans) with save/restore and persistent histories. Set precedence for assertions. Require a replay policy for overlaps across expired reads. |
| Text | Opt-in UTF-8 scalar domain, Unicode properties, classes, word boundaries, line modes and case folding | Pin table version. Test invalid input, CRLF cuts, multi-byte boundaries, scoped flags and fold expansions. Preserve byte offsets. Choose simple or full folds explicitly. |
| Wider assertions | Bounded unequal alternatives, then variable and nested lookaround | Track actual context and dependency order. Compare concurrent captureless lookbehind with reverse summaries on replayable input. A negative unbounded lookahead may need EOF. Refuse unavailable history explicitly. |
| Advanced syntax | Atomic groups and possessive repeats if a compatibility profile needs them | Prove when lower-priority alternatives can be discarded. A backreference reads captured content and invalidates ordinary state merging. Evaluate it only in a separate explicitly budgeted profile. |

A profile advertises supported features at compile time. No silent switch
to an unbounded backtracker. Distinguish invalid syntax, unsupported
features, missing source capabilities and exhausted execution budgets.

## Performance strategy

Start with exact literals, then mandatory-literal filters feeding ordered
verification. For small automata test word bitsets against ordered queues.
For frequently reused patterns test a capped transition cache, including
adversarial eviction. SIMD or assembly must beat the portable caller
under sparse and dense candidates with identical seam handling. [R27](../research/search.md#experiment-r27)
is the negative control. Track cold compilation, scratch bytes, candidate
density, work per byte, first match and total forward and reverse iteration.

Keep a differential corpus per profile. Compare the shared subset with a
pinned external engine, logging disagreements in semantics separately.
For [general assertions](https://arxiv.org/abs/2311.17620), cost the
precomputation and memory footprint as well as the matching pass. Require
a bound on live retention or an explicit replay requirement.
