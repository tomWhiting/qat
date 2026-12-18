# Roost

One headless host per working directory. Start a conversation, leave it running
and attach from one or more terminals. Each view keeps its own draft and scroll
position. The provider, speech tools and history reader are independently
[replaceable](plugins/README.md).

Run `gui/build` once to add the optional [graphical client and embeddable
view](gui/README.md). Use `roost gui` for a Mac window or `roost gui --web`
for the browser. Both attach to the same project host. The terminal and
headless host run independently of these assets.

In the terminal, type **/** to browse [commands and provider skills](COMMANDS.md). Use
[custom keys and chords](KEYS.md) or [move and hide bar fields](APPEARANCE.md).
Press **Ctrl-K** twice around a slowdown, then run `roost timings` in the
same working directory.

## Try it locally

From this directory, build the standalone release with the default Cargo
target. The release uses only local Rust crates. The optional Mac voice
helpers need the Swift toolchain.

```sh
mkdir -p target
TMPDIR="$PWD/target" cargo build --release --locked --offline
plugins/dictate/build
plugins/voicecore/build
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

The [native Claude Code and KKS Dictate adapters](plugins/README.md#optional-rust-adapters)
can run together or independently. Each lives outside the terminal, GUI
and host. The default provider and speech helpers stay the same.

## Follow an existing Lyx session

Build `cargo build --release --locked --offline -p roost -p roost-plugins`.
In a directory without another Roost host, run `roost lyx AGENT` for the
terminal, add `--gui` for a Mac window or `--web` for a browser. Use
`roost lyx AGENT --headless` to print the slot number and attach later.
Repeat for more agents in the same directory. **Ctrl-P** switches slots.

This is a [read-only view of recent records](plugins/README.md#lyx).
Keep sending and approving in the original session. Roost starts no
agent process. **Ctrl-D** detaches and `roost stop` ends the observer host.

## Continue a conversation

Run `roost open THREAD_ID` in the project directory. The terminal and
`roost gui` share that directory's host. Opening the same ID in either
client reuses its live slot. Each view keeps its own draft and cursor.

To move from Codex, finish the current turn and use the same Codex home.
Roost resumes the saved thread. It cannot take over a running turn in a
separate Codex process. Keep one writer while switching.

**Ctrl-P** lists this host's live conversations. For saved conversations,
press **Ctrl-W l**, type `/resume` or choose **Resume session** in the GUI.
Browse this exact working directory or switch to all projects. The list
covers non-archived CLI, VS Code, app-server and exec sessions in this
Codex home. Live badges refer to this host alone.

Type to filter a page by title, preview, path, source or ID. Use **Ctrl-F**
in the saved list or **Search titles** in the GUI to ask Codex for a
case-sensitive title search across pages. For a known ID, type `/resume `
and paste the ID, or paste it in the GUI and choose **Open ID**.

## Keep track of who you’re talking to

Type `/name Han Solo` in a conversation and `/me Tom` in the terminal.
Replies say **Han Solo**, your messages say **Tom**, and **Message Han Solo**
sits above the draft. Slot numbers stay visible alongside the colour cues.
Use **Ctrl-P** to filter by name and see which slots have a draft. **Tab**
cycles, **Ctrl-]** switches back to the previous slot and **F6** shows two
conversations at once. Each pane remembers its own draft, reading position,
tool expansions and selected item for each slot. If heavy output evicts
your selection, **Esc** clears it so you can act on the latest message.

**Ctrl-P**, then **Tab**, filters to waiting requests, failures and newly
updated ready slots. Tab again returns to the full list. The filter takes
a snapshot so another agent finishing cannot change which slot Enter opens.
Each pane starts with a quiet baseline when it attaches. The focused pane
marks a slot read at the live end. Use **End** if you were reading history.
Set `ROOST_ACTIVITY=off` to hide the new and failed counts. New-message
tracking requires the updated host. It adds no polling or saved read history.

The agent name belongs to the slot and travels with an explicit workspace
save. Your name applies to both panes of this terminal. Set `ROOST_USER`
and `ROOST_AGENT` for defaults on attach. These labels only affect display.
With an older running host, `/name` also sets a view-local recipient. Shared
recipient labels and message times need the new host.

Tool calls start as one line. Click to unfold a result. While following
output, a long result opens at its beginning. **End** resumes following.
**F5** sets all tools in the pane to the same state and resets individual
choices. Set `ROOST_TOOLS=open` to start expanded.

### Reading formatted messages and tool results

**F9** switches between formatted output and source. Editing, searching
and copying keep the original text. Completed code fences show a language
label, syntax colours for known languages and a left edge on wrapped lines.
Markdown pipe tables align their cells, wrap long values and shed padding
in narrow panes. Grids need two or more columns and at least three display
cells per column plus one. The limits are 16 columns and 512 rows per block.

Fences labelled `mermaid` can display a small flowchart directly in text.

```mermaid
flowchart TD
    A{Pass?} -->|yes| B[Ship]
    A -->|no| C[Revise]
```

The experimental renderer handles `graph` and `flowchart`, simple arrows,
labels, splits, parallel paths and joins. Left-to-right chains run across
the pane when they fit. Branches and narrower chains run down the page.
It accepts one connected root and up to 16 nodes, 24 edges and 4096 source
bytes. Cycles, other diagram types, unsupported statements and diagrams
that still cannot fit retain their source. Set `ROOST_MERMAID=source` at
attach to keep all Mermaid fences as code. No browser or helper is used.

Click a message and press **Ctrl-L** for its time, thread, turn, item ID and
display size, along with the slot’s current model and usage. Without a
selection this opens the last item. **Esc** returns to the draft. Live
times use the first observation by the host. Restored messages share the
provider's turn start if available. Times use the terminal’s UTC offset at
attach, including for earlier dates. Missing times remain blank.

Use [a status helper](plugins/README.md#status-line) to replace the bottom
shortcut hints. **F1** still opens help.

## Speak and listen

Press **Ctrl-W**, release it, then press **d**. Speak when the microphone
is ready. Both bundled helpers can update the draft as you speak. Edit
the words as they arrive. Once you edit recognised text, Roost keeps your
version and appends new speech. Check the join if recognition changes the
word count. Repeat **Ctrl-W d** to finish. **Esc** cancels and removes
untouched provisional speech. Your edits stay in the original draft even
if you switch slots. Review before sending. Dictation cannot approve a request.
At 4½ minutes the client asks for final words, with a hard stop at five minutes.

**Ctrl-W r** reads a drag selection (including an unsent draft), a selected
message, a search result or the latest reply. Repeat to stop. **Ctrl-W a**
toggles automatic reading for new replies in this view and slot. It skips
busy audio and active history results. F2, F3 and F4 also work for reading,
dictation and automatic reading respectively.

Type `/voice` to see this pane's setting. Use a launch flag before `attach`
to choose it on entry. A new split inherits the setting.

| Inside Roost | Launch flag | Read aloud | Dictation |
| --- | --- | --- | --- |
| `/voice local` | Default | macOS say | On-device |
| `/voice voicecore` | `--voicecore` | VoiceCore | On-device |
| `/voice shared` | `--voicecore-shared` | VoiceCore | Shared VoiceCore listener |
| `/voice private` | `--voicecore-private` | VoiceCore | Requires explicit private acknowledgement |

VoiceCore sends text to the speech service when reading, including automatic
reading. Moving from local speech to VoiceCore turns off automatic reading
for all slots in this pane. Shared dictation may be journalled or observed,
even on a private network. Private applies only to recognition. A failed
private handshake stops before microphone access and never retries as shared.

On-device recognition requires `roost-dictate` beside the executable and
an available local language. Set `ROOST_LOCALE=en_AU` to request a locale.
macOS can ask for microphone or speech recognition permission on first use.
Explicit `ROOST_TTS`, `ROOST_STT` and `ROOST_COPY` settings take precedence.
See [VoiceCore setup](plugins/README.md#voicecore-on-macos) and the
[helper contracts](plugins/README.md#voice-and-clipboard).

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

## Measure a slowdown

Press **Ctrl-K** or enter `/record` in the composer. The active pane shows
**● REC**. Type, switch slots, scroll or search, then toggle recording off.
The trace follows this pane across slots. Detach also closes the recording.
From a shell in the same project, `roost timings` summarises the newest file.
Use `roost timings .roost/perf-…jsonl` to select one explicitly. No host is
needed to read a recording.

The private, mode 0600 JSONL records elapsed microseconds, slot and local
item numbers, kinds, byte counts, visible range and offset, viewport size,
host round-trip and decoding time, new layout work, and draw through terminal
flush. Input time runs from the first input byte observed by the renderer
until the next frame is flushed. Bytes may be coalesced. Draw time covers
both panes in a split. These measures stop before the emulator displays pixels.
Inspect a message with **Ctrl-L** to see its provider identifiers.

Raw keys, message text, tool output and paths are excluded by default.
For sensitive projects, remember even timing and volume can be identifying.
`ROOST_TRACE_PATHS=1` opts into the first line of each reported file-change
item, up to 512 bytes. Codex puts the first changed path there. Other
adapters can put arbitrary text there. Shell reads are invisible to this
recorder. Review traces before sharing. The writer runs only during capture,
with a 1,024-record queue, a dropped-record count and a 16 MiB limit per file.
The files stay under `.roost/` until removed.

## Terminal controls

### Mouse

| Gesture | Action |
| --- | --- |
| Click the app or slot number | Open the conversation picker. Scroll and click a row to switch. Click **Tab attention** to filter or right-click to go back. |
| Click the underlined name or model | Prepare a rename or browse models. A draft already in progress is stashed. |
| Drag across text, then Ctrl-Y | Copy selected message bodies or prompt text. Headers and shortcuts stay out. Esc clears the selection. |
| Click a sender or right-click a message | Inspect details. Right-click again or click the bottom row to close. |
| Click message text | Select it for copy, read or fork. Click a tool heading to expand or collapse it. |
| Click inside a draft, reply or search field | Place the cursor, including on wrapped lines. Click beyond the text to move to the end of that row. |
| Wheel | Scroll the pane under the pointer. Keyboard focus stays put until you click. |
| Click the line above the draft | While reading history, return to live output. At the live end, open this slot's waiting request if present. |
| Click a bottom shortcut | Run the displayed action. A custom status line is display-only. |

Click and release on **Detach** to leave the host running. With unsent
drafts, the warning requires a keyboard **Ctrl-D** to discard them. Press
**F8** to use the terminal's native text selection and again to resume mouse
capture. Some terminals reserve right-click for their own menu.

### Keyboard

| Keys | Action |
| --- | --- |
| Ctrl-N, Ctrl-P, F10 | New draft, filter live slots, browse saved sessions |
| Tab, Shift-Tab, Ctrl-], `/go 42` | Next, previous in order, switch back, jump to slot |
| F6, F7 | Cycle columns, rows, single view. Change focus. Small windows fall back to one view |
| Page Up/Down, End | Scroll, return to live output |
| F5, F8, F9 | Fold tools, switch mouse capture for native selection, toggle rich text |
| Shift-arrows, Ctrl-W e | Extend selection, select the whole draft. Type or paste to replace it |
| Ctrl-Y | Copy selection, selected message, search result or latest reply |
| Enter, Ctrl-Q or Ctrl-Enter | Send or steer now, or queue a new turn |
| Shift-Enter, Option-Enter or Ctrl-O | Insert a line break. Ctrl-O works when the terminal reports modified Enter as ordinary Enter |
| Ctrl-S | Stash a draft. Send a different message or run a command to get the last draft back. Press on empty to restore it directly |
| Ctrl-K, Ctrl-W then h | Toggle timing capture, show help without a function key |
| Arrows | Move in a multiline draft or navigate a menu |
| Ctrl-A/E, Ctrl-U, Ctrl-R/T | Start/end, clear, recall older/newer local drafts |
| Ctrl-G, Ctrl-C, Ctrl-D | Open next waiting request, interrupt turn, detach |
| F1, Esc | Help, dismiss panel or cancel active helpers |

**Ctrl-G** opens a temporary reply field for the next waiting request.
Type the numbered command shown in the conversation. Sending it or pressing
**Esc** brings back the untouched message draft. **Ctrl-]** then takes you
back to the conversation you left. Press **Ctrl-G** with an empty reply
to cycle through requests. If another terminal answers first, the reply
stays in its own field until dismissed and cannot become a prompt.

Type `/name AGENT`, `/me NAME`, `/save`, `/restore`, `/resume THREAD_ID`, `/find TEXT`
or `/fork [TURN_ID]`. Answer requests by typing `/allow N`, `/deny N` or
`/answer N text`. Separate multiple answers with `|`. Only the first valid
answer to the current request is accepted across all views. Bracketed paste
fills a draft. Type approval commands directly. Use `//` to escape a leading
slash when typing a message.

A slot keeps up to 32 stashes per pane within 128 KiB. A full stash leaves
the current draft intact. If you recall a prompt while writing, sending that
prompt restores the interrupted draft first. A rejected command preserves
your text. The insertion cursor uses the terminal’s own shape.

The host holds up to eight queued prompts totalling 128 KiB per slot.
A failed or interrupted turn pauses pending work. Use `/dequeue` to resume
or `/unqueue` to clear waiting prompts. Queues and model overrides survive
detaching and end with the host. Catalog discovery reads up to 256 skills
and the first 128 models, within 128 KiB per list. Older running hosts need
a fresh host process for discovery and queues. Let active work finish and
save any thread IDs you need before stopping a host.

Unsent drafts, stashes and recall history belong to a terminal. Ctrl-D asks again if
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
| `open THREAD_ID`, `resume THREAD_ID` | Open and attach, or resume into a new slot without attaching |
| `recent [TITLE]`, `sessions [--all] [TITLE]` | Saved conversations here, or a page of JSON metadata |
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

The client uses Codex through a separate app-server process. The parent
workspace’s `just check` enforces the [Cargo dependency allowlist](../tests/boundaries.py)
for QAT, Roost and KKS Reader. All six QAT libraries have zero normal or
build dependencies. The checks include inactive targets, renamed packages,
optional features and explicit test-only exceptions.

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
