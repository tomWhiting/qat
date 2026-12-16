# Terminal session

This design addresses [P1–P4 and N1–N3](../SPEC.md#core).
The [decision ledger](decisions.md) records the initial choices.
The contract below includes acceptance targets beyond the shipped behaviour.

## Implementation status

The [pager](../src/pager.rs) uses [command bindings](../crates/qat-session/src/lib.rs),
[layout](../crates/qat-view/src/rows.rs) and a [terminal supervisor](../crates/qat-terminal/src/owner.rs).
The backend targets macOS and Linux x86-64 and AArch64. Other platforms
stream. Skip acquisition for missing or dumb TERM, a shared document and
command terminal, uncertain device ownership, named special files or more
than the configured `max_sources` operands (default 16). Forced paging still respects these exclusions.

- [Source storage](../crates/qat-source/src/pages.rs) allocates 64 KiB
  on first read unless the file receives an existing buffer. A `g` or `G`
  jump can move that storage directly from the previous top file to a
  parked destination. This invalidates the old byte range, lexer history
  and line index before reading the destination. Pipes never participate.
  Normal multi-file paints release offscreen
  caches, lexer history and stale line ranks when search no longer needs them. Returning to
  an evicted file can require fresh reads and replay. Allow up to one cache
  per operand. Stdin has a 1 MiB ring including boundary and pending input. [Reverse row scans](decisions.md#2026-12-14--d51--backward-source-windows)
  consume up to 16 KiB of cached suffix before refilling. Regular files
  use positioned reads. Size and modification time detect some changes.
  Stdin is sequential even when redirected from
  a regular file. Old pipe bytes can expire. Pause intake before displacing
  the top anchor. No disk spool or whole-document allocation.
- Probe regular files for fit with a 64 KiB budget, allowing the current
  fragment to finish. Live promotion also limits normal publication to a
  256 KiB threshold per source. With a stalled partial line, keep up to three
  incomplete UTF-8 bytes or a trailing CR pending. Publish settled text once.
- The [document renderer](../src/pager/document.rs) reuses a scratch buffer
  capped at 1 MiB of styled content. [Syntax recovery](../src/pager/syntax.rs)
  keeps 16 recent states, 16 nearby 512-byte intervals, 32 intervals that
  double from 1 KiB, one active replay and two cuts bracketing pipe expiry.
  Lexer lookbehind uses the ring's pending read area between reads. Search
  and navigation cannot access expired bytes. Replay yields after 256
  fragments or 64 KiB. A distant jump can show text with a `styling`
  indicator while context catches up. A pending live tail stays literal.
  Oversized lines retain lexer state across different display and lexer cuts.
  For [JSON Lines](../README.md#read-json-lines), a physical LF permits
  a fresh lexer. For a jump inside a record, search backwards for LF
  as far as the nearest checkpoint or the live floor. Retain the target
  and scanned edge and charge the reverse pass to the replay byte budget.
  An expired prefix cannot establish a new record. For JSONL keep the last
  frame during cold replay. Save the initial state even when the record
  starts partway into a window. Replaying an arrow burst retains the
  remaining distance and checks input at least once per viewport.
- [Indented JSONL](../src/out/pretty.rs) shares lexer checkpoints. Carry
  quote, escape, nesting and separator state across cuts. Only generated
  LF creates a hard row. Insert two spaces per level up to 24 spaces to
  bound expansion in the same scratch buffer. Preserve source mapping
  across hidden whitespace. A hit entirely in hidden bytes reveals the raw
  piece. Malformed input gets best-effort layout, reset at the next LF.
- On regular JSON, [expand only the selected value](../src/pager/expand.rs)
  between its validated source bounds. Keep eight recent layout points,
  the current top and a pending replay point. The prompt retains its
  own top. Cold reverse may replay from the opening delimiter, sharing
  the 64 KiB and 256-piece recovery allowance with lexical work.
  Keep the existing piece, indentation and styled buffer caps.
- While a table scans or reverse navigation waits for a restart, defer
  Escape for up to 50 ms to distinguish a lone cancel from the CSI or SS3
  prefix of a cursor key. Pause that work while waiting. Other idle input
  still blocks indefinitely. Retain outstanding vertical movement in
  counters, including across partial table records. In JSONL, defer a
  reversal until an unresolved forward move reaches a row or boundary.
  [Compact turns](../src/pager/records/motion.rs) only when clamping at
  either edge gives the same result. The first reversal can reserve 128
  up/down pairs (2 KiB on 64-bit). If another pair cannot fit, report
  skipped input and preserve accepted moves. An absolute jump supersedes
  queued moves. Quit and cancellation remain available during the scan.
- [Number resolution](../src/pager/rank.rs) scans at most four 16 KiB
  windows per batch. [Goal](../crates/qat-index/src/lib.rs) advances one
  window. The pager checks cancellation, EOF and syntax recovery.
  One 4,088-byte grid follows the last indexed regular
  file. Live counts start at the retained physical line. A numbered jump
  settles syntax before publication. A gutter request can show unknown
  numbers while counting.
- The [table projection](../src/pager/table.rs) bypasses the fit probe
  for an explicit dialect or [single-file detection](../README.md#read-a-table).
  Scan up to 64 KiB or 4,096 fields per input
  check. Keep 64 recent and 64 sparse record starts, up to 8,192 visible
  field spans and as many row descriptors, each bounded by terminal size.
  Decode at most 128 bytes per compact cell. No row buffer grows with the
  field count or payload length. A pipe retains a scanner at the eviction
  boundary so an expired leading fragment cannot introduce a false row.
  [Pinned headers](../src/pager/table/header.rs) cache one decoded preview
  per visible column. A new set of columns can require replay from byte
  zero, yielding after 16 KiB or 4,096 fields. The cache survives live
  eviction. If a different range needs expired bytes, hide the heading
  and report `header expired`. The first column uses one existing span
  per row. At one visible column or one available body row, prioritise
  the selected data over the corresponding pin.
- The [selected value](../src/pager/detail.rs) can occupy a full-width
  panel below either table. Reserve at most half the unpinned rows rounded
  up, always leaving at least one data row. Count one separator if it fits.
  Page keys move by the remaining data rows. A very small screen hides
  the panel until space returns. The decoder uses a fixed 16 KiB scratch
  area. A truncated prefix or hidden row ends in an ellipsis. Only a
  validated JSON string or a settled quoted field loses its outer quotes.
  Preserve isolated surrogate escapes, treat decoded CRLF as one break,
  and render controls through the plain row painter. Keep source offsets.
- The [JSONL projection](../src/pager/records.rs) seeks backwards by
  at most 16 KiB and feeds up to 64 KiB forward per input check. Reading
  names and painting can require additional positioned reads. The
  [validator](../lodestone/crates/lodestone-json/src/lib.rs) holds 1,024 nesting levels
  and constant token state. The view reserves up to 128 member spans
  provisionally and 128 rows of 128 value spans, with a shared 16 KiB
  name pool. Only a validated record can introduce columns. When the
  union fills, a row marked `new columns` rebuilds the schema on selection.
  An individual record exceeding those budgets shows `wide` or `depth`
  with source access. This is distinct from malformed JSON. No fixed
  value length applies on disk. A live row commits at LF or EOF.
  If it fills history, Space can release its prefix. Report that prefix
  as expired until the next LF. No suffix can introduce a new column.
- A [cell visit](../src/pager/records/inspect.rs) suspends a settled
  JSONL file table with its schema and accepted hit intact. Ctrl-K opens
  the selected container using the source expansion budget. Keep the
  cell range through wrapping, including after a long sibling string.
  Recheck the source generation on entry, while visiting and on return.
  A change drops the old selection and recomputes membership from a
  physical row boundary. Pipe visits remain open.
- [JSONL filtering](../src/pager/records/filtered.rs) binds one validated
  [jq expression](queries/jq.md) per batch. Keep one draft and one active
  query, each capped at the smaller of 4,096 bytes and `max_query_bytes`.
  Seek up to 64 KiB or 256 candidates per turn in either direction. An
  evaluation may additionally read one whole record. Borrow up to 16 KiB
  directly. Reuse one buffer for larger records up to 1 MiB excluding LF,
  including any padding. Apply the default jq work and output caps per
  record. Keep errors visible. Preserve physical line distances between
  visible rows. No history of rejected offsets accumulates.
  During evaluation check for terminal events every 32 callbacks across
  copying, validation, traversal and projection. A pending event interrupts
  the candidate. Dispatch it before retry. Only the foreground loop changes
  the query or publishes rows. A live tail waits for LF or EOF. Space may
  release a full history even if no second match exists. Never seek back
  automatically into the released prefix.
- [Search inside a filter](../src/pager/records/filtered/find.rs)
  shares the membership buffer. Keep one cursor per active search and
  at most one extra schema (128 names and 16 KiB of spelling) while
  previewing. Check each physical row before handing its original
  bytes to the matcher. Reset assertion history between rows. Both
  directions include the selected record. Within one turn share
  [65,536 regex steps](research/membership.md#experiment-r54) across
  candidates. Repeat excludes the previous
  start and admits overlaps. On live input Space releases completed
  misses and keeps the unfinished record. Report a record that alone
  fills history. Skip an expired fragment until the next LF.
- [Search](../src/pager/search.rs) feeds up to four 16 KiB windows per
  input check to a [bidirectional literal matcher](../lodestone/crates/lodestone-search/src/lib.rs).
  It carries a prefix length across reads and resets at each operand.
  [Endpoint filtering](research/search.md#experiment-r19) skips impossible starts.
  A single regular file can reuse a [336-byte proof of misses](research/search.md#experiment-r16)
  across edits up to 32 bytes at one origin. Longer queries, multiple
  operands, repeat, wrapping and pipes retain full search semantics.
  Fresh prompts follow `search_mode` (literal by default). Empty Enter
  reuses the last accepted pattern and its mode. The reusable prompt holds up to `max_query_bytes`. Each complete edit
  replaces the draft scan from the saved source origin. Each literal
  direction stores a byte and a machine word per query byte, retaining
  capacity for edits. Keep one accepted pattern and one draft. Protect
  both the starting position and preview against pipe eviction. Escape
  restores the previous selection while the saved file's observed replay
  generation holds and the saved member still stands. On a change or
  [refutation](decisions.md#2026-12-14--d61--drop-a-refuted-key), restore the position and accepted query
  but clear the hit and its notice, even for a permission change. Escape
  does not start another search. Enter keeps the current scan, including
  a pending partial match. A live forward scan blocks at
  the frontier. At backpressure, Space advances the protected anchor while
  keeping possible starts. Report an oversized overlap or expired history
  explicitly. A negative answer after eviction refers only to retained bytes.
- Ctrl-T limits search to comments. For a [literal](../src/pager/syntax/comments.rs),
  feed the matcher settled source bytes from the highlighting lexer,
  resetting at a new comment or a gap. Keep the deferred lexer suffix
  and up to one pattern length minus one byte before it on a live pipe.
  Each turn advances at most 64 KiB or 256 lexer fragments. Reverse
  search replays forward from a saved predecessor, retains the last
  eligible start and visits the preceding interval on a miss. A cold
  reverse search can require replay from the start. No token index is
  built. Missing lexical history stops the scan explicitly.
- With Ctrl-T and Ctrl-R together, [comment boundaries](../src/pager/syntax/domains.rs)
  use two bits per position in one 16 KiB window, including its end.
  The [scan](../src/pager/search/scoped.rs) shares the same lexer limits
  and separately grants 64 KiB of input and 65,536 VM steps per turn
  across comments. Reuse one regex stream. Only a lexical close or real
  EOF ends its input. Restart before possible lookbehind and include
  both sides of a shared boundary. Reverse expands the interval of
  candidate starts on a miss. Keep possible hits and replay context
  on a pipe. Report history pressure if these alone prevent progress.
  Queue up to 64 repeat directions during a scan, as for column search.
  The [pager cases](../tests/search.py) cover cancellation, early
  reversal, expiry and waiting for a close across writes.
- For Markdown (`md`, `markdown`, `mdown`, `mkd`, `mdx`), both comment
  modes use the [renderer’s fence scanner](../src/markdown/fence.rs)
  and the nested [language](../src/lang.rs). Skip leading ASCII whitespace
  after the opening run. The name ends at whitespace, a comma or `{`.
  Match code names and aliases case-insensitively within 32 bytes. Skip
  absent or unknown names, prose and languages with no comment rules.
  A Markdown document with no eligible comments gives a miss.
  A [closing line](decisions.md#2026-12-14--d49--contiguous-fence-closers)
  accepts ASCII spaces on either side of a single run of the opening
  marker, at least as long as the opener. Tabs disqualify the line.
  A closer ends a pending block at its first byte, after the
  preceding line break. An unclosed fence extends through actual EOF.
  [Lookahead](../src/pager/syntax/scope.rs) and replay share the lexer
  grant. Hold the unsettled cut across yields, cancel by dropping the
  cursor and report a candidate that fills history. After eviction,
  recover the marker, partial run and nested lexer from a restart.
  Never infer a fresh comment at a retained edge.
- Ctrl-K searches [decoded JSON keys](../src/pager/search/keys.rs).
  Each query keeps at most one UTF-16 unit per UTF-8 query byte. The
  active scan holds one grammar stack (1,024 containers), a partial
  scalar or escape and one candidate. Validate up to 64 KiB per turn.
  An ordinary JSON operand needs replay from byte zero through EOF
  on each edit or repeat, even backwards. Reject expired entry state.
  JSONL restarts at LF and commits at LF or final EOF. Forward source
  search streams at most 256 records per turn. Space can release bytes
  before an unfinished key or candidate. Reverse or filtered walks
  have a separate 64 KiB row discovery grant. A filtered search needs
  the whole record for admission. Stop on depth exhaustion or an
  unretainable candidate. Report malformed JSONL rows skipped on a hit
  or miss. [Source tests](../tests/search.py) cover split input and
  pressure. [Filter tests](../tests/records.py) pin membership.
- Ctrl-F from a CSV or TSV table captures one operand and column ordinal.
  [Row admission](../src/pager/search/fields.rs) and [field decoding](../src/pager/search/column.rs)
  share a 64 KiB grant with at most 4,096 framed fields per turn.
  Keep one selected field descriptor until the row settles. A malformed
  suffix stops the walk and preserves earlier settled hits. Reverse
  on a regular file can first scan from a [verified table row](decisions.md#2026-12-14--d50--reverse-column-replay)
  and keep the last hit. A miss resumes on the prefix. A malformed
  suffix without a hit restarts from zero after an input check.
  Forward can start at a verified row. A pipe skips a partially evicted
  row using the saved quote state. Keep the full matched row for `t` and
  report a pending record that fills history. Up to 64 queued repeats
  retain their order across turns. Overflow cancels the burst explicitly.
  [PTY cases](../tests/table.py) cover reversal, cancellation and pressure.
- Whole-document key search in a regular strict JSON file compares the
  cached head during validation. A difference restarts the scan. Even
  with unchanged stamps and head, invalid JSON clears that document's
  validated key and value. Neither Ctrl-K nor Escape can bring them back.
  A completed validation also [checks the current and saved occurrences](research/navigation.md#rechecking-a-held-member-in-one-traversal)
  by decoded name and exact key and value spans, even outside the repeat
  range. Ordinary misses and errors in another file preserve them. An
  undetected edit can still leave Ctrl-K acting on stale data before
  validation completes. Equal spans do not certify unchanged value bytes.
- Before each grant for whole-document or JSONL key search, filtered
  search and column search, check the same open file. A change of inode
  metadata [invalidates cached bytes and pending results](decisions.md#2026-12-14--d52--invalidate-structural-replay).
  Preserve the search bounds. Recompute membership from the physical
  JSONL row containing the anchor. Reparse CSV and TSV from byte zero
  after a change. [Recheck before returning a result](decisions.md#2026-12-14--d53--check-before-publication),
  including a miss or diagnostic. If invalidated, yield to input before
  retrying the current operand. If the displayed file changed,
  [discard the old selection](decisions.md#2026-12-14--d54--refresh-the-displayed-selection)
  even on a pending scan or miss. A fresh hit supplies its own row.
  Otherwise rewind to the physical row containing the filtered view's
  saved byte and check membership again. Do the same on Escape when
  the saved generation differs. Length and modification time changes
  remain errors. No reopening by path, periodic checks or guarantee
  of a stable snapshot across writes.
- Ctrl-R in the source prompt compiles a [byte regex](queries/regex.md).
  A [search job](../src/pager/search/job.rs) offers one 16 KiB window
  and at most [65,536 steps](research/search.md#experiment-r38) between
  event checks. Drop a replaced draft immediately. The stream retains
  assertion context and the source owns display bytes. Report expired
  lookbehind explicitly. At the live edge suspend until input or EOF
  if a higher priority path still needs a byte. Reverse search tries
  the nearest 16 KiB of candidate starts first and expands on misses.
  Greed and assertions can read past the last eligible start.
- [Mapping](../src/out/mapping.rs) tracks the selected source interval or
  looks up a wrapped row origin during encoding. The inverse overlay survives
  style changes and wrapping. Unmapped Markdown selections expose only the
  affected piece as escaped source. General semantic mappings and
  complete grapheme segmentation remain open.
- [Frame delivery](../crates/qat-view/src/screen.rs) compares complete styled
  rows using two 16 KiB images and 256 row spans each. It skips unchanged
  rows, erases replacements and can scroll by one row on the full alternate
  screen using CSI S/T. It writes status last. Larger frames stream a full
  redraw. Resize, resume and failed publication invalidate reuse.
  Normal text supplies row boundaries directly. Table and record views
  still supply addressed bytes. Both use the same comparison and fallback.
  During queued row movements the pager can defer up to 15 intermediate
  paints, including arrow prefixes. Each move still takes effect in order.
  A partial report alone cannot hold a completed move offscreen. No timer
  polls the idle terminal. See [R69](research/runtime.md#experiment-r69).
  Other hosts can [choose the moving rows](../README.md#reuse-the-reader-libraries)
  and omit the status row. The pager retains its original budget and modes.
- The single-threaded CLI starts the renderer only on interactive entry.
  The owner handles keyboard reads, frame delivery, mode changes and reaping.
  Probe the concrete terminal for poll support before entry. Wait indefinitely
  for events at rest. A nonblocking socket wakes the owner on resize, stop
  and termination signals. Only pending terminal output carries a two-second
  no-progress deadline. [R11](research/terminal.md#experiment-r11) measures the
  change in idle work. [R13](research/runtime.md#experiment-r13) covers both processes.
  Each key needs acknowledgement before another read. Renderer failure can
  be recovered while the owner and foreground terminal remain available.
  After a wait, check the foreground group again before acting on ready
  terminal input or output. On interrupted mode restoration, check the
  group again and retry once. Keep both errors when setup and rollback
  fail. [R66](research/terminal.md#experiment-r66) exercises failure
  paths. Forced loss of the owner can strand the terminal.

The [executable fixture](../tests/pager.py) exercises real PTYs, terminal
settings, output, process groups and exit status. It includes short and long
inputs, forced and suppressed entry, aliases, wrapping, monochrome, a live
producer, split UTF-8 and CRLF, typeahead, resize, suspension and termination.
It also checks configuration precedence, key conflicts and exact styled
rows after paging back across evicted checkpoints. The [search fixture](../tests/search.py)
adds overlaps, hidden markers, multiple operands, short reads, expiry,
cancellation and a cold jump across a 220,000-byte comment. The
[table fixture](../tests/table.py) follows selected spans across quoted
CRLF, an expired partial record, a million-byte field, malformed data,
column 50,001, a changed file with a cached view and cancellation during
a 1 GiB scan. Cold physical jumps exercise 300,000 blank lines
and a 200,000-byte tail both with and without final LF.
The [cell fixture](../tests/detail.py) checks preview clipping, decoding,
raw comparison, resize, live input, paging, controls and source return.
Use `cargo nextest run --locked -p qat --test pager`. Also run the
[release fixture](../README.md#engineering) with device access. A sandbox
may exercise only duplicated stdout. Release evidence covers macOS arm64
and [both native Linux targets at 4d86558](research/tables.md#experiment-r24).
Check each release candidate independently. A full emulator model and
failure injection at every setup and restoration step remain open.

## Decide once for the invocation

Choose the first applicable row. Document input and command input must be
distinct for the **entire** invocation. Opening the same device twice provides
two descriptors and one input queue.

| Condition | Output | Keys and state |
|---|---|---|
| Help, version, list or usage error | Immediate response, preserve existing exit codes | No session |
| Explicit plain | Original document bytes even on a terminal, regardless of colour | No session |
| Redirected stdout | Byte copy unless colour was explicitly forced. Then the existing styled stream. | Never page. Skip reader configuration on the default path. |
| Dumb terminal, unusable dimensions, background job, missing control terminal, or control terminal different from stdout | Stream terminal-safe text. Suppress styling on dumb terminals by default. | No key reads or mode changes. Respect shell output restrictions. |
| Any operand may consume the command terminal, including implicit stdin, a later `-` or a device alias | Stream all operands in order | No mode changes. Never pre-open a FIFO to classify it. |
| Paging disabled | Stream terminal-safe text | No session |
| Paging forced and eligible | Enter immediately, even for one line | Use the foreground control terminal |
| Automatic, all regular files | Probe for fit over the combined presentation | Print once if short, otherwise enter |
| Automatic, live or mixed input | Use the bounded transition below | Read keys only after entry succeeds |

An unused terminal stdin is fine for `qat file.rs`. For `qat file.rs -` with
terminal stdin, reserve it for data. For `producer | qat`, open the control
terminal separately. Check foreground ownership and that stdout refers to
that terminal. A successful [tcgetpgrp](https://man7.org/linux/man-pages/man3/tcgetpgrp.3p.html)
alone does not establish that every operand is independent. Revalidate the
opened device before reading it. If an operand changes into a control alias,
restore before allowing it to supply data. On unresolved identity, stream.

Treat colour independently. Use monochrome paging when `NO_COLOR` is
nonempty or colour is disabled.
Explicit colour overrides the environment. Plain still wins. In terminal
views display controls as data, including in paths, errors and queries.
Preserve raw bytes in the document. Only the backend emits terminal commands.

## First screen and live input

Let H and W be validated rows and columns. Use H−1 content rows for H ≥ 2,
leaving room for a prompt or status. Stream if H < 2 or W < 1.
Count tabs, wrapping, wide cells, escaped
controls and headers. A final LF completes its row without inventing another
content row. Count an unterminated final row once. An empty file uses none.
Test W−1, W and W+1 with and without final LF. Decide right-margin behaviour
from actual terminal traces before freezing a width policy.

**Regular files.** Stop at EOF, overflow or probe budget, whichever comes
first. Output a short presentation once in normal scrollback without entering
a mode. On overflow or unresolved fit at the byte cap, page from the original
anchor. In multi-file terminal presentation show headers on their own rows.
Separate an unterminated tail from the next header in layout only. Restart
the parser and search scope per source. Preserve argument order, report an
unreadable operand once and retain status 1 through a later quit.

**Live input.** A producer may wait for the reader before sending another byte.
The same prefix may be followed by EOF or a terabyte. Waiting for proof of fit,
displaying immediately and leaving no trace in normal scrollback for long input
cannot all be guaranteed. Use the following compromise.

1. Show settled rows in normal scrollback as they arrive. For an unfinished
   line, show a safe literal prefix as soon as input stalls. An incomplete
   code point or ambiguous control must never reach the terminal unescaped.
   Once published, do not rewrite that prefix. Mark the line literal for the
   remainder of the stream view. Preserve its source range for the pager.
2. Retain the published prefix and pending fragment within the probe budget.
   At EOF while short, finish once. At overflow or before exhausting retention,
   freeze the published frontier. Try the alternate screen once. Start with
   the first unshown span in view and allow navigation back through retained
   data. On clean setup refusal, stream from the first unshown span.
3. On quit, leave the normal prefix in place. Never print it again. A resize
   before promotion changes future fit only. Already published rows remain.
   Avoid this policy on terminals without a usable alternate screen. The
   [xterm controls](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)
   distinguish normal and alternate buffers. Issuing a sequence alone cannot
   prove what a particular emulator displayed.
4. In the pager alternate bounded input, key and paint work. Service quit
   even while a writer is idle or flooding. Pause reads when accepting more
   would displace the visible anchor. Show the retained interval and pause
   reason. Advancing past the retained end authorises eviction of the old
   anchor to resume intake. Quit remains available while paused.
   On a pipe, `G` goes to the received end and labels it live until EOF.
   Following future writes is a separate operation.

Reject promotion if it loses or duplicates normal output, requires unbounded
retention, makes colour or search depend on arbitrary read cuts, or strands
the shell. Compare equal arrival schedules separately from actual stalls.
A stall can change provisional styling. Settled source classifications must
agree for identical complete bytes. Before promotion normal shell interruption
applies. A literal `q` is never a command until the reader owns the terminal.

## Ownership transitions

```text
inspect ── ineligible or short ──> stream ──> done
   │
   └── eligible ──> save ──> apply ──> verify ──> active
                      │         │         │          │
                   no change    └─────────┴──────────┤
                      │                              v
                    stream                       restore
                                            /       │       \
                                  setup failure   quit      suspend
                                        │           │          │
                                    stream*       reap       stopped
                                                    │          │
                                                   done     inspect again
```

- One owner controls terminal I/O. Save fresh attributes, size and foreground
  identity. Track every mode attempted. Defer handled termination and stop
  requests across transitions, then act on them before reading keys.
  [tcsetattr](https://man7.org/linux/man-pages/man3/tcsetattr.3p.html) can
  succeed partially. Read back required bits. Unwind partial setup too.
- Stop producing frames before rollback. Undo owned screen modes, restore
  attributes and verify independently. Never flush typeahead to disguise a
  failure. A failed screen write must not skip attribute restoration.
  `stream*` requires verified rollback and a known publication boundary.
  Otherwise report failure and avoid further document output. Preserve the
  original error alongside any cleanup error.
- Before a handled job-control stop, restore and pause all producers. Background
  continuation must not reacquire or read keys. On foreground resume take a
  fresh snapshot, remeasure and repaint from the saved source anchor. If
  ownership was lost unexpectedly, avoid terminal writes from the background
  and surface any unverified restoration. Forced stop can bypass preparation.
- Use a minimal terminal owner supervising a renderer on interactive entry.
  It can recover after renderer abort only if the owner survives,
  owns all terminal changes and detects the exit independently. Keep control
  and cancellation independent of blocked document I/O. Close unused pipe
  ends promptly and reap every child before final exit. Compare first-screen
  and per-frame overhead. No design guarantees cleanup after all owners die.

## Acceptance traces and remaining evidence

Record ordered input writes and source ranges, EOF, terminal identity,
foreground group, key events, sizes, writes, interpreted cells, terminal
settings, child status and remaining open endpoints. A PTY captures bytes.
Use an independent screen model for cells and real emulator checks for width
and screen transitions. Trigger actions on observed state. A deadline can
fail an experiment but never establishes readiness.

| Fixture or intervention | Required observation |
|---|---|
| H=5, W=40, rows `a\nb\nc\nd\n`, then EOF or `e\n` | Four rows print once. Fifth requires paging when eligible. In the live trial the first four stay in normal history, `e` is visible in the pager, and quit adds no document rows. |
| Pipe carries `q\n`, then stalls after entry | Document shows q. A control-side q exits 0, restores modes and closes every read copy. Producer observes closed reader. A second trace sends quit while live input has filled terminal output, then drains. With an independent terminal, the release suite also withholds all reads through failure. Require exit 1, a diagnostic, restored attributes and a closed pipe even if screen control bytes cannot be delivered. |
| Control A, stdout B, then control A plus a late stdin operand on A | No keyboard consumption or mode changes. Retain sentinels on unused input queues. Repeat with no controlling terminal. |
| Missing first operand, valid long second operand, quit | Diagnostic once, no dropped valid prefix, status 1. Bad option exits 2 before acquisition. Ordinary downstream broken pipe is quiet. |
| Fail each setup step or interrupt after the first mode change | Rollback precedes fallback or exit. Record any unrecovered state. Never replay committed bytes. |
| Suspend, resize and change shell settings, background and foreground resume | Restore before observed stop. No background reads. Repaint at new size and restore the **new** shell settings on exit. |
| Terminate renderer while active, then repeat with owner loss | Check actual attributes and control sequences independently of exit. Record recovery boundary. A pipe closing alone does not prove reaping. |
