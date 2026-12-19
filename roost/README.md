# Roost

See [Architecture and maintenance](ARCHITECTURE.md) for module ownership,
dependency rules and daemon lifecycle. Run `just check-roost` from
the repository root to exercise the local release with isolated providers.

One local daemon can serve both Codex and Claude across projects.
Start a conversation, leave it running
and attach from one or more terminals. Each view keeps its own draft and scroll
position. The provider, speech tools and history reader are independently
[replaceable](plugins/README.md).

Run `gui/build` once to add the optional [graphical client and embeddable
view](gui/README.md). Use `roost gui` for a Mac window or `roost gui --web`
for the browser. Both attach to the same project host. The terminal and
headless host run independently of these assets.

In the terminal, press **:** at an empty prompt, **Ctrl+:** or **Ctrl-W c** to
[search actions and skills](COMMANDS.md) while keeping your draft in place.
Try `rename`, `model` or `resume`. Typed slash commands still work. Use
[custom keys and chords](KEYS.md) or [move and hide bar fields](APPEARANCE.md).
Press **Ctrl-K** twice around a slowdown, then run `roost timings` in the
same working directory.

[Touchstone](COMMANDS.md#touchstone) keeps an exact reference to a message
or passage. Start `roost --provider touchstone`. Touchstone writes messages
as dated Markdown in a private Git checkout and answers **Keep as Touchstone**
and **Touchstone history**. Roost only asks. Run
`roost --provider touchstone touchstone 1 path` for the directory.
Conversations driven directly on Codex or Claude keep no such history and
say so when asked.

## Before the first message

Use [context controls](CONTEXT.md) to choose a smaller starting prompt,
set your own instructions or select Claude tools. Defaults stay unchanged.

To prepare a Claude worker while composing a new message, start the host
with `ROOST_CLAUDE_WARM=1 roost --provider claude`. Keep that environment
on reconnect. Set 0 (the default) to wait for the first prompt or 1–8 to
bound unused prepared workers. This does not cap active conversations.
A warm worker may run project hooks. Browsing saved conversations leaves
them cold. Model and command discovery can use a separate short-lived
process with hooks disabled.

Use [Subagents and background tasks](COMMANDS.md#background-work) to
inspect a provider's report without sending a message.

## Try it locally

From this directory, build the standalone release with the default Cargo
target. The release uses only local Rust crates. The optional Mac voice
helpers need the Swift toolchain.

```sh
mkdir -p target
cargo build --release --locked --offline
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

For [native Touchstone sessions](../touchstone/tools/README.md#from-roost),
run `roost --provider touchstone`. Use `/model` to choose a model from the
installed Codex and Claude Code catalogs. Touchstone uses `cdx` by default.
Choose a different executable with `codex_command` in `~/.touchstone/settings.json`
or set `TOUCHSTONE_CODEX` for an individual launch.
Touchstone owns the session files and tools. Its Shell executes directly
with your account permissions. Start it only in trusted projects.
For a source build, also run `cargo build --release --offline --locked -p touchstone-tools`
in `../touchstone`. Roost discovers the sibling release binary automatically.

Change to the project where the provider should work. Run `"$roost"` to type
interactively. To start headless and join later, use the same directory.

```sh
slot=$("$roost" ask 'Read the README and summarise this project. Make no edits.')
"$roost" list
"$roost" attach "$slot"
```

By default the host launches `cdx app-server` on stdio. Set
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

From a writable Codex or Claude conversation open **Commands** with
**Ctrl-W c**. Choose **New Claude session** or **New Codex session**.
**Enter** opens it in this pane and **Ctrl-O** opens it alongside.
Choose the **in another directory** variant and paste an absolute path
to work in a different project. The focused project determines where
terminal actions run. The [GUI](gui/README.md) labels the launch project
separately.

**Device sessions** in Commands or **Ctrl-P**, then **Ctrl-G**, shows
registered live Roost slots across projects and providers. Filter by name,
provider, title, state, thread ID or directory. The GUI has **Sessions →
Device**. The local host keeps working when you switch. Terminal drafts
belong to their pane and host generation. A pane can hold unsent drafts
from up to 32 inactive hosts. Closing a host leaves its visible drafts
in that terminal. Copy them before leaving the disconnected view.

Press **Ctrl-W l** or type `/resume` for live and saved conversations.
Roost reads up to 30 saved results per connected provider in the current
project and a snapshot of registered live conversations. **Ctrl-L** connects
the other provider if needed. Browsing alone never starts a worker per result.
Check the destination before opening a saved session. Claude uses the chosen
host directory. Codex can report a different project on resume.

- **Ctrl-P** lists live slots. **Ctrl-F** there opens the combined browser.
- **Tab** switches between this directory and all projects. In all projects,
  **Ctrl-T** filters by the selected directory. Repeat to clear the filter.
  Type to filter by title, preview, path, source or ID. **Ctrl-F** or
  **Search titles** asks the provider to search beyond this page.
  Claude searches sampled titles and previews. **Ctrl-N** goes to older
  results, **Ctrl-B** to newer ones and **Ctrl-R** to the latest.
- **Enter** opens a row. **Ctrl-O** opens it beside your current conversation
  in the terminal. **Ctrl-W f** changes focus. Each pane keeps its drafts.
  A live ID reuses the slot. Opening it twice shows the same conversation.
- For a known ID use `roost open THREAD_ID`, `/resume ID` or **Open ID**.

Codex lists non-archived CLI, VS Code, app-server and exec sessions in
this Codex home. Finish the turn in another client before moving here.
Roost cannot take over a separate process's running turn. Live badges
reflect the last snapshot. Keep one writer per conversation.

[Claude Code](plugins/README.md#claude-code) discovery reads local metadata.
Selecting an ID prepares the slot. The first send resumes it in the host's
working directory. Earlier turns stay in Claude. Workers remain running
by default, including after detach. Ordinary `roost stop` refuses reported
background work. A forced stop can end that work.

### From a shell

`roost browse claude` and `roost browse codex` select the provider on entry.
`roost device` lists registered live hosts and slots as JSON. Use
`roost --provider claude list --json`, `roost --provider codex attach 1` or
`roost --provider claude stop` to address a particular host in this directory.
The first host still owns the default socket. Explicit selection reuses
an existing provider or starts a runtime for launch commands.
Use `roost new` to create an empty slot without submitting a prompt.

The first built-in runtime starts a daemon in the private device directory.
The daemon exits after its last runtime closes. A stop addresses the selected
runtime. Existing standalone hosts remain available. Custom providers, demos,
observers, disabled device discovery and very long socket paths can still use
standalone processes. Set `ROOST_IDENTITY` consistently for an execution
identity. Mismatched launch profiles are refused on managed connections.
See [session ownership](ARCHITECTURE.md#session-ownership) for the limits.

Discovery reads up to 256 private registration files under
`$HOME/.roost/devices` and requests current rosters only on demand.
The files identify provider and socket. They contain no messages.
Set `ROOST_DEVICE_DIR` to a private absolute directory for an isolated
group, or to an empty string to disable discovery. Hosts launched before
registration was available, observers, demos and third-party plugins can
be absent from this list.
A slow host, an unreachable Unix socket or the two-second or 2 MiB
listing bounds can leave entries out. A writable GUI launch URL can
access other registered sessions. Keep it private.

## Keep track of who you’re talking to

Type `/name Han Solo` in a conversation and `/me Sam` in the terminal.
Replies say **Han Solo**, your messages say **Sam**, and **Message Han Solo**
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

The tool calls of one turn start as one line with the agent, the time and
what ran, such as `▸ agent  23:58  4 tools · 3 Bash, 1 Read`. Failed,
declined, unanswered and running calls stay visible in that line. A
subagent's calls get their own line under its name. Click the line, or
select it and press **F5**, to list the calls. Open a call to see its
command, fields, patch, output and state together. A long result shows
its first forty and last twenty lines with a count of what lies between.
A structured result reads as named values. **Ctrl-W k** and **Ctrl-W j**
move between tool rows and **Esc** leaves them. The arrow keys with Option
stay with the draft. Bind `tool-previous` and `tool-next` to other keys
with `/keys` if preferred ([Keys](KEYS.md)). **Ctrl-L** shows the selected call's
identifiers, every stored section, the whole result, the original
arguments, the result as the provider returned it and whatever else the
provider reported about the call. **Ctrl-Y** copies the
record. `roost get N CALL_ID TURN_ID` reads a Codex call back from the
provider's own history when the record was cut. While following output, a long result opens at its beginning.
**End** resumes following. With no tool row selected, **F5** sets all tools
in the pane to the same state and resets individual choices. Set
`ROOST_TOOLS=open` to start expanded.

### Reading formatted messages and tool results

**F9** switches between formatted output and source. Editing, searching
and copying keep the original text. Completed code fences show a language
label, syntax colours for known languages and a left edge on wrapped lines.
A long message that a backend keeps in a file is read in 64 KiB pages. A
fence that crosses a page end is one block, coloured as one, and a fence
such a message never closes stays open to its end. Jumping far into a
very long one shows plain text first and formats it once the text before
it has been read, about 1.4 s for each GiB of prose.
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

The [bottom row](APPEARANCE.md) shows the provider, folder and usage.
An empty prompt offers **?** for Help and **:** for Commands. A
[status helper](plugins/README.md#status-line) can take priority there.

## Speak and listen

Press **Ctrl-W**, release it, then press **d**. Speak when the microphone
is ready. Both bundled helpers can update the draft as you speak. Edit
the words as they arrive. Once you edit recognised text, Roost keeps your
version and appends new speech. Check the join if recognition changes the
word count. **Enter** finishes dictation and sends the final text. **Ctrl-Q**
finishes and queues it. These follow your Send and Queue bindings.
Repeat **Ctrl-W d** to finish and review the draft instead. **Esc** cancels
and removes untouched provisional speech. Editing after Send, switching
slots before the result arrives or a transcription failure keeps the draft
unsent. Dictation cannot approve a request.
At 4½ minutes the client asks for final words, with a hard stop at five minutes.

**Ctrl-W r** reads a drag selection (including an unsent draft), a selected
message, a search result or the latest reply. Repeat to stop. **Ctrl-W a**
toggles automatic reading for new replies in this view and slot. It skips
busy audio and active history results. F2, F3 and F4 also work for reading,
dictation and automatic reading respectively.

Type `/voice` to choose reading and dictation in this pane. Checkmarks show
the current routes. Use `/voice status` to see them without opening the picker.
Search for `:voicecore dictation` from an empty draft. Press **Enter** on
**shared** only if the service may receive and log audio.
The **private** route requires an explicit acknowledgement from the server.
Use a launch flag before `attach` to choose a route on entry. A new split inherits the setting. Change one direction
with `/voice read local`, `/voice read voicecore`, `/voice mic local`,
`/voice mic private` or `/voice mic shared confirm`. Selecting a route applies it
immediately. Capture starts only when you begin dictation.

| Inside Roost | Launch flag | Read aloud | Dictation |
| --- | --- | --- | --- |
| `/voice local` | Default | macOS say | On-device |
| `/voice voicecore` | `--voicecore` | VoiceCore | On-device |
| `/voice shared confirm` | `--voicecore-shared` | VoiceCore | Shared VoiceCore listener |
| `/voice private` | `--voicecore-private` | VoiceCore | Requires explicit private acknowledgement |

VoiceCore sends text to the speech service when reading, including automatic
reading. Moving from local speech to VoiceCore turns off automatic reading
for all slots in this pane. Shared dictation may be journalled or observed,
even on a private network. Private applies only to recognition. A failed
private handshake stops before microphone access and never retries as shared.

On-device recognition requires `roost-dictate` beside the executable and
an available local language. Set `ROOST_LOCALE=en_AU` to request a locale.
macOS can ask for microphone permission. On macOS 26, the helper uses an
installed local speech model. Older systems can also ask for speech recognition permission.
Explicit `ROOST_TTS`, `ROOST_STT` and `ROOST_COPY` settings take precedence.
See [VoiceCore setup](plugins/README.md#voicecore-on-macos) and the
[helper contracts](plugins/README.md#voice-and-clipboard).

## Find an earlier idea

**Ctrl-F** previews case-sensitive literal matches as you type. **Tab** cycles
through all messages, user, assistant, tools and open tabs on this host.
**Ctrl-P** goes straight to tab search. **Esc** cancels without moving the
reading position or changing the draft. **Enter** accepts the preview.
Up/down or **p/n** moves between results. **Enter** locates a recent message or requests the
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
| Click an underlined name, model or effort | Open the corresponding picker over the current draft. |
| Click a URL or file path | Copy it or open it in the system default app. Dragging still selects text. |
| Drag across text, then Ctrl-Y | Copy selected message bodies or prompt text. Headers and shortcuts stay out. Esc clears the selection. |
| Click a sender or right-click a message | Inspect details. Right-click again or click the bottom row to close. |
| Click message text | Select it for copy, read or fork. Click a tool heading to expand or collapse it. |
| Click inside a draft, reply or search field | Place the cursor, including on wrapped lines. Click beyond the text to move to the end of that row. |
| Wheel | Scroll the pane under the pointer. Keyboard focus stays put until you click. |
| Click the line above the draft | While reading history, return to live output. At the live end, open this slot's waiting request if present. |
| Click a bottom shortcut | Run the displayed action. A custom status line is display-only. |

Links can be HTTP(S), local `file://` URLs, absolute paths or paths relative
to the conversation project. Quote paths containing spaces or use Markdown
links or inline code. `ROOST_OPEN` names an optional executable that takes one
literal argument. Set it to an empty value to disable opening.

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
| Ctrl-W k/j | Previous or next tool row. F5 opens or closes the selected one |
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

Each pane keeps its own draft stack. If you recall a prompt while writing, sending that
prompt restores the interrupted draft first. A rejected command preserves
your text. The insertion cursor uses the terminal’s own shape.

Touchstone accepts queued prompts without a count or byte cutoff.
Other providers retain the eight-prompt, 128 KiB queue per slot.
A failed or interrupted turn pauses pending work. Use `/dequeue` to resume
or `/unqueue` to clear waiting prompts. Queues and model overrides survive
detaching and end with the host. Touchstone follows Codex model catalogue pages and reads the Claude model list.

Click the model in the header, use **Ctrl-W** then **c** → **Choose model**
or type `/model`. Claude Code supplies the choices. Before a first turn,
Roost asks a short-lived Claude process with session persistence disabled.
Choosing a model keeps the draft intact. Roost waits for Claude to confirm
the change before sending the next message. A refusal holds back that message.

A fresh terminal can also switch an existing worker on an older Claude
host with native controls. Choosing before the first message requires an
updated host. Let active work finish before retiring an old host.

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
| `recent [TITLE]`, `sessions [--all] [--cursor TOKEN] [TITLE]` | Saved conversations here, or a page of JSON metadata |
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

## Native requests

Use `/protocol thread/read` inside a Codex conversation or
`/protocol get_context_usage` in a Claude conversation. Filter by method,
field or type. Use **Esc** to go back. Methods labelled `/call` have a direct
request path. Type `/call thread/read` or `/call get_context_usage` to try
one. A private, scrollable result opens in this terminal. Use Page Up,
Page Down or the wheel and **Esc**. The preview stops at 32 KiB.

The same catalogue works offline. Each JSONL row carries its capability-map
ID, pinned version, direction, exposure, parameter and reply names, and field
lists. `outbound` describes client requests on the wire. `callRoute` records
the subset exposed as direct calls. The host owns initialization, and the
Claude adapter owns interruption. A particular connection may lack a
listed method due to its version, account, permissions or feature flags.

```sh
roost protocol codex thread/read
roost protocol claude usage
roost capabilities
roost call 1 thread/read '{"includeTurns":false}'
roost call 0 thread/list '{"limit":5}'
```

Run calls in the directory of a running host. Use `0` for Codex host
requests and an existing slot for conversation calls. Roost supplies
a declared top-level `threadId` from that slot and refuses conflicting
values. **A slot is not a sandbox.** A native method can act on other
resources, run commands, change settings, or reference a path or another
session in its arguments. Use normal Roost commands for lifecycle actions
such as resuming and forking so the host can track their state.

For [Claude Code](plugins/README.md#claude-code), keep a worker open and try
`roost call 1 list_models` or `roost call 1 get_session_cost`.
A control call never wakes a released Claude process. Lyx observers are
read-only. New clients need a new host for native calls. Check
`roost capabilities` for `control` and restart only when idle.

Use `-` in place of JSON to read parameters from stdin. Typed native
commands with pasted content are refused in the terminal. Call results
go only to the requesting client. Provider events and effects of the
call can still be visible to every connected client. Parameters are
limited to 128 KiB, results to 1 MiB. The host waits up to 12 seconds.
Stopping the wait, timing out or exceeding the reply budget leaves the
outcome uncertain. Check provider state before repeating a mutation.

See [the portable Rust libraries](harness/README.md) and
[provider extensions](plugins/README.md#native-controls-and-approvals).

## Limits and verification

The client uses Codex through a separate app-server process. The parent
workspace’s `just check` enforces the [Cargo dependency allowlist](../tests/boundaries.py)
for QAT, Roost and KKS Reader. All six QAT libraries have zero normal or
build dependencies. The checks include inactive targets, renamed packages,
optional features and explicit test-only exceptions.

- Local Unix sockets. Hosts accept 64 connections, including
  transient commands. Each visible pane occupies a connection. The second
  pane stays connected when hidden. The 128-slot ceiling applies only to other providers.
- A conversation holds its newest 512 items and 256 KiB of display text
  in memory. With Codex, or when following another program's record,
  older items leave the display. Any other conversation writes them to a
  private file beside the host's socket and loses none: the terminal
  view, search, Keep and `export` reach every item, while `show`,
  `events` and the graphical view give the newest items under a line
  that counts the earlier ones. The file is removed when the host stops.
  Assistant and tool items sent as text clip at 32 KiB. Text that is still streaming past that
  limit shows its newest 32 KiB under a line that says so, until the
  complete item replaces it. [Text kept in a
  file](plugins/README.md#text-kept-in-a-file) is read from the file and
  never clipped. The prompt preview and single-message lookup show up to
  128 KiB. Touchstone records full messages in Git. A view recalls the most
  recent prompt plus older ones that fit within 32 entries and 128 KiB.
- Local frames use a four-byte length. An incomplete provider line
  disconnects that provider. Restart the
  host if disconnected. JSONL export also limits each record to 16 MiB.
  Streaming search over stdin or a history adapter avoids both record limits.
  Queries cap at 4096 bytes.
- One pending question or approval per slot. Unsupported requests and secret
  questions receive errors. Two attached views can both send or interrupt.
- [Checks, measurements and remaining risks](research/README.md) cover the
  release, private terminals, a real app server with scripted responses,
  external adapters and large-record search.
