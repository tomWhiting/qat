# Reader design and implementation

The [outcomes](../SPEC.md) give
the criteria. The [ledger](decisions.md) records settled decisions.
[The original baseline](baseline.md) preserves the starting implementation.
See [implementation order](#implementation-order) for progress and open
work, and [R13](research.md#experiment-r13) for the runtime baseline.

## North Star review

Reviewed the [original discussion](../NORTH_STAR.md) against the [interactive](research.md#experiment-r20)
implementation on 2026-12-13. The product boundary holds. One read-only
command can copy, render or page without setup, a plugin runtime or
third-party production libraries. The [first interaction](#first-interaction) now
includes literal search and a source-linked table. Structural predicates still need verified
source spans.

| Original aim | Evidence and consequence |
|---|---|
| Learn only what the current action needs | Positioned reads and [settled syntax restarts](../src/pager/syntax.rs) avoid a mandatory full scan. Line counts and lexical context still have [different costs](research.md#separate-answers-that-have-different-lower-bounds). A [lazy grid](research.md#experiment-r15) accelerates repeated line jumps. [R7](research.md#experiment-r7) gave little support for eager comment summaries. |
| Reuse the visible page | [Delivery](../crates/qat-view/src/screen.rs) compares complete styled rows and can reuse a shifted page. [R14](research.md#experiment-r14) measures terminal traffic and CPU. Layout and styling still run for visible rows. |
| Separate bytes, logical records and presentation | Physical line starts have source offsets. The [wrap anchor](../crates/qat-view/src/rows.rs) addresses styled bytes. Escapes add bytes and Markdown hides some. Keep this anchor local to layout. Use source ranges for matches and map them to cells before adding overlays. |
| Apply one navigation model to data | JSON and JSONL have lexical colouring. [R25](research.md#experiment-r25) exploits independent records for cold JSONL jumps. The [table fixture](../tests/table.py) maps multiline records to source bytes and back. [JSONL](../tests/records.py) preserves missing fields, duplicates and source anchors. Keep filtering distinct from moving to a match. Typed interchange remains exploratory. |
| Make resource use explicit | The [source and query budgets](../README.md#configure) are adjustable. The history and frame caches have fixed capacities. [R23](research.md#experiment-r23) found no Rust allocation requests during steady scrolling. [Scratch storage](../src/pager/document.rs) can grow when a longer styled line appears. |
| Make specialised paths earn their place | [R18](research.md#experiment-r18) compares generated code against NEON and assembly. [R19](research.md#experiment-r19) tests guarded endpoint filtering against KMP. Require differential tests across cuts and malformed inputs. Fuzz coverage, worst-case work and platform evidence remain incomplete. |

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
for forward and backward search. Move between hits with Ctrl-N and Ctrl-P
during preview or `]` and `[` after acceptance.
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
label](research.md#a-limit-on-streaming-markdown) illustrates why replay
cannot always be avoided.

Keep physical line lookup and semantic restart separate. Use lazy cumulative
LF counts at fixed byte positions and retain a few exact recent starts.
Only use a grid point strictly below the requested LF rank. An equal rank
can extend into the requested line. Consult exact starts separately. On
eviction replay from a valid predecessor. [R6](research.md#experiment-r6)
charges both construction and local replay. Defer specialised comment
summaries given [R7](research.md#experiment-r7).

Reject results from old generations, cancelled queries and stale layout
requests. On a gutter change or resize, recompute cells from the same
anchor. A hidden marker still has a source position. A hit with no visible
cells should offer a source view centred on that hit.

### Search contract to test

Start with nonempty byte literals over the source. Order overlapping matches
by start. Next and previous select strictly later and earlier starts. At a
boundary report the end of the search interval before explicit wrap. Give
each block its match starts and supply enough right context in both directions
([R3](research.md#experiment-r3)). A pipe with a pending suffix can leave a
candidate undecided. A gap cannot justify global absence or adjacency.

Rendered search needs mappings for hidden Markdown and decoded escapes.
Never silently switch domains. The JSON source `"\u0061"` contains no literal
`a`, while the decoded cell does. Require verified spans for token or field
predicates. Keep invalid input, incomplete context, cancellation, exhausted
budgets and no match distinct. Bound pattern size, compiled states and
result storage before adding regex.

### Hand-labelled traces for the first reference

In the following fixtures escapes denote input bytes. Offsets are half-open.
Keep these expected answers independent of both the existing highlighter
and any future optimised implementation.

| Input | Expected trace |
|---|---|
| Rust `fn\nf\n() {}` | Byte [3,4) names a function even after restart at 3. No same-line parenthesis supplies that information. |
| Markdown `~~~~rust\n/*\nfn\n*/\n~~~~\n**aaa**\n` | [12,14) is comment text. [25,28) paints three bold cells [0,3) on its row without a gutter. Source `aa` starts at 25 and 26. From EOF, previous twice then next yields 26,25,26. Source `**` starts at 23 and 28 although both markers are hidden. |
| CSV `a,"b\r\nc""d",e\r\nx,y,z` | Payload [0,13), delimiter [13,15), last record [15,20) settled at EOF. Field [2,11) decodes to `b\r\nc"d`. Its literal quote maps to [7,9). No record starts at 6. |

Split at every byte, especially 27 in Markdown and 5, 8 and 14 in CSV.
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

Keep the executable at the root and libraries under `crates/qat-*/`. The root
owns command dispatch, process exit and [executable tests](../tests/cli.rs).
Each library owns its contract tests. Share lint policy, lockfile and build
profiles. A future monorepo move should preserve independent package checks.

**Present.** The root wires together seven libraries across three paths.

- [Dispatch](../src/main.rs) skips reader configuration and the pager when
  stdout is redirected. The default [copy path](../src/out.rs) passes bytes
  through without recognition, layout or numbering.
- [Streaming](../src/reader.rs) uses the [line classifier](../crates/qat-source/src/lines.rs)
  and [window driver](../crates/qat-source/src/stream.rs) for bounded
  lookahead. A split CRLF is one delimiter. Only true EOF closes an
  unterminated line. Apply the [gutter](../crates/qat-view/src/gutter.rs)
  at physical starts. Short unfinished styled lines can wait for more input.
- The [pager](../src/pager.rs) combines [positioned and rolling sources](../crates/qat-source/src/pages.rs),
  [commands](../crates/qat-session/src/lib.rs), [literal scans](../crates/qat-search/src/lib.rs),
  [physical ranks](../crates/qat-index/src/lib.rs), [delimited records](../crates/qat-table/src/lib.rs),
  [JSON spans](../crates/qat-json/src/lib.rs),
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
| `qat-json` | Validate a JSON value across chunks and expose provisional member spans | Standard library |
| `qat-table` | Frame CSV and TSV records and decode field spans | Standard library |
| `qat-code` | `lang`, `lex`, `checkpoint` recognise languages and classify code spans | source |
| `qat-markdown` | `block`, `inline`, `fence` retain source mappings and nested code state | source, code |
| `qat-search` | `literal`, `cursor` order matches and track covered intervals | source |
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

## Implementation order

### Current progress

| Outcome | Working path and evidence | Remaining work |
|---|---|---|
| P1, P2 · Copy and presentation | [Process tests](../tests/cli.rs) cover byte copy, status, operand order, physical numbering and the four original rendering failures. | Resolve [short-read sensitivity](baseline.md#read-partition-changes-terminal-output) in streaming recognition. Exercise emphasis and code delimiters after the unmatched link fix. |
| P3, P4, N3 · Paging and lifecycle | [PTY tests](../tests/pager.py) cover fit, live promotion, keyboard ownership, typeahead, suspend, resume and quit. | [Native Linux checks](research.md#experiment-r24) passed on both architectures. Extend [failure injection](session.md#acceptance-traces-and-remaining-evidence) for renderer loss, blocked output and rollback. |
| N1 · Position and style | Row and page moves, numbered jumps, gutter reflow and [reverse syntax recovery](research.md#experiment-r12) work. | Exercise the [lazy index](research.md#experiment-r15) with source-linked spans and [restart cases](#hand-labelled-traces-for-the-first-reference). |
| N2 · Literal search | [Scalar comparisons](../crates/qat-search/src/tests.rs) and [PTY cases](../tests/search.py) cover live previews, previous and next hits, cancellation, overlaps, wrapping, hidden source and expired input. | Separate lexical recovery from [measured navigation](research.md#experiment-r20) on long code files. |
| C1 · Configuration | [Settings](../README.md#configure) control paging, number, table and search keys and resource budgets. | Preserve remapped keys as actions grow. |
| F3 · Record streams | [JSONL and NDJSON](../README.md#read-json-lines) restart highlighting at each verified record. [Cold jumps](research.md#experiment-r25) skip prior records. [Field tables](research.md#experiment-r26) validate each record and return to source. | Compare selective nested paths with direct record traversal. |
| F4 · Tables | [CSV and TSV](../README.md#read-a-table) open automatically with independently pinned headings, physical numbering and source reveal. [R24](research.md#experiment-r24) measures the cost. | [Span reuse](research.md#experiment-r22) covers visible columns. Compare access beyond the visible range on very wide records. |
| Q1–Q4 · Quality | [R13](research.md#experiment-r13) establishes process costs. [R23](research.md#experiment-r23) measures first display, per-process footprint peaks and allocation requests. The [session](session.md#implementation-status) lists explicit bounds. | Separate private and shared memory. Exercise growth during resize and changes in styled line length. |

Use [R20](research.md#experiment-r20) for the paired release comparison
and [verification scope](research.md#verification-scope) for checks and
proof bounds. Keep [R13](research.md#experiment-r13) as the original reference.

### Next work

Measure cold lexical recovery separately from [raw navigation](research.md#experiment-r20).
Carry verified source spans through the code and Markdown readers.
Exercise a comment-only literal before introducing regex or data predicates.
A rendered colour cannot prove token membership. Keep the raw literal matcher
as the independent reference for candidate positions.

For data, run the [query experiments](#query-library-experiments) against
the existing JSON spans. Revisit shared indexing only after measuring
repeated path selection under the same budget.

### Query library experiments

Keep these proposals outside the production dependency graph until a
caller and a differential oracle agree. Share only the machinery that
survives both a reader and a batch pipeline.

1. **Match spans.** Start with ordered Thompson simulation and explicit
   limits on instructions, active states, lookaround and work per resume.
   Compare a small bit-parallel machine against the same spans, including
   overlaps, greedy priority, empty matches and reverse navigation. Add
   positive and negative fixed-width assertions with bounded history and
   delayed publication. Distinguish an open suffix from a negative answer.
   Study [captureless lookbehind](https://systemf.epfl.ch/blog/re2-lookbehinds/)
   for variable width. A lookahead for an arbitrarily distant terminator
   may need EOF. Test a chunk seam, an expired prefix and cancellation
   before optimising. [R27](research.md#experiment-r27) only nominates
   candidate positions for one pattern.
2. **Stream values.** Compile a small pure filter once. Test paths, array
   iteration, optional access, comparisons, `select` and composition.
   The [jq manual](https://jqlang.org/manual/) defines filters with zero,
   one or many outputs. Preserve order, errors and early consumer stop.
   Compare with jq and jaq on a shared corpus. Pin intentional differences
   for missing fields, duplicate names, exact decimal spelling and escaped
   strings. The reader needs source identity even where jq yields a
   computed value. Track provenance separately and permit no source span.
3. **Keep policy local.** A host chooses raw bytes, decoded field text or
   serialised values. Keep deadlines, output limits, cancellation, allowed
   functions and worker isolation at that boundary. Differential tests
   must reject a change in refusal behaviour as well as wrong answers.
   Measure compile cost, bytes read, peak state and first result before
   replacing an existing engine. No filesystem, environment or process
   access is needed for the first filter.
