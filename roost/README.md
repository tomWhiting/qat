# Roost

**Trying Roost without an account?** Download the [portable preview](https://github.com/tomWhiting/qat/releases/tag/roost-v0.1.0).
Follow the [Linux](#share-the-terminal-on-linux) or [Apple Silicon](#share-the-terminal-on-an-apple-silicon-mac) instructions.
The trial uses scripted replies and real local Markdown notes. The provider
commands below are for a separate live session.

See [Architecture and maintenance](ARCHITECTURE.md) for module ownership,
dependency rules and daemon lifecycle. Run `just check-roost` from
the repository root to exercise the local release with isolated providers.

Run `roost` in a project. Type a few letters and press **Enter** or click
to start Claude, Codex or Longhand. Browse saved sessions for any of the
three. **Esc** leaves a fresh project untouched.

To go straight to a conversation, run `roost longhand`, `roost codex` or
`roost claude`. Roost starts or rejoins that provider in this project.

With one running host, Roost rejoins it directly. With several, the picker
also lists live conversations in this project. From a conversation, use
**:** on an empty prompt to start another.

One local daemon can serve multiple projects. Start a conversation, leave it running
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

[Longhand](COMMANDS.md#touchstone) keeps an exact reference to a message
or passage. Choose **New Longhand session**. Longhand writes messages
as dated Markdown in a private Git checkout and answers **Keep as Touchstone**
and **Touchstone history**. Roost only asks. Run
`roost longhand 1 path` for the directory.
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

## Share the terminal on Linux

Send **`Roost-Linux.tar.gz`**. One download covers x86-64 and ARM64. In a
terminal in the download directory:

```sh
tar -xzf Roost-Linux.tar.gz
cd Roost-Linux
./try-roost
```

Type `/note`, press Enter, write a line and click **Save**. After “Saved”,
press Esc, then Space and `n` on an empty draft to find it again. Type
`/longhand path` in chat to find the current Markdown checkout. Use Ctrl-D
on an empty chat line to leave. The example replies are scripted; edits
are real. No account, network, compiler or installer needed. Git is required
for notes. This is a separate home, not a sandbox.

- `./try-roost --paths` prints the absolute executable and trial paths, plus
  the welcome conversation's Markdown directory after first use. The trial
  uses `$XDG_DATA_HOME/roost-tryout` when absolute, otherwise
  `~/.local/share/roost-tryout`. Move the extracted folder after quitting,
  not the conversation checkout. Share only the original archive.
- `./try-roost --check` checks the executables and Git without starting a
  host. `./try-roost --demo` runs a session simulator without Git.
- See [the included guide](portable/Linux.txt) for optional clipboard
  programs and running a live provider with a separate login.

To **build** from `qat/roost` on macOS or Linux with Rust installed:

```sh
rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl
python3 -IB portable/build.py --linux
# Run on Linux with Git and Python 3.11+:
python3 -IB tests/portable.py target/portable/Roost-Linux.tar.gz
```

The packager uses Rust's bundled linker and checks the ELF machine,
interpreter and shared-library requirements before writing the archive.
The test drives the extracted launcher in a clean pseudoterminal, with
spaces in the paths, then relocates it and revises the original note.

## Share the terminal on an Apple Silicon Mac

From `qat/roost` on macOS with the Rust Apple Silicon target, run:

```sh
python3 -IB portable/build.py
python3 -IB tests/portable.py target/portable/Roost-Mac-arm64.zip
```

Share only `target/portable/Roost-Mac-arm64.zip`. It contains the two Rust
executables, an offline example, a Finder launcher and a short guide. The
build overrides local native CPU tuning for an M1 baseline and checks for
non-system libraries and local paths. It does not include the GUI, voice
helpers, external model clients, user settings or session checkouts. The
executables have local signatures, not Developer ID signing or notarization.
A Mac can block a downloaded build. Do not disable Gatekeeper.

After extraction, **Try Roost.command** opens a scripted conversation with
real editing and Git notes in `~/Library/Application Support/Roost Tryout/`.
Use one trial window at a time. The launcher starts from an empty environment
with a separate home and device discovery off. This is not a sandbox. Without
Git it offers only the terminal simulator. Live use is separate and requires
an independently configured provider. See `Read me.txt` in the ZIP.

The test uses macOS `ditto`, launches the extracted command in a private
terminal, moves the folder after closing it and checks that a saved note can
be revised. It also simulates missing Git. It does not test Finder quarantine,
older operating systems, a second physical machine or live authentication.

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

For [native Longhand sessions](../touchstone/tools/README.md#from-roost),
run `roost` and choose **New Longhand session**. Use `/model` to choose a model from the
installed Codex and Claude Code catalogs or a [configured Responses model](../touchstone/tools/README.md#direct-responses-on-macos) on macOS.
For direct Responses, run `roost login` once to sign in, then choose a Responses
model in `/model`. Signing in alone doesn't change a conversation's model.
Longhand uses `cdx` by default.
Choose a different executable with `codex_command` in `~/.touchstone/settings.json`
or set `TOUCHSTONE_CODEX` for an individual launch.
Longhand owns the session files and tools. Its Shell executes directly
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

Headless commands that need a new host default to `cdx app-server` on stdio. Set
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

From a writable built-in conversation open **Commands** with
**Ctrl-W c**. Choose **New Claude session**, **New Codex session** or
**New Longhand session**.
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

Run `roost browse longhand` in the original project. Search by ID or
the latest user message. Opening a saved conversation displays the pinned
messages from Git before you send anything. Reopening a live one rejoins
its slot. No assignment is repeated. See [Longhand](COMMANDS.md#touchstone).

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

## Terminal layout

Start `roost` normally. The [header](APPEARANCE.md) shows the slot state and
running tool purpose even when you scroll back. Tool rows put the reason
before the tool name. Drag over text to see **Copy** and **Read**.
Attaching another view of the same slot keeps its draft and open calls separate.

In wide panes, `seen` measures time since this view first saw the
active slot, not when the provider started. `update` measures time since a
change in its transcript revision. Times are sampled when the view paints,
with one wake after 30 seconds without a change. `quiet` does not mean the
provider has stalled. No heartbeat requests are sent.

Use `/away` before leaving and again when back. With an
unsent draft, use **Ctrl-W c → Start or finish away summary** instead.
This compares two snapshots of the same host's slots, once per changed
slot: finished replies, new requests, failures, paused queues and other
updates to ready conversations. It cannot count intermediate turns, infer
build outcomes, or follow you across a detach. **Ctrl-P** opens the slots.

Drag over a passage, then **Ctrl-W g** to keep it. **Ctrl-W v** browses
[Touchstones](COMMANDS.md#touchstone) when the backend supports references.
In Longhand, highlight text and type `/comment Why this number?` to save a
Markdown note with the passage without starting a turn. To come back, type
`/comments number` or choose **Search comments** from `:`. If you still have
the exact selection, `/comments` alone lists comments on it. **Enter** reads
the result, **e** edits the current file. Click **Save** or press
**Shift-Tab** then **s**. [Editing a
comment](COMMANDS.md#editing-a-comment) never changes the original binding.

In either layout, **Ctrl-W b** opens the latest completed or failed tool
call, including one inside a folded group. Repeat to step backwards in
conversation order from the selection. **Esc** clears the selection;
**End** follows live output. This reads loaded records only. It never
resubmits a command. Use **Ctrl-F** to search beyond the loaded window.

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
marks a slot read at the live end. When you scroll back or open a tool group
that fills the pane, **Reading history** keeps your place. **↓ New output**
means the conversation has changed. Press **End** or click the line above
the draft to follow again. Sending or queueing a message also returns to live
output. Messages and tool descriptions wrap at word boundaries when they fit.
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
Older hosts can send a command as plain text. Roost groups adjacent
commands with item IDs in the same known turn and labels them **Shell**.
The heading can omit a simple shell wrapper. **Ctrl-L** retains the
original command. Plain text supplies no separate child identity.
Tool reasons use the normal foreground. Follow and Bind show the references
and ordered results instead of the JSON envelope. Use **Ctrl-L** for the
original record. A structured result reads as named values. **Ctrl-W k** and **Ctrl-W j**
move between tool rows and **Esc** leaves them. The arrow keys with Option
stay with the draft. Bind `tool-previous` and `tool-next` to other keys
with `/keys` if preferred ([Keys](KEYS.md)). **Ctrl-L** shows the selected call's
identifiers, every stored section, the whole result, the original
arguments, the result as the provider returned it and whatever else the
provider reported about the call. **Ctrl-Y** copies the
record. `roost get N CALL_ID TURN_ID` reads a Codex call back from the
provider's own history when the record was cut. While following output, a long result opens at its beginning.
**End** resumes following. With no tool row selected, **F5** opens or closes
the groups without changing which calls are open inside them. Click a call
or select it and press **F5** to toggle just its details. A standalone call
opens directly. Set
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

Click **Dictate** below the draft or press **Ctrl-W**, release it, then
press **d**. Speak when you see **Listening**. With VoiceCore,
**Audio arriving** means the microphone has picked up sound and sent audio.
**Live text** means words are arriving in the draft. You can edit
them while you speak. Once you edit recognised text, Roost keeps your
version and appends new speech. Check the join if recognition changes the
word count. **Enter** finishes dictation and sends the final text. **Ctrl-Q**
finishes and queues it. These follow your Send and Queue bindings.
Click **Finish** or repeat **Ctrl-W d** to review without sending. **Esc** cancels
and removes untouched provisional speech. Editing after Send, switching
slots before the result arrives or a transcription failure keeps the draft
unsent. Dictation cannot approve a request.
At 4½ minutes the client asks for final words, with a hard stop at five minutes.

**Ctrl-W r** reads a drag selection (including an unsent draft), a selected
message, a search result or the latest reply. Repeat to stop. **Ctrl-W a**
toggles automatic reading for new replies in this view and slot. It skips
busy audio and active history results. F2, F3 and F4 also work for reading,
dictation and automatic reading respectively.

**Ctrl-Y** and **F2** use the same highlighted text. Start dragging in a
message, its left margin or its speaker heading and finish in another
message. Headings and folded tools stay out. A click on the heading still
opens details. A page cut inside a
long word does not add a line break. Scrolling keeps up to four extra file
pages for a drag, in addition to the visible pages and chosen message. If
part of a selection is unavailable, select again rather than copying or
reading only the surviving fragments.

With no voice flag, Roost starts with local reading and dictation unless
[the companion settings](plugins/README.md#voicecore-on-macos) select
private or explicitly confirmed shared dictation. No audio is sent at startup.

Run `roost voice mic-check` to diagnose the configured input route without
recording or testing playback. For a pane-specific VoiceCore override, use
`--private` or `--shared` to match that pane. See [voice checks](plugins/README.md#voicecore-on-macos).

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
| `/voice local` | Unconfigured default | macOS say | On-device |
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
can be edited after opening its full text. With Longhand, the new slot
has its own Git history. Earlier message commits keep their IDs. No text from
the replaced turn or later turns goes into the new model request. **Ctrl-P**
switches back to the original. This requires a host and worker with `timeline`
support. Direct Codex sessions use Codex turn boundaries,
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

During a Longhand turn, **Enter** queues the message for the next turn
instead of interrupting the current one. The count above the draft shows
what is waiting. Providers that support steering still steer on **Enter**.
Longhand accepts queued prompts without a count or byte cutoff.
Other providers retain the eight-prompt, 128 KiB queue per slot.
A failed or interrupted turn pauses pending work. Use `/dequeue` to resume
or `/unqueue` to clear waiting prompts. Queues and model overrides survive
detaching and end with the host. Longhand follows Codex model catalogue pages and reads the Claude model list.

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
| `events 1 --roster` | Watch one host's slot titles, states, thread IDs and ready revisions. Requires an existing slot. Emits a changed summary without transcript bodies. |
| `reply 3 deny 12`, `reply 3 -`, `interrupt 3` | Answer a numbered request inline or via stdin (up to 128 KiB), or interrupt the turn |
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
  128 KiB. Longhand records full messages in Git. A view recalls the most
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

## Verifying a portable release

For a `roost-v*` tag, build both archives before tagging. From
`roost/target/portable`, run `shasum -a 256 Roost-Linux.tar.gz Roost-Mac-arm64.zip`
and record the two lines in `roost/portable/SHA256SUMS` in the release commit.
Publish the exact archives and that file together. The [tag check](../.github/workflows/roost-preview.yml)
allows a short delay for publication, then downloads the public Linux archive
on x86-64 and ARM64. It checks the bytes against the tagged manifest **before**
launching the offline trial. If publication takes longer, rerun the check.
The Mac zip needs a local run of the portable test before publishing.
