# Decision ledger

Append consequential decisions in date order. Keep the current contract in
one place. Link a superseded entry to its successor and retain the reasons.

Find a decision by subject. The numbers are stable search terms.

| Subject | Decisions |
|---|---|
| Product and practice | D1–D5, D23, D25, D27–D29, D33, D38, D57–D58 |
| Crates, input and terminal | D6–D10, D13, D18, D34, D60, D64–D101 |
| Search, indexing and performance | D11–D12, D14–D16, D22, D30–D31, D35–D37, D39, D41–D42, D44, D47–D49, D51 |
| Tables and JSON | D17, D19–D21, D24, D26, D32, D40, D43, D45–D46, D50, D52–D56, D59, D61–D63 |
| KKS Reader and Dictate | D103–D107 |

## 2026-12-12 · D1 · Name

Adopt **qat**, pronounced *cat*. Of kat, qat, qax and cax, qat keeps the
pronunciation and command-line association without the unwanted spelling.
The choice is editorial. Registry availability remains unchecked. Revisit if
a concrete distribution conflict arises. Preserve historical material as written.

## 2026-12-12 · D2 · Reader boundary

Own paging and presentation natively. A delegated pager could supply navigation
quickly, but field-aware search, raw-to-structured positions and terminal work
per action need access to the underlying document. Keep redirected output
byte-exact by default. The current conversion to terminal bytes loses token
identity before a downstream pager could use it. Revisit delegation if it can
preserve those semantics and meet the same resource budget.

Keep the core useful on its own. Optional extensions and directory collections
are research questions. Any proposal to grant effects beyond reading requires
a separate decision about authority, failure and recovery.

## 2026-12-12 · D3 · Engineering and records

Adopt [engineering practice](../AGENTS.md). The existing Rust package already
enforces lint and allocation discipline. Preserve it across small, cohesive
crates with explicit dependencies so each can be checked in isolation and
eventually moved into a larger build. Prefer this to growing a single binary
crate. Reconsider a boundary if it forces duplicate logic or measurable
overhead without an independently testable contract.

Keep current guidance separate from historical evidence. Use one maintained
description per subject and dated decisions instead of accumulating plans,
transcripts and per-session reports. Revisit the layout if a reader can no
longer locate the active decision and its evidence together.

## 2026-12-12 · D4 · Outcomes before mechanisms

