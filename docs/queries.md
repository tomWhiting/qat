# Search and query libraries

**[Lodestone](../lodestone/README.md).** The matcher finds the four digits in
`id=9021;` across any read cut. The [jq subset](queries/jq.md) runs independently.
The [pipeline engine](queries/pipeline.md) can drive both. [D23](decisions.md#2026-12-13--d23--library-boundaries)
and [D25](decisions.md#2026-12-13--d25--pipeline-execution) set the boundaries. Names for unbuilt components remain provisional.

| Independent caller | Responsibility | Status |
|---|---|---|
| [`lodestone-search`](../lodestone/crates/lodestone-search/src/lib.rs) | Exact byte literals, directional windows, overlap | Shipped |
| [`lodestone-json`](../lodestone/crates/lodestone-json/src/lib.rs) | Validate and select source spans, preserve duplicates and map decoded strings | [Nested selection](../lodestone/README.md#try-nested-selection) |
| [`lodestone-regex`](../lodestone/crates/lodestone-regex/src/lib.rs) | Compile once and search slices or streams | [Live in qat](research/search.md#pager-integration) |
| `lodestone-jq` | Compile a filter and generate ordered values from one input | [Selection subset](../lodestone/README.md#try-a-filter) |
| [Haematite caller](../ops-bench/haematite/README.md#query-a-pinned-range) | Run a compiled selection over pinned pages with a shared work budget and record-relative spans | [Single-shard trial](../ops-bench/haematite/check_query.py) |
| [`lodestone-pipeline`](../lodestone/crates/lodestone-pipeline/src/lib.rs) | Compose typed stages, explain order and account for work | [Live serial cursor](../lodestone/README.md#try-a-pipeline) |
| [Expression binding](../examples/pipeline/binding.rs) | Lower a closed stage vocabulary into the same typed plan as a direct Rust caller | [Example parity](../tests/binding.rs), no general query crate |
| Host | Choose sources, stage catalogue, authority, budgets and presentation | [Example adapters](../examples/pipeline/host.rs), reader integration open |

Each library must work in a small Rust program without the pager, a worker
process or a mandatory query language. Give each its own errors and tests.
Keep matchers independent of JSON. Keep jq grammar and coercions out of the JSON scanner.
Check the minimal dependency graph and release size for each standalone
caller. Extract a reusable adapter only when the same connection proves
useful in a second host.

## Regex

[Roadmap through captures, Unicode and general assertions](queries/regex.md)

**Available.** A standalone compiled matcher and [opt-in live regex](../README.md#use)
in the pager, including next, previous, cancel and wrap.
Keep the existing literal path and key bindings. Reuse the prompt and
source selection. A changed draft invalidates pending work. A syntax
error carries a pattern byte range and leaves the accepted search intact.

- The current byte matcher supports literals, classes, dot
  excluding LF, grouping, alternation, absolute boundaries, greedy and
  lazy repetition, and positive and negative fixed-width lookaround.
  Measure width in bytes. Reject unknown constructs, variable-width
  assertions and backreferences precisely. Capture extraction belongs
  to the separate [CaptureRegex](../lodestone/crates/lodestone-regex/tests/capture.rs)
  slice and stream API. It numbers up to eight groups in opening order and rejects
  captures within assertions. Only a settled winning path exposes groups. Treat
  Unicode text as a separate future mode with scalar boundaries.
- Compile once into an immutable program. Bound parser depth, expanded
  repetitions, instructions and assertion context before allocation.
  Keep reusable mutable scratch per scan. Account for epsilon closure
  and assertion work as well as consumed bytes. Yield on a work quantum
  and report hard budget exhaustion distinctly.
- For each permitted start take the first successful path by branch
  priority. Forward chooses the lowest start, backward the highest, with
  the same end at a given start. The pager and `Overlap::Allow` advance
  by one start, including after an empty hit. Slice callers can also
  [request disjoint matches](queries/regex.md#iterate-over-a-slice).
  Visit the final boundary once. Search
  limits constrain starts. Anchors and assertions see the full domain.
- [R34](research/search.md#experiment-r34) compares the ordered machine
  with a bounded interpreter. Retain that comparison for bitsets or
  [SIMD filters](research/search.md#experiment-r27).
  A set of active states alone can lose priority. Restarting at every
  start can rescan a long suffix quadratically. Measure total work across
  repeated next and previous on `a+` and a long failing `a+b`. Compare
  forward replay retaining the last eligible hit with a reverse candidate
  scan and forward verification. Reject a reversed greedy answer.

The pager supplies settled source bytes for [comment literals](../src/pager/syntax/comments.rs)
and [comment regex](../src/pager/search/scoped.rs). Each outer comment
is a separate input. Its delimiters, internal line breaks and nested
comments belong to that input. A line comment ends before LF or CRLF.
Anchors and lookaround use the same boundaries as consuming matches.
At a shared boundary merge identical spans and order distinct spans by
both endpoints ([D47](decisions.md#2026-12-14--d47--regex-within-comments)).
In Markdown, [D48](decisions.md#2026-12-14--d48--comments-in-markdown-fences)
limits each nested lexer to one fence body. The matcher receives source
bytes and learns nothing about the surrounding document format.
Keep token classification, decoding and source mapping outside the matcher.

### Incomplete input

Feed contiguous chunks with absolute offsets and an explicit end signal.
Read the new absolute offset from `next_offset()` after a hit, miss,
request for input, yield, exhaustion or error. With a positive work grant, each resume must consume bytes, advance
bounded internal work, produce an answer or identify the missing input.
A temporary empty read cannot settle absence. Carry bounded left
context and defer assertions for missing right context. If history expired,
request replay or surface unavailable context. Cancellation drops the cursor.

| Trace | Required result |
|---|---|
| `(?<=id=)[0-9]{4}(?=;)` over `id=90`, then `21`, then `;` | Wait twice, then emit [3,7) exactly once. |
| `a(?!b)` after `a` | Wait. A following `b` defeats it. EOF confirms [0,1). |
| `ab\|a` after `a` | The preferred branch can still win. Reversing branch order allows immediate publication. |
| `aba` over `ababa` | Starts 0 and 2 in forward order, 2 and 0 backwards. |
| `(?<!x)id` at a retained floor | Require the prior byte or proof of true domain start. |

Test every partition of the short traces, including a zero-byte feed,
both directions, a cancelled draft, an exhausted grant and resume. Add
nested empty repetitions and oversized counts. Charge each state at most
once per closure at a position. Compare the whole ordered span stream,
including no-match and error outcomes, before measuring throughput.

Study [captureless lookbehind](https://systemf.epfl.ch/blog/re2-lookbehinds/)
with concurrent assertion automata next. Evaluate [general lookaround](https://arxiv.org/abs/2311.17620)
separately. A reverse pass with a fact per position spends input-sized
storage. On a pipe, an unbounded negative lookahead can require EOF.

## JSON and jq

[Roadmap through functions, updates, generators and modules](queries/jq.md)

**Available independently.** [Try a nested selection](../lodestone/README.md#try-nested-selection).
Choose the access pattern before deciding what to retain.

- `Value::parse` borrows one complete record. `children()` walks immediate
  children in source order with quoted key tokens where present. Every
  child has its original spelling and record-relative span. A walk can
  rescan nested containers when descending. No tree or index is built.
- [KeyScan](../lodestone/crates/lodestone-json/src/keys.rs) searches
  exact decoded object names at all depths. Use the same compiled key
  across consecutive feeds. Restrict starts by the first interior byte.
  Finish validates the entire record and releases the first or last
  eligible interior span in its original spelling. [Cut tests](../lodestone/crates/lodestone-json/tests/keys.rs)
  distinguish duplicate names, a surrogate pair and malformed tails.
  [`finish_member()`](../lodestone/crates/lodestone-json/tests/members.rs)
  releases the same occurrence and its complete value range. The key
  excludes its quotes. The value includes string quotes or container
  delimiters and excludes adjacent whitespace.
- To [recheck up to two saved members](../lodestone/crates/lodestone-json/tests/held.rs),
  set slots 0 and 1 on a fresh `Held` before input. Use `feed_held`
  with the same scan, held set and compiled names from the first byte
  through the last. Passing no name for a slot abandons it. On valid
  input `finish_held` returns the ordinary search result and one optional
  verdict per slot. A positive verdict checks decoded name and exact
  key and value spans, independently of the search bounds. A value can
  change in place without changing its span.
- [`Value::same_name_with`](../lodestone/crates/lodestone-json/tests/names.rs)
  compares two validated string tokens with bounded cancellation intervals.
  Compare UTF-16 units so an isolated surrogate cannot alias U+FFFD.
- `Selector::new(steps, limit)` accepts up to 1,024 typed steps. `Key`
  matches decoded object names, `Index` a zero-based array position and
  `Each` every immediate value. Preserve duplicate occurrences. Missing
  steps or incompatible containers yield no output. An empty path selects
  the root. Feed consecutive chunks. Only `finish()` releases ordered spans.
  A malformed sibling invalidates the entire selection and takes precedence
  over output exhaustion. The table projection still uses provisional
  `Scanner` events. All three callers share one grammar.
- `Value::decode` visits provisional UTF-8 runs with their original ranges.
  An isolated surrogate fails strict decoding. The display preview can
  preserve its spelling. `source_span` walks the string again to translate
  decoded byte boundaries, rejecting an interval that splits one escape.
  [Combined tests](../tests/selection.rs) compare decoded regex hits and
  source spellings, including the escaped-only control.
- [R39](research/search.md#experiment-r39) compares one selection and
  repeated use of the same path. Retain spans only within a source
  generation and a caller budget. For replay, the host owns an immutable
  source or sufficient retained input.

**Available independently.** The [selection interpreter](queries/jq.md)
runs identity, field lookup, object and array iteration, constant indexing from
either end, optional access, scalar comparisons, field presence via
`select(has("key"))` and pipe on a validated value. General expressions,
standalone `has` and comma remain open.
Keep jq's own pipe operator inside jq. Accept parsed values so another
host need not serialise and reparse every record. Compare borrowed traversal
against a simple owned tree. Make retention beyond the input lifetime
explicit and charged.

Follow [jq generator semantics](https://jqlang.org/manual/) for the supported
subset. Missing field access yields null. Presence remains observable with
`has`. Resolve duplicate names to their last value for jq lookup. Preserve
all occurrences in the reader. Compare numbers exactly within a bounded
decimal budget and reject arithmetic until its rounding policy is explicit.
Keep syntax errors, zero outputs, null and errors after a valid output
distinct. [R28](research/search.md#experiment-r28) and
[R40](research/search.md#experiment-r40) supply executable cases for the
[compiler experiments](queries/jq.md#compiler-experiments).

## Composition

[R46](research/pipeline.md#experiment-r46) compares the [typed pipeline](queries/pipeline.md)
with a direct walk of the same inputs.
For each output of `.messages[] | select(.role == "assistant") | .content`,
match `(?<=id=)[0-9]{4}(?=;)` on the decoded string. The host chooses whether
to return spans or retain the containing record once. Clearing a filter
restores the original selection where possible.

- In JSON source `"id=\u0039021;"`, decoded bytes [3,7) correspond to
  source bytes [4,13) including the escape. Preserve occurrence and input
  generation. A computed value may have no exact source range.
- In `"id=9021;id=\u0039021;"` expect two ordered hits at decoded byte
  ranges [3,7) and [11,15), mapping to [4,8) and [12,21) relative to the
  opening quote. A record predicate retains one record. Compare each
  policy with its own direct loop. Include the escaped-only case above
  so a raw search cannot pass on the first spelling alone.
- [Select the field and decode once](../tests/selection.rs). The JSON
  string `"id=\\u0039021;"` yields a literal backslash. A second decode
  would invent an ID. Require zero hits and zero retained records for
  this case and for an ID found only in a different field, whether the
  requested field is missing or present with a near miss.
- Pull outputs on demand. When the caller requests one value, pause
  before the next. Stopping the consumer cancels upstream work. Charge work,
  retained bytes and outputs across the whole input, including fan-out.
- Keep flags, field selection, deadlines, refusal codes, worker isolation
  and allowed operations with the host. Exercise a typed builder first. Add
  the pipeline expression frontend once it lowers to the same plan. Test that invalid
  queries fail before reading records and that an interrupted or expired
  scan cannot report a global miss.

Measure cold compile, time to first settled result, complete traversal,
peak retained bytes, allocations and maximum work between cancellation
points. Compare against direct calls and the [runtime reference](research/runtime.md#experiment-r13).
Reject a shared layer that changes ordering, errors, source identity or
resource bounds.
