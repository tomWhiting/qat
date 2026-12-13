# jq library roadmap

[Initial semantics](../queries.md#json-and-jq) · [Number and error probes](../research/search.md#experiment-r28)

**Available.** [Try a filter](../../lodestone/README.md#try-a-filter).
The [compiler](../../lodestone/crates/lodestone-jq/src/compile.rs) accepts
identity, ASCII identifier fields, array iteration, paths, pipes and
`select(.key == "text")` with an unescaped UTF-8 constant. A query borrows
at most 4,096 bytes and has at most 64 operations. Invalid syntax rejects
the query before execution. Object iteration returns a distinct runtime
error. Further rows below describe planned work.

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
