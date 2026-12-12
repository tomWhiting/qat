# Regex library roadmap

[First contract and incomplete input](../queries.md#regex) · [Reference cases](../research/search.md#experiment-r28)

**Proposed scope.** Preserve one observable matching policy across several
execution strategies. Ship a useful byte matcher with lookahead and
lookbehind before adding compatibility profiles. No dependency on terminal,
pipeline or JSON types.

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
