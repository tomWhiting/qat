# Roost adapters

Each setting names one trusted executable. Use an absolute path and a wrapper
script for arguments. Roost invokes the executable directly in the project
directory. Helpers inherit your environment and can see the text sent to them.
Choose them accordingly. The examples use Python 3.11+, the shell or Swift.
None is required to run the native Codex client.

## Optional Rust adapters

From the Roost package directory, build the optional executables. Each uses
only the standard library and the local Lodestone JSON reader.

```sh
cargo build --release --locked --offline -p roost -p roost-plugins
bin="$PWD/target/release"
```

### Lyx

Run the following from a directory set aside for these views, with the
release executables together and `roost` on PATH. Substitute local agent names.

```sh
roost lyx reviewer --headless
roost lyx writer --headless
roost list
roost attach 1
# From another terminal in the same directory
roost gui 1
```

The adapter reads the latest local announcement in
`$LYX_HOME/sessions` (default `~/.lyx/sessions`) and pins the agent and
session ID. It prefers the Lyx Codex or Claude stream and otherwise uses
the announcement's local JSONL transcript. Only use a trusted Lyx home.
A repeated open shares the slot. If Lyx publishes a different session,
the old view ends with its messages intact. Run the command again to open
the new ID. Replacement or detectable truncation of a record also ends
the view. To reopen a stopped view of the same ID, restart the observer host.

**Following** means watching the file, even if the agent is offline. One
reader checks all open records, draining available data in 256 KiB slices.
It waits up to one second between checks when quiet. Startup reads the last
2 MiB plus a boundary byte and, for a transcript, up to 64 KiB to identify
a Codex rollout. Only complete lines count. Malformed JSON is ignored,
lines over 1 MiB are skipped with a notice, and ordinary Roost retention
applies (512 entries or 256 KiB of text per slot). Search and export
cover the retained view. This is unsuitable for archival recovery.

Codex streams show completed user and assistant messages, commands and
tool names. Raw rollouts use message events. Claude streams and transcripts
show top-level text and tool names. Reasoning, tool results and token deltas
are omitted. Timestamps use Codex event times when available and otherwise
show observation time. The host refuses sends, queues, approvals and
interrupts. Lyx inbox delivery addresses an agent across sessions, so it
cannot guarantee delivery to the conversation shown here.

### Claude Code

Run `roost browse claude` to start or join the native Claude host in
this directory. The release needs `roost-claude` beside `roost`. You can
also start with `ROOST_PROVIDER="$bin/roost-claude" roost`. Other terminals
and `roost gui` can join. An existing Codex host stays in place. Use
`roost --provider claude capabilities` to address the Claude host directly.
In Commands choose **New Claude session** without leaving the terminal.

Browse local Claude records under `$CLAUDE_CONFIG_DIR/projects` or
`~/.claude/projects`. The adapter samples the first and last 64 KiB of
each candidate, with up to 256 candidates per page request. Large lines,
unusual paths or missing metadata can hide a record. Follow the next
cursor even after an empty page. Browsing leaves workers alone. Selecting
a saved ID or using `roost open SESSION_ID` prepares a slot. The first
send resumes that ID in the host's working directory. Old turns stay
with Claude. Use a history reader for earlier content.

The adapter launches `ROOST_CLAUDE` or `claude` directly. Each active
slot keeps its process by default, even after a reply, a switch or a
detach. This uses memory while the CLI is running. A later send resumes
by ID if that process exited. Roost queues new turns and never retries
a prompt after a broken connection. Interrupting a turn requests
cancellation, closes input and reaps the worker. Normal host shutdown refuses
reported background activity. A forced stop ends the workers. Even an
ordinary stop can end work Claude has yet to report.

To opt into expiry, set `ROOST_CLAUDE_IDLE_SECS` before host startup. Zero
releases a worker as soon as it qualifies. Active turns, including those
awaiting permission, and pending control calls keep the worker open.
Task activity or an uncertain background report suspends expiry until
Claude reports an empty background list for that session. Older CLIs may
omit this signal. Leave expiry unset if tasks could go unreported or
be reported late.

The CLI's own login, settings, permissions and billing apply. This path
does not start a Lyx identity, supply its inbox or attach to an existing
Lyx session. Keep a single writer per conversation. Text blocks, tool
calls, text results and usage are shown. Nested streams stay out of the
main answer. Steering and forks remain unavailable.

#### Startup and reuse

Every Claude process answers `initialize` and `get_settings` before it
receives a prompt. A send that arrives first waits for both, then for each
requested setting, and is written once. Startup has 60 seconds by default.
Set `ROOST_CLAUDE_INIT_SECS` from 1 to 600 to change that. A refused, ended
or late start reports `Claude startup failed · message not sent` with the
reason. Interrupting a waiting send ends that process only. Other
conversations continue. A reply from a replaced process is discarded.