Use [SPEC.md](../SPEC.md) as the single target for evaluating designs.
The original discussion combines goals with candidate mechanisms. The
[pipe observations](research/terminal.md#experiment-r2) show why a convenient fit
test can conflict with immediate output. Preserve the required interaction
and vary the mechanism. Keep model results separate from shipping evidence.
Revisit the core scope when a counterexample makes an outcome unattainable
or a product priority changes. Record the trade-off here.

## 2026-12-12 · D5 · First implementation

Close the initial design pass. Use the following defaults for the first
implementation. Reopen a choice on a failing acceptance case, an unmet
resource bound or a measured advantage under the same work and space limits.

- **Navigation.** Give seekable inputs a direct suffix read and lazy byte
  checkpoints plus a small recent-position cache. Resolve absolute numbers
  and syntax independently. [R4](research/navigation.md#experiment-r4) and
  [R6](research/navigation.md#experiment-r6) expose the worst-case cost of relying on
  line stride or recency alone. Retain sequential replay as the reference.
  Cache sizes and packing remain tunable.
- **Interpretation.** Resume from settled checkpoints. Preserve pending
  input or replay. Defer eager nested-comment summaries. [R7](research/syntax.md#experiment-r7)
  found no qualifying 4 KiB block even though [R5](research/syntax.md#experiment-r5)
  established the shortcut for known context.
- **Presentation.** Use bounded live promotion where eligible. Stream if
  a safe transition is unavailable. [R2](research/terminal.md#experiment-r2) and
  [R9](research/terminal.md#experiment-r9) favour preserving progress and short output.
  Use a minimal terminal owner supervising an interactive renderer. [R8](research/terminal.md#experiment-r8)
  demonstrated the value and limit of recovery after renderer loss. Keep
  both processes off the ordinary copy path.
- **Search.** Start with exact source literals, overlapping matches ordered
  by start, paired forward and backward navigation and a visible wrap boundary.
  [R3](research/search.md#experiment-r3) shows why independent block searches fail.
  Keep query syntax and semantic extensions outside the first slice.

## 2026-12-12 · D6 · First crate boundary

Keep the root executable and extract physical framing first. Moving the
existing splitter unchanged would preserve its [false line breaks](baseline.md#executed-observations)
as a library contract. Instead, expose borrowed fragments with explicit
line starts, endings and EOF. Keep the current binary as the comparison
until the readers handle continuations. Retire the original splitter at
that point. Revisit the interface if a reader needs unbounded buffering
or cannot resume after a read cut. The remaining [package layout](design.md#workspace-layout)
is provisional.

## 2026-12-12 · D7 · Streaming presentation

Adopt the [window driver](../crates/qat-source/src/stream.rs) and retire
the carry array from D6. A single 16 KiB buffer holds input and replay.
Allow a consumer to defer a suffix on a full window. Require progress,
consume an entire settled ending and keep EOF distinct from read failure.
A full window without LF cannot restart a token or advance the gutter.

Offer explicit physical numbering in the stream before interactive navigation.
Count per source to preserve source coordinates. Keep default pipes byte-exact
and give plain mode precedence over every decoration. The [process tests](../tests/cli.rs)
cover these choices and detect the previous false breaks. Revisit the window
size or delivery interface if [measurements](research/terminal.md#experiment-r10)
or the stalled-prefix contract require it.

Render oversized prose literally until the physical line ends. Carry fence
recognition separately so even a late disqualifying byte affects the next
line correctly. Oversized delimiters may already have been painted as text
or code. In code, classification requiring distant lookahead can retain
the initial style of a long identifier or string. Do not use these paint
decisions as evidence for semantic search. Keep the product name from D1
for the executable, Cargo package, diagnostics and proof discovery.

## 2026-12-12 · D8 · Pager entry and key ownership

[D9](#2026-12-12--d9--device-readiness-idle-work-and-controls) revises the
device probe, idle wait and number shortcut.

Use the [native session](session.md#implementation-status) for eligible
interactive output. Reserve one row for status and start numbering from the
CLI choice. Reflow on `#` and resize. A measured short file stays in normal
scrollback. Pipes publish a bounded prefix before promotion. The [PTY suite](../tests/pager.py)
reproduced a false extra row when one numbered line arrived in separate
writes. Carry the display column across publications. Retain provisional
encoding bytes independently of the physical line count.

The supervisor reads one key at a time. Eager reads consumed shell typeahead
after quit. Preserve the acknowledgement boundary unless a replacement
passes the queued-input and renderer-loss cases. Revisit the owner model
if latency, resource bounds or restoration evidence rule it out.

For the [stream window](../crates/qat-source/src/stream.rs), keep the
decision to move a displaced suffix independently testable. The surviving
logical-OR mutation left bytes unchanged but requested empty or self
copies. The new test checks the requested range, including both no-work
cases. This measures the decision, not the machine instructions emitted.

## 2026-12-12 · D9 · Device readiness, idle work and controls

Amend D8. On macOS the controlling alias `/dev/tty` accepted mode changes
but returned `POLLNVAL` on the first wait. The supervisor reported a broken
pipe. Both device opens were denied under sandboxing, hiding the failure.
Open the concrete terminal and check readiness support before entry.
Exercise [both paths](session.md#implementation-status) on release builds.

Keep the small blocking descriptor set. Replace the 50 ms idle timeout with
a signal wakeup socket. [R11](research/terminal.md#experiment-r11) measures the cost
removed. Revisit if signal delivery, restoration or descriptor pressure
invalidates this choice.

Replace the fixed `#` shortcut with `n` for keyboard accessibility. Allow
rebinding and paging defaults in a [bounded user file](../README.md#configure).
Keep the grammar to scalar assignments until a concrete setting needs more.
The [search bindings in D12](#2026-12-12--d12--source-search-and-live-continuity) preserve configured keys.

## 2026-12-12 · D10 · Syntax on reverse navigation

The 64-entry FIFO discarded the state needed for the first rows on return.
Restarting a lexer in neutral state would misclassify multiline tokens.
Recover from an earlier settled boundary before measuring wrapped rows or
painting. Keep the same slot count. Reserve both nearby and progressively
wider intervals so repainting a tall screen cannot evict all local context.
[R12](research/syntax.md#experiment-r12) compares the FIFO and two replay policies.
Revisit the split if long reverse walks or sparse jumps dominate interaction
time. Keep literal fallback when the required prefix is unavailable.
[D12](#2026-12-12--d12--source-search-and-live-continuity) extends recovery across long lines and pipe expiry.

## 2026-12-12 · D11 · Runtime comparisons

Use [R13](research/runtime.md#experiment-r13) as the initial reference for CPU and
memory. Owner-only RSS omits the renderer. Unpaced utilisation also varies
with delivery speed. Retain fixed inputs, account for both processes and
compare CPU time per trace alongside elapsed time and memory. Keep the
original observations when adding a new baseline. Link any replacement to
the reason for changing the workload or method.

The same binary produced different timings across runs. Defer numerical
pass thresholds until repeated measurements establish host variability.
Preserve exact output, idle blocking and terminal restoration as independent
acceptance criteria.

## 2026-12-12 · D12 · Source search and live continuity

Use two prefix tables for forward and backward literal search. Independent
window scans missed crossing matches in [R3](research/search.md#experiment-r3).
An incremental cursor carries the matched prefix across arbitrary cuts and
resets per operand. Count source bytes, order overlaps by start and require
a second action at wrap. The keys in [D9](#2026-12-12--d9--device-readiness-idle-work-and-controls)
remain usable through validated swaps. Expose the query and open file
budgets in [configuration](../README.md#configure).

Extend [D10](#2026-12-12--d10--syntax-on-reverse-navigation) with an active
replay cursor and adjacent lexer states around pipe expiry. A jump across
a large comment and expiry of its opener both exposed permanent colour loss.
[Terminal tests](../tests/search.py) require recovery at the destination
and the retained start. Keep visible history separate from lexer lookbehind.
Reconsider the tables if measured preparation dominates short searches,
and the mapping if a structured reader can emit verified source spans.
[D16](#2026-12-12--d16--literal-candidates-and-edit-history) extends the scan.

## 2026-12-12 · D13 · Terminal updates

[R13](research/runtime.md#terminal-output-per-row) measured repeated transmission
of unchanged rows. Compare complete styled bytes. A hash alone risks stale
cells, and an unbounded back buffer would violate the working space goal.
Use a one-row scroll only for an exact overlap that saves output. Clear
and write the complete image when cheaper than individual replacements.
Invalidate reuse on resize, resume or incomplete delivery. Larger screens
retain full display through the streaming path.

The [paired runs](research/runtime.md#experiment-r14) include the cost of comparing
unrelated pages. Reconsider frame indexing or row preparation if varied
page moves dominate. Revisit scroll controls for a terminal with different
alternate-screen behaviour.

## 2026-12-12 · D14 · Live literal search

Extend [D12](#2026-12-12--d12--source-search-and-live-continuity) to preview
every complete query while typing. Restart edits at the original source
position. Starting at the last preview loses earlier matches after deletion.
Ctrl-N and Ctrl-P step between hits while retaining printable brackets as
query text. Accept the highlighted hit on Enter without starting another
scan. Keep the previous pattern and view until acceptance so Escape can
restore both.

The [terminal tests](../tests/search.py) check preview before Enter,
backtracking, direction changes, explicit wrap, cancellation during a
1 GiB miss and a delayed pipe. [Pattern tests](../lodestone/crates/lodestone-search/src/tests.rs)
compare replacements with an independent scan and verify storage reuse.
See [D16](#2026-12-12--d16--literal-candidates-and-edit-history) for reuse of scanned prefixes.

## 2026-12-12 · D15 · Physical ranks on demand

Rank and syntax have separate costs. Use a single adaptive grid and two
verified recent line starts for the last indexed regular file. Count from
the retained boundary for a pipe. [R15](research/navigation.md#experiment-r15) compared
replay, sparse, grouped and paired counts. Grouping helped some byte lookups
but cost more to build. [R20](research/interactive.md#experiment-r20) shows the benefit
for repeated jumps. Preserve the cheap suffix read without numbers. Revisit
the grid if observed replay on large inputs or alternating files dominates.

Use blocked safe Rust for LF counts. [R18](research/tables.md#experiment-r18)
found similar times with handwritten assembly and NEON. Keep those kernels
as comparisons. Reconsider specialisation when the compiler fails to produce
the measured loop and the effect survives input and terminal costs.

## 2026-12-12 · D16 · Literal candidates and edit history

Keep KMP for streaming state, short windows, long needles and dense
verification. Filter complete candidate starts by both endpoints. Use
checked 16-byte NEON loads on little-endian AArch64 with NEON enabled and
eight-byte safe words elsewhere. [R19](research/search.md#experiment-r19) found
a long-miss advantage for Two-Way but higher preparation costs. The
[terminal comparison](research/interactive.md#experiment-r20) favoured NEON on repeated
hits. Reconsider if the portable loop catches up or dense workloads regress.

Reuse misses only for an exact common prefix in the same preview on one
unchanged regular file. Retain a boundary per prefix to support deletion.
[R16](research/search.md#experiment-r16) rules out the raw cursor and quantifies
overhead on immediate hits. Keep verification before returning any result.
Revisit the reuse budget with real edit-length distributions.

## 2026-12-12 · D17 · Tables as source projections

Adopt the [explicit dialects](../README.md#read-a-table). [D19](#2026-12-13--d19--automatic-tables-and-pinned-context) revises entry and presentation. Keep values as
byte ranges and every header as an ordinary record. A cell can be empty,
missing or clipped without losing the distinction in source. A malformed
quote makes a later physical LF unsafe as a restart. Show completed rows,
report the byte and allow source inspection. At pipe expiry preserve enough
scanner state to skip a partial record safely.

[R17](research/tables.md#experiment-r17) found a compact composable transition
summary. It cost more to build than incremental framing on all five inputs.
Use verified record boundaries for seeks. Reconsider summaries for parallel
construction or frequent random access. Require a second structured reader
before extracting a shared projection interface.

[R21](research/tables.md#experiment-r21) found that a punctuation mask can help
long fields while slowing common short rows. Keep scalar framing. Revisit
only after demonstrating a cheaper way to select long runs. Within a
viewport, move the selection over retained spans. [R22](research/tables.md#experiment-r22)
shows the cost of parsing the same wide row for every column change.

## 2026-12-12 · D18 · Target selection and terminal checks

Keep native CPU tuning specific to Apple Silicon. Linux builds use the Rust
target baseline. Select proof tool archives by host and verify pinned digests.
[Linux CI](../.github/workflows/linux.yml) exercises the workspace and release
PTY suites on x86-64 and Arm64. Cross-linking can catch missing symbols but
cannot establish device behaviour. Revisit the platform list only with
ABI checks and an executable terminal fixture. The inherited settings
[regression](../tests/pager.py) demonstrated that ordinary line discipline
could corrupt UTF-8 and intercept key bindings.

## 2026-12-13 · D19 · Automatic tables and pinned context

Extend [D17](#2026-12-12--d17--tables-as-source-projections). Open a
single named CSV or TSV directly, including short files. A name supplies
the dialect without sampling or consuming a stream. Keep multiple operands
in source order and respect an explicit language. Allow a forced dialect
or source-first preference. Revisit detection with ambiguous-file evidence.

Use the first row and column as visual context by default. Keep them
independently selectable, switchable and part of the original numbering.
No schema inference. Prefer the active cell on small screens. [R24](research/tables.md#experiment-r24)
quantifies extra terminal bytes. Reconsider the layout if distant-column
replay or terminal throughput becomes a measured bottleneck.

## 2026-12-13 · D20 · JSON Lines lexical restart

Use physical line boundaries to restart JSONL and NDJSON highlighting.
Ordinary JSON retains multiline lexical context. Treating all three as
one language let a malformed record change later colours and forced cold
jumps to replay unrelated records. [R25](research/jsonl.md#experiment-r25)
measured the cost on many short records and one giant record.

Preserve state across reads inside a record. Seek backwards in bounded
steps to a verified boundary or a retained restart. Prefer this reduction
in work to a faster whole-prefix lexer. Reconsider specialised scanning
for costly within-record recovery after measuring representative traces.
A structural projection needs its own validator and field mappings.

## 2026-12-13 · D21 · JSONL record projection

Extend [D20](#2026-12-13--d20--json-lines-lexical-restart). Preserve fast
source-first access for heterogeneous logs. Offer a table on demand or
by explicit flag. A file-wide schema pass would delay the first view and
cannot settle on a live pipe. A map of decoded values would discard duplicate
names and spelling. Use a streaming grammar, commit spans only at record
completion and align keys by decoded name and occurrence. Keep the grammar
independent of the terminal and the projection budget. [R26](research/jsonl.md#experiment-r26)
separates tail access, exact numbering and full validation. Revisit the
projection layout for very wide records or selective nested queries.

## 2026-12-13 · D22 · Raw file window placement

Use the full existing cache in the scan direction for raw byte requests.
Retain the centred neighbourhood for piece boundaries and the same file
change checks. [R26](research/jsonl.md#experiment-r26) exposed repeated reads of
the same bytes during numbering. Reconsider placement if alternating
directions or scattered cell previews show a regression. Keep assembly
out of the shipping matcher until it improves on intrinsics at the caller
with the same semantics and portable fallback. [R27](research/search.md#experiment-r27)
found no consistent advantage for the isolated filter.

## 2026-12-13 · D23 · Library boundaries

Keep JSON interpretation, jq evaluation and regex matching independently
usable under [D3](#2026-12-12--d3--engineering-and-records). JSON preserves
duplicate occurrences. A filter can collapse them or produce values with
no source range. Putting jq in the parser would force those choices on
every reader. Putting all three in a central engine would require a
pipeline just to match a byte string. [R28](research/search.md#experiment-r28)
also exposes a numerical choice that belongs to the filter language.

Compose completed library operations in the caller first. Extract a shared
connector when two hosts demonstrate the same need for sequencing,
backpressure or cancellation. The [plan](queries.md) leaves algorithms
and package names open. Revisit a boundary if a measured copy, repeated
parse or incompatible lifetime prevents an independent caller from
meeting its budget.

[D25](#2026-12-13--d25--pipeline-execution) separates the reusable executor
from host-specific adapters. [D27](#2026-12-13--d27--lodestone) settles the first package names.

## 2026-12-13 · D24 · JSONL presentation

Keep indented JSON, field projection and source as distinct views. Format
during paint using the same bounded lexer restarts and original spans.
Reserialising a parsed tree could change duplicates, numbers and escapes.
The [burst traces](research/jsonl.md#experiment-r29) also rule out guessing
a raw layout during pending reverse movement. Keep the previous frame
until the JSONL anchor settles. Preserve pending movement and resolve an
ambiguous Escape before cancelling a scan. Revisit if replay delays input
or a terminal splits valid arrows past the ambiguity deadline.

## 2026-12-13 · D25 · Pipeline execution

Refine [D23](#2026-12-13--d23--library-boundaries). Design a standalone
[planner and executor](queries/pipeline.md) alongside the direct caller.
An ad hoc loop gives no shared place to explain source demand or justify
rewrites. A mandatory common language would couple every library to host
policy. [R30](research/search.md#experiment-r30) isolates one safe rewrite
and two counterexamples using only host stages and limits. Keep adapters
local until two hosts need the same boundary. Revisit the executor shape
if the combined trace forces copies or changes budgets, order or errors.
[R33](research/search.md#experiment-r33) adds logical progress to the observable contract.
[D38](#2026-12-13--d38--ordered-pull-and-release) sets the first execution rules.

## 2026-12-13 · D26 · Inspect a selected value in place

Use an optional, bounded full-width preview for the selected cell in all
three table formats. Wrapping every cell would require measuring the
tallest value in each row and changing page distances as columns move.
Keep the compact grid, reserve a stable preview height and let the source
view handle arbitrary lengths. [Terminal traces](../tests/detail.py)
cover a 2 MiB value, exact source return and clipped multiline fields.

Decode one layer according to the field grammar. Blindly stripping
backslashes would lose literal text and could expose terminal controls.
Keep raw spelling available. Revisit multi-row cells if comparing several
wrapped values proves more useful than following the selection.

## 2026-12-13 · D27 · Lodestone

Adopt [Lodestone](../lodestone/README.md) as the reusable library family
within one Cargo workspace. A separate repository would split changes to
a library and its first caller. Keeping every package reader-specific would
hide which components can be used alone. The existing literal and JSON
libraries require only the standard library. Move both and start regex
as an independent package. Check [declared edges](../tests/boundaries.py)
including optional, build and target-specific dependencies. Keep CSV with
the reader pending another caller. Revisit packaging when a second
consumer needs independent release or compatibility guarantees.

Keep query syntax separate from execution. A typed plan must work without
parsing a string. A host can retain an existing language and worker policy.
[R33](research/search.md#experiment-r33) requires per-output progress and
logical stage identities even when execution shares a stop check. Revisit
cursor representation when bounded replay or a second host requires it.

## 2026-12-13 · D28 · Build comparison

Retain Cargo for development, delivery and verification. Run fuck2 as an
isolated comparison using the same manifests. [R31](research/build.md#experiment-r31)
finds release work worth targeting. [R32](research/build.md#experiment-r32)
establishes test identity and source sensitivity for one leaf. A wholesale
migration now would confound changes to the toolchain, graph and program.
Reconsider after parity of inputs, test selection, proofs and release
behaviour on both platforms, plus repeatable end-to-end gains including
analysis, memory and idle cost.

## 2026-12-13 · D29 · Collaborative practice

Use [direct technical exchange and a named integration role](../CONTRIBUTING.md)
within agreed scope. Routing each exchange through the project owner
adds a dependency to every experiment. Leaving conclusions in chat loses
the evidence needed to challenge them. [R34](research/search.md#experiment-r34)
shows why an independent reference and a small witness are valuable.
Keep the owner informed at decisions and handoffs. Revisit this practice
if ownership overlaps, a result cannot be reproduced independently or a
consequential decision reaches the owner too late.

## 2026-12-13 · D30 · Regex across reads

Run the same ordered machine for closed and growing byte domains. A
start range limits candidate injection. Assertions retain their absolute
context. Suspend the current instruction before recording a visit when
a byte is missing. Replaying independent windows invents end anchors.
Retaining every pending match would copy an unbounded prefix for `a+b`.
[Partition tests](../lodestone/crates/lodestone-regex/tests/stream.rs)
cover priority, exact step budgets and missing context. [R38](research/search.md#experiment-r38)
measures the grant chosen for the first caller. Revisit retained context
for variable-width assertions or a host that cannot replay selected bytes.
[D39](#2026-12-13--d39--regex-scratch-lifetime) adds explicit restart.

## 2026-12-13 · D31 · Live regex in the pager

Keep literal search as the default. Ctrl-R flips the current draft
between literal and byte regex. A separate prompt would duplicate the
preview, cancellation and wrap rules. Reinterpreting existing punctuation
would change literal searches. Keep literal prefix evidence scoped to
literal scans. Preserve an accepted program while editing its replacement.

For previous, evaluate forward over disjoint sets of candidate starts,
nearest first. Double the interval after a miss and cover at least the
distance just scanned. A full forward pass from zero would delay a nearby
tail hit. Reversing the expression can change its preferred end. The
[terminal cases](../tests/search.py) exercise repeated previous across
long failures, both wraps, empty EOF and pending negative lookahead.
Revisit the strategy if repeated overlapping matches spend substantial
work replaying the same suffix. Require identical start, end and priority.

## 2026-12-13 · D32 · Nested JSON selection

Use a shared grammar with separate observers for provisional table
members and complete paths. Offer an independent child iterator over
validated bytes for callers that need to explore a value. A typed path
selects every matching occurrence, including escaped duplicates. Keep
last-key resolution and missing-field coercion in the future jq caller.

A selector holds only bounded result spans until validation succeeds.
An invalid suffix takes precedence over a spent output budget. Preserve
source spelling when a decoded match crosses an escape. If a byte boundary
would cut the expansion of one escape, reject that mapping explicitly.

[R39](research/search.md#experiment-r39) favours selecting while parsing
for one known path and reusing the same spans for repeated reads on a
stable source. Revisit a shared structural index when changing paths or
deep traversal justify its cost. Require identical ordered spans, failure
timing and measured retention under the same caller budget.

## 2026-12-13 · D33 · Track gaps by outcome

The earlier combined F1, F2 and F5 row let a nested JSON library result
stand beside two unrelated reader gaps. Split the [progress table](design.md#current-progress)
by spec ID. Keep open cases and regression triggers beside the evidence.
A separate backlog would duplicate the same information at handoff.

[Check coverage](../tests/progress.py) in the normal build checks. A
passing structure check cannot establish adequacy of a test. Revisit the
granularity if a handoff loses a case within one outcome or if linked
experiments repeatedly need their own independent scheduling.

## 2026-12-13 · D34 · Streaming recognition

[R41](research/terminal.md#experiment-r41) exposed a false positive, a
false negative and a producer waiting for a partial interpreter name.
Waiting for a complete line before displaying anything stalls that producer.
For an unknown path, publish a leading hash line literally as it arrives.
Use complete words in the first 1,024 bytes to recognise the body.
Explicit language and path choices still win.

In coloured terminal streaming, stop at a NUL within the first 16 KiB.
Preserve previously visible text and append a notice at that boundary.
Withholding the entire window would delay the first visible byte. Revisit
if an alternative preserves prompt publication and cut-independent output
on stalled streams. Keep raw copy and pager policy separate.

## 2026-12-13 · D35 · Observable order in selection

[R42](research/search.md#experiment-r42) rules out treating a sorted
object or reprinted number as an identity for every caller. Preserve
array order, repeated outputs, spans and original tokens. For jq field
lookup the last decoded key wins. A missing field produces a synthetic
null. Keep all occurrences available to the JSON reader.

Adopt [ordered replay](queries/pipeline.md#determinism-and-identity) as
a design constraint. A parallel implementation must reproduce the
serial prefix and first error. Revisit reuse across distinct source
spellings only for an explicit output contract with demonstrated
equivalence. [D56](#2026-12-14--d56--object-iteration-in-jq) settles
object iteration. Persistent addressing remains open.
[D36](#2026-12-13--d36--complete-answers-and-interrupted-attempts) refines completion and reuse.

## 2026-12-13 · D36 · Complete answers and interrupted attempts

Refine [D35](#2026-12-13--d35--observable-order-in-selection). Hashing
output tokens without framing equated six pairs in [R43](research/search.md#experiment-r43).
At work cap three, `.[]` distinguishes `[]` from `[ ]` even though both
emit nothing. At caps 20 and 21, `.[].x` on `[{"x":1},2]` emits the same
prefix before reaching a work cap and a type error respectively. Run the
[R42 driver](research/search.md#experiment-r42) for these extra controls.

Treat safety caps as interruptions and query limits as semantic operations.
Keep exact request bytes and logical charges. Restrict reuse to
[complete answers](queries/pipeline.md#completion-and-reuse) and keep
host hashing optional. Revisit spelling-independent reuse when an
alternative accounting model preserves the result, status, provenance
and resource bounds at every suspension. No digest format adopted.

## 2026-12-13 · D37 · Cancellation inside JSON scans

[R44](research/search.md#experiment-r44) shows why a check per output or
per child misses long padding, keys and rejected values. Check each active
child call at entry and after at most 4,096 bytes of cursor advance. One
interval spans all phases of a child. Check early if an escape pair would
cross the boundary. Use the same bound for validation and string comparison.
Track the root span while validating to avoid a second whitespace scan.

Keep cancellation independent of logical work charges. Check immediately
before yielding and end the run once a request is observed. A reader still
owns stale-result rejection. Revisit the interval with measured caller
latency and throughput or when a host needs to suspend and resume within
a single value instead of stopping permanently.

## 2026-12-13 · D38 · Ordered pull and release

Implement [D25](#2026-12-13--d25--pipeline-execution) with a typed chain
over a closed slice. Keep compiled languages and source mapping in the
host. A single grant follows demand through the chain. Preserve the
logical counters of adjacent limits even when their outputs coincide.

[R46](research/pipeline.md#experiment-r46) rejected waiting until the next
pull to release a producer. Drop its cursor on the last permitted item.
A downstream generator can still have work. Preserve the consumer's
ability to stop before discovering a terminal result. Revisit static
composition when runtime binding needs a different representation, or
when a measured barrier needs shared storage. Require matching traces,
including release and first failure, before adopting a rewrite.

## 2026-12-13 · D39 · Regex scratch lifetime

Keep suspension and a fresh search distinct. Expose restart with a new
step cap and the same compiled program. Begin the next search only when
requested. In the pipeline example retain capacity within one selected
string, releasing it with the stage cursor. [R47](research/pipeline.md#experiment-r47)
found repeated allocation in the direct loop too. Reuse reduced calls
with unchanged measured peak heap. Reconsider longer retention only
with evidence on mixed program sizes, sparse inputs and idle memory.

## 2026-12-13 · D40 · JSON Lines membership

Use the [jq subset](queries/jq.md) as a predicate in the reader. Stop on
the first truthy output and display the original row once. Returning all
outputs would change record identity and navigation. Hiding an error
would make a failed check look like a definite miss. Show a diagnostic
row for a failure observed before the decision. Keep the predicate
separate from source search and from the pipeline's ordered value stream.

Apply on Enter. Keep the selected source row when possible and seek
adjacent matches in bounded batches without building a document index.
[Live input tests](../tests/records.py) exposed two hazards. Seeking back
into a released page can block intake again. Rebinding a filter mid-record
can turn an expired prefix into a syntax error. Retain the release decision
and check continuation at the new anchor. Revisit buffering for giant
records with a streaming evaluator that preserves duplicate-key resolution,
error order, work accounting and cancellation.

[D43](#2026-12-13--d43--search-within-a-filter) defines search over these rows.

## 2026-12-13 · D41 · Specialisation follows demand

Keep the instruction interpreter in the reader. [R49](research/compiler.md#experiment-r49)
compared reducing capacity, fusing lookups and patching a native key guard.
Fusion saved a second walk on hits. The gain largely disappeared for
first-truthy membership on dense input. The native guard never won a short
batch median against packed Rust. Keep executable memory in the isolated
experiment. Preserve logical work at each suspension even when removing
a physical scan. Reopen for a measured caller win against the best portable
path, including first execution, rare hits, fallback and retained storage.

[Follow-up D42](#2026-12-13--d42--paired-selection-for-membership)
reopens the reader path with caller measurements.

## 2026-12-13 · D42 · Paired selection for membership

[R52](research/membership.md#experiment-r52) compared independent walks,
a shared JSON walk and bounded flat probes in Rust and ARM64. Use the
shared walk for membership with a single array iteration followed by a
terminal string selection and field projection. Carry the unused scan
interval into the comparison. Keep the instruction cursor for generation
and multiple iterators. Preserve source origins, duplicate resolution,
error order and logical charges. Static probes helped flat rejects,
lost on some irregular inputs and gave no consistent advantage over the
portable probe through the terminal. Keep them in research. Reopen with
a mixed caller win, including cancellation and the cost of refusal.

## 2026-12-13 · D43 · Search within a filter

Use one byte domain per admitted JSONL record, including diagnostics.
Searching a whole operand exposed hidden matches. Concatenating survivors
could invent a match across a gap. Searching the rendered grid would
depend on clipping and escape display. Preserve the source range, omit
LF or CRLF and reset anchors and assertions at each boundary. Retain the
filter when moving between hits. Opening source returns to operand search.

[Terminal tests](../tests/records.py) exercise overlapping and empty
matches in both directions. A 128-column preview displaced the original
headings, so save one bounded schema for rollback. A live search also lost
its cursor when Space released history. Keep the unfinished candidate
until LF or EOF. Reopen for decoded search with a source-span oracle or
a cross-record operator with explicit separator semantics.

## 2026-12-13 · D44 · Literal search in comments

Use Ctrl-T in either prompt to restrict a literal to one comment.
A painted run can join adjacent comments and colour can be disabled.
Checking only the start would accept `*/ hit` in the
[reference trace](design.md#hand-labelled-traces-for-the-first-reference).
Share the reader's lexer and restarts. Mark each opener and feed the
existing literal matcher only contiguous bytes within that comment.
Keep the default search independent of lexical recovery.

The [pager regression](../tests/search.py) first selected byte 9 inside a
string. It now selects 18 and 35 in order and reverses them from EOF.
Releasing pipe history also exposed an obsolete lower bound. Advance it
with the settled cursor while protecting a possible match suffix. Reopen
for regex once assertions and zero-width boundaries have explicit domains,
or for a measured reverse replay cost that justifies an index.

[D47](#2026-12-14--d47--regex-within-comments) settles the regex case.

## 2026-12-14 · D45 · Exact decoded JSON keys

Ctrl-K selects whole decoded names at every object depth. A raw search
can select a value or miss an escape. Path selection returns values and
jq lookup collapses duplicate names. Instead compare each name during
validation and keep one eligible source interior until the domain closes.
[Cut tests](../lodestone/crates/lodestone-json/tests/keys.rs) retain
both occurrences through separate starts and reject an invalid suffix.

Use strict JSON per operand and per physical JSONL record. Preserve
[D43](#2026-12-13--d43--search-within-a-filter) admission under a filter.
[The pressure trace](../tests/search.py) could not reach a late key when
the forward JSONL search held its entire row. Stream unfiltered records
and protect pending spans. Reopen for checkpoints if repeated edits or
reverse hits on large documents justify their cost. Require equivalent
late-error rejection, duplicate order and exact source offsets.

[D52](#2026-12-14--d52--invalidate-structural-replay) handles observed changes during validation.

## 2026-12-14 · D46 · Search one decoded CSV or TSV column

Capture the ordinal when opening search in a table. A heading can repeat.
Searching source bytes alone finds the opening quote at 2 in the
[CSV trace](design.md#hand-labelled-traces-for-the-first-reference).
The decoded quote occupies [7,9). The [forward CSV reference](../tests/column_search.rs)
materialises a source range for each decoded byte. In both dialects each
matched quote always contributes exactly one extra source byte. Count
quotes in the needle once and subtract the resulting width from each
match end. Keep no per-byte map. Wait for the entire row before matching
so a malformed later field cannot publish a provisional hit.

The [pager regressions](../tests/table.py) exposed two ordering errors.
A fast reversal over a 256 KiB gap selected byte 2 instead of returning
to 8. Preserve repeat order across grants. A hit on a later physical
line allowed the start of its live record to expire. Protect the record
head until the selection is released. Reopen the mapping rule for other
escape grammars and the reverse replay cost before adding checkpoints.

[D50](#2026-12-14--d50--reverse-column-replay) reuses a table restart.

## 2026-12-14 · D47 · Regex within comments

Ctrl-T selects comment scope independently of Ctrl-R. Previously Ctrl-R
in a comment prompt returned to source regex. Keep the restriction and
use Ctrl-T to leave it. JSON key and table column search stay exclusive.

Give each outer comment its own assertion context. Filtering whole-file
hits loses the greedy `c.*` in [R55](research/search.md#experiment-r55).
On `/*abc*//*def*/`, `$|/\*d` visits [7,7), [7,10), [14,14).
Order by start then end, merging only identical spans. The
[pager regression](../tests/search.py) reverses at byte 7 and checks
that an input cut cannot supply `$`. Waiting for every close also
delayed a settled reverse `^` on a live block. Return a settled answer
as soon as no later eligible start can change it.

Reopen for a new grammar if its boundaries cannot be recovered from
the highlighting lexer, or for a measured repeat cost that warrants
an index. Require the same isolated assertions, order and live results.

[D48](#2026-12-14--d48--comments-in-markdown-fences) adds nested Markdown scope.

## 2026-12-14 · D48 · Comments in Markdown fences

Use the same language choice, lexer and restart state for highlighting
and Ctrl-T, including Ctrl-R. A lexer over all Markdown also searches
prose in [R56](research/search.md#experiment-r56). Each recognised
fence body starts with fresh language state. A real closing line ends
even an unterminated block comment before the first delimiter-line byte.

As [D7](#2026-12-12--d7--streaming-presentation) permits speculative paint
on oversized delimiters, defer semantic claims while a line could still
close a fence inside a comment. Probe with a copy of the scanner and
replay from the saved cut with the verdict. Probing every possible
closer caused an unnecessary live history refusal outside comments.
No supported comment opener consists solely of marker bytes and spaces.
Check that premise [against the language list](../src/markdown/fence.rs).

Reopen if a language breaks this premise, or when deciding whether
spaces may separate markers in a closer. Keep both consumers aligned
and rerun the [split closer and pressure trials](../tests/search.py).

[D49](#2026-12-14--d49--contiguous-fence-closers) settles separated markers.

## 2026-12-14 · D49 · Contiguous fence closers

Counting marker bytes across spaces closed a four-tilde fence on both
`~~ ~~` and `~~~~ ~`. In the [R56 fixture](research/search.md#experiment-r56)
the first error ended the comment at 15 instead of 21. Require a single
run of the opening marker at least as long as the opener. Keep unlimited
leading and trailing ASCII spaces and the existing rejection of tabs.

The [pager regression](../tests/search.py) originally painted the row at
byte 24 as prose and reported the end of matches after byte 12. It now
keeps 24 and 37 as comment hits in both directions. The longer cases put
the split inside a physical line longer than a lexer window.

Carry the run phase and remaining length across fragments. Display
and comment lookahead share the [same transition](../src/markdown/fence.rs).
A space after a short run rejects immediately. After a sufficient run,
only spaces can follow before LF, CRLF or EOF. Reopen on a deliberate
dialect change or a cut that changes the [public trace](../tests/search.py).

## 2026-12-14 · D50 · Reverse column replay

On a regular file, retain one logical row start from the table's
existing history with the selected column. Choose the nearest known
row at least one source window before the selection. This lets
nearby repeats share the same starting point. No additional row
index or stored match list. [R58](research/interactive.md#reverse-csv-repeats)
reduced the first repeat from 34 grants to one on short rows.

Reparse from that row when it precedes the search bound. A local hit
outranks all earlier rows. On a miss continue with the disjoint
prefix after an input check. On a malformed suffix without a local
hit replay from zero to preserve an earlier hit or report the error.
Keep the original walk for live input and expired history. Use the
same open file and change checks as the table itself. A timestamp
does not prove snapshot identity.

The [pager regression](../tests/table.py) crosses the restart and
returns to the correct multiline row. Reopen if distant repeats or
extra turns on misses dominate, or if a source revision invalidates
an otherwise eligible restart.

[D52](#2026-12-14--d52--invalidate-structural-replay) supersedes the change check above.

## 2026-12-14 · D51 · Backward source windows

Let the source cache serve a contiguous suffix immediately below an
exclusive end. On a disk hit consume whatever remains, up to one
16 KiB window. On a miss leave one window above the cut for a
forward read of the row. Keep the 64 KiB allocation and the existing
live floor. Only the retained start yields an empty suffix.

[R59](research/navigation.md#experiment-r59) found that an extra
positioning read helped a caller that inspected every row but made
a count-only walk refill thousands of times on 128 KiB. Requiring
full windows also discarded usable bytes near the edge. Reopen if
a new consumer needs longer lookahead or mixed long rows dominate
file traffic. Preserve exact grants and [expiry](../src/pager/records/reverse.rs).

## 2026-12-14 · D52 · Invalidate structural replay

A same-size overwrite with restored modification time left a cached
JSON key visible after its document became invalid. A single earlier
quote could also invalidate every later CSV restart. Even rereading
the bytes left a provisional key and an already narrowed search range
in the [R58 controls](research/interactive.md#changing-the-open-file).

At each grant for JSON keys, filtered records and selected columns,
use the inode change time from the existing descriptor check. On a
different stamp forget cached bytes and restart the scan with its
original bounds. Discard provisional results, recover physical JSONL
boundaries and reassess membership. After any observed change, decline
table row shortcuts for the rest of that open handle. Keep length and
modification time failures. A permission or link change alone can cost
a replay and must leave the open file readable.

On Escape compare the bookmarked file's observed generation again.
Preserve the position and accepted query. Drop a stale selection and
notice even for a metadata-only change. Avoid asynchronous revalidation
on cancellation. The [caller](../tests/search.py) had highlighted
`ix` as a match for `id` immediately after correctly rejecting it.

This is an invalidation signal. It cannot prove identity on a coarse
clock or prevent writes during a grant. Require stronger evidence before
reusing validation or claiming a coherent snapshot across commands.
Reopen if metadata churn prevents progress on an unchanged document.
[D53](#2026-12-14--d53--check-before-publication) adds a final observation.

## 2026-12-14 · D53 · Check before publication

A writer changed `id` to `ix` after validation consumed the final byte.
The entry check had already passed. [R58](research/interactive.md#final-grant-publication)
also exposed a stale miss and a stale diagnostic. Checking only hits
would leave both failures.

For the structural searches in D52, check the open descriptor once
more when a grant settles an operand. Discard an invalidated answer
and return control to the event loop. The next grant, if requested,
restarts that operand from its original bounds. An unfinished grant
needs no exit check because the next grant checks on entry.

The observation covers one operand. Writes can follow the check and
timestamps can repeat. Reopen on cancellation delays under churn or
before reusing results across searches.
[D54](#2026-12-14--d54--refresh-the-displayed-selection) covers the previous answer.

## 2026-12-14 · D54 · Refresh the displayed selection

A [reverse repeat](research/interactive.md#reversing-after-a-rewrite)
correctly rejected a broken JSON suffix and still highlighted the prior
key. Clearing only that span left a second failure. A filtered row
remained visible after its `keep` key changed to `keex`.

Compare the displayed file's generation across the search grant using
the observations from D52 and D53. A change invalidates the displayed
selection and cached line counts, even during a yield. Install a fresh
hit if one arrived. Otherwise rebuild the filtered viewport from the
physical row containing its top byte. Reuse the bounded backward scan
on restore too. Trusting the old row start would admit the second half
of a joined record. Revalidating the old match separately would spend
another scan on a result the user is leaving.

This adds no polling or file stamp checks. The same limits on timestamp
resolution and concurrent writes apply. Reopen before skipping a grant
on reversal, or if input during a long rewind reveals a stale row.
[D61](#2026-12-14--d61--drop-a-refuted-key) extends this rule when the
file stamps agree.

## 2026-12-14 · D55 · Keep a key and its value together

Resolve the value of the exact decoded-key occurrence in the same
validated walk. A second lookup by name would jump to the last duplicate.
[Cut and malformed-tail cases](../lodestone/crates/lodestone-json/tests/members.rs)
check both spans. In source, Ctrl-K after acceptance switches between
them. Repeat from the key even inside a nested value. Keep the containing
piece available for the return while history permits it. The [reader
cases](../tests/search.py) cover a decimal spelling, history pressure and
observed rewrites. Revisit the retention policy before supporting a value
whose start and end cannot coexist in live history.

## 2026-12-14 · D56 · Object iteration in jq

Follow the [R42 observations](research/search.md#experiment-r42).
For each distinct decoded name in first occurrence order, emit the
last value at its original span. Sorting keys changes the answer.
Emitting every occurrence remains useful for inspection in the reader.
Use bounded rescans for the [filter](queries/jq.md) to avoid retaining
a table of all keys. Charge the opening and each rescan, even when a
duplicate produces nothing. A trailing question mark can skip a type
error at that instruction. It cannot hide a limit or cancellation.
[Object cases](../lodestone/crates/lodestone-jq/tests/object.rs) and
[record membership](../tests/records.py) cover the distinction. Reopen
the storage choice with a workload that regularly exhausts work and a
bounded alternative preserving source, order, charges and interruption.

## 2026-12-14 · D57 · Serve a pinned public projection

Use an isolated Ops Bench adapter with a fixed public account catalogue
and the Liminal SDK. Keep both the reader and the query crates independent
of the exchange and storage implementation. Export at a Haematite root
selected by the operator. Accept only named reads. The [exchange
caller](../ops-bench/liminal/check.py) resolves an absent passage, a
missing revision and a positive read from an earlier checkout. The
[replay viewer](../ops-bench/ui/trace.ts) can revisit the recorded steps
without opening an exchange or sending a fresh request. The trial
assumes one operator-controlled audience and synthetic history. Reopen
for independent caller identity, permission-change delivery and renewal
of a shared catalogue. Keep review drafts out of this projection.

## 2026-12-14 · D58 · Keep demand across line boundaries

For finite input, a single serial run borrows the record slice.
A live evidence exchange may remain open after a useful answer.
Use the same compiled jq and regex programs on each demanded JSON
line. Carry the remaining work, output cap, record offset and final
limit across lines. Resetting the budget per line admits arbitrarily
many hits. Collecting the whole stream first prevents a caller from
seeing a response before EOF.

The [binding cases](../tests/binding.rs) cover exhaustion and read
failure. The [exchange caller](../ops-bench/liminal/check.py) withholds
the next line and EOF. This decomposition requires record-local stages
and one limit at the tail. Revisit with the first cross-record stage
or any limit between host stages.

## 2026-12-14 · D59 · Keep decimal equality exact

Use the validated JSON spelling for both operands. Floating point
merges adjacent integers, and bounding the exponent by machine width
loses comparisons at a carry. [R67](research/search.md#experiment-r67)
compares signed carries with independent integer arithmetic. Charge
the number literal on each comparison and retain its borrowed spelling.
Revisit when introducing computed numbers or a measured need to cache
normalised constants. Keep cancellation and a one-unit-short case.

## 2026-12-14 · D60 · Recheck the terminal after a wait

Checking the foreground group once before blocking allowed a pending
read to reach another owner's input. [R66](research/terminal.md#experiment-r66)
reproduces the stop. Check again after the wait, before ordinary terminal
I/O. Retry an interrupted restoration once after checking ownership.
Preserve both failures on unsuccessful rollback. Do not repeat screen
sequences or retry from the destructor. Reopen on a handoff between
the check and syscall, or evidence of a stranded terminal after retry.

## 2026-12-14 · D61 · Drop a refuted key

Keep full validation on reversal. The [R63 hint](research/navigation.md#experiment-r63)
doubled validation work on a lost predecessor without a consistent
benefit on unchanged input. Compare the cached head during regular JSON
key validation. Simply discarding it can leave a stale selection.

An [invalid suffix beyond that head](research/navigation.md#invalid-json-beyond-the-compared-head)
refutes a previously validated member of the same document even if the
generation stays unchanged. Drop the key and value, including the saved
selection behind a prompt. Preserve position and query. An ordinary miss
or a failure in another file gives no such evidence. Revisit on a valid
rewrite beyond the head, a stale expansion or a concurrent edit.
[D62](#2026-12-15--d62--recheck-held-members) covers the valid rename
when another whole-document scan completes.

## 2026-12-15 · D62 · Recheck held members

After a valid rename beyond the compared head a miss can leave a
different key actionable. Clearing on every miss loses valid selections.
One parser per held selection [tripled grammar input](research/navigation.md#rechecking-a-held-member-in-one-traversal)
with both a current and a saved pair, even as the read budget held.

Use the existing regular JSON validation walk. Observe up to two exact
occurrences outside the search bounds as well as inside. Compare decoded
names and the key and value spans. Apply a verdict only once the document
validates. Keep the query and position. D61 still covers invalid input.
Reopen for a direct action before validation, a concurrent edit or a need
to verify value contents rather than spans.

## 2026-12-16 · D63 · Select objects by field presence

A decision may be pending (`null`), negative (`false`) or absent. Testing
the field for truth drops all three. Comparing it with null groups the
first and last together. A second object walker would duplicate the
decoded-name, budget and cancellation rules.

Compile `select(has("decision"))` as one selection. The existing lookup
retains a source value even for an explicit null. On a hit, publish the
whole input once. A later projection can recover the last duplicate's
source span. [Library checks](../lodestone/crates/lodestone-jq/tests/has.rs)
cover both name paths. The [pager](../tests/records.py) keeps type errors
visible. The [pinned caller](../ops-bench/haematite/check_query.py) refuses
a late error before emitting any rows.

Reopen when a caller needs a computed Boolean, a dynamic key or an array
index. Those need their own result and error rules.

## 2026-12-16 · D64 · Terminal profiles for other applications

Other full-screen applications need the same ownership and restoration
as qat but declare different modes and session keys. A second caller
wrote its mouse modes from the renderer, so suspend and restore could
not undo them. Options were a new crate, runtime settings or
compile-time choices within `qat-terminal`. A new crate adds only a
compatibility wrapper. Runtime settings add branches to the owner loop.

Keep the standard-library-only `qat-terminal`. A `Profile` declares
enter and leave bytes, end keys, an optional suspend key, a minimum size
and a write deadline as constants. `probe` and `run` keep their
signatures through the `Pager` default. `probe_with` takes another
profile, and an invalid one fails to build. `Event` is unchanged.
`Document` now means any readable auxiliary descriptor. An optional
`input::Decoder` names keys, SGR mouse reports and bracketed paste, but
qat does not call it. Bindings, frames, colour and the `TERM` check stay
with each application. [Unit tests](../crates/qat-terminal/src/lib.rs)
pin the pager's constants to 20e292b. Preservation of performance relies
on the constants alone: R10, R11 and R13 were not re-run.

Reopen if a caller needs runtime choices, more than one auxiliary
descriptor, a different keyboard mode or no fork. Also reopen if the
caller PTY tests or the [fault driver](../research/session_failures.py)
show changed restoration.

[D65](#2026-12-16--d65--independent-reader-libraries) reopens the
single-descriptor limit.

## 2026-12-16 · D65 · Independent reader libraries

Keep the four [existing crates](../README.md#reuse-the-reader-libraries)
individually usable with the standard library. A combined session object
would make screen geometry depend on input ownership. Duplicating the
pager in each caller would also duplicate recovery and scroll arithmetic.

Let a host lend watch slots to one blocking poll and service ready sources
even when a key wins. Keep the single-key acknowledgement. Accept borrowed
row starts and a byte anchor per view. The host chooses a full-width scroll
range, a frame budget and when to publish. A partial input report alone
requires no paint. Keep window advancement in the index, file cache release
in the source and cancellation, EOF, follow mode and query policy with
the caller. Reuse Lodestone through ordinary byte windows.

[R68](research/runtime.md#experiment-r68) measures both the benefit with
fixed controls and the full repaint beyond the image budget. Keep the
pager defaults. Revisit if an application needs independent horizontal
regions, runtime-sized images or an owner without a fork, or if a caller
cannot meet its latency budget with bounded work between waits.

[D66](#2026-12-16--d66--publication-input-and-retention) revisits terminal
ownership, abandonment and when to pay for retained data.

## 2026-12-16 · D66 · Publication, input and retention

An application that already owns its terminal needs no second owner. Expose
the same descriptor operations used by the supervisor. Keep lifecycle and
signal policy with the host in that mode. The [byte test](../tests/byte.py)
covers literal Ctrl-C and 0xff, typeahead and restoration. The supervised
[scratch example](../crates/qat-terminal/examples/scratch.rs) exercises
independent editing, mouse, paste and pipe readiness.

The streaming writer in D65 cannot guarantee cancellation after overflow.
Let the caller stage trusted rows without a writer and choose whether to
present or discard them. Reject excess input before publication. Retain
the last successful image until a device write is attempted. Preserve
the streaming alternative for hosts that must keep progress on huge rows.
Use the same geometry, row differences and failure recovery for both.

The pager applies queued movements in order. Combining signed distances
loses reversals at a boundary. Defer a bounded number of intermediate
paints only while more movement is pending. Keep acknowledgement per key.
Release idle file caches at ordinary multi-file paints outside search.
[D67](#2026-12-16--d67--reuse-file-storage) refines jumps between files.
The listener chooses its own single-layout retention limit. Keep host
policies out of the four libraries.

[R69](research/runtime.md#experiment-r69) records the costs, including
variable tail latency. Revisit on an input-order mismatch, a missed
playback deadline, a repeatable isolated-key latency regression or a
caller needing a hard peak layout budget.

## 2026-12-16 · D67 · Reuse file storage

[R70](research/runtime.md#experiment-r70) found a new 64 KiB allocation on
every jump between the first and last files. Keeping all caches would lose
the opening memory saving. A spare would retain another page. Instead,
transfer ownership of the previous top file's buffer on a jump to a
parked regular file. Keep validity, file identity and history separate.
The pager decides when the previous view can be abandoned. The source
library can refuse a transfer without changing either side.

[R71](research/runtime.md#experiment-r71) checks the two endpoints.
Reopen if small files spanning several views cause repeated reads or
allocations, or an active search needs to retain an evicted page.

## 2026-12-18 · D68 · Keep harness protocols outside the reader

Use independent [Codex and Claude crates](../roost/harness/README.md) with
a shared JSON transport vocabulary and bounded reply correlation. The
host owns scheduling and permissions. A single combined operation list
would drop provider-specific controls. Generating both tables offline
keeps SDKs and generators out of the build. The Claude CLI probe rejected
one declared control. Preserve that distinction when refreshing the map.
Revisit on a changed [wire contract](../roost/harness/generate/README.md)
or a consumer needing a different transport. Guard the dependency
direction in [the workspace check](../tests/boundaries.py).

## 2026-12-18 · D69 · Keep action search separate from the draft

A [terminal palette](../roost/COMMANDS.md) can reuse existing actions and
provider catalogues without writing commands into an unfinished message.
The former toolbar had to stash that message to make room. Compose the
palette with the cached frame, buffering one row while open. Only named
reads can run directly from the native catalogue. New methods enter review.
The [terminal cases](../roost/tests/palette.py) cover draft retention,
private results and a split resized to the minimum dimensions. Revisit if
a provider changes a read's effects or needs a richer argument editor.

## 2026-12-18 · D70 · Browse sessions without taking ownership of work

Share one page of metadata between the terminal, GUI and command line.
Codex lists threads through its app server. Claude samples local records.
Starting every saved CLI to obtain titles would turn a search into a
collection of running processes. An open pane shares its slot and owns
its draft. Branching requires a separate action.

A Claude turn can finish while a task continues. Keep its worker by
default. The [terminal check](../roost/tests/sessions.py) reproduced a
normal shutdown during reported background activity. Refuse it until
the worker reports a matching empty task list or exits. An explicit
force stop can still terminate work. [Loopback](../roost/research/claude_loopback.py)
checks a cold resume from another directory with prior context. Revisit
the file reader if Claude offers a native session index, or worker
expiry if the protocol can guarantee quiescence.

## 2026-12-18 · D71 · Address a conversation by host generation and slot

Leave the primary socket intact. Start the requested provider independently
when needed. Replacing a host to change providers would terminate running
work. An explicit device lookup reads private per-user registrations and
queries live rosters on demand. No transcript index or permanent polling
process is needed. An older host remains accessible from its project.

[Terminal cases](../roost/tests/device.py) exercise same-number slots,
a deep directory, drafts, shutdown and replacement. The original terminal
exited when one host closed. A closed pane now keeps its visible draft.
[GUI cases](../roost/gui/tests/integration.mjs) exercise destination identity
and the read-only boundary. Revisit the registry when measurements show
the discovery bounds exclude expected hosts or socket paths remain too long.

## 2026-12-18 · D72 · Ask Claude for the available models

The terminal required an advertised model list. Claude supplied native
controls and the adapter omitted the list, so a click failed. Ask Claude
on demand to reflect the installed version and account. Before the first
message, a non-persisting process answers the query without starting a
conversation. A live session keeps its worker. Hold the next prompt until
Claude acknowledges the requested change. Falling back silently could
send it to a different model.

[Terminal cases](../roost/tests/palette.py) cover clicks, drafts, refusal
and recovery on one worker. [Protocol cases](../roost/tests/protocol.py)
check the model on outgoing requests to a local server. Revisit if Claude
offers model selection on individual messages.

## 2026-12-18 · D73 · Enforce Roost dependency direction at build time

A single binary crate let terminal code reach host and adapter internals.
Separate the conversation contract, providers, daemon, client and terminal
into local libraries. Keep one executable and the existing provider
processes. The [architecture](../roost/ARCHITECTURE.md) owns the rules.
The [dependency check](../tests/boundaries.py) rejects reverse edges and
the root check now exercises the release clients.

The GUI previously guessed the project socket independently. It now asks
the CLI for the selected address and verifies its generation and PID.
[GUI cases](../roost/gui/tests/integration.mjs) cover a retired primary
with a live secondary. Revisit address selection when moving from D71
to a user daemon. Keep old hosts usable during that migration. See D74.

## 2026-12-18 · D74 · Share admission and isolate provider runtimes

Four simultaneous launches across two projects and two providers started
four Roost processes. Keep the project listeners from D71 and admit new
built-in runtimes through one private daemon. This avoids a forced migration
and keeps old hosts reachable. A single shared provider would mix working
directories and execution identities. Pass the caller's environment to
each child separately. See the [lifecycle](../roost/ARCHITECTURE.md#session-ownership)
and [cold launch and failure tests](../roost/tests/device.py).

Keep capability discovery separate from permission to act. A provider
reports choices and confirms changes. The client shows pending choices
separately. An approval answers one request, even when two views are open.
See [settings](../roost/tests/settings.py) and [review](../roost/tests/approval.py).
Revisit the addressing scheme when a project needs concurrent identities
for the same provider, or a handle must survive daemon replacement.

## 2026-12-18 · D75 · Confirm Claude's state before a prompt and match replies by message

Roost sent a prompt to a Claude process that had reported nothing. Models
came from a separate query, and commands, agents, effort and permission
mode were unknown. A background completion in the same session ended the
active run and its real reply was lost.

Options were to read the first turn's report, to scan local directories, or
to perform Claude's handshake on every process. The first is too late for
a choice made before a message. The second guesses what Claude loaded.
Choose the handshake, then confirm each requested setting before writing
the prompt. Refuse the send when a setting is not in effect. Keep what
Claude declares, what this session can enter and what is confirmed as
separate lists. The local scan only names entries Claude did not load.

Give every prompt its own message ID. A reply belongs to a run when Claude
echoes that ID. Work Claude starts by itself gets a separate run. Child
output is keyed by its task and stays out of the parent's items.

Keep the latest handshake per adapter and answer a conversation without a
process from it. What a running process reports afterwards describes that
process alone, so one conversation's change never alters another's list.
A replacement process restores its conversation's kept choices as soon as
it starts. A later choice then replaces them. Restoring at the next prompt
let an older kept mode override a newer one. A permission request belongs
to the run whose message made the call. One with no such run is refused.

Warming stays off by default because a warmed process is a session and
runs its hooks. Only `prepare` warms. A process reporting running work is
never given up for another. The listing process runs no hooks. See the
[evidence](../roost/research/README.md#claude-startup-discovery-and-settings--2026-12-18),
[fixture](../roost/tests/claude_stream.py) and [wire examples](../roost/plugins/README.md#startup-and-reuse).

Revisit if Claude reports terminal-only commands or a default effort in the
handshake, stops echoing message IDs, or offers a way to read the
permission mode. See [D76](#2026-12-18--d76--prepare-new-conversations-on-request) for the client policy.

## 2026-12-18 · D76 · Prepare new conversations on request

A listing can answer discovery questions. A prepared session also pays
for a worker and can run project hooks. Starting every listed worker would
make browsing expensive and observable. Waiting for a prompt always puts
initialization on the first send. Allow a bounded, opt-in warm worker when
creating a blank conversation. Ignore late settings after a user choice.
See the [terminal case](../roost/tests/background_ui.py) and
[stale reply case](../roost/tests/activity.py).

Keep [context profiles](../roost/CONTEXT.md) in the provider launch
identity so a new choice cannot silently reuse an incompatible runtime.
Use native process options for Claude and thread options for Codex.
Changing shared model files would affect unrelated sessions. Local captures
show that providers retain some instructions or tools. Revisit when either
offers per-session control over those residuals or when the cost of
preparation changes enough to reconsider the default.

## 2026-12-18 · D77 · Keep search and conversation controls compact

A filled corner cell leaves a square outside a rounded glyph. Draw the
outline on the terminal background and fill only the interior cells.
[D78](#2026-12-18--d78--use-the-terminal-background-and-separate-voice-routes) revises the interior fill.
Reclaim the title and navigation rows for results. Put scope and count
beside the query and reserve extra rows for confirmations, restrictions
and help. Share the [overlay geometry](../roost/terminal/ui/palette/overlay.rs)
between pointer selection, cursor positioning and drawing. The larger Help
view replaces the second, non-scrolling shortcut screen.

A permanent key strip competes with the conversation. Offer `?` and `:`
on an empty prompt, preserve doubled punctuation and paste, and keep
the strip available through [bar configuration](../roost/APPEARANCE.md).
Revisit the cutoffs if [terminal checks](../roost/tests/palette.py)
show lost input space or hidden actions at smaller dimensions.

## 2026-12-18 · D78 · Use the terminal background and separate voice routes

Even an inset fill leaves a rectangle inside a rounded border. Keep the
default background throughout, with a bold marker for [selection](../roost/tests/palette.py).
Offer microphone and reading choices in both Commands and the voice picker.
Keep shared capture explicit when a private handshake fails.
[D79](#2026-12-19--d79--accept-a-choice-once) records the selection gesture.

On macOS 26 the terminal can lack the speech usage string required by the
legacy helper, causing an abort before recording. Use the installed on-device
[transcriber](../roost/plugins/dictate/Analyzer.swift) and share capture
and resampling with VoiceCore. Keep the legacy path for older systems.
Revisit if [offline verification](../roost/plugins/dictate/check) loses
partial results or a supported locale cannot run locally.

## 2026-12-19 · D79 · Accept a choice once

A second acceptance step made it hard to tell whether a setting had
applied. Enter or a click accepts the highlighted item in [slash menus](../roost/terminal/ui/commands.rs)
and the [palette](../roost/terminal/ui/palette.rs). Tab fills a slash
command for editing. Right opens optional skill instructions or effort.
Keep argument entry for native requests and leave pending approvals separate.

An explicit Send during dictation belongs to that recording. Wait for
the final words. Edits after Send withdraw the request and the result
stays in its original draft when the conversation changes. Revisit if
[terminal tests](../roost/tests/interactions.py) show a partial, duplicate
or misdirected submission.

## 2026-12-19 · D80 · One record per tool call, keyed by the provider's call ID

Four read-only calls produced eight transcript rows, each labelled
`folded` and each apparently the user's. A call was keyed by its message
and block, its result by `result.<id>`, so nothing joined them. Opening a
call showed serialized arguments and hid the description the model had
written for it.

Options were to pair rows in the terminal by position or name, to add a
call type to the local wire format, or to keep one record per call in the
room under the existing kinds. Pairing in the view guesses when results
arrive out of order or two calls share a name. A wire change would break
attached older views and the graphical client. Choose the record. Its body
is readable text: a title line, a tab-led line of facts and section sizes,
the sections, then output, so streamed output is a plain append. Only the
[record path](../roost/core/data/activity.rs) writes that second line, so
other text cannot pose as a record.

Key the record by the provider's call ID within its turn. Keep the order
calls were first named. A repeated call cannot reopen a finished one. A
result for an unknown ID is kept and marked. One without an ID is refused.
A turn that ends, a finished child or a lost provider marks waiting calls
as having no result. Adapters describe arguments by member name through
typed sections and a bounded generic fallback, so an unknown tool or
provider needs no terminal change. The terminal groups consecutive calls
of one turn and caller and formats only what is open.

On the [switching workload](../roost/research/README.md#tool-activity--2026-12-19)
the grouped view measured 0.454–0.577 ms per switch with no release of the
previous revision to compare. See the [terminal case](../roost/tests/tools.py),
[adapter fixture](../roost/tests/claude_stream.py) and
[event contract](../roost/plugins/README.md#tool-calls). Revisit if a
provider reuses a call ID within a turn, a view needs sections as separate
wire fields, or switching cost on that workload rises with history.
[D81](#2026-12-19--d81--tool-records-keep-what-is-established-and-adapters-state-only-what-a-provider-defines)
replaces reading arguments by member name and settles what a late event
may change.

## 2026-12-19 · D81 · Tool records keep what is established and adapters state only what a provider defines

Review of [D80](#2026-12-19--d80--one-record-per-tool-call-keyed-by-the-providers-call-id)
confirmed five defects. Settlement indexed entries by a count taken before
it rewrote them, so a record that grew at the 256 KiB limit evicted the
oldest entry and the loop read past the end. A late copy of a call's first
event, with no arguments, erased the description and sections of a
finished call. Codex dropped `structuredContent` whenever text came with
it, and Claude's structured result was dropped apart from its patch.
Arguments were typed by member name, so any tool with `path` and `content`
read as a file edit. Option-Up and Option-Down were taken from the draft.

**What an event may change.** Options were sequence numbers on events,
last-writer-wins with a guard on status alone, or rules that depend on
whether the provider has answered. Neither provider numbers its events
and a status guard still loses text. Choose the rules. While a call waits,
a named event with sections describes it afresh and a result replaces only
the sections it names. After `completed`, `failed` or `declined`, an event
adds what the record lacks and changes nothing it holds. Nothing empty
replaces something stated. `no-result` is the host's own conclusion and
yields to a real answer. Settlement visits entries by distance from the
newest, which eviction at the front cannot move.

**Whose meaning.** Options were to keep reading by member name, to read a
tool's input schema at run time, or to state Claude's own tools in a table
and list everything else by name. Member names prove nothing for an MCP
tool. Claude's stream gives no schema with a call. Choose the
[table](../roost/plugins/claude_tools.rs): seven built-in tools with the
role of each member. Every other tool, and every MCP tool, gets `fields`
and `raw` with no label, path or patch inferred. A structured result is
shown as named values only where the provider says the tool answers with
data: Claude `mcp__` tools, Codex `mcpToolCall` and `dynamicToolCall`. The
record says so with `result fields`. What a command or a file printed is
never reinterpreted, including JSON.

MCP lets a server send a structured answer and text together and nothing
makes them agree. Options were to show both in full, to drop any text that
parses as JSON, or to compare them. Showing both doubles the common case
and dropping loses a server's own words. Choose the comparison. A text
block that is a JSON object or list is checked against the structured
answer by value, whatever the member order or spacing. Members the answer
already [covers](../roost/harness/wire/src/json.rs) are left out. The rest
are listed by name under `[also in text]`. Other text is kept as written.
`1` and `1.0` count as different, so a doubt is shown.
[D82](#2026-12-19--d82--a-repeat-is-told-by-one-bounded-pass-or-not-at-all)
replaces the comparison by value with a bounded one.

**Display and retention.** The record keeps up to 32 KiB. An open call
shows the first 40 lines or 4 KiB and the last 20 lines or 2 KiB of its
output, with a count between. Details and copy give everything held.
`raw-result` keeps the result as returned where the output shows it as
fields. `raw-detail` keeps an outline of whatever else the provider said,
with a value over 256 bytes stated by its size. Neither replaces the
other. Each is cut at 4 KiB by its adapter, sections share the room's
12 KiB, and every cut is marked and named in the record. Retention limits
are unchanged.

**Originals.** Options were a store of original events, raising the
record limit, or a reference into the provider's own history. A store is
a persistence subsystem and a larger limit multiplies the room's 256 KiB.
Choose the reference. The details view gives thread, turn and call ID.
`roost get N CALL_ID TURN_ID` rebuilds a Codex call from
`thread/turns/list` without the room's item limit. Claude keeps originals
in its session file under the same session and call ID, and Roost does not
read that file. Images and other non-text result blocks, a JSON result
over the adapter's 33 KiB allowance and the middle of any value over the
outline's limits are not recoverable through Roost.

**Keys.** `tool-previous` and `tool-next` keep Ctrl-W k and Ctrl-W j and
lose their default Option arrows. They remain bindable. A group of one
call is that call: it has no row of its own, so search, folding and
stepping act on the group, a call opened alone is still open when a second
joins it, and a call left alone by eviction stays closed if it was.

Evidence is in the [unit cases](../roost/core/data/activity.rs), the
[terminal case](../roost/tests/tools.py) and the
[audit](../roost/research/README.md#tool-result-retention--2026-12-19).
Revisit if a provider numbers its events or sends an input schema with a
call, if a reader needs an original that only the Claude session file
holds, or if the excerpt hides something that mattered.

## 2026-12-19 · D82 · A repeat is told by one bounded pass, or not at all

[D81](#2026-12-19--d81--tool-records-keep-what-is-established-and-adapters-state-only-what-a-provider-defines)
compared text with a structured answer member by member. Each member was
looked up by name in the other value, so the work grew with the square of
the member count while the provider host's lock was held. The names of
covered members were collected without limit. A name given twice in the
text was compared once, so `{"status":"passed","status":"failed"}` beside
`{"status":"passed"}` could be left out as a repeat.

Options were a budget on the member comparison, sorted or hashed member
names, or a comparison that needs no lookups. The first two keep the
machinery and its duplicate-name cases. Choose the third.
[Two values are the same](../roost/harness/wire/src/json.rs) when their
tokens match in order apart from spacing: one pass, nothing held, work at
most their combined length. Another member order, a subset, an escape
spelled differently or a repeated name reads as different, and then both
are kept. Each result has 64 KiB of answer and text to read for this.
Past it nothing more is parsed or compared and a block that looks like
JSON is kept as written. The answer comes first. Everything sent with it,
prose included, follows under `[also in text]`, shares 8 KiB and ends with
`…` where it was cut, so nothing can push the answer out of the record.
Once that is full, later blocks are not decoded. A block is decoded only
as far as it can be compared or shown, and the result as returned is
copied only as far as it is kept. The flattener holds no more of a value
than it can show and counts its own names, indentation and line breaks.

A serializer that orders members differently in the two copies now shows
both. That costs rows, not information. Evidence is in the
[projection cases](../roost/providers/codex/routing.rs): the cost of one
comparison is asserted to the byte, and seven repeats of a 10 KiB answer
are read three times and no more. Revisit if a common server is seen to
order the two copies differently, or if 8 KiB beside an answer hides
something that mattered.

## 2026-12-19 · D83 · Work from a pinned passage

Record an explicit selection as ordinary dated Markdown. D84 moves recording to the conversation. D85 separates preservation and assignment. Use a Git branch
for each assignment and keep its receipt in an event commit. A second event
store would add reconciliation work. A merge would add the worker's history
to the recipient. The [two-worker case](../roost/tests/touchstone.py) shows
how to take one finding, keep a concurrent edit and recover either source
with a single receiving parent. Revisit storage after measuring capture
and checkout costs.

A historical turn may contain other input. Sampling the latest turn also
includes later changes. The optional [text request](../touchstone/execution/README.md)
uses explicitly selected text and scoped instructions. The [loopback
check](../roost/tests/touchstone_codex.py) inspects what the model endpoint
receives. Revisit the extension when the ordinary provider can give the same
isolation. Live account behaviour and cache reuse remain unmeasured.


Roost's part in D83, selection sent to an isolated Codex request, was removed by [D96](#2026-12-20--d96--roost-asks-the-backend-for-touchstone-actions).

## 2026-12-19 · D84 · Record before selection

An old reply can acquire meaning after it leaves the display buffer. In
the [terminal exercise](../roost/tests/touchstone.py), the original build
produced no file until the first selection. Selecting twice also made two
documents. The enabled host now pins the prompt before dispatch, records
completed native items and resolves later selections against the original.
The file can change independently. Git remains the event history.

A bounded writer keeps Git waits off the host lock. On macOS a filesystem
notice wakes that writer for external saves. D85 narrows when the host also checks for edits. The [loopback exercise](../roost/tests/touchstone_codex.py)
checks two ordinary turns through restart, including identical replies in
different turns. Revisit the queue and lookup strategy after measuring
burst behaviour and process interruption on the integrated host.


Superseded for Roost by [D96](#2026-12-20--d96--roost-asks-the-backend-for-touchstone-actions). Touchstone records its own conversations.

## 2026-12-19 · D85 · Preserve a passage before deciding what it means

A reader selected a sentence and received a model-written checklist. A
worker assigned one line could replace a whole plan. Keeping a reference
now pins original bytes locally. Only **Assign** sends selected material
and the chosen instructions. The [terminal case](../roost/tests/touchstone.py)
asks for work on a proposal before acceptance and recovers its evidence
under a changed launch profile.

Accepting a proposal adds a new file. The source, the task and the
destination are separate decisions. The receiving commit identifies
the adoption so an interrupted receipt can be repaired. An explicit append
takes one finding into today's version and cites the source. An editor
handles other revisions. Reconsider machinery for applying patches if
a real review cannot be expressed safely this way.

Keep one editable checkout and no worker checkouts. Removing the isolated
index or installation record would risk unrelated staging or displaced
editor drafts during [interruptions](../touchstone/history/interruption.rs).
D86 supersedes the single-store decision for observation. Cache opened repositories, publish lookup
refs with the event and read recent summaries in a batch. Inspect pending
saves on initial recording, notification, submission, use of current text,
message listing and shutdown. See the [host comparison](../touchstone/history/research/record.md)
before revisiting the cost of a durable prompt.

A killed recorder and a partial resume page could leave an apparently
complete history. A one-byte marker now distinguishes an orderly drain
from uncertain recording. Report that uncertainty in the conversation
and Git. A second queue of message bodies would add another recovery
protocol and cannot recover observations the provider never supplied.

The [ephemeral control](../roost/tests/touchstone_codex.py) exposed tools
even with an empty dynamic tool list. Keep the existing isolated text
request. Revisit when an ordinary app-server request can exclude tools
and unrelated history. No new model-facing operation is needed to keep,
inspect, revise or incorporate text.

The daemon's keep, accept and append were removed by [D96](#2026-12-20--d96--roost-asks-the-backend-for-touchstone-actions). Touchstone answers keep and append.

## 2026-12-19 · D86 · Preserve before publishing

Superseded by D87.

D85 required a verified, editable copy before each send. That combined
three questions. Which bytes did the host see? What may an editor change?
What did anyone decide to keep? A locked Git index should affect only
the latter two. Waiting to fetch old text from the provider loses evidence
when the next resume page omits it.

Keep a private append-only recording for observations. Sync before releasing
the request. Publish selected originals or explicitly request a full Git
view. Keep Git's checks for application of edits, isolation of staging and
recovery after publication. Keep the existing scoped text operation unchanged.

The [comparison](../touchstone/history/research/preservation.md) also tests
a persistent Git importer. Its checkpoints create packs and require further
work for verified publication. The append makes the common path independent
of Git at the cost of a second backup item. Revisit full export if it becomes
routine, or if one verified Git path can match capture and recovery costs.

## 2026-12-19 · D87 · The shell can read the conversation

D86 made a person or agent choose a message before ordinary tools could
find it. That rules out finding the message by searching the files. Restore
the conversation checkout and open a linked worktree for each assignment.
Keep the branches independent.

Sync the prompt file before delivery and commit the frozen bytes in order
on a background thread. This replaces the wait for Git in D85 and removes
the second store in D86. The [terminal test](../roost/tests/touchstone.py)
holds the Git index lock across delivery and reads an unselected reply
from disk. A crash can leave an untracked prompt and incomplete evidence.
Report the interruption. See [capture limits](../touchstone/history/README.md#observations).

The recorder in Roost was removed by [D96](#2026-12-20--d96--roost-asks-the-backend-for-touchstone-actions).

## 2026-12-19 · D88 · Choose the working directory separately from the prompt

For the native runtime see [D92](#2026-12-19--d92--touchstone-owns-its-sessions). D87 restored shell access. A tool-free sample still cannot use its checkout.
Keep it for isolated tasks. For interactive work use a normal Codex slot
with its own linked worktree and recorder. A Git reference selects bytes.
An optional origin selects ancestry. Neither selection replays a transcript.

A plain commit after an assignment broke review when the reader expected a
receipt at the tip. Follow first-parent history to the receipt while retaining
the current tip for writes. Keep action descriptions in the Git subject.
The [terminal case](../roost/tests/touchstone.py) and [local shell check](../roost/tests/touchstone_codex.py)
cover the distinction. Revisit lookup only if long branches show measurable cost.

`work` and `agent` from the client were removed by [D96](#2026-12-20--d96--roost-asks-the-backend-for-touchstone-actions).

## 2026-12-19 · D89 · Try both tool vocabularies on one history

Use a [standalone CLI](../touchstone/tools/README.md) and ordinary pipes to
compare the five verbs and the plainer four. Share Git receipts and invocation
code. This keeps either vocabulary removable without migrating a conversation.
An output row can retain a source ID even after a text replacement. The
[pipe tests](../touchstone/tools/tests/pipes.rs) require changed bytes to
receive their own identity and a plain filter to preserve source identity.
See [D90](#2026-12-19--d90--follow-references-and-bind-selections) for the chosen interface.

## 2026-12-19 · D90 · Follow references and bind selections

Choose [Shell, Agent, Bind and Follow](../touchstone/SPEC.md#four-tools).
A collection can have an identity like any other item, so Follow needs
no list mode. Keeping each source with its links lets a caller find common
destinations without a dedicated traversal service. Reopen the interface
if a real inquiry cannot preserve its sources through this composition.

## 2026-12-19 · D91 · Compose ordinary calls in parallel

Keep scheduling in the [CLI](../touchstone/tools/README.md#pipes-and-parallel-work).
One request can send several independent pipelines and use their receipts
as the next tool's input. The [overlap case](../touchstone/tools/tests/pipes.rs)
requires the second command to start before the first can finish.
Serialise publication on each history branch and preserve request order
at the join. Reconsider deferred execution if an actual workflow needs to
continue automatically when background work finishes.

## 2026-12-19 · D92 · Touchstone owns its sessions

See [D93](#2026-12-19--d93--one-system-prompt-per-conversation) for prompt inheritance.

The earlier recorder located histories beside the client socket. The
four-tool CLI separately required a caller-supplied checkout. Neither
choice gave a second client a reliable home for new sessions. Keep that
location in Touchstone. Resolve the home from the requesting environment,
retain existing private checkouts and verify the owner before reuse.

Both built-in profiles previously removed tools. A reviewer could no
longer check its sources with Shell. Profiles now scope instructions and
inherit tools by default. [Tests](../touchstone/tools/tests/profiles.rs)
run Shell through each built-in and exercise explicit restrictions.
[The native client](../roost/tests/touchstone_native.py) keeps and reopens
one recorded reply without starting a second recorder. Reconsider the
launcher contract if a real provider cannot honour the selected instructions,
tool access or session identity.

## 2026-12-19 · D93 · One system prompt per conversation

Resolving settings on each turn let a restart change an existing session.
A profile could also replace the runtime explanation. The [launcher
checks](../touchstone/tools/tests/profiles.rs) reproduced both replacements.
Append preferences once and keep the bytes in a shared Git ref. A file in
the current working tree could change or be absent at an older binding.
Give the child its skill in its next message. Keep the checkout path in
the environment. The [client check](../roost/tests/touchstone_native.py)
compares launch inputs across a settings edit, dispatch and restart.
Cache reuse remains provider dependent. Revisit the adapter contract if
a provider changes these inputs or injects other instructions.
See [D94](#2026-12-19--d94--touchstone-chooses-inference) for native providers.

## 2026-12-19 · D94 · Touchstone chooses inference

Keeping a provider thread alive would leave a second history to reconcile
when switching providers. Requiring a custom launcher left a new installation
unable to send. Start Codex app-server or Claude Code per turn and retain
the optional launcher. Roost can resume one Touchstone session through
either provider. Git records the material selected for a turn.

The [client test](../roost/tests/touchstone_providers.py) exposed two
unwanted transfers. An empty selection admitted recent messages and a
second delegation carried the first worker's skill. Respect an empty
selection and carry only the task into subsequent context. The complete
messages remain available through Follow and Git. The [CLI checks](../roost/tests/touchstone_loopback.py)
exercise the provider boundary. Codex can add tools of its own. Revisit
the adapter when exact provider replay, tighter tool control or measured
startup costs justify it.

Superseded for interactive sessions by [D95](#2026-12-19--d95--keep-the-conversation-open).

## 2026-12-19 · D95 · Keep the conversation open

Starting over each turn lost native tool context and imposed a history
cutoff. Keep a provider stream per active Touchstone conversation. Roost
already sends a model choice with the next prompt. Use that choice to
switch in place and rebuild from Git only on a cold start or switch.
[Two-turn checks](../roost/tests/touchstone_loopback.py) recover the
previous tool result in both installed CLIs. Revisit idle resource usage
if measurements warrant a user-controlled release policy.

## 2026-12-20 · D96 · Roost asks the backend for Touchstone actions

Roost's daemon linked `touchstone`, `touchstone-history` and
`touchstone-execution`. It opened histories itself, carried about 1,700
lines of reference handling and recorded directly driven Codex conversations
in Touchstone's format. Two programs then wrote one format. `ts --stdio`
answered only `send` and `models`, so even a native conversation had its
references resolved by the client.

| Option | Result |
|---|---|
| Keep the daemon's copy and share the crates | Two writers. Every history change needs a Roost release. |
| Move the daemon's code into a third process | A new recorder. The direct Codex path keeps a second history. |
| Ask the backend over the provider protocol | **Chosen.** One writer. Roost needs no Touchstone crate. |

A backend advertises `references` and answers one `reference` request
with text. [Touchstone](../touchstone/tools/references.rs) answers `list`,
`open`, `preview`, `keep`, `path`, `messages` and `append`, the seven that
worked on a native conversation before. Older short IDs still list and
open. The [daemon](../roost/daemon/host/references.rs) checks the view
and forwards. Directly driven Codex and Claude keep no Touchstone history.
A request there is refused in the backend's name and nothing is sent. The
recorder, isolated `work`, worktree `agent`, `cancel`, `accept`, `decline`
and `draft` are gone from Roost. Only the direct Codex integration ever
offered them, since the bridge never accepted `scoped` or `worktree-agent`.
Touchstone refuses them by name. Histories the recorder wrote stay on disk.
Roost no longer opens them.

Keep with nothing selected used to take the last agent message on screen.
After a failed turn that was an earlier turn's answer, or commentary. Roost
now names only the run of the newest prompt. One function in Touchstone
requires that run's reply under `answer`, recorded with `Role: assistant`
and a zero exit. A failure receipt and a failed launcher's partial output
share that key, so existence proves nothing. Otherwise it keeps nothing.

Review of this change found three gaps. The newest prompt was read from
the entries a room still held, so nine 32,000-byte commentary items evicted
it and Keep refused a good answer. The room now remembers that run. A
selected `answer` item was checked only for a failure receipt, so a failed
launcher's partial text could be kept by hand. One rule now serves both
paths. A selected prompt or earlier answer is unaffected, and a dated path
still names any recorded text. Keep with nothing selected had also lost
the view generation it used to send. It sends `keep REV@` again, and a
view that is behind keeps nothing. Each has a test that failed first.

Evidence. With the previous manifest restored, the [dependency check](../tests/boundaries.py)
prints three forbidden edges from `roost-daemon` and fails. The [keep
check](../roost/tests/touchstone_keep.py) fails on the binaries built from
`0276a38`, where Keep after a failed turn answered `Kept` with the first
turn's answer. It passes here for commentary then an error and for partial
answer text then an error. [Client requests](../touchstone/tools/tests/references.rs)
fail when the success test is removed. [Direct backends](../roost/tests/touchstone.py)
refuse sixteen requests on Codex and Claude, with and without a view
guard, and leave no files.

Limits. The reply is one string within the control frame. A lost reply
leaves the outcome unknown for 30 seconds of waiting. A proposal whose
acceptance was interrupted under the old daemon reads as proposed, since
reading no longer repairs a receipt. `touchstone-execution` has no
production caller.

Reopen if a backend should offer assign, accept or decline to a client,
if another backend records in this format, if a reference reply outgrows
one frame, or if run and item identities change.

## 2026-12-20 · D97 · Command output is a file, read by position

A Shell command's output was read whole into memory, copied into a JSON
receipt, stored inside a commit message as an `Output:` fact and loaded
whole again by every reader. Printing 256 MiB took 2,088 MiB at the peak
and 1 GiB took 6,912 MiB. There was no way to read part of an output.

| Option | Result |
|---|---|
| Cap what is captured | Bounded, but the record loses bytes. Refused by the outcome. |
| Add output files to the conversation tree | Every checkout and every worker's linked checkout materialises each output. |
| Point a ref at a blob | Reachable, but a clone of the branch leaves it behind and publication takes a second transaction. |
| An output commit as the result event's second parent | **Chosen.** One transaction, reachable from the branch, absent from every tree and `--first-parent` walk. |

Shell drains each stream into a file through one 64 KiB buffer. Git hashes
both from disk into a parentless commit with the paths `stdout` and
`stderr`, writing anything above 1 MiB straight into a pack. The
[result event](../touchstone/history/output.rs) takes that commit as its
second parent and then holds only status, exit and sizes. A reference is the
commit, the path and a half-open byte range, as for a message. The spool
stays as a read-only plain copy in the shared Git directory, named by the
commit, so a range is one seek. A committed output never changes, so the
copy needs no change detection. Where it is missing Git streams the object
and earlier bytes are discarded as they pass.

What the model receives inline is the one policy here. Up to 32 KiB of
UTF-8 per stream arrives whole and is recorded with the event as before,
since committing it added three Git processes and four synced objects to
every short call. Its spool is kept as the plain copy, so every call has a
file. Beyond that the receipt carries the first 16 KiB and last 8 KiB, cut
at line ends, with the size of each stream, the ranges shown and the
reference. Follow returns at most 32 KiB of a range per call with a `next`
reference, since Follow records what it returns. `ts read` writes any range
or all of it to a pipe as exact bytes and records nothing. The head shows
what ran and the tail shows how it ended, which is where a failure reports.

`qat-source` was considered for the reads and left out. Its cache and
change detection serve a viewer that revisits a file that may change. A
committed output is read once per request at a known offset, which the
standard library does in one seek and read. No crate edge was added.

Evidence. [Measurements](../touchstone/history/research/output.md) on
identical commands: 1 GiB printed with a 5.0 MiB peak in 3.4 s, against
6,912 MiB and 21.6 s. One hundred bytes from the middle take 0.03 s and
4.4 MiB. The [executable test](../touchstone/tools/tests/output.rs) fails
on `adbf3ef` with a 10,486,472 byte receipt and passes here. It asserts
a peak below one hundredth of a 1 GiB output. The [library test](../touchstone/history/tests/output.rs)
covers ranges across buffer and pack boundaries, a linked checkout, a
missing copy and refused requests.

Limits. An incompressible output costs twice its size on disk, once plain
and once in Git. The plain copy is trusted like the object store beside it
and is not rehashed on read. A committed output adds three Git processes
to its call. The copy of recorded text has no object behind it. An Agent
launcher's reply is still held and recorded as a message. Messages are
still read and rehashed whole. A spool abandoned by a killed worker stays
under `outputs/pending-*`. Results recorded before this change keep their
text in the commit message and read as before.

Reopen if text recorded with the event should be committed too, if disk use
calls for dropping the plain copy of compressible output, if a clone must
restore copies on first read, or if receipts should show a different part.

## 2026-12-20 · D98 · A cold start makes a fixed number of Git calls

After a restart, Touchstone launched Git repeatedly for each recorded
message. It also waited for the reply's commit before showing the answer.
At 2,048 messages the traced send took 134 s over 10,330 Git launches.
The answer appeared 348 ms after the offline provider replied.

| Option | Result |
|---|---|
| Read Git's object store directly | 62 and 183 ms traced at 16 and 2,048 messages. No Git process started in either timing window. Rejected because it required 1,057 lines of local object reading and verification. |
| One batch for the context, session reads as before | 499 and 833 ms traced. Thirteen further calls reopened the checkout and found the owner, system text and route. |
| Batch session and context together | **Chosen.** Five foreground Git calls on an ordinary cold resume and none on a continued turn. |

The original zero-launch test counted background writers too. In the first
direct-reader trial, a successful pipe write could precede Claude reading
the prompt. A later named pipe delayed publication to enforce that ordering.
The gate was dropped. A prompt commit can run concurrently with delivery
as long as the provider and client can proceed with that writer blocked.

A [cold resume](../touchstone/history/context.rs) reads configuration and
refs, lists message creation commits, directory trees and blobs in one
`git log`, verifies the named objects and reads commits and blobs over one
`cat-file` pipe. Continued turns check checkout identity and replay refs
on disk. The client gets the answer after the dated file is written.
Only `done` confirms both commits.

The [untraced measurements](../touchstone/history/research/record.md#cold-send-and-publication)
show cold sends of 100–107 ms at 16 messages and 209–326 ms at 2,048, against
53–61 and 190–207 ms for the direct reader and 1,109 and 120,152 ms before.
Answers show in 5–10 ms. Verification takes 10–12 and 39–61 ms. The
[caller test](../touchstone/tools/tests/publication.py) holds Git after five
calls on a cold resume and from the start on a continued turn, and requires
the reply to be delivered and shown before Git is released. A substituted
commit, directory or blob is refused before anything is sent.

Cold work and provider input still grow with the bytes of history. The
foreground process count stays fixed. Peak child RSS at 2,048 messages was
24.2 MiB against 14.1 MiB for the direct reader. New checkouts, recovery,
replay, older unindexed histories and explicit assignment selections take
other paths.

Reopen if cold start comes to dominate measured interactive use.

## 2026-12-20 · D99 · Roost reads text a backend keeps in files

Roost's host held a copy of every item's text and its terminal view held
another. Both stayed small through limits: 32 KiB an item, 256 KiB or 512
items a conversation. With 4,000 short messages and one of 60 MiB the host
kept 512 of the short ones and none of the long one, and peaked at 125 MiB
while reading the one event line. A backend such as Touchstone already has
each message as a file of known length.

| Option | Result |
|---|---|
| Raise the limits | Memory follows message bytes in two processes. |
| Move the pager out of the reader's binary and embed it per item | The right end state for highlighting across any position. It did not fit the slice, and the view would still need an index of items. |
| Name a file and a byte range in the bridge, and read 64 KiB pages by position in the view | **Chosen.** The host records positions and reads nothing. Text backends are unchanged. |

An `item` or `tool` event may carry `file`, `start` and `end` in place
of `text` or `output`. The [adapter contract](../roost/plugins/README.md#text-kept-in-a-file)
has the rules and [the architecture](../roost/ARCHITECTURE.md#reading-what-a-backend-keeps-in-files)
says who reads what. Pages end at fixed offsets from the start of the item
and each reader moves an inner end to the next line start by looking only
at the bytes after it, so pages can be numbered without reading and read
in any order. The file is checked once on arrival and its size and time on
every later look. An agent item replaced by empty text is withdrawn.

The 512-item and 256 KiB window also destroyed history. A recording
backend sends short messages as text, and 513 of them pushed out every
earlier entry, pages in files included. An adapter is never asked for
older history again, so a conversation fed by one now keeps every entry.
Each text item keeps its 32 KiB limit. Codex pages older history from
its own store and keeps the window, as does a slot that follows another
program's record.

With the same 4,000 messages and 60 MiB message sent as files nothing is
cut or dropped, both ends are reached and search finds the first, middle
and last line. The [measurements](../roost/research/README.md#conversations-kept-in-files--2026-12-20)
give the memory of each process. [Terminal cases](../roost/tests/reads.py)
fail on the earlier binary.

Reopen to window the index when a conversation's entries, not its bytes,
set the memory: the host and the view each hold one small entry per item
and per page, numbered when the item arrives, and the text of every text
item. [D101](#2026-12-20--d101--entries-that-leave-the-window-go-to-a-file)
does that. Code fence and lexer state now cross a page end. Reopen for a
table or diagram divided by a page end and to show a call's whole output
in place and not only in its own pane.

## 2026-12-20 · D100 · Stream previews and name recorded tool results

A Follow of one recorded message or an Agent answer can outgrow the
inline preview. Reuse the existing file range when the dated file still
matches the receipt byte for byte. A changed or missing file and a
collection of results retain the structured preview. No second store
or provider receipt change is needed. The [offline cases](../touchstone/tools/tests/stream.py)
cover both providers, an edited file, a compound result and JSON escapes.

A provider can repeat the entire message in one correction. Use Lodestone's
decoder to split long previews on complete string units under the original
item ID. The [measurements](../touchstone/history/research/reply.md) compare
this with buffering the whole preview line and with spooling provider
frames and recording replies from disk. The last option kept both processes
below 3 MiB at 60 MiB but added a separate publication path for a size
the offline fixture was chosen to stress. Keep the existing recording
path. Reopen if replies routinely exceed a few MiB.

## 2026-12-20 · D101 · Entries that leave the window go to a file

After [D99](#2026-12-20--d99--roost-reads-text-a-backend-keeps-in-files)
a conversation fed by an adapter kept every entry in the host and again in
each terminal view. With 40,000 short messages and one of 60 MiB the host
peaked at 20 MiB and the view at 33 MiB, the conversation took 2.5 s to
load and a streamed reply slowed to 17,500 deltas a second. An item naming
a file was numbered into one entry per 64 KiB page on arrival, so a sparse
file of 1 TiB would have queued 16.8 million entries. The rule is that
nothing is held that can be read. Short text a backend sent inline has
nowhere to be read from unless Roost puts it somewhere.

| Option | Result |
|---|---|
| Keep every entry in memory | Memory and the cost of each change follow the conversation's length. |
| Ask the adapter for older history again | The backend has the record, but each adapter would need a new request and some cannot answer one. No capability was to be added. |
| Hold the newest entries and an index of where the others are | The index still grows with every entry. |
| Hold a window of the newest 512 entries and 256 KiB, and write each entry that leaves it to a private file that readers follow by position | **Chosen.** The host and a view hold a window whatever the length. |

The [file](../roost/core/earlier.rs) is one per conversation and only
appended to. A record carries its length at both ends, so it is read in
either direction from any record's end. The host tells each reader how
much is written and a reader never looks past that, so no record is read
half written. Nothing is synced: the file lives as long as its host and
the backend has the record. An item kept in a backend's file is one entry
whatever its length, and whoever reads it numbers its pages.
[The architecture](../roost/ARCHITECTURE.md#entries-that-leave-the-window)
says who reads what.

Four further choices follow from it.

- **A late change.** An entry can change while its turn runs. Its record
  is then marked replaced and the entry comes back as the newest, so there
  is one version. Finding the record needs a place for each entry that can
  still change. A map in memory would grow by about 30 bytes an entry for
  the length of one unfinished turn. A table of places in a second file,
  by a hash of turn and key, holds nothing, and is emptied when no turn
  with records runs. An entry of an ended turn does not change.
- **Readers without the file.** `show`, `events` and the graphical view
  are sent the window under one line that counts the earlier entries and
  names the terminal view and the export as the way to them.
- **Privacy.** The files hold conversation text. They are created with
  mode 0600 in a directory of mode 0700 beside the host's socket, named
  from the socket's whole file name and marked by the host. A host removes
  its files on stopping and a killed host's on the next start, and only
  after proving without following a link that the directory is one it made
  and its user owns. It removes only names it writes and unlinks a file
  only when it is the one it holds open. Anything else is left as it is,
  and the host then keeps entries in memory and says so.
- **Keep.** A selection is checked under the host's lock, read from the
  file in one pass outside it and refused as stale if the conversation,
  its file or its count of replaced records changed meanwhile.

With the same 40,000 messages the host now peaks near 2.7 MiB and the
view near 3.3 MiB, against 1.8 and 2.0 MiB for ten messages. Loading
takes 0.23 s and a streamed reply runs at 300,000 deltas a second. The
[measurements](../roost/research/README.md#conversations-kept-in-files--2026-12-20)
give every figure, and where the rest goes. [Terminal cases](../roost/tests/reads.py)
cover scrolling across 4,000 entries, search and Keep on old ones, a late
change, a killed host and an unrelated directory under the old name. Three
of them fail on the earlier binary.

Reopen if a backend can serve older history on request, which would make
the file unnecessary. Reopen if entries of an ended turn must change, or
if a conversation must outlive its host. Reopen to bring the view within
1 MiB of its ten-message figure: it holds the host's window at about
0.95 KiB a message, and a smaller record or a smaller window of its own
would close the gap. Reopen the ownership proof on a system without
`/usr/bin/id`.

## 2026-12-20 · D103 · Install KKS independently of Cargo

Cleaning Voicecore removed the Silero model and its ONNX library. A
generated phrase still passed WebRTC but failed when Silero opened the
old checkout path. Changing just the model folder would leave the app
and the side pane tied to disposable build products.

Install [KKS Dictate](../kks-reader/desktop/README.md#offline-speech-files)
in the user's Applications folder with signed helpers, runtime and sealed
model. Keep the pinned build inputs alongside the signing fingerprint in
Application Support. Save only custom file choices. Migrate the two old
defaults separately so choosing one file does not reset the other or
erase detector tuning.

The [speech trial](../research/dictation-speech.sh) exercises the desktop
configuration with the installed files. Revisit bundling if other clients
need to share a separately installed, versioned runtime or a new target
architecture needs different binaries.

## 2026-12-20 · D104 · Give each dictation transformation its own conversation

One 15 minute take resumed a single Claude Code session for 149 requests.
The last request carried 479,130 tokens of earlier turns. Changing the
operation replaced the system prompt and rewrote that context three times.
The model then answered a Key points request with an apology about
cleaning, and the editor wrote that sentence over the draft six times.

Options were to keep one session and trim it, to keep a session per
operation, or to send every request as a new unsaved conversation. Each
request already carried its scope, guidance, references and surrounding
text. Only the last option removes the earlier operation from view.

[Each request](../kks-reader/desktop/TakeAgent.swift) now starts a new
conversation and saves nothing. The request names its operation. History
carries the author's corrections and typed revision requests only. KKS checks
for [recognisable refusals](../kks-reader/desktop/Transformations.swift)
before replacing text, including each part of a grouped reply. See the
[evidence](research/dictate.md#stateless-transformations-20-december-2026).
Reopen if a transformation needs more than the 8,000 preceding characters
it is given, or if a provider offers a cheaper bounded memory.

## 2026-12-20 · D105 · Keep a take independent of its sidebar

Reader and Dictation keep separate views. They can occupy opposite edges
or take turns on one edge. Hiding the draft used to call the finish action.
Switching or dismissing now changes visibility only. One shared editor
would couple playback and capture and risk losing the inactive selection.
Revisit if the same passage needs simultaneous reading and editing in one view.

The [recovery trial](research/dictate.md#sidebars-and-recovery-20-december-2026)
found a newer working copy behind a named revision. Recover the checkpoint
as a child so both remain reachable. The grouped refusal was an unwanted
write by one editor. Replicating it would also replicate the loss.
Revisit a CRDT when independent editors need to merge concurrent changes.
The first case to try is a delayed rewrite of one paragraph while a second
editor inserts another paragraph above it, then edits the target itself.

## 2026-12-20 · D106 · Use the receiving app’s Paste action for terminal dictation

A [physical-key editor](research/dictate.md#terminal-field-delivery-20-december-2026)
received twelve copies of the letter A in place of 226 UTF-16 units.
Changing the batch size or virtual key would still send physical keys
to a host that can ignore the text. Keep direct Accessibility edits in
writable fields. Elsewhere use the same guarded Paste action for live
speech, final words and explicit inserts of any length. Hold at most one
unsent suffix until the previous clipboard loan ends. Recheck the target
before delivery. Leave the draft available if the host refuses Paste.

Reopen for an editor with a reliable direct text API or evidence that
the clipboard interval drops or duplicates text in a supported host.

## 2026-12-20 · D107 · Recover a shortcut after a missing release

The [Carbon fixture](research/dictate.md#shortcut-recovery-20-december-2026)
lost a second press when the first release never arrived. A timer alone
could trigger another action while the key is still held. Check just the
registered key every 200 ms while awaiting release. Cancel the check on
release or unregistration. Preserve unrelated chords when playback
changes. Reopen if a held key repeats an action or a missed shortcut
leaves no press in the system log.
