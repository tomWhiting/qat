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

In a project without an existing Roost host, choose the Claude provider
at startup. Use a fresh project for a first try. Changing the environment
on an existing client leaves its host alone.

```sh
ROOST_PROVIDER="$bin/roost-claude" roost
```

In the same directory, `roost gui` and other terminals can join the host.
`roost capabilities` reports the active provider. Use `roost open SESSION_ID`
to select a saved Claude conversation in that host. The first send resumes
it by ID. Old turns stay with Claude. The Codex saved list is unavailable
here. Use an external history reader for older content.

The adapter launches `ROOST_CLAUDE` or `claude` directly. Each active
slot has a separate Claude process. Successive prompts use the same
stream until the CLI exits or sits idle for 60 seconds. Set
`ROOST_CLAUDE_IDLE_SECS` before startup to change that interval. Zero
releases the CLI after each turn. A later send resumes by ID. Interruption
requests cancellation, closes input and reaps the process. Roost queues
new turns. The adapter never retries a prompt after a broken connection.

The CLI's own login, settings, permissions and billing apply. This path
does not start a Lyx identity, supply its inbox or attach to an existing
Lyx session. Keep a single writer per conversation. Text blocks, tool
calls, text results and usage are shown. Nested streams stay out of the
main answer. Interactive approvals, steering, provider commands and forks
are unavailable. An unexpected control request fails the turn.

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
exit fails the job. A short first diagnostic on stderr helps explain a voice
failure. Esc cancels helpers. Use `exec` in wrappers so stopping the process stops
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
only. F3 starts microphone access. An empty helper setting disables that action.

## VoiceCore on macOS

Build `plugins/voicecore/build` in the Roost package. The optional executable
uses Foundation and AVFoundation. Only the terminal launches it. Attaching
another client or running a headless host starts no audio work.

Set WebSocket origins in the attaching shell. The defaults are shown here.

```sh
export ROOST_MOUTH=ws://127.0.0.1:8088
export ROOST_EARS=ws://127.0.0.1:8090
roost voice voices
roost voice check --shared
roost voice verify --shared
roost --voicecore-shared attach 1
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

`check` gets the voice list and completes an empty recognition stream.
`verify` synthesises “The blue boat arrives at seven.” in memory, converts
it to 16 kHz mono and verifies the returned words, allowing the numeral 7.
Neither opens the microphone or speakers. Both use private recognition by
default. Add `--shared` only to use the ordinary listener. Run
`plugins/voicecore/check` for offline tests against a localhost fixture.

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
The state field `first` gives the oldest retained local number. Clear old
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

A custom executable uses newline-delimited UTF-8 JSON over stdin/stdout.
Flush each line, reserve stderr for diagnostics and exit on stdin EOF. Emit
a greeting within six seconds, including newline within 4096 bytes.

```json
{"version":1,"provider":"example","capabilities":["resume","steer","interrupt","usage"]}
```

Use a unique name of 1–64 ASCII letters, digits, underscores or dashes.
Names `demo` and `codex` are reserved. Send is implicit for writable adapters.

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
serves the whole host. Malformed JSON or lines over 16 MiB can disconnect it.
