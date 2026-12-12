Oh, that changes how I'd approach this quite considerably. If the point is to explore the limits of what's possible, I'd treat **kat as a research project with a genuinely useful executable as its output.**

And a read-only source viewer is a particularly interesting environment for that. You can discard an enormous amount of machinery that a text editor needs.

## 1. I'd explore alternatives to ropes

Ropes solve a problem you had in your editor. Inserting and deleting text efficiently while maintaining a navigable document.

Here, the document is immutable for our purposes. That's an extraordinary luxury.

I'd investigate these representations.

| Representation | Interesting property |
|---|---|
| Memory-mapped file | Let the operating system manage residency |
| Sparse line index | Trade a little scanning for dramatically less memory |
| Hierarchical newline counts | Navigate by line number without storing every offset |
| Succinct bit vectors | Explore the information-theoretic cost of indexing |
| Fixed-size block cache | Explicit control over memory and locality |
| Rope-like tree of metadata | Navigate the document without owning its contents |

That last one is where I think your rope intuition becomes interesting.

**What if the tree contained knowledge about the text, but none of the text itself?**

Each node could describe a region of the file.

- Byte length
- Newline count
- Lexical state information
- Whether it contains non-ASCII characters
- Whether any lines require wrapping
- Potential search metadata

The underlying file remains the source of truth. The index becomes an increasingly informed description of it.

## 2. How little memory does a line index actually need?

Imagine a 1 GiB source file averaging 64 bytes per line.

| Index strategy | Approximate storage |
|---|---:|
| 64-bit offset per line | 128 MiB |
| 32-bit offset per line | 64 MiB |
| One bit per input byte marking newlines | 128 MiB |
| One 64-bit checkpoint per 1,024 lines | 128 KiB |
| 16-bit newline count per 32 KiB block | 64 KiB |
| No persistent index | 0 B |

The block-count approach is particularly appealing. Add a small hierarchy of cumulative counts above it, and you can locate a requested line by descending the hierarchy and scanning a single block.

Now the question becomes how quickly we can scan 32 KiB.

Which brings us to SIMD.

## 3. Yes, I'd absolutely explore SIMD

There are several places in kat where I'd expect this to be interesting.

| Operation | SIMD opportunity |
|---|---|
| Line splitting | Locate or count many newlines simultaneously |
| Lexing | Find the next character capable of changing lexer state |
| Searching | Find candidate matches across many bytes |
| UTF-8 handling | Identify runs of ASCII text cheaply |
| Terminal rendering | Detect tabs, escapes and other characters requiring special treatment |
| Markdown | Skip ordinary prose until a potential formatting marker |

The lexer is where I'd personally start experimenting.

Consider this line:

```rust
let extraordinarily_long_identifier = another_identifier + 42;
```

A conventional lexer examines individual bytes to determine where identifiers end.

A SIMD-assisted lexer could classify a vector of bytes at once, producing masks that describe their properties.

```text
Input       let extraordinarily_long_identifier = ...
Whitespace  ...1...............................1.1...
Operators   ................................1....
Digits      .....................................
```

The scalar lexer can then operate on the interesting positions.

I'd explore three implementations of the same primitive:

1. Carefully written, portable scalar Rust.
2. Architecture-specific Rust intrinsics, particularly ARM NEON on your Mac.
3. Handwritten assembly.

Then inspect the generated machine code and measure them against one another.

I'd be delighted if the scalar Rust won. I'd be equally delighted to discover an instruction sequence that LLVM consistently misses and understand why.

The assembly is very much worth exploring as a learning exercise. I'd make it earn its place in the shipping binary.

## 4. The really interesting problem is stateful random access

Suppose you open a 4 GiB Rust file and immediately press `G`.

How do we correctly highlight the final screen?

The first visible line might be inside a nested block comment that began 300 MiB earlier. Or a raw string with an unusual delimiter. Or a Markdown code fence containing another language.

The obvious solutions involve scanning from the beginning or maintaining checkpoints.

There's a more interesting possibility I'd love to investigate.

### Composable lexical state transitions

Imagine treating each block of text as a function.

```text
incoming lexer state → block → outgoing lexer state
```

If we can summarise that function compactly, we can compose neighbouring blocks.

```text
        ABCD
       /    \
     AB      CD
    /  \    /  \
   A    B  C    D
```

