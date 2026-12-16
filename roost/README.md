# Roost

One headless host per working directory. Start a conversation, leave it running
and attach from one or more terminals. Each view keeps its own draft and scroll
position. The provider, speech tools and history reader are independently
[replaceable](plugins/README.md).

## Try it locally

From this directory, build the standalone release with the default Cargo
target. The release uses only local Rust crates. The optional Mac dictation
helper needs the Swift toolchain.

```sh
mkdir -p target
TMPDIR="$PWD/target" cargo build --release --locked --offline
plugins/dictate/build
roost="$PWD/target/release/roost"
"$roost" demo 60
```

The simulator streams for about 14 seconds and stays available. Press **F6**
for a split, **F7** to switch focus, **Ctrl-P** to pick a conversation and
**Ctrl-D** to detach. Reattach with `"$roost" --demo attach 42`. End the
simulator with `"$roost" --demo stop --force`. It has its own socket and
uses no model account. Speech and clipboard shortcuts still use local helpers.

## Real conversations

Change to the project where the provider should work. Run `"$roost"` to type
interactively. To start headless and join later, use the same directory.

```sh
slot=$("$roost" ask 'Read the README and summarise this project. Make no edits.')
"$roost" list
"$roost" attach "$slot"
```

By default the host launches `codex-channels app-server` on stdio. Set
`ROOST_CODEX` to a compatible executable or `ROOST_PROVIDER` to a
[provider adapter](plugins/README.md#provider) before starting the host.
A running host keeps its provider. The provider's login, model, sandbox and
approval configuration apply. Live prompts consume normal provider usage.
Threads here share working files. Use separate worktrees for conflicting edits.

## Speak and listen

- **F2** reads the selected message, search excerpt or latest reply. Press
  again to stop. **F4** toggles automatic reading for this view and slot.
  Auto-read skips a reply when another helper or a history result is active.
- **F3** starts dictation. Press again to finish or **Esc** to cancel. The
  text goes into the original slot's draft even if you switch conversations.
  Review and press Enter to send. Dictation never approves a request.
- macOS defaults to `say`, `pbcopy` and the optional sibling
  `roost-dictate`. The first dictation can prompt for microphone and speech
  recognition access. The helper requires on-device language support.
  Set `ROOST_LOCALE=en_AU` to request a specific locale. No audio file is saved.
- Set `ROOST_TTS`, `ROOST_STT` and `ROOST_COPY` per terminal to use other
  executables. See the [pipe contracts](plugins/README.md#voice-and-clipboard).

## Find an earlier idea

**Ctrl-F** opens a separate search field and leaves your draft alone. Enter
runs a case-sensitive literal search over message text. Up/down or **p/n**
moves between results. **Enter** locates a recent message or requests the
older message by ID. Page Up/Down scrolls the result. **Esc** returns.
The terminal keeps up to 48 hits. The command line streams all matching records
with one excerpt per record, including the turn and item IDs.

**f** on a search result forks through its turn. **Ctrl-B** in the conversation
forks through the selected message's turn or branches from the current end.
**Ctrl-X** opens the selected user prompt or the latest one for editing.
It requests a branch *before* that turn and copies the text to an unsent draft.
The original conversation and any side effects remain. An older user result
can be edited after opening its full text. Branches use Codex turn boundaries,
so an intervening steer within a turn shares that boundary. Check the new
slot's status before sending. There is no cache reuse guarantee.

## Terminal controls

| Keys | Action |
| --- | --- |
| Ctrl-N, Ctrl-P, F10 | New draft, filter live slots, filter up to 30 recent Codex threads here |
| Tab, Shift-Tab, `/go 42` | Next, previous, jump to slot |
| F6, F7 | Cycle columns, rows, single view. Change focus. Small windows fall back to one view |
| Click, wheel, Page Up/Down, End | Select a message or toggle a tool, scroll, return to live output |
| F5, F8, F9 | Fold tools, switch mouse capture for native selection, toggle rich text |
| Ctrl-Y | Copy selected message, search result or latest reply |
| Enter, Ctrl-O, arrows | Send or steer, insert newline, move in a multiline draft |
| Ctrl-A/E, Ctrl-U, Ctrl-R/T | Start/end, clear, recall older/newer local drafts |
| Ctrl-G, Ctrl-C, Ctrl-D | Next waiting request, interrupt turn, detach |
| F1, Esc | Help, dismiss panel or cancel active helpers |

Type `/name TITLE`, `/save`, `/restore`, `/resume THREAD_ID`, `/find TEXT`
or `/fork [TURN_ID]`. Answer requests by typing `/allow N`, `/deny N` or
`/answer N text`. Separate multiple answers with `|`. Only the first valid
answer to the current request is accepted across all views. Bracketed paste
fills a draft. Type approval commands directly. Use `//` to escape a leading
slash when typing a message.

Unsent drafts and recall history belong to a terminal. Ctrl-D asks again if
detaching would discard a draft or active dictation. Closing the terminal
loses those drafts. A workspace save stores thread IDs and labels, including
default prompt previews, in `.roost/workspace.jsonl` with mode 0600. It replaces
the prior snapshot for this directory. Restore skips open IDs and rejects a
provider mismatch. Save after threads have received IDs. Keep the private
`.roost/` directory out of version control.

## Headless commands

| After `roost` | Effect |
| --- | --- |
| `start`, `serve`, `capabilities` | Start background host, serve in foreground for diagnostics, inspect active provider |
| `ask - < brief.md`, `send 3 'message'`, `send 3 -` | Start a slot, start or steer a turn, read stdin |
| `list [--json]`, `show 3`, `attach 3` | Roster, recent display, independent terminal |
| `events 3 [--once]` | Follow coalesced JSONL state and item updates or take one snapshot |
| `reply 3 deny 12`, `interrupt 3` | Answer a numbered request or interrupt the turn |
| `name 3 TITLE`, `save`, `restore` | Label a slot, save the workspace, reopen saved threads |
| `recent [TITLE]`, `resume THREAD_ID` | Query saved Codex conversations, resume by ID |
| `export 3`, `search 3 TEXT`, `get 3 ITEM_ID [TURN_ID]` | Stream JSONL, search the slot's history, fetch one message |
| `search - TEXT < archive.jsonl` | Search normalized JSONL directly without a host |
| `fork 3 [TURN_ID]`, `before 3 TURN_ID` | Branch through or before a turn into a new slot |
| `stop`, `stop --force` | Stop when idle or terminate active work |

A successful submission means the host accepted the request. Check the slot
for later errors. Slot numbers last until the host exits. A separately running
Codex process owns its own work. Resuming loads the latest eight turns.
Codex history requests read eight turns per page, newest turns first. Export
covers the text, commands, plans, file diffs and tool summaries Roost understands.
Use [a history adapter](plugins/README.md#history) for an external store.
The demo and external provider fallback expose only the recent display.

## Limits and verification

- Local Unix sockets. Up to 128 slots and 64 connections per host, including
  transient commands. Each visible pane occupies a connection. The second
  pane stays connected when hidden.
- Each slot retains up to 512 items and 256 KiB of display text. Assistant
  and tool items clip at 32 KiB. Prompts and single-message lookup cap at
  128 KiB. A view keeps up to 32 submitted prompts per slot within 128 KiB.
- Local frames cap at 2 MiB. An incomplete or oversized provider line
  (16 MiB including a whole RPC page) disconnects that provider. Restart the
  host if disconnected. JSONL export also limits each record to 16 MiB.
  Streaming search over stdin or a history adapter avoids both record limits.
  Queries cap at 4096 bytes.
- One pending question or approval per slot. Unsupported requests and secret
  questions receive errors. Two attached views can both send or interrupt.
- [Checks, measurements and remaining risks](research/README.md) cover the
  release, private terminals, a real app server with scripted responses,
  external adapters and large-record search.