Warming is off by default. Set `ROOST_CLAUDE_WARM` from 1 to 8 to allow that
many unused processes at once. The greeting then includes `prepare`. Only
that request starts a conversation's process ahead of a prompt. It returns
the listing once the process is usable, and the first prompt goes to that
same process. An unused process ends after the idle interval, or five
minutes when none is set, and whenever a newer `prepare` needs its place.
A process in which Claude reports running work is never given up for
another, is not released when idle and does not count against the
allowance. A prompt or `prepare` for a different conversation in its slot
is refused. Warming starts Claude in the project, so its session hooks can
run. A listing and browsing saved sessions never start a conversation's
process.

```jsonl
{"op":"prepare","slot":2,"run":"c7","thread":""}
{"event":"control","run":"c7","result":{"stage":"handshake","commands":[],"models":[],"settings":{"model":"sonnet","permission":"default"}}}
```

A conversation's model, effort and permission mode are kept with its slot.
A replacement process restores them as soon as it starts, before a prompt,
a `configure` or a listing is answered. A later choice therefore replaces
the kept one. If Claude will not take a kept setting back, each send fails
with `Claude model NAME was not restored · … · message not sent` until
that setting is chosen again.

#### Discovery

`models`, `skills` and `catalog` return one listing. It is held for the
project, configuration directory and login the adapter was started with.
The first request starts a private process with `--no-session-persistence`.
It never receives a prompt and ends once it has answered. Later requests
are served from memory. Pass `"refresh":true` to ask a new private process.

A request naming a slot with a running process for that `thread` is
answered from what that process has reported: its handshake, its turns and
its later changes. Those reports never reach another conversation. Any
other request gets the latest handshake, with `stage` `handshake`. Processes
that gave the same handshake share one copy.