To determine the incoming state at D, we could compose the summaries of AB and C.

This opens up some fascinating possibilities.

- Parallel lexical analysis.
- Logarithmic navigation through an existing index.
- Lazy construction of lexical summaries.
- Reuse of previous work when revisiting distant regions.

The difficulty is finding a compact representation for those transitions, particularly with nested comments, arbitrary Markdown fences and raw-string delimiters. Some language features may make a complete transition table prohibitively expensive.

That's precisely the sort of problem I'd enjoy exploring here. There might be a useful hybrid between full transition summaries, synchronisation points and conventional checkpoints.

## 5. I'd make the renderer differential

Your terminal editor experience will probably be useful here.

When somebody presses `j`, how much work actually needs doing?

Ideally:

- No re-lexing of lines already visible.
- No reconstruction of the entire viewport.
- No allocation.
- One terminal scroll operation where supported.
- One newly rendered line.
- One buffered write where practical.

I'd want to measure **bytes sent to the terminal per user action** alongside CPU time.

Terminal emulators are a significant part of the experience. Saving a microsecond in the lexer isn't particularly useful if we're unnecessarily asking the terminal to repaint 20,000 characters.

I'd also explore storing a viewport as references to source ranges and compact style runs, rather than a conventional grid of fully materialised cells.

## 6. Search could become its own little research project

I'd want to explore progressively more specialised search strategies selected from the query itself.

| Query | Candidate implementation |
|---|---|
| Single character | Vectorised byte search |
| Short literal | SIMD candidate filtering |
| Long literal | Two-Way or skip-based search |
| Multiple literals | Aho–Corasick |
| Simple regex | Bit-parallel automaton |
| General supported regex | Thompson NFA |
| Syntax-aware query | Matching constrained by lexer classifications |

Bit-parallel regex is particularly attractive given the project's aims. For sufficiently small automata, we can represent active states in machine words and update many states using bitwise operations.

I'd be interested in how far we could get with a fixed memory budget and no heap allocations during search.

## 7. I'd establish a performance laboratory from the beginning

Since this is the purpose of the project, I'd make performance experimentation a first-class part of it.

These would be the measurements I'd care about.

| Metric | What we're trying to minimise |
|---|---|
| Time to first screen | Startup latency |
| Keypress to completed write | Interactive latency |
| Bytes examined per action | Unnecessary work |
| Bytes written per action | Terminal workload |
| Peak private memory | Actual memory cost |
| Allocations after startup | Runtime allocation overhead |
| Cycles per input byte | Processing cost |
| Branch mispredictions | Control-flow cost |
| Cache misses | Data-layout cost |
| Binary size | Implementation footprint |

With deliberately unpleasant inputs:

- A billion empty lines.
- A single 1 GiB line.
- Deeply nested Rust comments.
- Dense Unicode and combining characters.
- Minified JavaScript.
- Vast quantities of ordinary ASCII.
- Markdown containing hundreds of fenced languages.
- Cold and warm filesystem caches.

And I'd keep a simple reference implementation of each interesting algorithm as an executable specification against which the clever implementations can be tested.

That fits beautifully with your existing property testing, mutation testing, Kani and Verus work.

## 8. Some rules I'd be tempted to adopt

As experimental objectives, subject to what we discover:

- Zero third-party production dependencies.
- Zero heap allocation in steady-state rendering.
- A configurable, bounded working-memory budget.
- No mandatory whole-file preprocessing before first display.
- No performance optimisation accepted without measured evidence.
- Every specialised implementation has a portable reference equivalent.
- Unsafe code confined to narrow, independently testable primitives.
- Investigate the theoretical lower bound before optimising an algorithm.

That last one is probably the most important.

For instance, asking how to make a line index faster is interesting. Asking whether we need to construct a line index at all for the user's next action is more interesting.

---

**The thing I find most compelling about kat is that its apparent simplicity gives you room to go extraordinarily deep.**

You could spend a weekend investigating the fastest possible way to find a newline on Apple Silicon. Another exploring succinct data structures. Another investigating finite automata, cache-aware layouts, terminal protocols or mechanically verified SIMD primitives.

And at the end of each experiment, you've improved a tiny tool you might use hundreds of times a day.

I'd resist turning it into another editor. I'd want it to feel almost impossibly immediate, whatever you throw at it. Open a file, understand it, find something, leave. No configuration ceremony, no perceptible startup, no unnecessary work.

