# qat

Pronounced *cat*. A read-only terminal reader for source, prose and data.
The native pager handles files and live pipes, with source highlighting,
rendered Markdown, live literal search and optional line numbers. Redirected
output preserves the original bytes by default.

## Use

```sh
cargo build --release --locked
target/release/qat src/main.rs
target/release/qat --paging=always -n README.md
printf 'first\n\nlast' | target/release/qat --number
target/release/qat --plain README.md
```

Short documents print once. Longer documents open the native pager on a
foreground terminal. Use `--paging=always` to enter for a short file or
`--paging=never` to stream. With redirected stdout, paging stays off.
`--plain` copies raw bytes and overrides colour, numbering and paging.

| In the pager | Action |
|---|---|
| `n` | Toggle physical line numbers, keeping the selected text in view |
| `j` / `k`, down / up | Move by one display row |
| Space / `b`, Page Down / Page Up | Move by one screen |
| `g` / `G` | Jump to the start or the last available screen |
| `42g` | Jump to source line 42 in the current document |
| `/` / `?` | Search forward / backward in the original source |
| Ctrl-N / Ctrl-P | Jump to the next / previous match while typing |
| Enter / Escape in search | Accept the preview / restore the starting view and previous query |
| `]` / `[` | Select the next / previous match after accepting, including overlaps |
| Escape | Cancel a prompt, scan, count or jump, or clear the selection |
| `q` | Restore the terminal and quit |

`-n` or `--number` starts with numbers on. Counts restart at one per source
and include blank lines. Wrapped rows share the first row's number. A
`?` marks a number still being resolved or too wide for the margin.
`--color=never` and `NO_COLOR` leave keyboard navigation available.

Press `/` and type a case-sensitive literal. The view moves to the first
match as you type. Try Ctrl-N to jump to another hit, then press Enter
to stay there. Backspace removes a character. Ctrl-U clears the prompt.
Enter on an empty prompt reuses the last accepted query.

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

## Configure

Use `~/.config/qat/config` or `$XDG_CONFIG_HOME/qat/config` when the latter
base directory is absolute. The file is optional. These are the defaults.

```ini
paging = auto
toggle_numbers = n
search_forward = /
search_backward = ?
next_match = ]
previous_match = [
max_query_bytes = 65536
max_sources = 16
```

Set `paging = always` to page short files too, or `paging = never` to stream.
Use one printable ASCII key per action. Digits, spaces and fixed navigation
keys are reserved. Taking another action’s default swaps the keys. Two
explicit assignments to the same key are errors. For the old number
shortcut use `toggle_numbers = #`.

Both budgets take positive decimal integers. An overlong query stays in
the editor with an error. An invocation with more than `max_sources`
operands streams. Raising it permits paging more files at the cost of one
descriptor, a 64 KiB cache and syntax state per open regular file.

Use one assignment per line without quotes. Lines beginning with `#` are
comments. Files are limited to 4 KiB. Unknown or repeated settings are errors.
`--config FILE` selects another file and `--no-config` bypasses configuration.
The last of those flags wins. An explicit `--paging` overrides the file.
Redirected output and `--plain` skip configuration entirely.

## Engineering

`just check` formats the workspace in place, runs Clippy and executes tests.
The [pager](tests/pager.py) and [search](tests/search.py) PTY suites use
Python 3.11 or newer with its standard library. Run both against a release
build with ordinary terminal access.

```sh
python3 -IB tests/pager.py target/release/qat --require-device
python3 -IB tests/search.py target/release/qat --require-device
```

`just all` adds proofs and mutation testing.
The [process tests](tests/cli.rs) exercise the built executable.

Start with the [product outcomes](SPEC.md), [engineering practice](AGENTS.md)
and [decision ledger](docs/decisions.md).
[The original discussion](NORTH_STAR.md) is preserved verbatim, including
the old name. Examples there are hypotheses unless adopted in the ledger.

| Question | Record |
|---|---|
| How does the implementation compare with the original goals? | [North Star review](docs/design.md#north-star-review) |
| What CPU and memory should a change be compared against? | [Baseline](docs/research.md#experiment-r13) and [paired comparison](docs/research.md#experiment-r14) |
| How did the original binary behave under test? | [Original kat baseline](docs/baseline.md) |
| Which ideas have evidence, and how can it be reproduced? | [Research and experiments](docs/research.md) |
| Where do crates and modules belong? | [Workspace layout](docs/design.md#workspace-layout) |
| When does it page, and who owns the terminal? | [Session contract and test cases](docs/session.md) |
| Where should work resume? | [Implementation order](docs/design.md#implementation-order) |
