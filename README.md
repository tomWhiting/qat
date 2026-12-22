# qat

Pronounced *cat*. A read-only terminal reader for source, prose and data.
The native pager handles files and live pipes, with source highlighting,
rendered Markdown, live literal and regex search, line numbers and tables for CSV,
TSV and JSONL. Redirected output preserves the original bytes by default.

For a worked example of how contributors test each other's assumptions,
start with [Working together on qat](CONTRIBUTING.md).

For spoken playback with Kokoro, see [kks-reader](kks-reader/README.md).
It uses the terminal, session and view libraries in this repository and
builds separately. Run `just listen` to rewrite the clipboard with Haiku
and start listening, or `just listen read FILE` to read a local file directly.

[Roost and Longhand](roost/README.md) use the same terminal and view
libraries for conversations and Git-backed Markdown notes. The
[portable preview](https://github.com/tomWhiting/qat/releases/tag/roost-v0.1.0)
runs offline on Linux (x86-64 or ARM64) and Apple Silicon Macs. No build
or account required. Follow the [Linux quick start](roost/README.md#share-the-terminal-on-linux)
or open the included Mac guide.

## Use

```sh
cargo build --release --locked
target/release/qat src/main.rs
target/release/qat measurements.csv
target/release/qat --table=jsonl events.jsonl
target/release/qat --paging=always -n README.md
printf 'first\n\nlast' | target/release/qat --number
target/release/qat --plain README.md
printf 'id,id\r\n001,"a\r\nb"' | target/release/qat --table=csv
```

Short text documents print once. Tables open interactively. Longer documents open the native pager on a
foreground terminal. Use `--paging=always` to enter for a short file or
`--paging=never` to stream. With redirected stdout, paging stays off.
`--plain` copies raw bytes and overrides colour, numbering and paging.

In streaming mode, when neither a language override nor the filename
identifies a language, a shebang prints literally as it arrives. The
interpreter name selects highlighting for subsequent lines. Coloured
terminal streaming stops at a NUL in the first 16 KiB, keeps the visible
prefix and prints a notice. Redirected output still copies bytes by default.

| In the pager | Action |
|---|---|
| `n` | Toggle physical line numbers, keeping the selected text in view |
| `j` / `k`, down / up | Move by one display row |
| Space / `b`, Page Down / Page Up | Move by one screen |
| `g` / `G` | Jump to the start or the last available screen |
| `42g` | Jump to source line 42 in the current document |
| `/` / `?` | Search source bytes forward / backward, within kept records when filtered |
| Ctrl-R in search | Toggle between literal and regular expression search |
| Ctrl-T in search | Restrict a literal or regular expression to comments, or return to source |
| Ctrl-K in search | Toggle exact decoded JSON key search |
| Ctrl-K in source after accepting a key | Visit its original value or return to that occurrence |
| Ctrl-F in search opened from CSV or TSV | Toggle literal search in the selected column |
| Ctrl-N / Ctrl-P | Jump to the next / previous match while typing |
| Enter / Escape in search | Accept the preview / restore the starting view and previous query |
| `]` / `[` | Select the next / previous match after accepting, including overlaps |
| `p` | Switch between indented JSON and original lines in JSONL or NDJSON |
| `p` on a selected object or array in a regular JSON file | Expand that value inline, or collapse it to the original source |
| `t` | Switch between table and source in CSV, TSV, JSONL or NDJSON |
| `h` / `l`, left / right | Move by column in a table |
| `w` | Open or close a wrapped preview of the selected table value |
| `u` | Switch the preview between decoded text and original spelling |
| `H` / `C` | Toggle the pinned first row / first column |
| Escape | Cancel a prompt, scan, count or jump, or clear the selection |
| `q` | Restore the terminal and quit |

`-n` or `--number` starts with numbers on. Counts restart at one per source
and include blank lines. Wrapped rows share the first row's number. A
`?` marks a number still being resolved or too wide for the margin.
`--color=never` and `NO_COLOR` leave keyboard navigation available.

Press `/` and type a case-sensitive literal. The view moves to the first
match as you type. Try Ctrl-N to jump to another hit, then press Enter
to stay there. Backspace removes a character. Ctrl-U clears the prompt.
Enter on an empty prompt reuses the last accepted query and its mode.
Escape restores the starting view and previous query. If qat detects a
change to the open file's metadata, even a permission change, it drops
the saved highlight and match notice. Press `/` then Enter to search again.

To find a note in code, press `/` or `?`, then Ctrl-T and type `TODO`.
The whole match must fit inside one comment, including its delimiters.
The pager uses the same lexer with colour on or off. It skips languages
without a comment grammar, including JSONL. On a pipe, a short
unfinished line can wait for a newline or EOF.

In Markdown, Ctrl-T searches comments in labelled code fences.
For example, `~~~rust` and `~~~RS,ignore` both select Rust. Prose,
fence markers, language labels and code without a recognised language
are excluded. A closing line needs one uninterrupted run of the same
marker, at least as long as the opener. Spaces can surround the run.
Use `-l md` for Markdown on stdin. A possible closing
line inside a block comment can delay a hit. If the unresolved text
fills live history, the pager reports the limit.

Press Ctrl-T and Ctrl-R in either order for a regular expression in
comments. Ctrl-R now keeps the comment restriction. Press Ctrl-T again
to search all source bytes with the same expression. Both keys keep
the text you typed. Each comment has its own anchors and lookaround.
For example, `TODO$` finds a line comment ending in TODO before LF or
CRLF. Block comments include internal line breaks and nested comments.
At a shared boundary an empty match appears once, before any nonempty
match starting there in forward order. Reverse visits them in reverse order.

In JSON or JSON Lines, press `/` or `?`, then Ctrl-K and type a whole
key name. In `{"id":"id","\u0069d":2}`, `id` finds both names in their
original spelling and skips the value. Matching is case-sensitive at
every depth. Ctrl-K again in the prompt returns to ordinary literal search.
Press Enter to accept. From source, Ctrl-K now switches between that
name and its value. In `{"k":1,"k":2.0}`, accept the second `k` to see
`2.0`. Repeats start from the key even while viewing the value. Escape
clears the selection. From a filtered table, reveal source first.

In `{"k":1,"k":{"k":2.0},"tail":[3]}`, accept the second `k`, press
Ctrl-K to visit its object and press `p`. The object expands while the
other members keep their original spelling and layout. Press `p` again
to collapse it, then Ctrl-K to return to that second key.

If a repeat detects an overwrite, qat clears the old highlight and
rechecks which rows belong in a filtered JSON Lines view.

A JSON document must validate through EOF before a hit appears, even
when searching backwards. This uses strict JSON for `.jsonc` and `.json5`
too. JSON Lines validates one record at a time and reports skipped
malformed records. On a pipe use `-l json` or `-l jsonl`. Space can
release an earlier prefix during a paused forward search. If a pending
hit itself pins the full history, the search reports the limit.

For a regular expression, press `/`, then Ctrl-R, and type
`(?<=id=)[0-9]{4}(?=;)` to select only the digits in `id=9021;`.
Ctrl-R also works in `?` and keeps the current text. Each fresh prompt
defaults to literal mode unless configured otherwise. Invalid expressions show the pattern byte range
and stay open for correction.

Regex operates on bytes. Dot skips LF. In ordinary source search
`^` and `$` refer to the whole file. Lookahead and lookbehind require fixed byte widths. Groups
do not capture. An empty match shows its source offset without highlighting
a character. Repeat moves by start position, breaking ties by end. On a
pipe, a greedy match or assertion can wait for more bytes or EOF.
See the [supported syntax and limits](docs/queries/regex.md#available-independently).

Each edit searches from the row where you opened the prompt. After `G`, reverse search begins at the received end.
At either boundary press the indicated repeat key to wrap. A match can cross
display rows and read windows. Each file is searched separately in argument
order. The status shows the zero-based source byte. Hidden Markdown matches
reveal the matching piece as raw source until the selection clears.

For a pipe, initial rows can stay in normal scrollback. The pager shows the
retained byte interval. A forward search waits for more input. If intake
pauses, Space releases the old view and continues the search while preserving
a possible match across the boundary. Accept an open preview first so
Space acts as a command. On a live input
`G` goes to the received end. A terminal used for document input stays in
streaming mode. See [session limits](docs/session.md#implementation-status)
for supported platforms, literal fallback and memory bounds.

## Read JSON Lines

Open a `.jsonl` or `.ndjson` file, or use `producer | qat -l jsonl`.
Each physical line starts with fresh JSON highlighting. Press `G` to
inspect the tail of a file or `?` to search backwards. A cold jump into
the middle of a long record can require reading earlier bytes in that
record. An escaped `\n` inside a string stays part of the same record.
Use `-l json` for ordinary multiline JSON.

Press `p` to indent each record, then `p` again for the original lines.
For a short file, open with `qat --paging=always events.jsonl`. From the
table, `p` opens the whole current record. Numbers and `42g` still count
physical lines. Search matches the original bytes. The layout leaves
escapes, duplicate keys and number spelling intact. It does no validation.
Indented output stays in the pager.

Press `t` in the pager to compare records as a table and `w` to [read a long value](#inspect-a-cell). To start in the
table, including on short inputs and pipes, use `qat --table=jsonl FILE`.
Try this example and press `n` to show physical record numbers.

```sh
printf '%s\n' '{"v":null}' bad '{}' '{"v":""}' | qat --table=jsonl
```

Each complete line is validated independently. The four rows show
`null`, `malformed`, `missing` and `""`. Object keys become columns in
discovery order. Repeated keys get occurrence numbers. The `$` column
holds arrays and scalars. Values keep their original spelling.

Use `j/k` for records and `h/l` for fields. `G` selects the last record.
`H` and `C` control the headings and first column. Press Enter or `t`
to read the original record with the selected value highlighted. Press
`t` to return. Search operates on source bytes. A hit inside a value
selects that column when you return. Long records scan in batches.
If an unusually wide or deeply nested record exceeds the [projection
budget](docs/session.md#implementation-status), press `t` to inspect it in source.

### Filter JSON Lines

Press `f` in source, indented or table view. Type a jq expression and
press Enter. For example, try `select(.level == "error")` on this stream.

```sh
printf '%s\n' '{"level":"info"}' '{"level":"error","id":7}' | qat --table=jsonl
```

The table keeps each record once, as soon as a result is truthy. Only
`false` and `null` are falsy. A record with no results is hidden too. Try
`.messages[] | select(.role == "assistant")` to find records with any
assistant message. This [jq subset](docs/queries/jq.md) includes fields,
object and array iteration, indexing, pipes and string selection. Try `.messages[-1]?.content?`
for the last message. A trailing `?` skips a type error at that step.
It cannot suppress work limits. Lookup uses the last
occurrence of a decoded key. The table keeps all occurrences.

Use `select(has("decision"))` to keep every record with a decision field,
including `false` and explicit `null`. A missing field or one found only
inside a nested object drops out. The same [query runs on pinned
Haematite records](ops-bench/haematite/README.md#query-a-pinned-range).

Move by visible records with `j/k`, Space and `b`. Line numbers and `42g`
refer to physical input. The selected row stays put if it qualifies.
Otherwise qat looks ahead, then back. Press `f` again to replace the filter.
Escape discards a draft. Empty Enter in the prompt or Escape in the
filtered table clears the filter at the current row. Opening source or
pretty view also leaves the filter.

While filtered, press `/` or `?` to search the kept records, starting
with the selected one. Try `/id` on the example above. Use Ctrl-R for
regex, Ctrl-N or Ctrl-P to preview another hit, Enter to accept, then
`]` or `[` to repeat. Escape in the search prompt restores your row,
column and headings. Press `t` on a hit to see its exact source position.

Each record is searched separately, including diagnostic rows. Ctrl-K
searches decoded keys in the kept records, including valid records that
raised filter errors. Literal and regex searches use the original JSON
spelling, even when the cell preview decodes escapes. Regex anchors refer to the record without its LF or CRLF.
A live record becomes searchable at LF or EOF.

Malformed records, evaluation errors and [budget limits](docs/session.md#implementation-status)
appear as labelled rows you can open. The reader allows up to 1 MiB per
filter input excluding LF. Larger records remain readable in source.

## Inspect a cell

In a JSON Lines file, select a cell containing an array or object. Once
the table has settled, press Ctrl-K to expand that value in the original
row. Scroll with `j`, `k` or the page keys. Ctrl-K, `t` and Escape return
to the same row, column, filter and accepted hit. A detected rewrite
forces the reader to check the row again. This visit requires a regular
file. The preview below also works for scalars and piped records.

Press `w` in a JSONL, CSV or TSV table. The preview follows the selected
cell and uses the full terminal width. It shows up to four lines by
default and marks omitted text with `…`. Press `t` to read the source,
then `t` to return. Press `w` again to close the preview.

Press `u` to compare decoded text with the original spelling. A JSON
string containing `\n` breaks onto another line. A literal `\\n` in
the same string stays a backslash and an n. Numbers, arrays and objects
keep their spelling. In CSV and TSV, decoding removes outer quotes and
turns doubled quotes into one quote. Embedded terminal controls stay
inert. Search and source selection always use original bytes.

## Read a table

Run `qat measurements.csv` or `qat readings.tsv`. A single named file with
either extension opens as a table even if it fits on one screen. Matching
ignores case. Multiple operands and an explicit language start in source
view. In the pager, `t` switches the current file between views.

Use `--table=csv` or `--table=tsv` for pipes, extensionless files or a
different dialect. Use `--table=off` to start in source view, or
`--table=auto` for extension detection. Plain output, redirected stdout
and `--paging=never` bypass the table view.

The first record stays above the fine rule and the first column stays on
the left as you move. Both remain selectable data. Press `H` or `C` to
unpin either. A very small window gives the selection priority.
The highlighted cell marks the current position. Use the arrows to move, Space and
`b` to page, `g` and `G` for the first and last available records, and
`42g` for record 42. The status counts rows and columns from one and shows
a zero-based byte range excluding the ending offset. The `n` gutter counts
physical lines even inside quoted records. A table covers the current
operand. Press `t` for source navigation, or `/` to search source bytes.
Press `t` again to locate the selected cell or search hit in the table.
Use `toggle_table` to change the shortcut. If another binding takes `h` or
`l`, the arrows still move between columns.

To search one column, select it in the table, press `/` or `?`, then
Ctrl-F. The prompt shows the column number. Both directions include
the current cell. Type a case-sensitive literal such as `"` to find a
decoded quote and highlight both source bytes of `""`. Missing fields
are skipped. Duplicate headings stay distinct by position. Ctrl-F again
returns to source search with the same text.

Ctrl-N and Ctrl-P preview other hits. Escape returns to the starting
cell. Enter keeps the source selection, `]` and `[` repeat in that
column of the same file, and `t` opens the matched cell. A pipe must
finish the entire record before a hit can appear.

Comma and tab dialects both accept LF or CRLF. A quoted field starts with
`"`, can span lines and uses `""` for a literal quote. Every row is data,
including a possible header. Duplicate names, leading zeros and whitespace
survive. The status distinguishes an empty field from a missing column.
Previews escape controls and mark clipped text with `…`. Inspect the
original field with `t`. If quoting or a line ending is malformed, the
view stops before that record and reports the byte offset.

A pipe publishes complete records as they arrive. If a single pending row
fills retained history, inspect it as source or press Space to skip it.
The reader follows quoting through the skipped bytes to the next record.

## Configure

Use `~/.config/qat/config` or `$XDG_CONFIG_HOME/qat/config` when the latter
base directory is absolute. The file is optional. These are the defaults.

```ini
paging = auto
toggle_numbers = n
table = auto
header_row = on
header_column = on
toggle_table = t
toggle_pretty = p
table_wrap = off
table_decode = on
preview_rows = 4
toggle_wrap = w
toggle_decode = u
toggle_header_row = H
toggle_header_column = C
filter = f
search_mode = literal
search_forward = /
search_backward = ?
next_match = ]
previous_match = [
max_query_bytes = 65536
max_sources = 16
```

Set `paging = always` to page short files too, or `paging = never` to stream.
Set `table = off` for source first. Set `header_row = off` or
`header_column = off` to start with either pin disabled.
Set `table_wrap = on` to open the preview by default or `table_decode = off`
to start with the source spelling. Set `preview_rows` to a positive number
of lines. Small windows give the selection and headings priority.
Use one printable ASCII key per action. Digits, spaces and fixed navigation
keys are reserved. Taking another action’s default swaps the keys. Two
explicit assignments to the same key are errors. For the old number
shortcut use `toggle_numbers = #`.

Set `search_mode = regex` to open both search directions in regex mode.
Ctrl-R changes the current prompt. Empty Enter reuses the last accepted
pattern and its mode. If your existing `search_forward = f` takes the new
filter key, `/` opens the filter.

The source and query budgets take positive decimal integers. An overlong query stays in
the editor with an error. Filters also have a 4,096-byte compiler limit. An invocation with more than `max_sources`
operands streams. Raising it permits paging more files at the cost of one
descriptor, syntax state and up to 64 KiB of page storage per open regular file.

Use one assignment per line without quotes. Lines beginning with `#` are
comments. Files are limited to 4 KiB. Unknown or repeated settings are errors.
`--config FILE` selects another file and `--no-config` bypasses configuration.
The last of those flags wins. An explicit `--paging` overrides the file.
Redirected output and `--plain` skip configuration entirely.

## Engineering

`just gaps` lists open [reader](docs/design.md#current-progress) and
[Ops Bench](ops-bench/README.md#current-progress) cases without building.
`just check` formats in place, checks both progress tables, the decision
index and [dependency boundaries](tests/boundaries.py), runs Clippy and executes tests.
On macOS or Linux x86-64 and Arm64, run `just release-pty` with ordinary
terminal access to build and test the optimised executable. The
[pager](tests/pager.py), [search](tests/search.py), [table](tests/table.py),
[JSONL](tests/records.py), [pretty view](tests/pretty.py) and [cell preview](tests/detail.py)
fixtures require Python 3.11 or newer. [Linux CI](.github/workflows/linux.yml)
runs both recipes on native runners. `just setup-check` installs the test
runner. `just setup` also installs the proof and mutation tools.

The [file-switch guard](src/pager/interaction/switches.rs) runs during
`just check`. On macOS, `just bench-switches` also checks 4,096 switches
per round in a private terminal and reports timing and memory as JSON lines.
Pass saved release executables as extra arguments for a rotating comparison
against the current build. See [R71](docs/research/runtime.md#experiment-r71).

`just all` adds proofs and mutation testing.
The [process tests](tests/cli.rs) exercise the built executable.
Run `just claims` separately with the [pinned Git history](ops-bench/README.md#challenge-two-claims-about-one-row)
available locally. It checks competing interpretations and reopens
synthetic review history in fresh processes.

### Reuse the reader libraries

Each of these four Rust 2024 crates builds with the standard library alone.
Use any one as a Cargo path dependency under `crates/`. The manifests inherit
the edition and lints from this workspace. The [standalone test](tests/primitives.rs)
joins the four APIs to [Lodestone](lodestone/README.md). A split search and
a mouse press on a wrapped wide character find the same live bytes.
Run `cargo test --locked -p qat --test primitives` on Unix.

| Library | What a caller can do |
|---|---|
| [qat-source](crates/qat-source/src/pages.rs) | Borrow forward or backward windows on Unix. Open with `Pages::parked_file` for allocation on first read. Release an idle file’s 64 KiB buffer with `Pages::park` or move it to a parked file with `Pages::recycle_into`. Discard old positions on either eviction. Check `verify_replay` and discard derived positions on a changed generation. Live history stays resident. |
| [qat-index](crates/qat-index/src/lib.rs) | Start a `Goal::Byte` or `Goal::Line` from a checkpoint. Feed `advance` up to 16 KiB per call and stop between windows. The caller decides what EOF means. |
| [qat-view](crates/qat-view/src/lib.rs) | Borrow item starts with `Viewport`. Keep one byte `Anchor` per view. Use `Line::plain` for untrusted bytes and `Line::hit` for the input range under a cell. |
| [qat-terminal](crates/qat-terminal/src/lib.rs) | Own and restore a foreground terminal, wait on multiple sources, or use the input decoder by itself. |

For a full alternate screen, choose which full-width rows may scroll.
For example, `1..height - 2` leaves one header and two controls fixed.
Use `0..0` to disable scrolling commands. Invalidate after a resize, resume
or external write. The range, `Line::hit` and `Line::paint_rows` use
zero-based coordinates. Mouse reports and ANSI addresses start at one.

- **Ready frame.** Use [`Screen::defer`](crates/qat-view/src/screen.rs)
  and paint in ascending order with `line.paint_rows(&mut frame, …)`,
  `frame.row(index, bytes)` or `write!(frame.writer(index)?, …)`.
  Pass only trusted, independently styled row payloads. Use `Line::plain`
  for file or network bytes. Omitted rows clear. Drop to abandon, or call
  `frame.present(&mut out)` to compare with the last successful flush.
  An overfull frame fails before touching the device. An output failure
  can be partial and forces a full repaint next time.
- **Streaming.** `begin_region` takes an output writer up front.
  Use `into_rows()` for the same row interface, or supply existing
  addressed output through `Write`. Call `finish`. Overflow starts
  writing immediately. The [pager](src/pager.rs) uses `begin` to reserve
  the bottom status row and `into_rows()` for text. The
  [listener](kks-reader/src/render/cache.rs) streams only when a staged
  image would exceed its budget.

`Screen` stores two 16 KiB images inline, each with 256 row slots.
`CachedScreen::<32768, 80>::default()` changes both limits. See the
[byte counts](docs/research/runtime.md#experiment-r68) and
[queued input measurements](docs/research/runtime.md#experiment-r69).

### Terminal library

Try an independent [scratch editor](crates/qat-terminal/examples/scratch.rs)
with a live stdin counter. Type, paste, move with arrows, click or resize.
Ctrl-D discards the line and exits. The example chooses ASCII, a 2 KiB
line, two rows and a four-millisecond paint interval.

```sh
printf 'background data' | cargo run --release --locked -p qat-terminal --example scratch
```

If the host already owns a terminal, use [`native`](crates/qat-terminal/src/lib.rs)
for size, foreground checks, mode snapshots and polling caller-owned slots.
The [one-byte example](crates/qat-terminal/examples/byte.rs) shows the
entire sequence. It has no child, signal handlers, reserved bytes or automatic
cleanup. Restore the saved modes even after a failed change. The host owns
suspension, resume and exit handling.

Use the supervised path below for foreground ownership and restoration.
Both paths use only the standard library.

```rust
let Some(terminal) = qat_terminal::probe_with::<MyProfile>()? else {
    return plain_output(); // Not a usable foreground terminal.
};
// SAFETY: single-threaded through fork, default signal dispositions, no
// outstanding stdout borrow and no external child reaper.
let finished = unsafe { terminal.run(|control| app(control)) }?;
```

- **Choices.** `Profile` constants declare `ENTER` and `LEAVE` bytes for
  every mode the application enables, `END` keys, an optional `SUSPEND`
  key, `MIN` size and `DEADLINE_MS`. `probe()` uses
  [`Pager`](crates/qat-terminal/src/lib.rs), qat's own choices. The reader's
  [`tui::Host`](kks-reader/src/tui.rs) is the pager plus SGR mouse modes. An
  invalid profile fails to build. Key bindings, frames, colour, the `TERM`
  check and fallback output stay with the application. The optional
  `input::Decoder` names keys, SGR mouse reports and bracketed paste.
- **Lifecycle.** Probing changes nothing. `run` sets the keyboard mode and
  writes `ENTER`, then forks a renderer whose stdout reaches the terminal
  through the owner. `Control::poll` returns `Key`, `Resize(size)`,
  `Document` (the auxiliary descriptor is readable) or `Timeout`, and
  forwards one key per acknowledgement. `Ok(None)` means setup was refused.
  `Control::poll_many` takes a caller-owned slice such as
  `[Watch::CONTROL, Watch::read(a), Watch::write(b)]`. Check each auxiliary
  slot's `ready()` even on a key or resize. Drain within a budget and remove
  closed descriptors and completed writes before sleeping again.
  - *Pause.* `SUSPEND` or `SIGTSTP` stops the renderer without reaping it,
    writes `LEAVE`, restores the attributes and stops the owner. In the
    foreground again, the owner takes a fresh snapshot, rewrites `ENTER`,
    continues the renderer and sends `Resize`. Woken in the background, it
    stops the renderer again and waits. A renderer that exits during the
    pause fails the session.
  - *Final exit.* When the renderer returns `Ok(flag)`, the owner reaps it,
    writes `LEAVE` and restores the attributes. `run` returns
    `Ok(Some(flag))`.
  - *Failure.* A worker error or a renderer killed by a signal is reaped
    and reported as an error. An `END` key, `SIGHUP`, `SIGINT`, `SIGQUIT`,
    `SIGTERM` or an expired write deadline makes the owner kill and reap
    the renderer. Restoration follows in each case.
  - *Background.* An owner that loses the foreground kills and reaps the
    renderer but writes no `LEAVE` and leaves the attributes alone, since
    another job owns the terminal.
- **Limits.** Native support covers macOS and Linux on x86-64 and Arm64.
  Elsewhere `probe` returns `None`. A process can have only one owner,
  because the signal handlers are process-wide. The keyboard mode is fixed.
  Byte `0xff` is reserved. A mode enabled inside a frame is not restored. With a full
  output queue, `LEAVE` gets only the remaining write deadline and may be
  cut short, though the owner still tries to restore the attributes.
  `SIGKILL` or `SIGSTOP` of the owner bypasses restoration. The owner does
  not notice an external `SIGSTOP` of the renderer.
- **Open.** [N3](docs/design.md#current-progress) has one untested case: an
  interrupt after keyboard setup and before the first screen byte, with a
  shell key ready. See [D64](docs/decisions.md#2026-12-16--d64--terminal-profiles-for-other-applications).

Start with [engineering practice](AGENTS.md) and the relevant [product
outcome](SPEC.md). The [decision ledger](docs/decisions.md) records the rationale.
[The original discussion](NORTH_STAR.md) is preserved verbatim, including
the old name. Examples there are hypotheses unless adopted in the ledger.

| Question | Record |
|---|---|
| How does the implementation compare with the original goals? | [North Star review](docs/design.md#north-star-review) |
| What have we asked for in the workspace and review app? | [Ops Bench capabilities](ops-bench/CAPABILITIES.md) |
| How can I follow a performance result into the reader? | [Ops Bench · local review and design](ops-bench/README.md) |
| What should an interface help people see, hear and remember? | [Keep your place · design philosophy](ops-bench/WORKSPACE.md) |
| What CPU and memory should a change be compared against? | [Baseline](docs/research/runtime.md#experiment-r13) and [interactive comparisons](docs/research/interactive.md#experiment-r20) |
| How did the original binary behave under test? | [Original kat baseline](docs/baseline.md) |
| Which ideas have evidence, and how can it be reproduced? | [Research and experiments](docs/research.md) |
| Which results transfer to another project? | [Engineering lessons](docs/research.md#transferable-engineering-lessons) |
| How do I select nested JSON values outside the pager? | [Run the Lodestone example](lodestone/README.md#try-nested-selection) |
| Can I run a jq filter independently? | [Try the selection subset](lodestone/README.md#try-a-filter) |
| Can I run jq and regex together? | [Try the ordered pipeline](lodestone/README.md#try-a-pipeline) |
| Where can I try the standalone matcher? | [Lodestone](lodestone/README.md) · [Lodestar](lodestone/NORTH_STAR.md) · [Query design](docs/queries.md) |
| Where do crates and modules belong? | [Workspace layout](docs/design.md#workspace-layout) |
| When does it page, and who owns the terminal? | [Session contract and test cases](docs/session.md) |
| Where should work resume? | [Implementation order](docs/design.md#implementation-order) |