That's a really interesting engineering target.

I'd push the bar higher too. The freedom of a learning project is that we can afford to investigate things a commercial project would struggle to justify spending time on. We can take the time to establish why an implementation is correct, how close it is to the theoretical limits, and whether a fundamentally better approach exists.

And I think the data idea expands the ambition of this project in a really interesting direction.

## A universal terminal reader

The common operation across all these formats is remarkably similar. You have something on disk or arriving through a pipe, and you want to understand it immediately.

I'd love for all of these to be natural:

```sh
kat main.rs
kat README.md
kat Cargo.toml
kat response.json
kat events.jsonl
kat customers.csv
kat measurements.tsv
kat dataset.parquet
```

And potentially:

```sh
curl -s https://example.com/api | kat
some-command --json | kat
```

Same executable, same navigation principles, same search experience, with a presentation appropriate to the underlying structure.

## 1. JSON

I'd go considerably further than syntax highlighting.

Imagine opening a minified JSON response and seeing an immediately navigable, formatted structural view.

```text
▾ {
    "status": "success",
    "total": 28491,
    "users": [
      ▸ { "id": 1, "name": "Alice", … }
      ▸ { "id": 2, "name": "Bob", … }
      ▸ { "id": 3, "name": "Charlie", … }
    ],
    "metadata": ▸ { … }
  }

  $.users[1]                              JSON
```

- Expand and collapse objects and arrays.
- Navigate siblings, parents and children.
- Toggle between original and formatted representations.
- Jump to a path.
- Search keys, values, numbers or strings independently.
- Copy the current value or its path.
- View homogeneous arrays of objects as tables.

There's a particularly interesting performance challenge here. Can we provide structural navigation without constructing a conventional, heap-allocated JSON object tree?

I'd investigate SIMD structural scanning, compact structural indexes, lazy decoding and succinct representations of balanced parentheses.

A 10 GiB JSON document should be an interesting benchmark, rather than an inherently unreasonable input.

## 2. JSONL

I think this could be one of kat's strongest use cases, particularly given the amount of agent infrastructure, telemetry and event data you work with.

Imagine opening a multi-gigabyte JSONL trace.

```text
  timestamp       level   component    duration   message
────────────────────────────────────────────────────────────
  12:04:31.008    INFO    scheduler         2ms   queued
  12:04:31.010    INFO    worker           41ms   started
  12:04:31.051    WARN    cache             0ms   miss
  12:04:31.052    ERROR   resolver        128ms   unavailable
  12:04:31.180    INFO    worker            1ms   retrying

  4 / 18,294,821 records                         JSONL
```

Select a row, press Enter, and inspect the complete underlying JSON object.

I'd want:

- Automatically discovered columns.
- Persistent column selection and ordering.
- Nested field projection.
- Record expansion.
- Field-specific searching.
- Filtering.
- Live following of appended records.
- Explicit handling of malformed records and changing schemas.

A JSONL file containing heterogeneous events might be better presented as a compact list of expandable records. A homogeneous one might naturally become a table.

The reader should be able to switch between those views without rereading or converting the entire dataset.

## 3. CSV, TSV and tabular data

This is where I'd borrow some interaction ideas from spreadsheet software and database clients, while keeping kat firmly a reader.

```text
    │ customer_id │ name           │ region     │    revenue
────┼─────────────┼────────────────┼────────────┼────────────
  1 │       10284 │ Alice Thompson │ Victoria   │  14,294.00
  2 │       10285 │ Bob Smith      │ Queensland │   2,108.50
  3 │       10286 │ Charlie Green  │ NSW        │ 104,291.21
  4 │       10287 │ Diana Lee      │ Victoria   │     390.00

  Row 3   Column 4   revenue   Decimal              CSV
```

Features I'd be interested in:

- Horizontal and vertical navigation.
- Frozen headers and pinned columns.
- Automatic column sizing with sensible limits.
- Numeric alignment.
- Column hiding and reordering.
- Cell expansion for long values.
- Selection and copying.
- Column-specific search and filtering.
- Optional summaries, distributions and statistics.

**Correct CSV parsing would be non-negotiable.** Quoted delimiters, escaped quotes, embedded newlines, CRLF, missing fields, empty fields and malformed records all need deliberate semantics.

