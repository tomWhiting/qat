# jq library roadmap

[Initial semantics](../queries.md#json-and-jq) · [Number and error probes](../research/search.md#experiment-r28)

**Proposed scope.** Compile jq independently and run a filter on a single
value. The caller supplies input framing, capabilities and scheduling. A
standalone caller can use a borrowed JSON view or already materialised
values. Keep [JSON validation](../../lodestone/crates/lodestone-json/src/lib.rs) usable by
readers that preserve duplicates and original lexemes.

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

Compare the owned interpreter, borrowed interpreter and a direct JSON
walk for the same nested selection. Measure one lookup then repeated
lookups, sparse and dense keys, giant strings, escaped paths and rejected
records. Only cache structure when repeated access pays for its memory.
Give the [pipeline](pipeline.md) an adapter which pulls one output at a
time. The jq compiler owns every operator inside the quoted filter.
