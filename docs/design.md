# Reader design and implementation

Start at the [checkpoint](#checkpoint) and use the [progress table](#current-progress) for open cases.
The [outcomes](../SPEC.md) give the criteria. The [ledger](decisions.md) records settled decisions.
[The original baseline](baseline.md) preserves the starting implementation.
See [R13](research/runtime.md#experiment-r13) for the runtime baseline.

## Implementation order

### Checkpoint

**2026-12-14 · Committed reader baseline at [`fd289b9`](https://github.com/tomWhiting/qat/commit/fd289b9be7060ac29bcb3a7c692c2cb2950c1a16).**
[Structural search](#north-star-review) covers comment literals and regex,
including [Markdown fences](decisions.md#2026-12-14--d49--contiguous-fence-closers),
[decoded JSON keys](decisions.md#2026-12-14--d45--exact-decoded-json-keys)
and [CSV or TSV columns](decisions.md#2026-12-14--d46--search-one-decoded-csv-or-tsv-column).
A [nearby reverse column search](decisions.md#2026-12-14--d50--reverse-column-replay)
can reuse a known row. A key search still validates the entire JSON value.

On regular files, a detected change can invalidate both the bytes and
the search bounds. [D52](decisions.md#2026-12-14--d52--invalidate-structural-replay)
and [D53](decisions.md#2026-12-14--d53--check-before-publication) cover grant
entry and publication. A writer can still change the file after the check.
[Follow-up controls at `5ac4e69`](https://github.com/tomWhiting/qat/commit/5ac4e696ca09dca51d005c068bfff569c13b4638)
exercise [Escape during a retry](research/interactive.md#cancelling-a-retry)
and [malformed-record warnings](research/interactive.md#replaying-a-jsonl-warning).
[D54 clears stale selections](decisions.md#2026-12-14--d54--refresh-the-displayed-selection)
and rechecks filtered rows after an observed rewrite.

The reader uses [portable paired selection](research/membership.md#experiment-r52)
for JSONL filtering. The [typed pipeline](research/pipeline.md#experiment-r46)
runs serially in the library. [ARM64 and JIT probes](research/compiler.md#experiment-r51)
remain experiments. [Ops Bench](../ops-bench/README.md#current-progress)
uses this decision to test evidence and history. Its B outcomes appear
alongside the reader in `just gaps`.

**Local verification · 15 December.** On macOS arm64 with rustc 1.100.1,
`just check` passed 529 tests with zero skips on the working tree
based on `5b0d71a`. With ordinary terminal access, `just release-pty`
passed all six suites. The [held member checks](research/navigation.md#rechecking-a-held-member-in-one-traversal)
passed 17 debug sessions with `python3 -IB research/reversal.py --rename --expect-fixed`.
The probe masks ctime to exercise coincident stamps. `just claims`
passed for Ops Bench and fresh-process history replay. Linux, Kani,
Verus and the full mutation suite remain unverified on this candidate.

**Earlier verification at [`1490c4d`](https://github.com/tomWhiting/qat/commit/1490c4d8a121930af5970c4e68d77c0e5fbbe4ad).**
`just check` passed 364 tests with no skips and
`just release-pty` passed six suites on macOS. [Linux x86-64 and ARM64](https://github.com/tomWhiting/qat/actions/runs/49115952329)
passed both checks. Kani, Verus and mutations were not rerun for that revision.
These results predate the column and comment regex changes.
The [R54](research/membership.md#experiment-r54) shared-grant build matched
the macOS arm64 release at `3e89f5b`.
[R48](research/runtime.md#experiment-r48) predates filtered search.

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
| N1 · Position | [R12](research/syntax.md#experiment-r12) covers reverse syntax recovery. [R15](research/navigation.md#experiment-r15) separates rank from position. [R59](research/navigation.md#experiment-r59) checks backward cache fills with and without row reads. [Search and click](../tests/primitives.rs) agree on a wrapped glyph. [Verified lookup](../crates/qat-view/src/viewport.rs) covers anchors, ties, page bounds and signed movement. [Parked rank](../tests/pager.py) checks a changed line break on return. [Held position](../kks-reader/tests/held_pty.py) covers reflow between views. | Open | Before another view, exercise lazy rank lookup, eviction, resize and gutter changes across the [restart traces](#hand-labelled-traces-for-the-first-reference). Compare the original source selection and final cells. |
| N2 · Source search | [Search tests](../tests/search.py) cover repeat and expiry. [R60](research/interactive.md#experiment-r60) separates scan distance, recovery and frame cost on greedy failures. | Open | Before specialising backward search, move a failing candidate across a reverse window boundary at fixed distance. Compare grants, bytes and paired CPU with forward. |
| N3 · Terminal ownership | [PTY tests](../tests/pager.py) cover foreground handoff and renderer loss. [R66](research/terminal.md#experiment-r66) injects setup and restoration failures. [Profile unit tests](../crates/qat-terminal/src/lib.rs) pin the pager's choices ([D64](decisions.md#2026-12-16--d64--terminal-profiles-for-other-applications)). [Concurrent readiness](../crates/qat-terminal/src/owner.rs) covers acknowledgement and closed pipes. [Direct mode](../tests/byte.py) reads reserved bytes and [scratch](../tests/scratch.py) edits under live input. | Open | Interrupt after keyboard setup and before the first screen byte with a shell key ready. Require termination without consuming the key. Check actual modes, exit and reaping separately. Repeat for a profile with no suspend key and its own leave bytes. |
| C1 · Configuration | [Defaults and bypass](../tests/pager.py), [search mode](../tests/search.py) and [remapped filter](../tests/records.py) exercise the reader. | Guard | On any new binding, load older remaps in either order and preserve the explicit conflict, bypass and document-local exclusion tests. |
| F1 · Structural search | [Pager tests](../tests/search.py) cover comments in source and Markdown, plus decoded JSON keys. [Filtered records](../tests/records.py) pin membership. [Table tests](../tests/table.py) cover CSV and TSV columns, reverse restart and fallback, cancellation and live expiry. [D52](decisions.md#2026-12-14--d52--invalidate-structural-replay) and [D54](decisions.md#2026-12-14--d54--refresh-the-displayed-selection) cover replay and stale selections after rewrites. R58 covers [cancellation](research/interactive.md#cancelling-a-retry), [JSONL warnings](research/interactive.md#replaying-a-jsonl-warning) and [warm key repeats](research/interactive.md#warm-json-repeats). | Open | Before extending reuse, [test Ctrl-K before revalidation](#next-work) after a valid rename with unchanged stamps. |
| F2 · JSON navigation | [Member spans](../lodestone/crates/lodestone-json/tests/members.rs) and [terminal cases](../tests/search.py) follow the second duplicate to its value, expand just that span, collapse, return and reject stale state. | Open | From the expanded second duplicate object, enter its first child and return to that parent without revisiting the first duplicate. Check eviction and a rewrite while inside. |
| F3 · Record streams | [Cell visits](../tests/records.py) retain a nested file selection across schema changes, scrolling and reversal. [R29](research/jsonl.md#experiment-r29) covers scroll bursts. | Open | Before supporting a pipe visit, keep the selected cell and table under pressure. On explicit release, report expiry without presenting a different record. |
| F4 · Tables | [Pinned headers](research/tables.md#experiment-r24), [cell previews](../tests/detail.py) and [multiline records](../tests/table.py) retain source anchors. | Open | Before extending the cell cache, repeat [R22](research/tables.md#experiment-r22) beyond the visible columns of a wide record. Compare spans, bytes read and latency. |
| F5 · Filtering | [JSONL tests](../tests/records.py) compare literal and regex hits with a materialised reference across omitted rows, overlaps and CRLF. [Field presence](decisions.md#2026-12-16--d63--select-objects-by-field-presence) keeps explicit null and false across the pager and [pinned query](../ops-bench/haematite/check_query.py). Object iteration, duplicates and optional tail access also drive membership. [D43](decisions.md#2026-12-13--d43--search-within-a-filter) preserves [R52](research/membership.md#experiment-r52) admission. | Open | Before extending beyond JSONL, preserve selection on filter replacement across multiline records. Before background execution, reject stale publication even after the last cancellation check. |
| F6 · Pipelines | [Binding](../tests/binding.rs) compares expressions, arguments and JSON lines. [R62](research/pipeline.md#experiment-r62) checks serial charges. [Announcing the next stage](research/pipeline.md#announcing-the-next-stage) recovered the serial first error under a hard scratch cap in a private trial. | Open | Before adopting admission, bound scratch before the first read, including a fixed allocation in `Stage::start`. Check resize peaks against the bound and keep the single cancellation poll. |
| Q1 · Stable meaning | [Differential tests](research/search.md#experiment-r34), [R64 mutations](research/interactive.md#experiment-r64) and [proof scope](research/interactive.md#verification-scope) cover specific algorithms. | Open | On parser changes, vary seams, eviction and invalid input. Refresh affected fuzz, mutation and proof evidence. Keep the surviving debug assertion and uncovered SIMD paths visible. |
| Q2 · Bounded resources | [Session budgets](session.md#implementation-status), [regex allocation counts](queries/regex.md#resource-accounting), [R38](research/search.md#experiment-r38), [R47](research/pipeline.md#experiment-r47), [R49–51](research/compiler.md), [R52](research/membership.md#experiment-r52) and [R54](research/membership.md#experiment-r54) cover selected grants, cursor sizes and heap peaks. [R69](research/runtime.md#experiment-r69) covers parked operands and retained layout. [R71](research/runtime.md#experiment-r71) guards repeated jumps between files. | Open | Before adding a VM, account for stack, heap, retained input and outputs together. Exercise exact budgets and one less on giant values and fan-out. Include cancellation without output. |
| Q3 · Immediate use | [R13](research/runtime.md#experiment-r13), [R20](research/interactive.md#experiment-r20) and [R23](research/interactive.md#experiment-r23) establish baselines. [R68](research/runtime.md#experiment-r68) compares the same pager traces and measures fixed controls. [R69](research/runtime.md#experiment-r69) measures queued reversals and single keys. | Open | Before changing input delivery, isolate the [R69](research/runtime.md#experiment-r69) latency tails at readiness, acknowledgement and visible output on an idle host. Separate private and shared footprint, first useful and settled output, resize and growing lines. |
| Q4 · Honest failure | [Process cases](../tests/cli.rs) and [terminal cases](../tests/pager.py) cover specific errors. The [checkpoint](#checkpoint) records native release coverage. | Open | Before release, check both native Linux jobs at the candidate revision, plus ordinary macOS terminal access. Inject stale source and closed output and verify cleanup independently. |
| H1 · Native provider calls | [Protocol contract](../roost/harness/README.md), [release cases](../roost/tests/protocol.py), [terminal palette and composer](../roost/tests/palette.py), [voice choices](../roost/tests/voice_routes.py), [shortcut help](../roost/tests/bindings.py), [session browser](../roost/tests/sessions.py), [mixed projects](../roost/tests/device.py), [settings](../roost/tests/settings.py), [external controls](../roost/tests/adapter.py), [approval review](../roost/tests/approval.py), [search](../roost/tests/live_search.py), [worker reuse](../roost/tests/background_ui.py), [follow-ups](../roost/tests/activity.py), [tool activity](../roost/tests/tools.py), [command origins](../roost/tests/catalog_ui.py), [context checks](../roost/CONTEXT.md), [Claude adapter cases](../roost/tests/claude_stream.py), [startup measurements](../roost/research/README.md#claude-startup-discovery-and-settings--2026-12-18) and [probe results](../roost/harness/generate/claude-probe.json) | Open | Run a nested agent with forwarded text on the installed CLI. Verify discovery and confirmed settings with normal project settings before and after resume. On a provider upgrade, rerun the [protocol checks](../roost/research/README.md#native-protocols). Read grouped tool activity from the installed CLIs, including a nested agent's calls and an edit, and in the graphical view. Check simultaneous live and saved sessions across directories, model choices before and during a session, and refused changes. Verify newly declared callbacks with refusal and cancellation before enabling them. |
| H2 · Revisitable messages | [Native sessions](../touchstone/PLAN.md#session-ownership-and-inheritance) check prompt identity across a binding and restart, child-only skills, tool inheritance and project separation. [Four tools](../touchstone/PLAN.md#independent-tools) exercise bindings, navigation, parallel pipelines and scoped profiles offline. Roost links no Touchstone crate. The [dependency check](../tests/boundaries.py) refuses one in any Roost manifest and a Roost source including one by path. [Client requests](../touchstone/tools/tests/references.rs) cover list, open, preview, keep, path, messages and append through `ts --stdio`, stale selections and older short IDs. [Keep after failure](../roost/tests/touchstone_keep.py) drives Roost and the real binary through commentary then an error and partial answer text then an error. Keep with nothing selected refuses both and binds nothing. [Direct Codex and Claude](../roost/tests/touchstone.py) refuse each action by name and write no history. The recorder, scoped work, worktree agents, accept and decline for direct Codex were removed with [D96](decisions.md#2026-12-20--d96--roost-asks-the-backend-for-touchstone-actions). [Shell output](../touchstone/tools/tests/output.rs) of any size is kept as files and read by position with a peak below one hundredth of 1 GiB ([D97](decisions.md#2026-12-20--d97--command-output-is-a-file-read-by-position)). A [tool event](../touchstone/tools/provider/events.rs) can name a Shell output, recorded message or Agent answer over 16 KiB. [Both providers](../touchstone/tools/tests/stream.py) split large previews at JSON boundaries ([D100](decisions.md#2026-12-20--d100--stream-previews-and-name-recorded-tool-results)). An [ordinary cold resume](../touchstone/tools/tests/publication.py) needs five foreground Git calls and a continued turn needs none. The reply appears before its commit ([D98](decisions.md#2026-12-20--d98--a-cold-start-makes-a-fixed-number-of-git-calls)). [Costs](../touchstone/history/research/record.md#cold-send-and-publication) cover up to 2,048 messages. [Native adapters](../roost/tests/touchstone_providers.py) cover offline cross-provider resume, nested skill lifetime and independent edits. [Live Shell checks](../touchstone/PLAN.md#session-ownership-and-inheritance) passed once on each provider. [Text kept in files](../roost/tests/reads.py) is read by position with nothing cut ([D99](decisions.md#2026-12-20--d99--roost-reads-text-a-backend-keeps-in-files)). The host and each view hold a window of a conversation of any length. [Entries that leave it](../roost/tests/reads.py) go to a private file that the view, search, Keep and the export read ([D101](decisions.md#2026-12-20--d101--entries-that-leave-the-window-go-to-a-file)). | Open | Verify restricted Claude profiles with approval. Bring the terminal view within 1 MiB of its ten-message figure and repeat the [file measurements](../roost/research/README.md#conversations-kept-in-files--2026-12-20) when its message record or window changes. Before wider rollout, agree on load and measure tail latency, peak memory and background commit lag as history grows. Rerun the keep check when run or item identities change. Decide whether a backend should offer assign, accept and decline to a client. See [remaining checks](../touchstone/PLAN.md). |

### Next work

**Next F1 case.** The [rename trial](research/navigation.md#rechecking-a-held-member-in-one-traversal)
covers completed validation. Before reusing a held member without
another scan, rename its key beyond the cached head with ctime masked.
Press Ctrl-K immediately. Then try Escape during an unfinished draft
scan. Compare both with a fresh read and an unchanged-file control.

Before changing [D54 rewind scheduling](decisions.md#2026-12-14--d54--refresh-the-displayed-selection),
repeat the [joined-record case](../tests/records.py) with 65,537 bytes
before the first LF. Cancel during rewind. Neither the pending nor
the restored frame may show the former second object separately.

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
Other token domains and in-place subtree expansion remain open.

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

[Roost](../roost/README.md) has a separate Cargo workspace. Its
[architecture](../roost/ARCHITECTURE.md) defines crate ownership and
session lifetimes. Run `just check-roost` for the offline release suite
or `just check` to include it with the root checks.

Its protocol libraries use the local Lodestone JSON reader. They have no dependency
on the terminal or application. The reader stays independent of all
provider crates and executables.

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
- The [terminal library](../crates/qat-terminal/src/lib.rs) serves other
  full-screen applications through a compile-time `Profile`
  ([D64](decisions.md#2026-12-16--d64--terminal-profiles-for-other-applications)).
  qat uses the `Pager` default. The optional [input decoder](../crates/qat-terminal/src/input.rs)
  names keys, SGR mouse reports and bracketed paste. qat still decodes keys
  in `qat-session`. The [standalone libraries](../README.md#reuse-the-reader-libraries)
  share no production dependencies. [D65](decisions.md#2026-12-16--d65--independent-reader-libraries)
  keeps scheduling, follow mode and the interpretation of clicks in each host.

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
| `qat-view` | `rows`, `gutter`, `viewport`, `screen` map spans and anchors to cells and deliver changed rows | Standard library |
| `qat-session` | `action`, `navigation`, `selection`, `budget` schedule work and reject stale results | source, index, search, view |
| `qat-terminal` | `sys`, `owner`, `input` isolate OS calls, restoration and input decoding. Hosts can use descriptor operations alone or opt into supervision with a profile and watch slots | Standard library |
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
