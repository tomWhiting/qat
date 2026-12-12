# Lodestar

Lodestone is a family of independently useful search and query libraries.
A reader, a storage engine and a workflow runtime should each be able to
use one without adopting the others.

The two architectural discussions below are preserved as design history
from 13 December 2026. Operational updates are omitted. Names, diagrams,
examples and figures in the discussions express intent. Consult the
[current map](README.md), [ledger](../docs/decisions.md) and
[experiments](../docs/research.md) for implementation status.
The [reader's original north star](../NORTH_STAR.md) stands separately.

---

# The bigger picture

I think we're arriving at a particularly interesting architecture here. We're effectively designing four independently valuable libraries, with qat as their first demanding consumer.

```text
                     qat
                      │
              Pipeline engine
              ┌───────┴───────┐
              │               │
          Regex engine     jq engine
                              │
                         JSON engine
```

Each library remains directly usable. Haematite could adopt any combination of them, as could entirely unrelated projects.

## 1. Regex — the next frontier

[Full design](../docs/queries/regex.md)

This is probably where I'd start having the most fun with the computer science.

The central idea is to compile a pattern into an immutable program, analyse its properties, and select an execution strategy appropriate to that particular pattern.

| Pattern | Candidate execution strategy |
|---|---|
| `hello` | Existing literal matcher |
| `error\|warning` | Multiple literal matching |
| `[0-9]{4}` | SIMD classification |
| Small regular expressions | Bit-parallel automata |
| General regular expressions | Ordered Thompson NFA |
| Repeated, suitable patterns | Bounded DFA cache |
| Lookaround | Assertion automata |

These are proposed strategies. Each needs to earn its place through measurement.

### Lookahead and lookbehind

I'd like these in the **first genuinely usable implementation**.

For example, suppose you're examining logs and want to find just the numerical identifier in:

```text
user_id=9021; status=active
```

You could search with:

```regex
(?<=user_id=)[0-9]+(?=;)
```

The matcher would return `9021`, preserving its exact source position.

The initial implementation would support positive and negative fixed-width assertions. From there, we could work toward variable-width and nested assertions.

The really interesting research question is how far we can take lookaround while maintaining predictable execution time and memory consumption. There are promising approaches involving concurrently evaluated assertion automata.

### The full-fat version

Eventually, I'd like to explore:

- Named and numbered captures.
- Greedy and lazy quantifiers.
- Unicode properties and character classes.
- Word boundaries and scoped flags.
- Variable-width lookaround.
- Atomic groups and possessive repetitions.
- Streaming execution across arbitrary input boundaries.
- Efficient forward and backward iteration.
- Optional, explicitly budgeted support for more expensive constructs.

Backreferences deserve their own design investigation. They fundamentally change what information the matcher must retain.

### Where assembly comes in

I'd keep assembly firmly on the table.

A particularly compelling possibility is generating a specialised candidate filter from the pattern's structure. The filter could examine dozens of bytes simultaneously, eliminating impossible match positions before invoking the more expensive matcher.

We already have some valuable negative evidence here. Our earlier hand-written NEON experiment didn't consistently beat the intrinsics implementation. That tells us where to investigate next.

I'd be especially interested in bit-parallel automata, combined character classification and eventually specialised machine-code generation, provided the measurements justify it.

## 2. JSON — the foundation for jq

This deserves to remain a substantial library in its own right.

Consider a 6 MB JSON record containing hundreds of nested fields. You want one value buried somewhere inside it.

Ideally, we should be able to:

- Validate the record.
- Traverse to the requested value.
- Borrow its original bytes.
- Decode only what is required.
- Retain its exact source location.
- Avoid constructing an entire object tree.

For repeated queries, we could investigate a lazily constructed structural index.

There are several fascinating competing approaches here, including structural bitmaps, selective parsing, borrowed value representations and SIMD-assisted structural discovery.

The workload should determine when indexing becomes worthwhile. A single field lookup and a thousand repeated queries against the same record have very different economics.

We've already made a small step towards this today. The new table decoder works on bounded JSON string prefixes without needing to allocate the complete decoded string.

## 3. jq — a proper generator language

[Full design](../docs/queries/jq.md)

I would approach jq as a programming language implementation.

The really important characteristic of jq is that an expression can produce **zero, one or many values**.

Take this expression:

```jq
.messages[]
| select(.role == "assistant")
| .content
```

Imagine the input contains 100,000 messages.

The evaluator should be able to return the first matching message, suspend execution, and resume precisely where it stopped when the caller asks for another.

That leads naturally towards a resumable interpreter with explicit execution state.

```text
Source expression
       ↓
Parser and syntax tree
       ↓
Name resolution and analysis
       ↓
Compiled generator program
       ↓
Resumable virtual machine
       ↓
Ordered output values
```

I'd build a straightforward reference interpreter first, then use it to verify the more ambitious execution engine.

### Implementation roadmap

| Stage | Capabilities |
|---|---|
| 1. Selection | Fields, indices, iteration, optional access, pipes, `select`, `has` |
| 2. Expressions | Arithmetic, comparison, conditionals, variables, object and array construction |
| 3. Abstraction | Functions, closures, recursion, destructuring, error handling |
| 4. Generators | `reduce`, `foreach`, recursive descent, mapping and traversal |
| 5. Updates | Assignment, update expressions, deletion and path operations |
| 6. Standard library | Strings, mathematics, grouping, sorting, encoding and regex |
| 7. Embedding | Modules, external bindings, supplied capabilities and streaming interfaces |

### Numerical correctness

One of the most interesting findings from our existing investigation was this expression:

```jq
[.v, (.v + 0)]
```

Given:

```json
{"v": 9007199254740993}
```

Our reference runs produced:

| Implementation | Result |
|---|---|
| jq 1.7.1-apple | `[9007199254740993,9007199254740992]` |
| jaq 3.1.2 | `[9007199254740993,9007199254740993]` |

Adding zero changed the number in one implementation.

I'd like us to make deliberate decisions about numerical representation, lexical preservation, exact comparisons and arithmetic rounding. Compatibility differences should be explicit and independently tested.

This is particularly important if Haematite eventually uses the library.

## 4. The pipeline engine — the most interesting architectural opportunity

[Full design](../docs/queries/pipeline.md)

I think your instinct about making this a first-class component is absolutely worth pursuing.

Imagine writing something along these lines:

```text
events
  | jq('.messages[] | select(.role == "assistant") | .content')
  | matches('(?<=id=)[0-9]{4}(?=;)')
  | limit(5)
```

That's illustrative proposed syntax.

The pipeline engine would understand how to compose these operations, validate them, reason about their properties and execute them efficiently.

The individual languages retain their independence.

### What a stage would describe

Every registered stage would provide information about its behaviour.

| Property | Example |
|---|---|
| Input type | JSON value |
| Output type | String |
| Cardinality | Zero to many |
| Ordering | Preserves input order |
| Determinism | Deterministic |
| Required fields | `messages`, `role`, `content` |
| Execution | Resumable |
| Memory | Bounded scratch and retained values |
| Provenance | Preserves source spans |
| Capabilities | No external access |

That information gives the optimiser something meaningful to work with.

It also creates a natural extension mechanism. A database host could register indexed scans, a mathematical host could register formulas, and eventually LuaD could provide programmable stages under an appropriate execution contract.

Adding a new stage shouldn't require modifying a giant central enumeration of everything the engine knows how to do.

### Query planning

I'd separate logical planning from physical planning.

The logical plan describes what the user wants.

```text
Read records
    ↓
Extract messages
    ↓
Filter by role
    ↓
Extract content
    ↓
Match identifiers
    ↓
Take five
```

The physical plan describes how to achieve it.

```text
Positioned record scan
    ↓
Selective JSON traversal
    ↓
Fused predicate and projection
    ↓
Borrowed string matcher
    ↓
Stop after fifth output
```

Depending on the host, the same logical query might use an index, an in-memory collection, a file or a live stream.

### Optimisations worth investigating

- Predicate pushdown.
- Projection pushdown.
- Operator fusion.
- Late materialisation.
- Reusing parsed structure across stages.
- Bounded top-k selection.
- Batched execution.
- Ordered parallel execution.
- Adaptive execution based on observed selectivity.

I'd also love to give it a genuinely useful `explain` facility that reports actual execution statistics.

For example, an illustrative report could look like:

```text
Records examined          14,283
Records materialised           5
JSON values decoded           83
Regex candidates             112
Matches returned               5
Peak retained memory       48 KiB
```

That would make the engine itself an excellent tool for investigating performance.

### We've already started testing this

The [pipeline experiment](../research/pipeline.rs) has now passed **23,328 differential execution traces** against direct Rust iterators.

It also exposed two important counterexamples.

Combining consecutive limits is safe under the tested conditions:

```text
limit(100) | limit(20) | limit(5)
```

can become:

```text
limit(5)
```

Moving limits across arbitrary generators or filters can change the number of results, hide errors and alter how much input gets consumed.

This is exactly the sort of behaviour I want our optimiser to reason about before it attempts a transformation.

## 5. How I'd organise the eventual workspace

Conceptually, something like:

```text
crates/
├── qat-json/
├── qat-regex/
│   ├── syntax/
│   ├── compile/
│   ├── analyse/
│   └── execute/
├── qat-jq/
│   ├── syntax/
│   ├── compile/
│   ├── runtime/
│   └── builtins/
├── qat-pipeline/
│   ├── logical/
│   ├── physical/
│   ├── optimise/
│   └── execute/
└── qat-query/
    ├── syntax/
    ├── catalogue/
    └── adapters/
```

These are proposed boundaries. I'd extract smaller crates whenever a component establishes a useful independent interface.

The important architectural distinction is that the pipeline engine can exist completely independently of the query language. Haematite could use its existing syntax frontend and compile into the same underlying execution machinery.

That is potentially where the greatest reuse lies.

## Where I'd go next

My preferred order remains:

1. **Regex compiler, reference interpreter and first production matcher**, including lookaround and interactive integration.
2. Nested JSON traversal and structural indexing experiments.
3. Standalone jq compiler and generator runtime.
4. Production pipeline execution with real adapters.
5. Optimisation research across the combined workload.

We can continue running independent pipeline experiments alongside the earlier stages.

I think there's a genuinely compelling possibility here of producing several small, exceptionally well-engineered libraries with usefulness well beyond qat. The discipline will be ensuring that every one of them earns its existence independently.

---

# Lodestone and the build system

I really like both of these ideas. And I think they're related in quite a useful way.

## 1. Lodestone

I'd adopt the name now.

I've had a look back through Haematite's design material, and Lodestone already has a history as the computational and query layer. I think what we're designing here is a natural evolution of that original idea.

I'd draw the conceptual boundary like this.

| Project | Responsibility |
|---|---|
| **qat** | Reading, presentation, navigation and interactive exploration |
| **Lodestone** | Search, structured data, expressions and query execution |
| **Haematite** | Storage, persistence, indexing and retrieval |
| **LuaD** | Deterministic programmable extension |

These are independently useful systems which happen to compose particularly well.

### Project organisation

I'd be inclined to establish the distinction physically within this repository, while keeping a single Cargo workspace.

```text
qat/
├── src/
├── crates/
│   ├── qat-source/
│   ├── qat-view/
│   ├── qat-session/
│   ├── qat-terminal/
│   ├── qat-index/
│   └── qat-table/
│
├── lodestone/
│   ├── crates/
│   │   ├── lodestone-search/
│   │   ├── lodestone-regex/
│   │   ├── lodestone-json/
│   │   ├── lodestone-jq/
│   │   ├── lodestone-pipeline/
│   │   └── lodestone-query/
│   └── docs/
│
├── research/
├── docs/
└── Cargo.toml
```

I'd move the existing `qat-search` and `qat-json` libraries into Lodestone. I'd also consider the underlying CSV/TSV parser as a candidate, leaving table presentation with qat.

The dependency direction would be quite deliberately enforced.

```text
       qat                 Haematite
        │                      │
        └──────────┬───────────┘
                   │
               Lodestone
                   │
          Optional LuaD adapter
```

Lodestone should have absolutely no knowledge of either consumer.

One particularly important distinction I'd make within Lodestone itself is between the **query language** and the **query engine**. Haematite's existing grammar could eventually become one frontend to the engine. The engine should also be perfectly usable through a Rust API without parsing a query string at all.

I'd retain the historical Lodestone design decisions and reconcile them with our new proposals before settling those interfaces. There could be some valuable thinking in the original material that we haven't incorporated yet.

### Why I think the name matters

It changes the questions we ask during development.

When designing `qat-regex`, it's easy to unconsciously optimise an interface around interactive terminal search.

When designing `lodestone-regex`, we immediately have to consider:

- A terminal searching a 10 GB file.
- A database filtering millions of individual values.
- A streaming log processor.
- A library consumer supplying its own memory and execution budgets.
- A query evaluator repeatedly invoking a compiled expression.

That broader perspective is healthy, provided we resist speculative abstraction.

## 2. Using qat as a proving ground for fuck2

**Yes. I'd very much like to do this.**

I checked the current workspace, and I think it's an unusually good candidate.

We have eight local library crates, one executable, no external production dependencies, `proptest` in development, aggressive release optimisation, platform-specific compilation flags, Clippy, nextest, Python PTY integration tests, Kani, Verus and mutation testing.

There's already quite a lot of interesting build-system behaviour here.

And the relatively simple dependency graph is actually an advantage for a number of the experiments I'd like to conduct.

### What we could investigate

| Experiment | Question |
|---|---|
| Cold builds | What is the minimum overhead of constructing and executing the build graph? |
| No-op builds | How close can we get to doing genuinely no work? |
| Incremental compilation | What is the smallest correct invalidation set? |
| Parallelism | How efficiently do we exploit independent compilation units? |
| Cache correctness | Are all relevant compiler inputs represented in the action identity? |
| Toolchain isolation | Can two machines produce equivalent artefacts? |
| Test selection | Can we establish precisely which tests must rerun? |
| Cross-compilation | Are host and target dependencies properly distinguished? |
| Whole-program optimisation | Can we preserve Cargo's release characteristics and runtime performance? |
| Build-system memory | What does the daemon, graph and worker infrastructure cost on a small project? |

The last one particularly interests me.

A build system that performs beautifully on an enormous monorepo can still have substantial fixed costs. A small project makes those costs much easier to isolate and investigate.

### Some very specific experiments

Suppose we change a private function inside `lodestone-regex`.

I'd want to examine:

- Which compilation actions execute?
- Which downstream actions are invalidated?
- Which downstream actions actually produce different outputs?
- Which tests rerun?
- How much CPU time was spent establishing that nothing else needed to change?

Then repeat the experiment with a public function signature change, a comment change, a compiler flag change and a test-only change.

We could build a really nice corpus of controlled changes with known consequences.

And because qat cares so much about runtime performance, we can go further than simply measuring build latency.

**We can measure the quality of the executable produced by the build system.**

That means binary size, generated assembly, startup time, throughput, memory footprint and potentially identical machine code where the compilation conditions permit it.

Our existing R13 benchmark gives us a starting point.

## 3. I'd keep Cargo

At least for the foreseeable future.

I looked at the current monorepo's build conventions, including buckgen's generated `FUCK` files and associated data. I'd preserve that general principle here.

Cargo manifests remain the authoritative description of the Rust packages and their dependencies. fuck2 gets a generated representation of that graph.

```text
              Cargo.toml
              Cargo.lock
                   │
          ┌────────┴────────┐
          │                 │
        Cargo            buckgen
                            │
                          fuck2
```

I'd aim for something like:

```sh
just check
just check-fuck2

just build
just build-fuck2

just bench-build
just compare-builds
```

Initially, Cargo remains the reference implementation of the build.

I'd want to avoid maintaining two independent descriptions of the same project. That would introduce exactly the sort of configuration drift we've been trying to eliminate elsewhere.

I'd also keep the public project accessible to somebody who has never heard of fuck2 and just wants to build qat with Rust.

### What this won't exercise

There are some important areas where qat will provide comparatively little coverage:

- Large external dependency closures.
- Complex Cargo feature unification.
- Extensive procedural macro graphs.
- Native dependency builds and build scripts.
- Distributed execution at monorepo scale.

We could introduce isolated synthetic build fixtures for those later, without compromising qat's production dependency policy.

## 4. The engineering opportunity

There's something I particularly like about the combination of these projects.

We could establish a small reference environment for our broader Rust engineering practices.

| Area | Proving ground |
|---|---|
| Runtime performance | qat |
| Algorithms and reusable libraries | Lodestone |
| Deterministic execution | LuaD |
| Persistent data systems | Haematite |
| Build performance and correctness | fuck2 |
| Verification and engineering discipline | Across all five |

The work we've already done on research records, negative results, performance budgets, proof coverage, mutation testing and architectural decisions could become a transferable engineering methodology.

I'd like to extend that to build engineering with the same level of scientific discipline. Every optimisation should have an observable claim, a reproducible workload, a reference implementation and an explicit rejection condition.

## My recommended order

1. **Establish Lodestone's identity.** Reconcile the existing design history, define boundaries and reorganise the existing reusable crates.
2. **Capture a Cargo build baseline.** Before the number of crates and compilation costs grow substantially.
3. **Investigate a minimal standalone fuck2 environment.** Determine how much of the monorepo's build infrastructure is genuinely reusable and how much assumes the monorepo.
4. **Begin Lodestone Regex.** Develop against Cargo while bringing up fuck2 independently.
5. **Establish build and runtime parity**, then begin the more ambitious build-system experiments.

I wouldn't make the fuck2 work a prerequisite for regex development. They're excellent candidates for parallel investigation.

And I'd resist creating another repository for Lodestone at this point. We can establish a clean architectural and semantic identity today while retaining the convenience of atomic changes across the entire workspace.

I think **qat powered by Lodestone** is a rather lovely outcome, actually.
