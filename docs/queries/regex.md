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
  Both kinds of parentheses group without capturing. `^` and `$` are absolute.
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
   assertions and later capture registers in caller-owned scratch. A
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
| Captures | Numbered and named groups, unmatched vs empty, branch priority, capture iteration and split | Tag capture boundaries on ordered paths. Compare copy, save/restore and persistent histories under a hard register budget. Repeated optional subgroups and captures inside assertions require explicit precedence tests. |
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