| Field | Contents |
|---|---|
| `stage` | `handshake` until a turn has reported its own lists, then `turn`. |
| `commands` | `name`, `description`, `argumentHint`, `aliases` and `source` such as `project`, `user`, `plugin` or `builtin`. After a turn, `kind` is `skill` or `command`. |
| `agents` | Definitions with `name`, `description` and `model`. Running work is under `tasks`. |
| `models` | Claude's choices unchanged, including `supportedEffortLevels`. |
| `servers`, `plugins` | MCP server `name` and `status`, plugin `name` and `source`. Known after a turn. Paths are omitted. |
| `modes`, `permissions`, `unavailable` | See [permission modes](#permission-modes). |
| `settings` | The confirmed `model`, `resolved` model ID, `effort` and `permission`. |

Claude names terminal-only commands with the first turn. From then on they
carry `"interactiveOnly":true` and a reason, and a send naming one is
refused. Before that turn Claude answers such a command itself.

The adapter also looks in `.claude` and `.agents` in the project and in
`$CLAUDE_CONFIG_DIR` or `~/.claude` for skills, commands and agents. An
entry Claude did not report is listed with `"enabled":false`, its `source`,
`location` and a reason. It cannot be run by name. The scan reads names
only, up to 128 entries per directory and 2 KiB per file.

When a conversation's set of runnable commands changes, its next active
run emits `skills_changed`. A send with `"command":"name"` runs `/name`
with the text as its arguments. A name that conversation's process has not
reported is refused before Claude sees the prompt.

#### Model and effort

A send may carry `model`, `effort` and `permission`. Each is applied in
that order and confirmed before the prompt is written. The model uses
`set_model`. Effort uses `apply_flag_settings` for this process only and
is read back with `get_settings`, since Claude drops an unsupported level
without an error. `default` returns to the model's own level. Saved user
settings are never written. A refusal names the setting, ends that run with
`message not sent` and leaves the process usable.

```jsonl
{"op":"send","slot":1,"run":"r9","thread":"session-5","text":"Go on","model":"sonnet","effort":"low"}
{"run":"r9","event":"settings","model":"sonnet","resolved":"claude-sonnet-5-5","effort":"low","permission":"default"}
{"op":"configure","slot":1,"run":"c8","thread":"session-5","setting":"effort","value":"default"}
{"event":"control","run":"c8","result":{"effort":"medium"}}
```

`settings` is emitted on the active run whenever a confirmed value changes.
`model` is the matching entry in `models` and `resolved` is the ID Claude
runs. In the event `effort` is `null` when the model has no levels, so a
stale level can be cleared. A listing omits it. `configure` accepts
`model`, `effort` and `permission` and replies with the value in effect.
For a saved conversation without a process it starts one, as the next
prompt would have.

#### Permission modes

`modes` lists every mode this Claude Code version declares, with its
description and any launch option it `requires`. The table is generated
from Claude's published schema. `permissions` holds the modes this process
can enter. `unavailable` gives the others with a reason, including any
Claude itself refused. `settings.permission` is the confirmed mode.

A change is confirmed by Claude's own report. If the acknowledgement names
no mode, the adapter waits up to ten seconds for that report. If Claude
stays in another mode, a live change replies with that mode and a staged
change fails the send. A change never answers a pending tool request.

By default Roost launches Claude with `--allow-dangerously-skip-permissions`.
This permits switching to `bypassPermissions` later. Claude still chooses its
initial mode. Set `ROOST_CLAUDE_BYPASS=0` before starting the Claude host
to omit the flag and remove the choice. The launch setting applies to
all workers on that host. Existing hosts retain their launch settings.

#### Child work and unprompted turns

Each prompt carries its own message ID. A reply belongs to a run when
Claude names that ID in `user_message_uuids` or `user_message_uuid`. A
result with a provider `origin` never belongs to a prompt. With neither,
the adapter falls back to whether Claude reported the prompt as started.
Work Claude begins by itself is reported under a separate run. It cannot
end the prompt's run or withdraw its approval.

A tool permission request is shown under the run that made the call.
Claude names the call in that run's message. Failing that, the request
goes to the one open run that is speaking. A prompt still waiting to be
taken up never receives a request from Claude's own turn. Such a request
arrives as `approval` on the `turn` run and is answered with that run. A
request no open run can be shown to own is refused without asking.

```jsonl
{"run":"a4-1","event":"turn","thread":"session-5","origin":"provider"}
{"event":"task","thread":"session-5","id":"t1","parent":"toolu_1","agent":"Explore","title":"Find callers","kind":"local_agent","status":"running","text":"","depth":1,"background":true}
{"event":"child","thread":"session-5","task":"t1","parent":"toolu_1","kind":"agent","id":"m3.0","text":"Two callers."}
{"op":"tasks","slot":1,"run":"c9","thread":"session-5"}
{"event":"control","run":"c9","result":{"tasks":[{"id":"t1","status":"completed","text":"Two callers."}],"dropped":0}}
```

`task` follows a child from start to finish. `child` carries its output
with the parent tool call, and never enters the parent's items. A child's
own [tool calls](#tool-calls) arrive as `child` events with `by` set to
its agent name. `tasks`
returns up to 64 children for the conversation with their latest text.
`dropped` counts those that did not fit. Set `ROOST_CLAUDE_SUBAGENT_TEXT=1`
to ask Claude to forward the text of foreground children as well.

Claude Code routes tool permission requests through stdio. Review the full
request before choosing `/allow N` or `/deny N`. Approval applies to that
invocation once. It leaves the original input and persistent rules alone.
A pending request expires after two minutes and is denied. A cancelled
request cannot be answered. The adapter refuses concurrent asks, requests
over 20 KiB, tools requiring their own interaction and unsupported callbacks.
It never approves a tool on receipt.

Inspect the local bindings without a running worker. Query the currently
open Claude process with a slot number, even during a turn.

```sh
roost protocol claude get_context_usage
roost call 1 get_context_usage
roost call 1 get_task_output '{"task_id":"TASK_ID"}'
```

Calls never start a CLI or resume a session. Send a normal message first
to open a worker. The running CLI determines availability. Some controls
can change permissions, settings or running work. Check the method before
calling it. Initialization and interruption are reserved for the adapter.
Each worker accepts four concurrent calls, up to 128 KiB of parameters and
1 MiB per result. After ten seconds the adapter stops waiting. A timeout
does not undo an action or retry it.

From the Roost package, exercise a simulated peer with
`python3 -IB tests/claude_stream.py --check target/release/roost-claude`.
Append `--timeout` to check the four-call limit and ten-second deadlines.
Name `controls`, `startup`, `discovery`, `settings` or `routing` after the
binary to run only those sections.
With a local Claude executable, run
`python3 -IB tests/claude_loopback.py target/release/roost-claude /path/to/claude`.
It uses a fresh home and project under `target`, dummy credentials and a
local model stub. It checks a refused write, an explicitly allowed write
and two context queries, then removes that test directory.
`python3 -IB research/claude_startup.py target/release/roost-claude` runs
the installed CLI the same way through startup, discovery, settings, a
pending approval and child work, and prints startup times and idle memory.

### KKS Dictate

In a terminal with the KKS Dictate app built, point at its helper.
`app` below is the absolute path of that app bundle. Use the same
settings with the Claude provider or a different provider.

```sh
ROOST_STT="$bin/roost-kks" \
ROOST_KKS_WORKER="$app/Contents/Helpers/kks-recent" roost
```

**Ctrl-W d** starts or finishes a take. **Esc** cancels. This launches
a separate capture with the KKS vocabulary. Leave the desktop shortcut
alone during the take. The worker sends audio to the chosen Voicecore
listener. The default is the local Mac listener (port 47444, configurable
with `KKS_VOICE_PORT`). Explicitly set `ROOST_KKS_BACKEND=remote` to use
the remote listener through a trusted loopback forward (default 47443,
overridable with `KKS_VOICE_TUNNEL_PORT`). The adapter never opens a
tunnel or switches services on failure. The terminal may need microphone
access. The desktop app's menu selection is independent.

Only corrected drafts and the final text reach the editor. The adapter
requests text, removes voice enrolment references, starts a single take
and rejects audio frames. It has no clipboard, synthetic keystroke or
Accessibility path. The GUI currently has no dictation control.

## Status line

Set `ROOST_STATUS` in the attaching terminal to an executable path. For
example, save this as an executable shell script and set
`export ROOST_STATUS="$HOME/bin/roost-status"` if that’s where you placed it.

```sh
#!/bin/sh
printf '  #%s   %s\n' "$ROOST_SLOT" "${PWD##*/}"
```

Each pane runs at most one copy at a time. Roost sends one JSON line on
stdin with numeric `slot` and string fields `thread`, `agent`, `user`, `state`,
`model` and `usage`. It leaves out the draft, messages and prompt preview.
The helper also receives `ROOST_SLOT` and `ROOST_THREAD`. A metadata change
queues the latest state and clears the previous line. Keystrokes and text
deltas alone do not trigger a refresh.

Return plain UTF-8 within two seconds and 4096 bytes of stdout. Roost uses
up to 512 characters of the first line, replaces control characters with
spaces and clips to the pane. An empty line restores the shortcuts.

## Voice and clipboard

Set these in the **attaching terminal**. You can change helpers by detaching
and reattaching while the host keeps working.

| Variable | Contract |
| --- | --- |
| `ROOST_TTS` | Read UTF-8 text from stdin through EOF, speak, exit. F2 again stops the helper. |
| `ROOST_COPY` | Read UTF-8 text from stdin through EOF and place it on the clipboard. |
| `ROOST_STT` | Start listening on launch. Return one UTF-8 draft on stdout and exit when ready. A newline then EOF on stdin requests completion. |

For live dictation Roost sets `ROOST_STT_STREAM=1`. Optionally write each
revision as the entire UTF-8 transcript so far followed by one NUL. Flush
after each. Always finish with the complete UTF-8 result followed by EOF,
without a trailing NUL. A helper that only writes the final result works
unchanged. There is room for one pending update. Keep each snapshot and
the final result within 128 KiB. Roost inserts speech into the original
draft and leaves sending to the user.

All three receive `ROOST_SLOT`, `ROOST_THREAD`, `ROOST_TURN` and `ROOST_ITEM`.
Missing IDs are empty. Speech and copy prefer the selected text. Otherwise they use
the displayed message body, including any clipping. Opening an older result by ID can retrieve more text. Dictation
strips trailing CR/LF, replaces unsafe controls and inserts up to the remaining
128 KiB draft capacity. If the text would overflow, insertion fails. A nonzero
exit fails the job. Put a short recovery instruction on the first line of
stderr. Keep transcripts and secrets out of it. If a voice helper fails
silently, Roost shows the route, exit code or signal and a recovery step.
Esc cancels helpers. Use `exec` in wrappers so stopping the process stops
the work. Reading has a 30 minute deadline. Dictation receives a
finish request at 270 seconds and has another 30 seconds to exit. The status
helper has two seconds.

For example, a Mac speech wrapper can contain the following two lines.

```sh
#!/bin/sh
exec /usr/bin/say -r 215
```

[On-device dictation](dictate/main.swift) is optional. Run `plugins/dictate/build`
from the package directory. `target/release/roost-dictate --check` checks launch
only. F3 starts microphone access. Wait for **Listening** before speaking.
On macOS 26 with Swift 6.2 or newer, the helper uses Apple's
[on-device SpeechAnalyzer](https://developer.apple.com/documentation/speech/asking-permission-to-use-speech-recognition).
Run `plugins/dictate/check` with the Australian English voice and speech
model installed to verify partial and final text without recording or playback.
Check Microphone in macOS Privacy & Security, Sound input and the language
in `ROOST_LOCALE`. Older builds also require Speech Recognition permission
and a terminal that declares its usage. An empty helper setting disables that action.

## VoiceCore on macOS

Build `plugins/voicecore/build` in the Roost package. The optional executable
uses Foundation and AVFoundation. Only the terminal launches it. Attaching
another client or running a headless host starts no audio work.

Set WebSocket origins in the attaching shell. The defaults are shown here.
Use `/voice read voicecore` for playback only and `/voice mic private` for
recognition only. Playback ignores the recognition address. Recognition
ignores playback settings. Shared recognition can expose speech to observers
and server logs. Choose it explicitly with `/voice mic shared confirm` or
select both services with `--voicecore-shared` after reviewing the destination.

```sh
export ROOST_MOUTH=ws://127.0.0.1:8088
export ROOST_EARS=ws://127.0.0.1:8090
roost voice voices
roost voice check
roost voice verify
roost --voicecore-private attach 1
```

Use a trusted origin without a path, credentials or query. Prefer `wss`
outside a trusted tunnel. For Mac local networking, use the machine's
resolvable host name if App Transport Security rejects a numeric address.
`ROOST_VOICE_STYLE` chooses a listed voice. `ROOST_VOICE_SPEED` sets a positive
speed. Unset variables use strings from `roost-voicecore.json` beside the
helper, then built-in defaults. For example, a machine-local file can contain

```json
{"mouth":"ws://speech-host:8088","ears":"ws://speech-host:8090","speed":"1.1"}
```

The file is local to this build. A clean removes it. The optional `style`
key takes a voice ID. Leave it out to use the server default.

Set `"mic":"private"` in this file to start terminal views with private
VoiceCore dictation and local reading. Leave it out for on-device input.
If the private listener has only one slot, a second service can handle
shared dictation. Set `"shared_ears":"ws://other-host:8097"` alongside
`ears`. Roost uses this address only for the shared route, including
`roost voice verify --shared`. An explicit `ROOST_EARS` overrides both.
Roost never switches a private recording to shared when a listener is busy.

Choose `/voice mic shared confirm` in the terminal if server logging and
observers are acceptable. To make that choice on every launch, set
`"mic":"shared confirm"`. An address alone or `"mic":"shared"` does
not enable network dictation. Voice flags and helper overrides take precedence.

`roost voice mic-check` follows the configured startup mic. It checks for
the local helper or reports a custom override without executing it. For
VoiceCore it performs an empty recognition handshake without contacting
playback, opening the microphone or sending audio. `--private` or `--shared`
checks that specific VoiceCore route instead. This does not test microphone
permission or sound levels. During recording, **Audio arriving** means input
has crossed the sound threshold; **Live text** means words have come back.

`check` gets the voice list and completes an empty recognition stream.
`verify` synthesises “The blue boat arrives at seven.” in memory, converts
it to 16 kHz mono and verifies the returned words, allowing the numeral 7.
Neither opens the microphone or speakers. Both use private recognition by
default. Add `--shared` only to use the ordinary listener. Run
`plugins/voicecore/check` for offline tests against a localhost fixture.
With `ROOST_STT_STREAM=1`, the helper's `verify` operation writes the same
draft revisions and final text as dictation. The fixture holds back each
revision until the preceding words are visible in the terminal.

Speech uses one `say` request on the mouth's `/v1/stream` and queues at most
twenty 100 ms buffers. Recognition sends mono f32le in 20 ms packets and
drains the last partial packet before `finish`. While listening it publishes the completed
phrases plus the current partial. After `done` it returns completed phrases. The private ears route `/v1/private/stream` must acknowledge
`"private":true` as a Boolean. The ordinary `/v1/stream` can expose speech to
observers and server logs. Cancellation stops further input. It cannot
recall data already sent. No recording is written by the bundled helper.

## History

Set `ROOST_HISTORY` on the client to replace the read side of search, lookup and
export for a slot with a thread ID. The host still owns live messages and the
provider still owns writes. The helper gets no stdin. Write one JSON object
per line to stdout, in the order results should appear.

```json
{"thread":"session-5","turn":"turn-4","id":"message-9","kind":"agent","text":"Keep the cursor fixed."}
```

Use a single top-level string `text` and short string IDs (up to 256 bytes).
Keep IDs intact. Omit absent IDs or use empty strings. An explicit nonempty
thread must match the requested thread. Use `you` for user messages. A message
ID supports lookup. A real Codex turn ID also supports branching on that
conversation. Synthetic IDs cannot create provider history.

- `ROOST_THREAD` and `ROOST_SLOT` identify the request.
- `ROOST_OPERATION` is `export`, `search` or `get`. The simplest helper
  returns all rows for that thread every time.
- Indexed stores can use `ROOST_ITEM` and optional `ROOST_TURN` to fetch a
  single row, or `ROOST_QUERY` to narrow search candidates. Roost still checks
  the ID or scans the decoded text with Lodestone.
- Exit zero on success. The reader may close early after a lookup or 48 UI
  matches. Search validates the entire matching record before publishing it.
  A later invalid row fails the command. Earlier output may already be visible.

The [archive example](archive) reads a normalized export. Save a snapshot
from a running host before setting the override. Supply an actual thread ID
from `list --json` for the slot. The example accepts letters, digits, dashes
and underscores in IDs.

```sh
mkdir -p .roost/archive
"$roost" export 3 > ".roost/archive/$thread.jsonl"
ROOST_HISTORY="$package/plugins/archive" "$roost" attach 3
```

Here `package` is the absolute Roost package directory. Change `ROOST_ARCHIVE`
to select another archive directory. A snapshot stays fixed until replaced.
For standalone search, use `"$roost" search - 'cursor' < exported.jsonl`.
Normalize native provider logs to the record above before feeding them in.

## Live data

`list --json` reports the provider, offline reason and slots. Each slot includes
its number, state, thread, current turn, model, title, usage label, waiting
prompt count (`queued`) and pending
request number (zero when absent). `events 3` follows one slot as JSONL.
`events 3 --once` produces a snapshot. Example records follow.

```jsonl
{"event":"state","slot":3,"thread":"session-5","state":"working","model":"example","title":"Reader","usage":"","request":0,"offline":"","first":1,"evicted":false}
{"event":"item","slot":3,"thread":"session-5","turn":"turn-4","id":"message-9","kind":"agent","local":2,"revision":8,"text":"Keep the cursor fixed."}
```

Replace a prior item with the same slot and local number within a host.
The state field `first` gives the oldest retained local number. `evicted`
is true only when older items were dropped. A conversation that keeps its
earlier items in the host's file sends, under `first`, one `system` item
that reads `[N earlier entries are not shown here · the terminal view and
the export reach them]`, and sends it again when N grows. Clear old
view state on reconnect. Updates coalesce and contain display text. For
durable references keep provider, thread, turn and item ID when present.
Local notes may have empty IDs. Use export for a normalized history snapshot.

## Provider

Before host startup, choose `ROOST_CODEX` for a compatible Codex app server or
`ROOST_PROVIDER` for a custom executable. Run `roost capabilities` on the
running host. Use a separate directory or stop an idle host to change provider.

```sh
ROOST_PROVIDER="$package/plugins/claude" "$roost" start
"$roost" capabilities
```

The [Claude example](claude) launches one Claude Code print process per
active turn, using `ROOST_CLAUDE` or `claude`. It reads streaming output,
reports tool names and usage, interrupts, and passes the session ID to the
next invocation. Normal CLI permissions and charges apply. It does not bridge
interactive approvals, steering, saved-thread discovery or forks. Supply a
history reader for older material. A bridge resume selects an ID locally and
contacts the provider on the next send.

An adapter with `history` and `resume` can display a saved conversation
immediately. Roost sends `{"op":"history","slot":1,"run":"h42-1","thread":"abc"}`.
Stream `item` records in reading order with the request's `run`, original
`turn`, `id`, speaker `kind` (including `you`) and Unix seconds in `at`.
Use the same text or file ranges as live items. Return saved model
`settings` when known and end with `done` or `error`. Reading history
must never submit a prompt.

A custom executable uses newline-delimited UTF-8 JSON over stdin/stdout.
Flush each line, reserve stderr for diagnostics and exit on stdin EOF. Emit
a greeting within six seconds, including newline within 4096 bytes.

```json
{"version":1,"provider":"example","capabilities":["resume","steer","interrupt","usage"]}
```

Use a unique name of 1–64 ASCII letters, digits, underscores or dashes.
Names `demo` and `codex` are reserved. Send is implicit for writable adapters.

For saved sessions advertise `recent` alongside `resume`. Answer with
a private control reply matching the request ID. Echo the provider,
scope and query. Return at most 30 records and 1 MiB per page, Unix
seconds for update time, and an empty next cursor at the end. An error
string can replace the result. Browsing must leave active work alone.

```jsonl
{"op":"sessions","run":"c42-1","all":false,"cursor":"","query":"plan"}
{"event":"control","run":"c42-1","result":{"provider":"example","all":false,"query":"plan","next":"","rows":[{"id":"abc-1","source":"example","cwd":"/work","name":"plan","preview":"Notes","updated":1780000000}]}}
```

With `references`, the backend keeps exact references to earlier messages
and answers the [Touchstone actions](../COMMANDS.md#touchstone). Roost
keeps no history for it. It forwards the action and its argument for one
saved conversation and shows the reply. Answer with one private control
reply whose result is a string for the person, or an error string. Roost
waits 30 seconds, then reports the outcome as unknown. A selection names
each chosen message by the run and item ID it was shown under, with the
displayed text and an optional UTF-8 byte range. Refuse it if the text
differs from your record. With nothing selected, `keep` carries `latest`,
the run of the newest prompt entered in that conversation, even after it
has left the display. Keep that run's successfully completed answer or
refuse. Refuse a selected answer of a failed run the same way. Never fall back to an earlier run, commentary
or partial text. A request must not start a turn. Without this capability
Roost refuses each action in the backend's name and sends nothing.

```jsonl
{"op":"reference","slot":1,"run":"c42-2","thread":"abc-1","action":"keep","argument":"","latest":"r42-7"}
{"op":"reference","slot":1,"run":"c42-3","thread":"abc-1","action":"keep","argument":"","selection":[{"run":"r42-3","id":"answer","text":"Notes on the plan","start":0,"end":5}]}
{"event":"control","run":"c42-3","result":"Kept 0123456789abcdef0123456789abcdef01234567"}
{"op":"reference","slot":1,"run":"c42-4","thread":"abc-1","action":"open","argument":"0123456789abcdef0123456789abcdef01234567"}
{"event":"control","run":"c42-4","error":"No such reference"}
```

With `background`, emit activity changes even between turns. A true hold
prevents ordinary host shutdown and still permits new turns. Send false
when the session has no remaining background activity.

```jsonl
{"event":"background","thread":"abc-1","hold":true}
```

For a read-only source, advertise `"capabilities":["observe"]`. This excludes
all write capabilities. Opening an ID starts a subscription immediately.

```jsonl
{"op":"observe","slot":1,"run":"r42-1","thread":"reader@session"}
```

Echo both `run` and `thread` on every event. Mismatched and late events
are ignored. An optional `session` event sets `agent`, `title` and `partial`
(earlier history omitted). Items may also use kind `you`, a source `turn`
and Unix seconds in `at`. Either `done` or `error` ends observation.
Stopping the host closes the subscriptions.

For writable adapters, advertise only the optional operations you implement. The greeting can also supply commands
for `/skills` and models for `/model`.

```json
{"version":1,"provider":"example","commands":[{"name":"review","description":"Review changes"}],"models":[{"id":"large","description":"Large model"}]}
```

For a live list, advertise `"models"` in `capabilities` and omit the
static array. Reply with the same run ID. A model can use `id` or `value`.

```json
{"op":"models","slot":1,"run":"c1","thread":""}
{"event":"control","run":"c1","result":{"models":[{"value":"large","displayName":"Large","description":"Long context"}]}}
```

Use unique IDs and command names of 1–128 UTF-8 bytes without whitespace
or controls. The 4096-byte greeting limit still applies. After choosing a
model, each new send in that slot includes `"model":"large"`. Invoking
`/skill review file.rs` adds `"command":"review"` to a single send with
`"text":"file.rs"`. Commands require an idle slot. Ordinary sends without
a selected model keep the original shape.

```json
{"op":"send","slot":3,"run":"r402-1","thread":"","text":"What changed?"}
```

Each new send has an opaque run ID. Steer and interrupt refer to an active
run. Thread is empty for new sessions. Interleave runs freely and echo the
exact run ID on every event. Output after a run finishes is ignored.

```jsonl
{"run":"r402-1","event":"session","thread":"session-5"}
{"run":"r402-1","event":"delta","id":"m1","text":"The cursor"}
{"run":"r402-1","event":"item","id":"m1","kind":"agent","text":"The cursor stays fixed."}
{"run":"r402-1","event":"usage","text":"42 in · 7 out"}
{"run":"r402-1","event":"done"}
```

Thread and item IDs must be nonempty when supplied, control-free and
at most 128 bytes. Keep the thread stable and unique across open slots.
`delta` appends and `item` replaces by ID within the run. Item kinds are
`agent`, `command`, `files`, `plan`, `tool` and `system`. Reserve `prompt-*`
for local user items. Complete with `done`, `done` plus
`"status":"interrupted"`, or `error` plus a `text` explanation. One bridge
serves the whole host. Malformed JSON can disconnect it. A line over
16 MiB, its line feed included, always does. Roost buffers one line at a
time, so it holds the first 16 MiB of such a line, stops reading there,
and shows `Provider line exceeds 16 MiB` in each conversation. The size
is judged before the encoding. Send longer text as a file.

### Text kept in a file

A backend that already holds an item's text in a file can say where the
bytes are and send none of them. `file`, `start` and `end` take the place
of `text` on an `item` event, and of `output` on a `tool` event.

```jsonl
{"run":"r402-1","event":"item","id":"answer","kind":"agent","file":"/abs/2026/12/20/101500.md","start":0,"end":62914560}
{"run":"r402-1","event":"tool","id":"toolu_7","status":"completed","file":"/abs/output/toolu_7","start":0,"end":4812233}
```

- `file` is an absolute path of at most 1024 UTF-8 bytes without control
  characters. `start` and `end` are integers and name the half-open byte
  range `[start, end)`, with `start <= end <= ` the file's length. Send all
  three or none. An event with a file must not also carry `text` or
  `output`. Roost asks once, when the event arrives, whether the path is a
  regular file that holds the range. It opens and reads nothing to do so.
  A bad triple, a missing file, anything that is not a regular file and a
  range past the end are refused like an item without an ID, which ends
  the bridge. Name a file only once it holds the range.
- The range holds exactly what `text` or `output` would have held once
  decoded: UTF-8, not JSON-escaped, with no header or trailer inside it and
  both ends on character starts. An empty range is empty text.
- The bytes in the range stay as they are while the conversation is open.
  The file may grow past `end`. Roost compares the file's size and time
  each time it reads or draws the item, so a later edit shows on the next
  draw. A file that no longer holds the range, or a path that has become
  something other than a regular file, shows as one line saying so. Roost
  never waits on such a path. Nothing is shown shortened.
- Only `item` and `tool` carry a file, never `delta`. Stream a preview as
  text deltas, then send the recorded form once under the same run and ID.
  That replaces the preview. While it streams, Roost holds the newest
  32 KiB of the preview and says so on its first line. A replaced item is placed at the end of the
  conversation, so replace one only while it is the newest, or send it
  with its file the first time, as a replay does.
- A reference request for a selected item kept in a file carries its `run`,
  `id` and any `start` and `end`, counted from the start of the item, and
  no `text`. The backend's own recording is the text.

Roost records the position as one entry and reads nothing when the event
arrives, so an item of any length costs what a short one does. The
[terminal view](../terminal/ui/message.rs) reads 64 KiB pages by position
as they are drawn and gives them back when they leave the screen, so an
item of any length is shown whole. A call's record holds the first 4 KiB
of its output and names the file. The call's details open the whole output
over the same pages, and the export that search reads carries every byte.
Other readers of the local socket are sent text: the newest pages within
the history limit, and a one-line statement for older ones.

Roost keeps every item an adapter sends for as long as the conversation
is open. It holds the newest 512 in memory and writes each one that
leaves them to a [private file of its own](../ARCHITECTURE.md#entries-that-leave-the-window),
text included, so send long text by position. The terminal view, search,
Keep and the export read that file. `show`, `events` and the graphical
view are sent the newest items under one line that counts the rest. An
item or a call may still change after it has left the newest 512, for as
long as its run has not ended: the changed form takes its place as the
newest item and the earlier form is not shown again. A call still
without a result when its run ends is marked `no-result`. An `agent` item
replaced by empty text is withdrawn. It leaves the conversation and is
not shown as an empty row.

### Tool calls

Report a call and its result as `tool` events that share the provider's
own call ID. The host keeps one record per ID within the run, in the order
calls were first named.

```jsonl
{"run":"r402-1","event":"tool","id":"toolu_7","kind":"tool","name":"Bash","label":"Summarise size of uncommitted changes","status":"running","parts":[["command","git diff --stat | tail -5"],["raw","{\"command\":\"git diff --stat | tail -5\"}"]]}
{"run":"r402-1","event":"tool","id":"toolu_7","status":"completed","notes":[["exit","0"]],"parts":[],"output":" docs/design.md | 14 ++-"}
```

An event with a `name` describes or revises the call. One without is its
result. `kind` is `tool`, `command`, `files` or `web`. `status` is `running`,
`proposed` for a change awaiting its outcome, `completed`, `failed` or
`declined`. `parts` are typed sections in display order: `command`, `path`,
`diff` as unified patch lines and `fields` as `name: value` lines. A type
starting with `raw` is kept for inspection and shown only on request: `raw`
for the arguments as sent, `raw-result` for the result as returned when
the output shows it another way, and `raw-detail` for whatever else the
provider said about the call. Send each that applies. One does not stand
in for another. An unknown type is shown as text. `output` replaces what was streamed. `notes` add short facts such as
`exit` and `ms`. They cannot restate `status`, `call`, `by` or `parent`.
The note `["result","fields"]` says the output is named values that the
adapter derived from a structured result, so a view shows it as given.

Leave a second copy of a result out of the output only when it is shown
to say nothing more than the first. Give that check a fixed cost and keep
both copies when it runs out. State only what the provider
establishes. Give a section its type because
the tool's own definition says what the member is, never because of the
member's name. List the arguments of any other tool as `fields`. Show a
structured result as `fields` only where the provider says the tool
answers with data, and leave what a command or a file printed as text.

Events can arrive late, twice or out of order, and the host keeps what is
established. While a call waits, an event with a `name` and sections
describes it afresh, and a result replaces only the section types it
names. Once a call is `completed`, `failed` or `declined`, a later event
adds facts, sections or output the record lacks and changes nothing it
holds. An empty value never replaces a stated one. Events carry no
sequence, so two descriptions of a call that is still waiting are taken in
arrival order.

A repeated call never reopens a finished one. A result for an ID that was
never described is kept and marked as unpaired until its call is
described. An event without an ID is
refused. When the run ends, calls still waiting read `no result`. Send a
child's calls as `child` events with the same members and `by` for its
display name. They are scoped to that task. Sections share 12 KiB and a
record 32 KiB. A cut is marked where it happens. These are what the host
keeps. A view may show less of a long result and must say so. Text sent as an `item` of
a tool kind stays plain text. It is shown alone and never joins a group.

### Native controls and approvals

Version 1 adapters can opt into either extension in their greeting.
An observer cannot grant itself either capability.

With `control`, handle the following request independently of a message
turn. Check the slot and session, echo the opaque control run, and
return exactly one JSON result or an error string. Replies may arrive out
of order. Commands are provider-specific. No tool or process may treat
parameters as shell text.

```jsonl
{"op":"control","slot":3,"thread":"session-5","run":"c402-4","method":"get_context_usage","params":{}}
{"event":"control","run":"c402-4","result":{"tokens":123}}
```

With `approval`, use the original active turn run and a distinct request ID.
Only one approval can be pending per slot. Display the exact operation
under consideration. The host issues a local request number for the user.
Accept a decision only for that exact slot, run and ID. Expire abandoned
requests and refuse unsupported interactions. A withdrawal uses
`{"event":"cancelled","run":"r402-1","id":"p7"}`.

```jsonl
{"event":"approval","run":"r402-1","id":"p7","text":"Read README.md once?"}
{"op":"answer","slot":3,"run":"r402-1","id":"p7","allow":false}
```

### Optional dynamic capabilities

The [external adapter fixture](../tests/adapter.py) is a runnable protocol
example. With `skills` in the greeting and no static `commands` array, answer
`op: skills` for the supplied slot and thread. Only advertise commands that
can run in this environment. Results use the control response envelope.

```jsonl
{"op":"skills","slot":1,"thread":"","run":"c2"}
{"event":"control","run":"c2","result":{"commands":[{"name":"review","description":"Check the patch"}]}}
```

An active run can emit `skills_changed` to invalidate that slot's commands.
The host rechecks the selected name before passing it as `command` on send.
Local shortcut names take precedence. The explicit `/skill NAME` form always
addresses a provider command.

With `effort` and `permissions`, the dynamic model result can contain
`supportedEffortLevels` and `defaultEffortLevel` on each model and a top-level
`permissions` array of IDs or objects with `id` and `description`. Confirm a
live change with its effective value, or return an error.

```jsonl
{"op":"configure","slot":1,"thread":"session-1","run":"c3","setting":"permission","value":"plan"}
{"event":"control","run":"c3","result":{"permission":"plan"}}
```

During an active turn, `session` or `settings` events may include the confirmed
`model`, `effort` and `permission`. Only advertise `stage-effort` or
`stage-permission` if you can apply that field on `send` before delegating
the prompt. Refuse a failed change without forwarding the prompt. Mode
changes leave outstanding approvals pending.
