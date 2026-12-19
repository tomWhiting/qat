# qat · product outcomes

Open a file or stream, understand its structure, find a detail and leave.
The same command should be useful in a pipeline, on a short snippet and
halfway through a file much larger than memory.

This is the target for design work. The [implementation record](docs/design.md#implementation-order)
tracks what works and what remains open. **Core** defines the first complete reading experience.
**Further outcomes** guide research beyond it. Neither list fixes an
implementation or a release date.

## Core

### Read

- **P1 · Copy faithfully.** With redirected stdout and default options,
  concatenate files and stdin in argument order. Preserve every byte,
  including invalid UTF-8, NUL and a missing final newline. No prompts,
  styling, headers or configuration side effects. Keep diagnostics on stderr.
  Explicit plain mode offers that byte path even to a terminal.
- **P2 · Show the document.** Present source with syntax colouring and
  Markdown as readable prose with highlighted fences. Keep plain text legible.
  Offer a language override and a way back to the source. Default to clean
  text without numbers, frames or a permanent gutter. Document bytes and
  names cannot issue terminal commands through a rendered view.
- **P3 · Page when useful.** An ordinary short file that fits prints once
  and returns to the shell. A longer document on an eligible terminal opens
  a native keyboard reader. Allow paging to be requested or suppressed.
  Keep keyboard navigation available in monochrome.
- **P4 · Make progress.** A live producer can send useful text and wait.
  Show it without requiring EOF. Never interpret document bytes as keys.
  If a separate control channel is unavailable, keep reading without taking
  over the terminal. State how far back the reader can still go. If keeping
  the current view pauses intake, give the reader an explicit way to advance.

### Navigate and find

- **N1 · Keep the place.** Move by line or page, jump to the beginning,
  end or a numbered source line, and toggle numbers while reading. Wrapping,
  resizing and changing views preserve the selected source location where
  it exists. Count physical source lines from one. Wrapping never increments
  a number. Show unknown numbers as unknown. Distinguish the received
  end of a stream from final EOF. When a host exposes several views,
  each can hold a place independently. A cell lookup uses the same
  wrapping and width rules as the painted line. Queued movements may share
  a repaint. Apply their bounds in order, including reversals at either end.
- **N2 · Find source bytes.** Start, repeat, reverse and cancel a keyboard
  search in either direction. Preview the match while typing. Allow movement
  between hits before acceptance. Start in literal mode and allow an
  explicit switch to byte regex without losing the draft. Show invalid
  pattern ranges. Preserve absolute boundaries across reads and wait
  for decisive input. An empty hit must support repeat in both directions.
  Cancellation restores the starting view
  and previously accepted query. Preserve syntax information on selection.
  Make the searched representation clear. A hit hidden by formatting must
  be inspectable. A truncated history or cancelled scan cannot establish
  absence from the entire document.
- **N3 · Leave cleanly.** Permit cancellation and quit while waiting for
  data or resolving a distant position. Preserve earlier input errors.
  Restore terminal state on normal and handled error exits and before a
  handled suspension. On resume respect changed shell settings and geometry.
  State exactly which failures the chosen ownership model can recover from.
  An application waiting on several sources can observe ready work alongside
  a key without giving up control of input order or reading ahead.
  A host that owns its terminal can keep its own event loop and cleanup.
  Abandoning an unpublished frame must leave the terminal and last
  confirmed image untouched, including when staging exceeded its budget.

### Configure

- **C1 · Work out of the box.** No setup, external pager, VM or project
  configuration is required. One optional user configuration controls
  presentation, paging, keys and search defaults. Allow explicit overrides
  and a bypass. Diagnose invalid settings precisely. Opening a document
  must never activate executable configuration from its directory.

## Further outcomes

| Goal | A successful interaction |
|---|---|
| **F1 · Structural search** | Find a word only in comments, a key only in JSON or a value in a selected column. Distinguish literal, regular expression and structural constraints. Reject unsupported or over-budget queries explicitly. |
| **F2 · Structured documents** | Expand a minified JSON subtree, locate a value in its original source and return to the same selection. In `{"k":1,"k":2.0}`, retain both occurrences and the original spelling of the second value. |
| **F3 · Record streams** | Switch between source lines, indented records and a table. Preserve physical line identity, colour and the selected view during scroll bursts. In `{"v":null}\nbad\n{}\n{"v":""}\n`, distinguish null, malformed line 2, missing and empty. Retain physical identities as fields appear. |
| **F4 · Tables** | Open a single CSV or TSV directly as a table. Retain optional row and column headings on scroll. In any table, wrap the selected value within a line budget, compare decoded text with source spelling and return to the same cell. With a CSV header, `id,id\r\n001,"a\r\nb"` retains both columns, leading zeros and one multiline cell. State the dialect, escaping and malformed-record policy. |
| **F5 · Filter** | Narrow a collection and clear the filter without losing the selected item if it still exists. Distinguish a missing field from one explicitly set to null or false. Search moves within a collection. Filtering changes membership. |
| **F6 · Pipelines** | Compose independently useful stages. Validate the whole query before opening input. Pause after one output, resume even within a record without omission or duplication, trace a match back to source and explain the chosen execution plan. For fixed inputs, evaluator, limits and demand, preserve emission order and the first error across schedules. Declare every external input required for replay. |

Typed dataframe interchange, directory exploration, live following and
optional scripted or external views remain candidates. They can be evaluated
against these outcomes without committing to Arrow, an extension ABI or a
file manager. Editing, mutating files and general command execution are
outside the reader's scope.

## Quality and acceptance

Correctness and bounded resource use constrain every experiment. Minimise
time to useful text, interaction latency and memory together. Measure the
cost of fully resolving a view separately from the cost of first displaying it.

| Invariant | Evidence required |
|---|---|
| **Q1 · Stable meaning** | On unchanged input, vary read cuts, seek order and cache pressure. Settled bytes, spans, numbers, matches and record boundaries agree with independent expected answers. Mark provisional or unavailable context explicitly. |
| **Q2 · Bounded work and space** | At fixed settings and viewport, grow the document and longest line beyond the working budget. Account for retained memory and any temporary storage. Preserve useful access, allow interruption and report limits without silent corruption, unbounded queues, panics or hangs. |
| **Q3 · Immediate use** | Display a useful prefix without mandatory whole-file preprocessing. Measure first output, first usable screen, complete context, worst-case replay, bytes touched and written, allocations and peak private memory on the same trace. Aim for zero steady-state scrolling allocations. |
| **Q4 · Honest failure** | Exercise malformed data, missing files, a closed consumer, stale results, lost history and failed terminal setup. A closed consumer alone ends quietly. Verify exit status, final terminal state and released resources independently. |

Keep [engineering constraints](AGENTS.md) in force, including zero third-party
production dependencies. Use the [measurement protocol](docs/research/runtime.md#next-comparisons) to establish
numerical targets on representative hardware. Reject a faster candidate that
changes a required answer. Compare remaining candidates against the simplest
correct reference under equal budgets. Record regressions as well as wins.
Where no candidate dominates, keep the trade-off visible in the
[ledger](docs/decisions.md) before choosing.

## Workspace clients

- **H1 · Native provider calls.** In Roost, inspect a provider's declared
  methods offline and send a native request to an open session. Keep its
  reply separate from the conversation. Find actions by name in the
  terminal without replacing a draft. Search help by action and see
  its current composer binding after reload. Open Commands with a colon on
  an empty prompt. Keep a literal leading colon and pasted text available.
  Give Help more room than Commands when the terminal allows. Keep the
  terminal background throughout a palette. Choose dictation independently
  of reading and require an explicit choice for shared microphone capture.
  Read the tool calls of a turn as one line under the agent that made
  them. Open a call to its inputs, result and state together. Pair results
  by the provider's call ID and reach the original record on request.
  Enter accepts the highlighted menu item. During dictation, Send waits
  for the final words and never submits a failed or cancelled recording.
  Separate
  the draft from status and history on taller panes. Review native changes before
  dispatch from the palette. Choose a model before a first or later
  message. Withhold the prompt if Claude fails to confirm the change.
  Allow opt-in preparation of new conversations. Browsing saved sessions
  must not warm their workers. Keep provider follow-ups and child activity
  distinct from the user turn. Allow explicit reductions in starting context
  without weakening sandbox or approval settings.
  Find live and saved sessions in either
  harness across directories. Start either provider inside the client.
  Address the intended project and host even when slots have the same
  number. Share a daemon for compatible built-in launches while keeping
  provider lifetimes independent. Review one approval in context and reject
  stale replies. Show the active permission policy separately from the
  sandbox, and distinguish reported settings from pending choices.
  Browsing and switching preserve other
  drafts and running work. Keep read-only observers read-only
  and require an explicit decision for an interactive approval. The reader
  and its terminal libraries stay independent of provider code.

- **H2 · Revisitable messages.** Touchstone owns the session history.
  Roost is a client. It links no Touchstone code and asks the backend for
  each action on a reference. A conversation Roost drives directly on Codex
  or Claude keeps no Touchstone history and refuses those actions in the
  backend's name. Start in the project and give each background agent
  a separate conversation checkout. Inherit tool access across profiles.
  Append personal preferences once. Preserve the system prompt across
  forks and restarts. Put profile instructions in the child's first message.
  From a Touchstone conversation in Roost,
  read prompts and replies as ordinary Markdown from the shell before
  anyone selects them. Send without waiting for a Git commit. Explore each
  assignment in its linked worktree. Let a working agent use the shell
  there. Choose the branch origin independently of the text supplied.
  Keep earlier references usable after ordinary Git commits.
  Recover committed history without
  provider retention. Report gaps explicitly.
  Keep a passage locally without assigning work. With nothing selected,
  keep the final answer of the newest turn and nothing else. After a failed
  turn keep nothing. Edit a reply without
  changing what was sent. Assign from a pin through Touchstone's Agent tool, keep separate
  interpretations and bring back one finding with its source. Recover the original and assigned versions after restart.
  Assigning, accepting and declining from the client's own menus were part
  of the removed direct Codex integration. No backend offers them now.
  Keep ordinary Codex and Claude available without Touchstone.

## What experiments may change

The [first implementation choices](docs/decisions.md) are revisable.
Key bindings, fit, pipe handling, retention, regex subset, configuration
syntax, indexes, parser checkpoints, SIMD, ownership and crate boundaries
can evolve without changing the outcomes.
Change a proposed mechanism when evidence favours another. If a result
challenges an outcome, record the counterexample and resolve the contract
explicitly before relaxing its acceptance criteria.
