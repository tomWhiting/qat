# jq library roadmap

[Initial semantics](../queries.md#json-and-jq) · [Number and error probes](../research/search.md#experiment-r28)

**Available.** [Try a filter](../../lodestone/README.md#try-a-filter).
The [compiler](../../lodestone/crates/lodestone-jq/src/compile.rs) accepts
identity, ASCII identifier fields, quoted names such as `.["a b"]`,
array iteration, constant array
indices such as `.[0]`, `.a[2]` or `.[-1]`, a trailing `?` on one field,
index or array iteration, paths, pipes and
`select(has("key"))`, `select(KEY == CONSTANT)` or `select(KEY != CONSTANT)`, where the constant is
a JSON string, number, `null`, `true` or `false`. A query borrows
at most 4,096 bytes and has at most 64 operations. Invalid syntax rejects
the query before execution. Further rows below describe planned work.

### Field presence

`select(has("decision"))` emits the original object once if it has that
immediate member. The value can be `null` or `false`. Missing members and
null inputs yield no output. Other non-object inputs give a type error.
Quoted names compare by decoded spelling. A following `.decision` returns
the last matching member with its own source span.

The [selection](../../lodestone/crates/lodestone-jq/tests/has.rs) costs
one instruction plus the bytes of the object opened for lookup, including
on a miss. It uses the existing cancellable field walk. Only a single
constant JSON string inside this predicate is supported. Standalone
`has`, numeric arguments and computed keys are rejected at compile time.

### Names and comparisons

A quoted name is a JSON string token, validated by the JSON grammar when
the query compiles and borrowed from the query. It matches an input name
when both decode to the same text, so escaped and literal spellings agree
and the last decoded duplicate wins. Its charge is that of an identifier.
Unknown escapes, control bytes, interpolation and isolated surrogate
escapes reject the query at the offending byte, as jq rejects them in a
string literal. As in jq 1.7, a string may follow a dot, as in `."a b"` or
`.a."b"`, and a bracket may follow a dot, as in `.a.[0]`, `.a.[]` or
`.a.["b"]`. Each compiles to the same instruction as its bracket
spelling. A space between the dot and the string is not accepted.

A selection compares decoded text, so `"\u0061"`, `"a"` and an escaped
input spelling agree. Only a string can equal the text. A name and text
without escapes compile to the same instruction as before and keep the
paired walk. A selection that needs decoding falls back to the general
path, with the same charge, provenance and errors.

Numbers compare as exact decimals, as jq 1.7.1 compares literals. Signs,
every significant digit and the position of the first one must agree, so
`1.0 == 1` and `1e2 == 100` hold while `1.000000000000000000001 == 1`
does not. All zeros are equal. Exponents of any length are compared
digit by digit from the right with a signed carry. No value passes
through binary floating point. Beyond jq's own exponent range jq treats
such numbers as equal, so `1e1000000000000000000 == 1e999999999999999999`
is a known difference: this library answers exactly. A missing field
equals `null`. Only a string equals text, only a number equals a number,
and `!=` is the negation. A number constant charges its spelling length
on each comparison, which bounds the query side. The record side lies
within the opened object. Every pass checks for cancellation at least
every 4,096 bytes. The constant is located once when the query compiles.

Object iteration follows jq. Values appear in the order each decoded
name first occurs, holding the value and source span of its last
occurrence. Escaped and literal spellings of one name are the same
member. The object's opening is charged in full, then each member costs
one full rescan, charged before it starts, whether it produces a value
or is a later duplicate. A name comparison scans at most the shorter
spelling and its quotes, so a rescan stays within the object's bytes.
Work is quadratic in the member count but known from the object, and a
large object reports exhausted work rather than a partial answer. The
frame holds the object and a member position only, uses no heap and
checks for cancellation during every scan and comparison.

An index past the end, or into null, produces a computed null. Indexing
any other kind is a type error. A source null remains distinct from a
missing element. Each index opens its array once, charged in full before
the scan, and stops at the element. Positions beyond `usize` find no
element. `.[-0]` is the first element.

Up to 64 from the end, one pass keeps the latest elements in fixed
storage and costs one opening. Further back, the query compiles to a
count followed by a fetch, charged two openings before the first scan,
found or not. The charge is therefore known from the query and the array
size. An overflowing charge reports exhausted work. Each lookup uses
bounded stack storage and no heap, and checks for cancellation as it
scans.

A `?` applies only to the field, index or iteration it follows. When that step
meets the wrong kind, its branch ends with no output and iteration
continues. The instruction is still charged. Budgets, cancellation, an
earlier step and a later step are never suppressed, so `.a.b?` still
fails on a number. Null remains a null result for a field or index.
`.[]?` produces nothing for null, a number, a string or a Boolean, and
iterates arrays and objects as `.[]` does.

Fractional positions, slices, expressions, the `.a.[0]` spelling, `?` on
identity or a selection, and a repeated or separated `?` are
rejected at compile time pending design. jq accepts them, so a rejection
is a known difference, never a silent change of result.

The [cursor](../../lodestone/crates/lodestone-jq/src/run.rs) traverses
one validated value in array order with fixed storage. Last decoded key
wins. Distinguish a source null from a missing field. Pulls preserve
earlier outputs on error. An error ends the run. The [comparison](../research/search.md#experiment-r42)
checks order, spellings and errors. See [replay identity](pipeline.md#determinism-and-identity).

Default per-run limits are 1 MiB of input value, 16 Mi work units and
65,536 outputs. Charge one unit per instruction plus the size in bytes of
each container opened, including revisits. The host pays for validation,
retaining the backing record and serialisation. Drop at an output or use
`Run::pull` for cooperative cancellation. Check before each branch, during
child traversal and equality, and immediately before publishing a value.
A cancelled run is terminal. Use `Value::parse_with` to interrupt host
validation too. The uncancellable entry points remain available.
`Run::remaining_work` reports unspent units at each suspension. A rejected
charge spends nothing. `Error::is_incomplete` distinguishes interruption
by a safety cap or cancellation from an evaluation error. Apply the
[completion rules](pipeline.md#completion-and-reuse) before reusing results.

[R44](../research/search.md#experiment-r44) covers the 4,096-byte scan
interval, including long padding around a one-byte value. The bound is
on source progress during a scan. Callback duration, blocking I/O and
time to display are separate. Recheck query generation at publication
because a newer request can race the last cancellation check.

For JSONL membership, `Query::any_truthy` stops at the first output
other than false or null. Later errors are unobserved. Count iterators
at compile time. Zero or one uses one frame, more uses the full cursor.
For a sole iteration ending in a string selection and a field projection,
the [paired walk](../research/membership.md#experiment-r52) collects
both last decoded keys while locating the end of the element. It can
compare the first value within the unused scan interval. An oversized
comparison gets its own checks. A successful predicate still incurs the
projection instruction and object charge before publication. Other
branches retain instruction dispatch. No object index survives the call.

## Execution model

- Parse with spans, including nested interpolations and patterns. Resolve
  lexical variables, labels, functions by name and arity, imports and
  builtins before reading input. Parameter filters and captured values
  have different calling conventions.
- Lower to a resumable generator program. A run owns explicit value,
  environment, continuation, error-handler and path stacks. A pipe feeds
  each left output into the right filter. A comma reuses its input for the
  next arm. A downstream pause can fall between any two outputs or before
  a later error. Use an interpreter as the reference for a compact VM.
- Carry borrowed slices until a value escapes its window. Charge retained
  input, constructed nodes, decoded bytes, decimal digits, call frames,
  work and output expansion separately. A user catch must never suppress
  host cancellation, expired input or exhausted resource limits.
- Preserve exact source paths for borrowed values. Computed values may
  carry parentage without an exact span. A path used for assignment is a
  structured key/index sequence. Do not confuse it with a byte offset.

## Compatibility ladder

| Delivery | Surface | Discriminating cases |
|---|---|---|
| Selection | [Initial subset](../queries.md#json-and-jq), negative indices, slices, iterators and optional access | Missing, null, empty, late failure, escaped duplicate keys and a malformed skipped sibling. |
| Expressions | Arrays and objects, interpolation, variables, comparisons, Boolean and arithmetic operators, alternatives and conditionals | Arrays collect all outputs. Object fields can multiply results. Test false vs zero, preservation of long decimals, rounding and division by zero. |
| Abstraction | Destructuring, user functions, filter arguments, closures, recursion, tail calls, labels, break and try/catch | Lexical shadowing, filter invoked twice, suspended exception, mutual recursion and deep inputs under a fixed stack budget. |
| Reductions | [reduce and foreach](https://jqlang.org/manual/v1.7/), range, map, paths, recursive descent and walking | Empty input, multiple initial states, intermediate emissions and cancellation inside a reducer. Distinguish streamed results from collection. |
| Updates | [Assignment and update assignment](https://jqlang.org/manual/), deletion, getpath, setpath and delpaths | Original vs selected input on the right, zero or multiple replacements, shared prefixes and shifting array indices. Updates construct values. Files stay read-only. |
| Library | Strings, encoding, ordering, grouping, sets, math, date functions and optional regex builtins | Pin collation, precision, locale and time policy. Define regex flavour and convert byte positions to jq string units. Keep the matcher adapter optional. |
| Embedding | Modules, imports, external bindings, further inputs and streaming events | Host-supplied resolution with cycle and version checks. Reproducible runs receive explicit inputs. No implicit environment, file or process access. |

Track each grammar production and builtin as supported, deliberate
difference, capability required or pending. Pin the reference version for
each compatibility run. Compare ordered outputs and the point of failure
with jq. Use jaq as another observation where the two disagree. Keep
lexical preservation, mathematical equality and arithmetic rounding as
three decisions. [R28](../research/search.md#experiment-r28) shows why a
round trip through a single floating-point representation loses information.

## First integration

The [reader](../../README.md#filter-json-lines) calls the borrowed
interpreter directly. A truthy result settles membership for one record,
including when a later pull would fail. The [pipeline example](../../examples/pipeline/host.rs)
instead requests a stream. Keep both policies outside the interpreter.

Compare the owned interpreter, borrowed interpreter and a direct JSON
walk for the same nested selection. Measure one lookup then repeated
lookups, sparse and dense keys, giant strings, escaped paths and rejected
records. Only cache structure when repeated access pays for its memory.
The [pipeline](pipeline.md) adapter pulls one output at a time. The jq
compiler owns every operator inside the quoted filter.

## Compiler experiments

[R49](../research/compiler.md#experiment-r49) exercises a family of
four-instruction programs. The reference case is

```jq
.messages[] | select(.role == "assistant") | .content
```

[R40](../research/search.md#experiment-r40) pins outputs and exit status
against jq and jaq. A missing field, a number and a string can all reach
the caller before a later type error. The compiler must preserve that
prefix. A consumer that stops after the first output need never request
the failing message.

The instruction interpreter, owned model and fused cursor agree on
selected cases. The owned model covers values and failure only. The
fused cursor preserves per-pull origins and charges. Keep these as controls
for a future generator VM. Add handler stacks, environments and nested
resumption one at a time. Recheck both early drop and full consumption.

### What can the compiler prove?

Extend the [shape model](../../research/compiler/shapes.rs) to nested programs. [MLsub and biunification](https://www.bcs.org/media/2128/algebraic-subtyping.pdf)
suggest separating what a producer can supply from what a consumer needs.
[MLstruct](https://cse.hkust.edu.hk/~parreaux/publication/oopsla22a/)
provides a model for structural records, unions, intersections and negation.

- A successful role comparison narrows the object on that branch. It
  establishes neither presence nor type of `content`. Model missing keys
  separately from JSON null until field access. Resolve escaped duplicate
  names before relying on the test.
- Track value shape separately from output count bounds and possible
  failure after output. Equality of two single values can produce one
  Boolean. `select((true,true))` can produce two identical records.
  An existence test would lose one.
- Limit analysis steps and distinct shapes per site. On exhaustion widen
  to unknown and run the general operation. Guard any assumption based on
  observations. Compare checks removed, compile time, memory and actual
  record throughput on homogeneous and alternating shapes.

### When is storage reusable?

Borrow unchanged spans first. Measure retained source bytes as well as
allocations. A tiny suspended result can pin a large record. Compare copying
the result with retaining its window under the same budget.

[R50](../research/compiler.md#experiment-r50) measures one owned array
with a suspended reader. Once updates exist, compare copying and shared
immutable nodes with [Perceus](https://www.microsoft.com/en-us/research/publication/perceus-garbage-free-reference-counting-with-reuse-2/)-inspired
last-use and reuse analysis. Only reuse uniquely owned constructed storage.
Count references held by suspended arms, handlers and escaped results.
In `(.v | .[0] = 7), .v` the second arm must still see the original array.
Check release on cancellation, error and early drop. Measure peak live
bytes, copies and reference count operations.

### When does compilation pay?

[R49](../research/compiler.md#experiment-r49) tested key comparison.
[R51](../research/compiler.md#experiment-r51) switches a whole element
between Rust and native scanning. A static entry with data operands
matched the installed body closely. [R52](../research/membership.md#experiment-r52)
measures the portable walk and static probes through the reader.
Revisit [copy-and-patch compilation](https://arxiv.org/abs/2011.13127)
for a region where specialising control flow can remove more work.
Keep the VM available everywhere.
A failed guard after output must resume at the same instruction and
generator position with the remaining budget. Restarting the record can
duplicate results or charge work twice.

Report time to first result, steady time per record, build and patch time,
code bytes and peak memory. Include short queries, repeated scans, frequent
guard failures and cancellation. For positive savings per record, divide
setup cost by those savings to estimate break-even, then test either side
in the caller. Require trace parity, bounded code storage, a reviewed
executable-memory policy and native Apple silicon and Linux evidence before
shipping. Keep compiler setup out of normal reader startup.