CSV is also a fascinating SIMD problem. Finding delimiters is straightforward. Establishing which delimiters are inside quoted fields, efficiently and correctly across arbitrary block boundaries, is considerably more interesting.

And just like the source lexer, this gives us opportunities to investigate composable parsing state.

## 4. Dataframes

Yes. Absolutely worth exploring.

I'd separate the concept of a dataframe from the formats used to transport and persist one.

| Format | Opportunity | Complexity |
|---|---|---|
| CSV / TSV | Universal tabular interchange | Moderate |
| JSONL | Semi-structured records | Moderate |
| Arrow IPC / Feather | Typed, columnar, potentially zero-copy access | High |
| Parquet | Large analytical datasets, selective column reading | Very high |
| SQLite | Browsing structured relational data | Very high |
| MessagePack / CBOR | Compact structured binary data | High |

**Apache Arrow is particularly interesting for this project.**

Its columnar representation offers opportunities to explore:

- Zero-copy access where the representation permits it.
- Memory mapping.
- SIMD filtering.
- Validity bitmaps.
- Dictionary encoding.
- Vectorised comparisons.
- Reading only the columns currently needed.

Imagine working in Python, Polars or another dataframe environment, serialising a dataframe to an Arrow IPC stream and piping it directly into kat.

You'd have a fast, independent, interactive dataframe viewer available to multiple languages.

Parquet would be a substantially larger undertaking under the existing zero-dependency policy. Compression codecs, metadata decoding, encodings and nested types are significant projects in their own right. I'd keep it as a serious longer-term ambition without compromising correctness or claiming partial support as complete.

## 5. A common underlying architecture

With this expanded vision, I'd want to reconsider the architecture before implementing the pager.

The existing line-oriented design is excellent for text. A line is a less useful fundamental unit for JSON, CSV with multiline fields, or columnar data.

I'd explore something like this:

```text
                  File / Pipe / Stream
                           │
                    Source access
                           │
                  Format recognition
                           │
          ┌────────────────┼────────────────┐
          │                │                │
         Text          Structured         Tabular
          │                │                │
      Source code         JSON              CSV
       Markdown           JSONL             TSV
       Plain text         CBOR             Arrow
          │                │                │
          └────────────────┼────────────────┘
                           │
                    Logical view
                           │
                 Navigation and search
                           │
                       Viewport
                           │
                  Terminal renderer
```

The important distinction is between:

- **Physical storage** — bytes, blocks, streams and mapped regions.
- **Logical structure** — lines, records, fields, objects and columns.
- **Presentation** — what the user currently sees.

A single document may have several valid presentations.

| Document | Available views |
|---|---|
| Rust | Highlighted, raw |
| Markdown | Rendered, source |
| JSON | Tree, formatted, raw, table |
| JSONL | Records, table, raw |
| CSV | Table, raw |
| Arrow | Table, schema, metadata |

I'd want switching views to preserve the user's position wherever possible.

That raises some lovely design questions around stable positions, indexes and the relationship between logical and physical offsets.

## 6. A common search language

This is where the earlier syntax-aware search idea becomes much more powerful.

Imagine supporting expressions along these lines:

```text
/timeout
```

```text
/@comment FIXME
```

```text
/@key customer_id
```

```text
/@field(level) ERROR
```

```text
/@column(revenue) > 10000
```

```text
/@path($.users[*].email) example\.com$
```

And, eventually, a dedicated filter mode:

```text
level == "ERROR" && duration > 100
```

```text
region == "Victoria" && revenue >= 1000
```

I'd distinguish searching, which navigates between matches, from filtering, which changes the visible collection.

A shared expression engine could potentially operate over source tokens, structured values and tabular fields, with specialised execution paths for each representation.

There is a great deal of scope for research into predicate evaluation and avoiding unnecessary decoding.

## 7. Central configuration

Definitely. I'd design this into the architecture early.

I'd probably use:

```text
~/.config/kat/config.toml
```

With support for `XDG_CONFIG_HOME`, an explicit config path, and a `--no-config` option.

Something like this, purely illustrative:

