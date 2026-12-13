# Reader design and implementation

Start at the [checkpoint](#checkpoint) and use the [progress table](#current-progress) for open cases.
The [outcomes](../SPEC.md) give the criteria. The [ledger](decisions.md) records settled decisions.
[The original baseline](baseline.md) preserves the starting implementation.
See [R13](research/runtime.md#experiment-r13) for the runtime baseline.

## Implementation order

### Checkpoint

**2026-12-14 · Reader revision [`1490c4d`](https://github.com/tomWhiting/qat/commit/1490c4d8a121930af5970c4e68d77c0e5fbbe4ad).**
The pager searches [literals in comments](decisions.md#2026-12-13--d44--literal-search-in-comments)
and [decoded JSON keys](decisions.md#2026-12-14--d45--exact-decoded-json-keys),
including keys in [filtered JSONL](../README.md#filter-json-lines).
The [typed pipeline](research/pipeline.md#experiment-r46)
runs serially in the library. [ARM64 and JIT probes](research/compiler.md#experiment-r51)
remain experiments. The reader uses [portable paired selection](research/membership.md#experiment-r52).

At this revision, `just check` passed 364 tests with no skips and
`just release-pty` passed six suites on macOS. [Linux x86-64 and ARM64](https://github.com/tomWhiting/qat/actions/runs/49115952329)
passed both checks. The [R54](research/membership.md#experiment-r54)
shared-grant build matched the macOS arm64 release at `3e89f5b`.
Kani, Verus and mutations were not rerun for this revision.
[R48](research/runtime.md#experiment-r48) predates filtered search.

Since that checkpoint the reader has gained [decoded column search](decisions.md#2026-12-14--d46--search-one-decoded-csv-or-tsv-column).
The [Chronicle](../ops-bench/README.md#replay-the-chronicle) replays
D41 across two revisions from the reader and compiler perspectives.
The [Ops Bench review](../ops-bench/README.md) uses F5 to test how much
of a decision a new contributor can recover. Its B outcomes appear
alongside the reader in `just gaps`.

### Current progress

Run `just gaps` for the open checks. **Open** names an unresolved case
and when to revisit it. **Guard** names a passing behaviour to protect
when its caller changes. The evidence column sets the scope of each claim.
A library test alone cannot close a reader interaction.

| Outcome | Evidence today | State | Check before advancing |
|---|---|---|---|
| P1 · Byte copy | [Process tests](../tests/cli.rs) cover opaque bytes, operand order and configuration bypass. | Guard | On dispatch changes, redirect invalid UTF-8, NUL and an unterminated tail with invalid configuration. Compare stdout byte for byte and check exit status. |
| P2 · Presentation | [R41](research/terminal.md#experiment-r41) passes all 67 cuts. [PTY tests](../tests/pager.py) exercise stalled prefixes and filenames. [Delimiter tests](../src/markdown/ticks.rs) and [work counters](../src/markdown.rs) cover unmatched code and emphasis. | Guard | On syntax changes, compare styled bytes, opener suffixes and failed scans on full windows. Keep the shebang and NUL stall cases. |
| P3 · Fit and promotion | [PTY cases](../tests/pager.py) exercise auto, forced, suppressed and monochrome paging. | Guard | On fit or device changes, cross the last available row with a stalled writer. Check published rows appear once and document input stays separate from keys. |
| P4 · Live progress | [Search](../tests/search.py) exercises expiry and backpressure. [PTY tests](../tests/pager.py) cover quit under output pressure and permanent blockage on an independent terminal. | Guard | On producer or owner changes, stall both directions. Verify modes, typeahead, group exit and writer closure separately. |
| N1 · Position | [R12](research/syntax.md#experiment-r12) covers reverse syntax recovery. [R15](research/navigation.md#experiment-r15) separates rank from position. | Open | Before reusing the [reverse walk](../src/pager/records/reverse.rs) for counts, check cache fills with and without forward reads of each row. Before another view, exercise lazy rank lookup, eviction, resize and gutter changes across the [restart traces](#hand-labelled-traces-for-the-first-reference). Compare the original source selection and final cells. |
| N2 · Source search | [Literal](../lodestone/crates/lodestone-search/src/tests.rs), [regex](../lodestone/crates/lodestone-regex/tests/stream.rs) and [pager](../tests/search.py) tests cover cuts, repeat and expiry. | Open | Before specialising search, measure repeated next and previous on long greedy hits and failing suffixes. Separate scan, lexical recovery, cancellation and frame latency. |
| N3 · Terminal ownership | [PTY tests](../tests/pager.py) cover normal quit, termination and suspension. | Open | Before changing ownership, inject setup, rollback and renderer failures from the [session traces](session.md#acceptance-traces-and-remaining-evidence). Check actual modes, exit and reaping separately. |
| C1 · Configuration | [Defaults and bypass](../tests/pager.py), [search mode](../tests/search.py) and [remapped filter](../tests/records.py) exercise the reader. | Guard | On any new binding, load older remaps in either order and preserve the explicit conflict, bypass and document-local exclusion tests. |
| F1 · Structural search | [Pager tests](../tests/search.py) cover comment literals and regex in source and [Markdown fences](decisions.md#2026-12-14--d49--contiguous-fence-closers), plus decoded JSON keys. [Filtered records](../tests/records.py) pin membership. [Table tests](../tests/table.py) cover decoded CSV and TSV column literals, reverse, cancellation and live expiry. [R57](research/interactive.md#experiment-r57) counts JSON key replay. | Open | Before indexing, [separate cache refills from validation](#next-work) on larger repeated edits. Measure reverse column repeats on large inputs. |
| F2 · JSON navigation | [R39](research/search.md#experiment-r39) proves nested selection on fixtures in the library. | Open | Before claiming reader support, open the second duplicate key from a minified object, expose its original decimal spelling and return to that occurrence. |
| F3 · Record streams | [Tables](../tests/records.py), [indentation](../tests/pretty.py) and [R29](research/jsonl.md#experiment-r29) cover JSONL views and scroll bursts. | Open | Open a nested value from a selected cell. Keep the same selection through schema changes and [direction changes](research/collaboration.md#experiment-r36) during scroll bursts. Check malformed, absent, null and empty values separately on a real terminal. |
| F4 · Tables | [Pinned headers](research/tables.md#experiment-r24), [cell previews](../tests/detail.py) and [multiline records](../tests/table.py) retain source anchors. | Open | Before extending the cell cache, repeat [R22](research/tables.md#experiment-r22) beyond the visible columns of a wide record. Compare spans, bytes read and latency. |
| F5 · Filtering | [JSONL tests](../tests/records.py) compare literal and regex hits with a materialised reference across omitted rows, overlaps and CRLF. [D43](decisions.md#2026-12-13--d43--search-within-a-filter) preserves [R52](research/membership.md#experiment-r52) admission. | Open | Before extending beyond JSONL, preserve selection on filter replacement across multiline records. Before background execution, reject stale publication even after the last cancellation check. |
| F6 · Pipelines | [R46](research/pipeline.md#experiment-r46) checks the typed cursor against serial iterators and a [direct walk](../tests/selection.rs) through equal IDs and a late error. | Open | Before fusion or parallelism, vary worker order against the [serial trace](queries/pipeline.md#determinism-and-identity). Check pulls, errors, spans, charges and explanation. Compare expression binding with the typed builder. |
| Q1 · Stable meaning | [Differential tests](research/search.md#experiment-r34) and [proof scope](research/interactive.md#verification-scope) cover specific algorithms. | Open | On parser changes, vary seams, eviction and invalid input. Refresh affected fuzz, mutation and proof evidence. Keep the surviving debug assertion and uncovered SIMD paths visible. |
| Q2 · Bounded resources | [Session budgets](session.md#implementation-status), [R38](research/search.md#experiment-r38), [R47](research/pipeline.md#experiment-r47), [R49–51](research/compiler.md), [R52](research/membership.md#experiment-r52) and [R54](research/membership.md#experiment-r54) cover selected grants, cursor sizes and heap peaks. | Open | Before adding a VM, account for stack, heap, retained input and outputs together. Exercise exact budgets and one less on giant values and fan-out. Include cancellation without output. |
| Q3 · Immediate use | [R13](research/runtime.md#experiment-r13), [R20](research/interactive.md#experiment-r20) and [R23](research/interactive.md#experiment-r23) establish baselines. | Open | Before a performance claim, separate private and shared footprint and first useful from fully settled output. Include resize and growing styled lines in allocation traces. |
| Q4 · Honest failure | [Process cases](../tests/cli.rs) and [terminal cases](../tests/pager.py) cover specific errors. The [checkpoint](#checkpoint) records native release coverage. | Open | Before release, check both native Linux jobs at the candidate revision, plus ordinary macOS terminal access. Inject stale source and closed output and verify cleanup independently. |

### Next work

**Next F1 case.** [R57](research/interactive.md#experiment-r57) measured
four passes over 65,537 bytes and five full file-cache fills plus four
single bytes. Before indexing, move all but one space ahead of the object,
then repeat both placements at 131,073 bytes. Shift the hit spans by
the leading padding. Split fills during validation from those during
hit selection and check settled frame latency in the release pager.
Keep the invalid suffix and abandoned draft controls. Require matching
traces and a trustworthy source revision before reusing validation.
Keep JSONL separate because a complete row can settle before EOF.

Keep the [Markdown fixture](#hand-labelled-traces-for-the-first-reference)
at [12,14) and reject [33,35) in appended prose. Preserve [R55](research/search.md#experiment-r55)
ordering and [R56](research/search.md#experiment-r56) closing boundaries.
The [materialised CSV reference](../tests/column_search.rs) covers forward
search only. [Caller tests](../tests/table.py) now select [7,9) for the
[multiline quote](#hand-labelled-traces-for-the-first-reference) in CSV and TSV.
[Key cut tests](../lodestone/crates/lodestone-json/tests/keys.rs)
check both spellings at every split.

Measure cold lexical recovery separately from matching and frame delivery.
Repeat the unchanged [R13](research/runtime.md#experiment-r13) workload
before claiming unchanged ordinary reading costs. Keep P2 and P4 under
regression tests. The next reliability work is N3 rollback and Q4 source
failure injection. For F6 follow the [serial reference and delivery order](queries/pipeline.md#delivery)
before introducing workers. [Library boundaries](decisions.md#2026-12-13--d23--library-boundaries)
and [host responsibilities](decisions.md#2026-12-13--d25--pipeline-execution)
still apply.

## North Star review

The [reader discussion](../NORTH_STAR.md) asks how little work the next
action needs. [Lodestar](../lodestone/NORTH_STAR.md) applies the same
question to the next output of a suspended generator. Keep both original
discussions intact. The [Ops Bench North Star](../ops-bench/NORTH_STAR.md)
extends the research practice in a sibling project. The reader remains
independent of its storage, interface and services.

Opening a document requires no query compilation.
The [first interaction](#first-interaction) now includes byte regex.
The pager searches original bytes or decoded keys within each kept JSONL
record. F1 also covers literals and regex in code comments, including
labelled Markdown fences, and literals in selected CSV or TSV columns.
Other token domains and F2 navigation remain open.

| Original aim | Evidence and consequence |
|---|---|
| Learn only what the current action needs | Positioned reads and [settled syntax restarts](../src/pager/syntax.rs) avoid a mandatory full scan. Line counts and lexical context still have [different costs](research/navigation.md#separate-answers-that-have-different-lower-bounds). A [lazy grid](research/navigation.md#experiment-r15) accelerates repeated line jumps. [R7](research/syntax.md#experiment-r7) gave little support for eager comment summaries. |
| Reuse the visible page | [Delivery](../crates/qat-view/src/screen.rs) compares complete styled rows and can reuse a shifted page. [R14](research/runtime.md#experiment-r14) measures terminal traffic and CPU. Layout and styling still run for visible rows. |
| Separate bytes, logical records and presentation | Physical line starts have source offsets. The [wrap anchor](../crates/qat-view/src/rows.rs) addresses styled bytes. Escapes add bytes and Markdown hides some. Keep this anchor local to layout. The [mapping](../src/out/mapping.rs) connects selections to cells. Test the same source identity after layout changes. |
| Apply one navigation model to data | JSON and JSONL have lexical colouring. [R25](research/jsonl.md#experiment-r25) exploits independent records for cold JSONL jumps. The [table fixture](../tests/table.py) maps multiline records to source bytes and back. [JSONL](../tests/records.py) preserves missing fields, duplicates and source anchors. Keep filtering distinct from moving to a match. Typed interchange remains exploratory. |
| Make resource use explicit | The [source and query budgets](../README.md#configure) are adjustable. The history and frame caches have fixed capacities. [R23](research/interactive.md#experiment-r23) found no Rust allocation requests during steady scrolling. [Scratch storage](../src/pager/document.rs) can grow when a longer styled line appears. |
| Make specialised paths earn their place | [R18](research/tables.md#experiment-r18) compares generated code against NEON and assembly. [R19](research/search.md#experiment-r19) tests guarded endpoint filtering against KMP. Require differential tests across cuts and malformed inputs. Fuzz coverage, worst-case work and platform evidence remain incomplete. |

The name, file grammar and keys were deliberate choices. [D1](decisions.md#2026-12-12--d1--name)
adopts `qat`. [D9](decisions.md#2026-12-12--d9--device-readiness-idle-work-and-controls)
uses a small declarative file and gives `n` to numbering. The [current shortcuts](../README.md#use) include search. Extensions and directory
views stay optional under the [reader boundary](decisions.md#2026-12-12--d2--reader-boundary).

## First interaction

Open a large Rust file. Jump to the end, turn on numbers, find a literal,
resize, turn numbers off and quit. A second run sends the same file through a
pipe. A third redirects stdout. These must exercise distinct policies without
requiring three parsers.

[Terminal session](session.md) specifies the initial output matrix,
fit threshold, live transition, ownership and acceptance traces.
Use `j/k`, Space, `b`, `g/G`, `42g`, `n`, Escape and `q`. Use `/` and `?`
for forward and backward search. Ctrl-R toggles byte regex in the prompt.
Move between hits with Ctrl-N and Ctrl-P
during preview or `]` and `[` after acceptance. Use `f` for a [JSONL filter](../README.md#filter-json-lines).
Keep bindings separate from actions. Toggling the gutter or resizing retains
the selected source location even when wrapping changes.

## What a view knows

A byte-backed position carries source identity, observed generation and a
half-open byte range. Keep a separate logical selection such as a record
and field, with a mapping to source spans where available. A directory entry
or a derived column may have no single contiguous byte range. Display rows,
columns and styles are disposable layout results. Never use them as identity.

1. **Source** exposes sequential reads, optional positioned reads, extent
   when known, and retained ranges. Distinguish pending input, EOF, expired
   history, change and error. An open handle survives a pathname replacement
   differently from an in-place rewrite. On detected truncation or rewrite,
   invalidate dependent indexes and matches. A generation check alone cannot
   guarantee snapshot consistency. Keep follow mode separate.
2. **Framing** consumes arbitrary fragments. Emit source spans with explicit
   continuation, delimiter and EOF information. A buffer limit never ends
   a line, token, grapheme or CSV record. Preserve partial CRLF, UTF-8,
   quoted fields and delimiter state. Permit a visible prefix of a huge line.
3. **Interpretation** emits classified spans or structured fields with source
   mappings. Keep language-specific state local. A Rust checkpoint needs
   pending declaration context, comment depth and string delimiters. A fenced
   Markdown checkpoint also needs the marker, length and nested lexer. Only
   resume at a valid boundary or retain partial-token state. On exhaustion,
   expose incomplete context and allow plain inspection.
4. **Navigation and search** ask for the facts needed by the action. On a cold
   `G`, scan backwards for LF-delimited text. Show a plain suffix with unknown
   absolute numbers while resolving the prefix on demand. Cancel stale work
   on navigation. A partial scan cannot establish absence. Report a retained
   range explicitly for pipes. A quoted CSV suffix requires validated entry
   state before displaying records.
5. **Layout and output** turn source-linked spans into bounded rows. Only the
   terminal backend emits control sequences. Apply search and selection over
   existing styles. Compare full repaint with row reuse under identical traces.
   A theme change invalidates paint, a resize invalidates layout, a language
   change invalidates classification. Preserve byte indexes when valid.

### Restart contract

Use zero-based byte offsets. A read cut may fall anywhere. A restart at r
must identify the source, generation, interpretation, next unread byte r
and everything needed to continue. Let f ≤ r be the first byte whose
classification could still change. Emit settled spans before f exactly once.
Retain or replay the pending range [f, r). A provisional display of that
range cannot justify a semantic search hit.

Start the reference with checkpoints only where f = r. A file can replay
from the previous valid checkpoint or byte zero. A pipe may retain the
bytes but have lost their entry state. Report unavailable context separately
from expired bytes. At the retained boundary keep a valid checkpoint if
possible. If an unresolved construct exceeds the budget, continue showing
literal data and label affected semantic queries incomplete. Never promote
a fragment to a new record to reclaim space. The [unresolved Markdown
label](research/syntax.md#a-limit-on-streaming-markdown) illustrates why replay
cannot always be avoided.

Keep physical line lookup and semantic restart separate. Use lazy cumulative
LF counts at fixed byte positions and retain a few exact recent starts.
Only use a grid point strictly below the requested LF rank. An equal rank
can extend into the requested line. Consult exact starts separately. On
eviction replay from a valid predecessor. [R6](research/navigation.md#experiment-r6)
charges both construction and local replay. Defer specialised comment
summaries given [R7](research/syntax.md#experiment-r7).

Reject results from old generations, cancelled queries and stale layout
requests. On a gutter change or resize, recompute cells from the same
anchor. A hidden marker still has a source position. A hit with no visible
cells should offer a source view centred on that hit.

### Search contract to test

Search nonempty literals or [byte regex](queries/regex.md) over the source. Order overlapping matches
by start. Next and previous select strictly later and earlier starts. At a
boundary report the end of the search interval before explicit wrap. Give
each block its match starts and supply enough right context in both directions
([R3](research/search.md#experiment-r3)). A pipe with a pending suffix can leave a
candidate undecided. A gap cannot justify global absence or adjacency.

Rendered search needs mappings for hidden Markdown and decoded escapes.
Never silently switch domains. The JSON source `"\u0061"` contains no literal
`a`, while the decoded cell does. Require verified spans for token or field
predicates. Keep invalid input, incomplete context, cancellation, exhausted
budgets and no match distinct. Keep [pattern and program bounds](queries/regex.md#available-independently)
independent of the size of a match.

### Hand-labelled traces for the first reference

In the following fixtures escapes denote input bytes. Offsets are half-open.
Keep these expected answers independent of both the existing highlighter
and any future optimised implementation.

| Input | Expected trace |
|---|---|
| Rust `let s = "hit"; /* hit */ hit(); // hit` | Plain `hit` starts at 9, 18, 25 and 35. Comment-only search returns [18,21) then [35,38), reversed from EOF. Reject `*/ hit` at [22,28) even though it starts inside a comment. |
| Rust `fn\nf\n() {}` | Byte [3,4) names a function even after restart at 3. No same-line parenthesis supplies that information. |
| Markdown `~~~~rust\n/*\nfn\n*/\n~~~~\n**aaa**\n` | [12,14) is comment text. [25,28) paints three bold cells [0,3) on its row without a gutter. Source `aa` starts at 25 and 26. From EOF, previous twice then next yields 26,25,26. Source `**` starts at 23 and 28 although both markers are hidden. |
| CSV `a,"b\r\nc""d",e\r\nx,y,z` | Payload [0,13), delimiter [13,15), last record [15,20) settled at EOF. Field [2,11) decodes to `b\r\nc"d`. Its literal quote maps to [7,9). No record starts at 6. |

Split at every byte, especially inside the Rust comment delimiters,
at 27 in Markdown and at 5, 8 and 14 in CSV.
For each cut compare uninterrupted parsing, restart from the previous
checkpoint, eviction and replay. Force a narrower viewport and restore the
original width. Require identical settled spans, selection and final cells.
Repeat on a pipe with missing context and require explicit incompleteness.
These are proposed parser tests. R3 exercises only the literal ordering.

## Resources and ownership

Charge source buffers, retained pipe history, index pages, parser state,
layout, query state and extension handover against explicit budgets. Include
stack and allocator overhead when measuring. Keep steady-state scrolling
allocation-free as a target. Avoid document-sized buffers, including one
allocation per line. Make oversized input, terminal dimensions and numeric
overflow explicit cases. Prefer eviction and replay for files. A pipe cannot
replay discarded bytes. Never silently introduce a temporary copy on disk.

[Ownership transitions](session.md#ownership-transitions) cover partial
setup, suspension and the limits of cleanup under abort.

For width, pin a Unicode policy and test tabs, combining marks, ambiguous
width, emoji sequences, malformed bytes and the right margin on actual
terminals. [Unicode Annex 11](https://www.unicode.org/reports/tr11/) describes
why width properties alone are insufficient. Bound exceptional clusters with
an explicit display fallback while preserving the underlying bytes.

## Workspace layout

Keep the executable at the root, reader libraries under `crates/qat-*/`
and [Lodestone](../lodestone/README.md) under `lodestone/crates/`. The root
owns command dispatch, process exit and [executable tests](../tests/cli.rs).
Each library owns its contract tests. Share lint policy, lockfile and build
profiles. A future monorepo move should preserve independent package checks.

The [Ops Bench executable](../ops-bench/README.md) shares those checks.
It reads published files through Git. The [dependency check](../tests/boundaries.py)
keeps the bench and reader independent in both directions.

**Present.** The root wires together ten libraries across three paths.
The [jq reference](../lodestone/crates/lodestone-jq/src/lib.rs) and
[ordered executor](../lodestone/crates/lodestone-pipeline/src/lib.rs) connect
through a [development example](../examples/pipeline/host.rs) and tests.
Only jq also enters the reader, as a predicate over one JSONL record.

- [Dispatch](../src/main.rs) skips reader configuration and the pager when
  stdout is redirected. The default [copy path](../src/out.rs) passes bytes
  through without recognition, layout or numbering.
- [Streaming](../src/reader.rs) uses the [line classifier](../crates/qat-source/src/lines.rs)
  and [window driver](../crates/qat-source/src/stream.rs) for bounded
  lookahead. A split CRLF is one delimiter. An early [binary stop](decisions.md#2026-12-13--d34--streaming-recognition) finishes the visible prefix. Apply the [gutter](../crates/qat-view/src/gutter.rs)
  at physical starts. Short unfinished styled lines can wait for more input.
- The [pager](../src/pager.rs) combines [positioned and rolling sources](../crates/qat-source/src/pages.rs),
  [commands](../crates/qat-session/src/lib.rs), [literal scans](../lodestone/crates/lodestone-search/src/lib.rs),
  [regex streams](../lodestone/crates/lodestone-regex/src/stream.rs),
  [physical ranks](../crates/qat-index/src/lib.rs), [delimited records](../crates/qat-table/src/lib.rs),
  [JSON spans](../lodestone/crates/lodestone-json/src/lib.rs),
  [record membership](../src/pager/records/filtered.rs),
  [row layout](../crates/qat-view/src/rows.rs)
  and the [terminal owner](../crates/qat-terminal/src/owner.rs).
  [Syntax checkpoints](../src/pager/syntax.rs) stay beside the root
  highlighter and Markdown reader. See the [session](session.md#implementation-status)
  for operational bounds and fallback.

**Target.** Each row names the modules to grow together and the dependencies
they may take.
Introduce another package when a caller and an independent test need it.

| Package | Modules and responsibility | May depend on |
|---|---|---|
| `qat-source` | `lines`, `position`, `file`, `stream`, `history` own byte access and validity | Standard library |
| `qat-index` | Resolve physical lines from supplied byte windows | Standard library |
| `lodestone-json` | Validate a JSON value across chunks, walk children, select nested spans and map decoded text | Standard library |
| `lodestone-jq` | Compile and pull selected values from one record | JSON |
| `lodestone-pipeline` | Compose typed stages, explain order and bound demand | Standard library |
| `qat-table` | Frame CSV and TSV records and decode field spans | Standard library |
| `qat-code` | `lang`, `lex`, `checkpoint` recognise languages and classify code spans | source |
| `qat-markdown` | `block`, `inline`, `fence` retain source mappings and nested code state | source, code |
| `lodestone-search` | Order byte matches and track covered intervals | Standard library |
| `lodestone-regex` | Compile and scan a slice or stream, independently of the pager | Standard library |
| `qat-view` | `cells`, `wrap`, `gutter`, `overlay` map styled spans and anchors to rows | source |
| `qat-session` | `action`, `navigation`, `selection`, `budget` schedule work and reject stale results | source, index, search, view |
| `qat-terminal` | `device`, `owner`, `input`, `paint` isolate OS calls, restoration and terminal encoding | view for painting only |
| Root binary | `args`, `config`, `policy`, `copy`, `reader` select the path and connect the libraries | All of the above |

Keep the copy path short. Decide on byte copy before configuration, probing,
session creation or terminal setup. For presentation, the root translates
device events into actions and reader spans into view inputs. The terminal
owner handles lifecycle and recovery without interpreting documents. A
process boundary does not require a second public executable.

### Migration order

1. Keep terminal presentation independent of colour and byte copy independent
   of configuration. Align the remaining streaming-only recognition and
   sanitisation cases with the pager. See [current limits](session.md#implementation-status).
2. Leave `args.rs` at the root. Resolve language names through the reader,
   keeping test-only language equality beside the type when `lang.rs` moves.
3. Change `highlight.rs` and `markdown.rs` to emit source-linked spans before
   extracting them. Move style choice to the view and SGR encoding from
   `style.rs` and `out.rs` to terminal paint. Keep device queries from
   `term.rs` beside terminal ownership. Move proofs with their functions
   and check both Verus entry points and result filters after each move.

Use plain text, fenced code and a quoted multiline CSV record to challenge
the boundaries. Keep format-specific checkpoints with their readers. Compare
static dispatch with a narrow batched interface before committing to a public
trait. Defer shared extension types until two real consumers need them.

### Configuration and optional views

The [user configuration](../README.md#configure) supplies paging, shortcuts and
source and query budgets. Resolve built-ins, user settings, CLI and session overrides
in that order. If matching rules become useful, apply them before CLI flags.
Never run code from the directory being viewed.

Treat drill-down as a stack of bounded selections. A directory preview and
a JSONL record opening as a tree both need return navigation. Test those
examples before generalising to archives or plugins. Consider declarative views
first, then an optional pure scripted projection. A separate process protocol may
be useful for heavier readers. No extension ABI or automatic script discovery
is needed for the first design. An external handoff would require a deliberate
user action and a separate authority decision.