```toml
[general]
theme = "midnight"
colour = "auto"
paging = "auto"
line_numbers = false
wrap = false

[pager]
scrolloff = 3
status_bar = true
mouse = false
horizontal_scroll = 8

[search]
case = "smart"
regex = true
incremental = true
wrap = true
highlight_all = true

[source]
syntax_highlighting = true
tab_width = 4

[markdown]
render = true
show_links = true

[json]
view = "tree"
indent = 2
expand_depth = 2

[jsonl]
view = "auto"
preferred_columns = ["timestamp", "level", "message"]

[table]
headers = "auto"
freeze_header = true
infer_types = true
max_column_width = 60
align_numbers = true

[memory]
index_budget = "4 MiB"
cache_budget = "8 MiB"

[keys]
toggle_line_numbers = "#"
toggle_wrap = "w"
toggle_raw = "r"
search = "/"
filter = "f"
next_match = "n"
previous_match = "N"
quit = "q"
```

I'd also support format and filename-specific overrides.

```toml
[[rules]]
match = "*.trace.jsonl"
view = "table"
columns = ["timestamp", "span_id", "event", "duration"]

[[rules]]
match = "*.rs"
line_numbers = true

[[rules]]
match = "*.csv"
freeze_columns = 1

[[rules]]
match = "Cargo.lock"
language = "toml"
```

And custom themes:

```toml
[theme.midnight]
keyword = "#c792ea"
string = "#c3e88d"
comment = "#697098"
number = "#f78c6c"
function = "#82aaff"
type = "#ffcb6b"
selection = "#323a54"
search_match = "#725d23"
```

I'd establish deterministic precedence:

```text
Built-in defaults
       ↓
User configuration
       ↓
Matching rules
       ↓
Command-line arguments
       ↓
Interactive changes
```

Configuration also needs to respect the performance objectives.

- No mandatory configuration file.
- No config parsing on the ordinary non-interactive passthrough path unless explicitly required.
- No repeated parsing during rendering.
- Unknown settings produce precise diagnostics.
- Invalid configurations have deterministic behaviour.
- No arbitrary command execution through configuration.
- No silently loading configuration from untrusted working directories.

Under the zero-dependency requirement, we'd also have to decide whether implementing a conformant TOML parser is worthwhile, or whether to define a smaller, explicitly documented configuration language. I'd be reluctant to ship something that calls itself TOML but only occasionally behaves like it.

## 8. Raising the quality bar

I'd like to see kat establish some unusually demanding engineering standards.

| Area | Standard |
|---|---|
| Correctness | Explicit contracts and independently checkable reference implementations |
| Parsing | Arbitrary input must never cause a panic or hang |
| Memory | Accounted for, bounded and measured |
| Performance | Reproducible benchmarks and regression detection |
| Optimisation | Evidence against competing implementations |
| SIMD | Differential testing against scalar implementations |
| Verification | Formal proofs for suitable critical algorithms and invariants |
| Testing | Property, mutation, fuzz, integration and real terminal tests |
| Compatibility | Byte-exact passthrough by default when non-interactive |
| Resource exhaustion | Explicit, predictable behaviour at every configured limit |
| Format support | Documented semantics and conformance testing |
| Dependencies | Preserve the existing production dependency policy |

I'd also like to maintain a record of experiments that **failed**. Which algorithms were slower, how much memory an approach consumed, where the hardware imposed limits, why a promising representation was abandoned. That's valuable engineering knowledge, particularly for a project like this.

## 9. The product I'd want to build

There are several existing tools whose individual strengths are worth studying.

- `cat` for immediacy and composability.
- `bat` for source presentation.
- `less` for navigation.
- `jq` for structured data.
- `VisiData` for interactive data exploration.
- `ripgrep` for search performance.
- `DuckDB` for analytical execution techniques.

I wouldn't aim to reproduce all their functionality. I'd keep one very deliberate product boundary.

**Kat is for reading, navigating, searching and understanding data.**

No editing. No database server. No project management. No language servers. No plugin runtime required to make the basic experience useful.

That boundary still leaves an enormous amount of interesting computer science to explore.

My instinct would be to spend some serious time on the design before writing the first pager implementation. In particular, I'd want to investigate whether we could develop a common approach to lazy structural indexing that works across source text, JSON, JSONL and delimited records while retaining the performance characteristics of specialised implementations.

That could end up being the most interesting technical contribution of the entire project.

And the nicest part is that the user-facing interface could remain as simple as:

```sh
kat something
```

Whatever `something` happens to be.
