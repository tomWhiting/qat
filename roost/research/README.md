# Roost checks

Can one host keep 60 conversations active while a terminal remains usable?
Can a large message be searched without retaining its body? For the first
question, require independent replies and a surviving host across detach.
For the second, require the exact late ID, the cross-buffer Unicode match
and no published hit from a malformed record. Timing is descriptive.

## Native protocols

Run `harness/check` from the Roost package for workspace tests, dependency
checks, release builds, control deadlines, synthetic peers and a private
terminal. With retained provider captures and local binaries, run the full
check. Paths are relative to this package or absolute.

```sh
harness/check ../../capability-map \
  ../../claude-catalog-352/inputs/node_modules/@anthropic-ai/claude-agent-sdk \
  "$(command -v cdx)" "$(command -v claude)"
```

The full check also reconstructs both descriptor tables and compares the
380 release IDs with the original map. It checks Claude control probes and
uses private workspaces under `target` with synthetic loopback responses.
No live model account is needed. Use `python3 -IB tests/lyx.py` to check
the observer boundary and `python3 -IB tests/smoke.py` for terminal regressions.

On macOS 26.6.2 arm64, based on `fb98a2a`, two concurrent Codex streams
returned the correct thread for each slot during generation. Resume,
catalogue discovery, eleven-turn history, search and branching worked
across host restarts. A permission refusal through Claude left the requested
file absent. A subsequent approval wrote the exact bytes in the fixture.
Context, model and cost queries returned to the requesting client.
Release sizes before and after were 1,200,672 and 1,368,480 bytes for Roost,
454,032 and 504,304 for the native Claude adapter. These are file sizes.
No comparative memory or latency claim follows.

Synthetic calls check framing and correlation with placeholder parameters.
The end-to-end checks exercise a subset of methods. Before adding any new
approval kind, demonstrate refusal, cancellation, stale responses and an
explicit decision through the host with an isolated provider.

## Observing Lyx records · 2026-12-18

Can two clients inspect a session without starting a second writer? Does
following many sessions require one reader process per agent?

```sh
cargo build --locked --offline --release -p roost -p roost-plugins
python3 -IB tests/lyx.py
python3 -IB research/lyx_follow.py
gui/check
```

On macOS 26.6.2 arm64, release based on `0a678d5`, one host and one reader
followed 60 small synthetic transcripts. After opening all slots each
process showed 2,496 KiB RSS. Both CPU times read 0.01 s before and after
five seconds quiet at the resolution of `ps`. One append per file and CLI
checks of all 60 slots took 474 ms together. The single timer backs off to
one wake per second across all slots and blocks indefinitely with none.
Revisit the polling choice if that idle interval hinders live use.

A separate sample on a local 870,118,262-byte Codex stream took 32 ms
through `roost lyx AGENT --headless` in a new directory. The first
`roost show SLOT` returned messages at 37 ms from launch. A sample about
half a second later showed 3,664 KiB RSS for the host and 2,816 KiB for
the adapter. Only the recent window was requested. These are single
observations, with unknown file cache state and potentially shared pages.
They exclude any UI or agent process. Concurrent opens, split writes,
foreign messages, a changed session, terminal write refusals and the web
controls use fixtures. The Claude loopback below also runs an independent
observer against the installed CLI's own transcript through the third turn,
including the restart. The Lyx announcement there is synthetic. A live
Claude launch under Lyx remains unverified.

## Claude Code and KKS Dictate · 2026-12-18

Can the user edit recognition in the terminal and send only the corrected
words through a persistent Claude Code session? Can that conversation
survive both processes exiting?

```sh
cargo build --locked --offline --release -p roost -p roost-plugins
python3 -IB tests/native.py
python3 -IB research/claude_loopback.py
```

On Claude Code 2.1.352, the second driver also checked that the saved
list found a transcript written by the installed CLI. Looking it up
left the original process in place. A cold host in another directory
found the record under all projects. The first send included the earlier
messages at the loopback server. [Terminal fixtures](../tests/sessions.py)
cover the two scopes, navigation, drafts, worker identity and background
shutdown protection. The task events in those fixtures are synthetic.

On macOS 26.6.2 arm64, release based on `237e6bd`, the second driver ran
the installed Claude Code 2.1.351 in bare mode, with a fresh home, tools
disabled and a localhost Messages fixture. A private PTY drove Roost and
the Rust KKS adapter against a scripted desktop worker. No model account,
microphone or desktop insertion was involved. No request arrived during
recognition. The next request contained the manual correction and new
suffix, once Enter was pressed. Two turns kept one CLI process and
displayed two text blocks each, exactly once. After stopping and starting
the host, a new CLI resumed by ID and the third request included both
earlier prompts and replies.

One `ps` sample after the second turn gave 123,888 KiB RSS for Claude,
1,808 KiB for the adapter and 2,192 KiB for the host. These are separate
resident sets after terminal detach. They can share pages. This does
not estimate long sessions or a configured Lyx agent.

The first driver checks cancellation, explicit remote selection, private
control pipe release, oversized and incomplete replies, tools, interrupt,
idle expiry, concurrent slots and failure isolation. The earlier Python
adapter replaced block one with block two and raised an argument error
when given a tool. Both adapters now retain both blocks and the tool.
The built KKS desktop worker separately rejected an invalid listener port
before capture. Live speech, native microphone permission and private
network delivery remain unmeasured.

### Integration boundary

At `ablative-mono` revision `50b195a09f`, see
`services/lyx/src/harness/claude_code/{command,input,stream,plugin}.rs`,
`src/launch/running.rs` and `src/dispatching/claude.rs` under that service.
Lyx builds the command with the profile, environment, hooks and MCP
servers, writes stream-json messages and observes the CLI. Dispatch
exposes the stream via `--shown` and ends with the task. A named terminal
seat has its own attachment path. Neither supplies a general persistent
Claude JSON-RPC socket for another writer. The direct Roost adapter
implements the CLI protocol and leaves identity management to Lyx.

For an existing Lyx seat, keep the session lock and sole input writer
in Lyx. First prove a read-only Roost view can reconcile `lyx history`
and `lyx watch` across a reconnect without duplicate messages. Before
allowing input, require a way to address the exact running session, reject
a stale intervention after restart and route a pending permission once.
Launching a second Claude on the same transcript would lose that guarantee.

KKS was changing in the main checkout over `129b6e2`. The relevant paths
are `kks-reader/desktop/Worker.swift` and
`kks-reader/recent/src/{desktop,realtime}.rs`. The private worker accepts
`m` for one take, `s` for finish and control EOF for release. The adapter
uses only cumulative `draft` and `final` text. Rolling capture, cursor
injection, the floating overlay and recent items stay in KKS. Recheck this
private interface when the desktop worker changes.

## Claude startup, discovery and settings · 2026-12-18

Can a Claude conversation be initialised, listed and configured before its
first prompt, with every setting confirmed and every reply attributed to
the prompt that asked for it?

```sh
cargo build --locked --offline --release -p roost-plugins
python3 -IB tests/claude_stream.py --check target/release/roost-claude --timeout
python3 -IB research/claude_startup.py target/release/roost-claude
```

The first command needs no CLI. The [driver](claude_startup.py) runs the
installed Claude Code behind the adapter in a new home and project under
`target`, with a local model stub and no account. It checks the handshake
precedes the prompt on one process, commands and agents by origin, an
unlinked `.agents` skill reported as unloaded, model and effort in the
following model request, a refused effort that sends no request, reset
without a saved settings file, a project command by name, a mode change
during a pending write, a background child and the follow-up turn Claude
starts alone.

macOS 26.6.2 arm64 on an Apple M5 Pro, Claude Code 2.1.352, release adapter
built from `495ea00` with this change, three runs:

| Measure | Result |
|---|---|
| First listing, private process started and ended | 202–209 ms |
| Later listing, no process | 5 ms |
| Cold first reply: start, handshake, settings and local reply | 127–141 ms |
| `prepare` until usable, warming on | 113–120 ms |
| First reply on the warmed process | 19–43 ms |
| Idle warmed process | 119–120 MiB RSS |

With this repository's own Claude settings, one listing took 179 ms and
returned 98 commands, 7 agents and 5 models in 41 KiB. No prompt was sent.
The release adapter is 686,560 bytes. Its size at `495ea00` was not taken.

Observations the adapter now depends on:

- `initialize` answers without a prompt and can be repeated. It lists
  commands, agent definitions and models. Skills, terminal-only commands,
  MCP servers and plugins are named only by a turn's `system/init`.
- Claude ran the project's session-start hook for a process that received
  only `initialize`. The listing process therefore starts with
  `--settings '{"disableAllHooks":true}'`. The listing was unchanged and
  the hook stayed unrun. A warmed process runs it once, as a session would.
- `apply_flag_settings` accepts any `effortLevel` and silently drops an
  unsupported one. `get_settings` shows the level in effect.
- `set_permission_mode` may name the new mode, name none or leave the mode
  unchanged. A `system/status` report follows a change. A pending
  `can_use_tool` request stays pending.
- A prompt's `uuid` is echoed in `user_message_uuids` on the status,
  assistant and result frames of its turn. A second prompt written during a
  turn joins it. A turn Claude starts by itself carries an `origin` and no
  echo. Before this change, such a result ended the active run and its
  real reply was lost.
- A warmed process wrote no transcript before its first prompt.

Limits. The model is a stub, so timings exclude inference and account
lookups. First send and idle memory with real project settings need a paid
prompt and are unmeasured. One background child was followed. Nested
agents, forked skills and forwarded foreground text are untested. A slow
hook was imitated by a delayed handshake. `prepare` and the `turn`, `task`
and `child` events were verified at the adapter only. Kept choices restored
to a replacement process, held work and approvals owned by a run are
covered by the fixture and not yet by the installed CLI.

## Tool activity · 2026-12-19

Does grouping calls into one record per call ID keep a closed transcript
cheap, and which fields do the providers actually supply?

**Fields.** Claude's tool inputs and `tool_use_result.structuredPatch` were
read from the retained [SDK reference](../feedback/claude-agent-typescript-reference.md).
Codex item shapes came from the installed CLI with no session started:
`codex app-server generate-json-schema --out target/codex-schema` on
codex-cli 0.177.2. It gives `commandExecution` with `command`, `cwd`,
`status`, `exitCode`, `durationMs` and `aggregatedOutput`, `fileChange`
with `changes[].path`, `kind` and `diff`, `mcpToolCall` with `server`,
`tool`, `arguments`, `result.content`, `result.structuredContent` and
`error`, and the `item/fileChange/patchUpdated` notice. The generated
schema is not retained. Neither provider was run against a model.

**Switching.** `python3 -IB research/tool_switch.py` on a working tree
based on `9ddcf1a`, Apple M5 Pro, macOS 26.6.2, Rust 1.100.1 release,
load averages 4.3–4.8. Sixty slots each hold eight commands with 30,000
bytes of output. Four runs of two laps gave per-lap median switch times
of 0.454–0.577 ms and maxima of 0.545–0.888 ms after the first lap of the
first run (3.315 ms). Host RSS was 19,216–19,936 KiB and the renderer
3,008–3,616 KiB. No frame drew closed output. The driver now accepts the
single grouped row as well as the per-call labels of earlier releases.

**Limits.** No release of `9ddcf1a` was built for an alternating
comparison, because builds were confined to this checkout's one output
directory. The closest earlier figure is 0.420–0.459 ms for the then
current release on [2026-12-17](#input-during-long-conversations--2026-12-17)
under different load, so a cost of up to about 0.1 ms per switch is not
excluded. The preserved `target/roost-pre-record` (`dd2bfd3bfa38`) measured
9.424–9.474 ms in the same session. Formatting cost with many calls open
was not measured. Behaviour is covered by the [terminal case](../tests/tools.py).

## Tool result retention · 2026-12-19

What do the providers supply about a call that the record dropped, and can
an original be read back from the provider's own history?

**Codex.** Members were read from the schema generated as
[above](#tool-activity--2026-12-19). `commandExecution` also carries
`commandActions`, `processId` and `source`. An `mcpToolCall` result has
`content`, `structuredContent` and `_meta`. A `dynamicToolCall` has
`contentItems`. The projection now keeps every member it does not show
elsewhere as an outline, uses `commandActions` for the label when every
action is classified, and shows `structuredContent` once. An `mcpToolCall`
item also has `readOnlyHint`, `pluginId`, `environmentId`, `appContext`,
`mcpAppResourceUri` and `mcpAppUi`, which the outline keeps beside the
result as returned.
`python3 -IB tests/tools.py check` reads a 20,000-line result back whole
with `roost get 1 sh-big turn-THREAD` from a double that answers
`thread/turns/list`, while the room's copy ends at 32 KiB. The installed
CLI was not run.

**Claude.** Key shapes of `toolUseResult` were listed from local session
files without reading values. Bash gives `stdout`, `stderr`, `interrupted`
and `isImage`. Read gives `file` with `content`, `filePath`, `numLines`,
`startLine` and `totalLines`. Write and Edit give `filePath`,
`originalFile`, `structuredPatch` and `userModified`. The adapter now
keeps these as an outline beside the text. The session file under the
CLI's `projects` directory holds each original by session and call ID.
The bridge pages the room's entries for Claude, so `roost get` returns the
record as held.

**Limits.** A value over 256 bytes in an outline is stated by its first
256 bytes and its size. `raw`, `raw-result` and `raw-detail` are each cut
at 4 KiB by the adapters and share the room's 12 KiB of sections with
`fields`, so the last of them can be cut again there, with a marker.
Claude's `tool_use_result` for an MCP tool was not observed. The fixture
uses a plain object. A JSON result over 33 KiB is cut before it is parsed and stays
text. Non-text blocks are counted, not kept. Events carry no sequence, so a
stale description of a call still waiting cannot be told from a revision.
Switching time was not remeasured: a closed group still formats nothing
and an open call now formats at most 6 KiB of its output.

## Conversations kept in files · 2026-12-20

Does Roost's memory follow the bytes of a conversation, and is anything
cut or dropped? A [stand-in backend](conversation.py) sends `COUNT` short
agent messages with one long one in the middle. Every message is text, or
with `--files` an item naming a file and a byte range. With `--mixed` the
short ones are text and the long one names a file, which is what a
recording backend sends. The driver opens the conversation in a private
terminal, jumps to the oldest row and back, searches for the first, middle
and last line of the long message, opens each hit in the conversation and
pages down inside it. It also runs `show`. Peak is each process's lifetime
maximum physical footprint from `proc_pid_rusage`, in KiB. Retained is
the footprint at the end.

```sh
cd roost
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py 10 0.001
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py 4000 60
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py 100 60
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py 4000 0.001
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py --mixed 4000 60
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py --files 4000 60
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py --files 100 60
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py --files 10 0.001
```

macOS 26.6.2 arm64, rustc 1.100.1, release builds. Before is `adbf3ef`.
After is the working tree on `adbf3ef`.

| Conversation | Build | Host peak / retained | Terminal owner peak | Renderer peak / retained | Shown |
|---|---|---|---|---|---|
| 10 messages | before, text | 1,360 / 1,328 | 1,248 | 1,296 / 1,280 | All. |
| 10 messages | after, text | 1,408 / 1,376 | 1,232 | 1,328 / 1,328 | All. |
| 10 messages | after, files | 1,472 / 1,440 | 1,232 | 1,328 / 1,328 | All. |
| 4,000 + 60 MiB | before, text | 128,112 / 64,528 | 1,728 | 1,424 / 1,392 | 512 short messages. The long one is gone and no search finds it. |
| 4,000 + 60 MiB | after, mixed | 5,424 / 5,392 | 1,248 | 5,840 / 5,840 | All 4,001. Oldest and newest row. First, middle and last line of the long message found and shown. |
| 4,000 + 60 MiB | after, files | 4,304 / 4,272 | 1,248 | 6,208 / 6,192 | All 4,001, as above. |
| 100 + 60 MiB | before, text | 127,872 / 1,904 | 1,488 | 1,344 / 1,328 | 100 short messages. The long one is cut to 32 KiB with one clip marker. |
| 100 + 60 MiB | after, files | 3,376 / 3,328 | 1,232 | 3,088 / 3,088 | All 101, as above. |
| 4,000 short | after, text | 3,456 / 3,424 | 1,232 | 4,496 / 4,496 | All 4,000. Before, 512. |

After, in the mixed 4,000 case, the conversation was ready 0.12 s after
the prompt. The jump to the oldest row took 3 ms. Each search answered
in 0.15 to 0.45 s, and opening the hit at the last line, which reads every
page before it, took 0.08 s. `show` printed all 4,000 short messages.
With every message in a file it prints the newest 2,000 as text and states
the file of each older page.

**Limits at that revision.** [The next part](#entries-that-leave-the-window)
removes the growth with entries and the numbering on arrival. Memory no
longer follows the bytes behind a file. It follows entries. Between the 100 and 4,000 rows the host holds about 0.24 KiB and
the view about 0.8 KiB for each item or 64 KiB page. A short text message
costs the host about 0.5 KiB and the view about 0.8 KiB. The rest above
the ten-message figure is one whole-conversation frame on attach, 68 KiB
page buffers during search and `show`, and what the allocator keeps
afterwards. A conversation fed by an adapter now keeps every entry, so
its memory grows with its length: 4,000 short messages cost the host about
2 MiB and the view about 3 MiB. Pages are numbered when an item arrives,
under the host lock. A sparse file of 1 TiB would queue 16.8 million
entries, about 4 GiB in the host. Reaching the ten-message figure, and
numbering pages only as they are reached, needs a windowed index in the
host and the view. The text rows show a second finding: the host reads
an adapter's event line whole, so its peak for text is about twice the
largest line, and the documented 16 MiB line limit is enforced for Codex
only. With the 1 KiB stand-in, the step that shows the last line in a
text conversation reports `not shown` on both builds. One run each.
Timings are descriptive. [Terminal cases](../tests/reads.py) cover a
call's output kept in a file, text items after a file item, an edit
between two draws, a pipe in place of the file and a range no file holds.

Later the same day the host stops reading a provider line at 16 MiB,
holds at most that much of it and ends the bridge with one error, so the
text peak above no longer grows with the line. A page of a long item is
also handed the code fence that the pages before it leave open. The
`line`, `fence`, `far` and `left` cases cover both. Neither change was
measured with the driver above.

A page reached cold is shown plain until the pages before it have been
walked. [`walk.py`](walk.py) times that at the end of one item, on macOS
26.6.2 arm64, an Apple M5 Pro, release, the working tree over `258af34`.
One run each. Resident size is from `ps` when the page was drawn, not
the footprint used above, and nearly all of it is the one entry for each
page that the view already held.

```sh
cd roost
ROOST_TEST_BINARY=target/release/roost python3 -IB research/walk.py 1 prose
ROOST_TEST_BINARY=target/release/roost python3 -IB research/walk.py 4 prose
ROOST_TEST_BINARY=target/release/roost python3 -IB research/walk.py 2 code
```

| Item | Last line shown plain | Drawn from its state | View resident | Start and back to the end |
|---|---|---|---|---|
| 1 GiB of prose, a fence at the end | 0.06 s | 1.46 s | 18,560 KiB | 0.03 s |
| 4 GiB of prose, a fence at the end | 0.09 s | 5.65 s | 59,968 KiB | 0.03 s |
| 2 GiB inside one Python fence | 0.07 s | 8.21 s | 32,512 KiB | 0.03 s |

So a jump to the end is plain for about 1.4 s for each GiB of prose and
4.1 s for each GiB of code, where every line is lexed. The runs predate
dropping a walk whose page has left the screen, which does not change a
walk that is watched to its end.

### Entries that leave the window

Can the host and the view hold about what ten messages use, whatever the
length, with nothing lost and nothing slower? Reject a message that no
reader can reach, an export that differs by a byte, a late change shown
twice, and a streamed reply or a load that slows as the conversation grows.

The driver gained checks and steps. It compares the export with what was
sent, byte for byte. It searches for a line of an early short message,
keeps an old message, pages down 200 times from the oldest row and streams
a reply of 20,000 deltas after everything else. `--sparse` makes the long
item a file with a hole between two lines of text, so its size costs no
disk.

```sh
cd roost
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py 10 0.001
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py --mixed 4000 60
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py --mixed 40000 60
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py --mixed 10 1
ROOST_TEST_BINARY=target/release/roost python3 -IB research/conversation.py --mixed --sparse 10 4194304
```

macOS 26.6.2 arm64, rustc 1.100.1, release builds. Before is `93a7ad3`,
one run. After is the working tree on `93a7ad3`, the range of two runs.
KiB, peak, with retained within 48 KiB of it in every row.

| Conversation | Build | Host | Terminal owner | Renderer | Loaded s | Jump to oldest ms | Search s | Streamed deltas a second |
|---|---|---:|---:|---:|---:|---:|---|---:|
| 10 messages | before | 1,920 | 1,216 | 1,904 | 0.04 | 3 | 0.15 | 317,000 |
| 10 messages | after | 1,728–1,744 | 1,216 | 1,872–1,952 | 0.03–0.04 | 0–1 | 0.15 | 328,000–476,000 |
| 4,000 + 60 MiB, mixed | before | 5,520 | 1,216 | 6,016 | 0.06 | 1 | 0.15–0.60 | 89,000 |
| 4,000 + 60 MiB, mixed | after | 2,384–2,400 | 1,232 | 3,040–3,120 | 0.05 | 1 | 0.15–0.51 | 274,000–370,000 |
| 40,000 + 60 MiB, mixed | before | 20,464 | 1,216 | 33,760 | 2.54 | 1 | 0.17–0.52 | 17,500 |
| 40,000 + 60 MiB, mixed | after | 2,656 | 1,200–1,232 | 3,216–3,280 | 0.23 | 0–1 | 0.15–0.40 | 282,000–400,000 |

After, every run exported all the short messages and the long one exactly,
found the first, middle and last line of the long message and a line of
an early short one, kept an old message and reached the newest row again.
Opening the conversation took 0.03 s on both builds at every length. The
export of 60 MiB took 0.25 to 0.28 s after and 0.27 to 0.31 s before.

A file's size costs nothing. One item of 1 MiB gave 2,320 host and 2,576
renderer. One sparse item of 4 TiB gave 2,144 and 1,760, loaded in 0.03 s.
Numbering it on arrival means 67 million entries by arithmetic. That was
not run.

Keep of 100 early rows at 40,000 read 363 MB in 667 ms with the host
locked. It now reads the 4.1 MB file once in 7 ms outside the lock.

**Where the rest goes.** The host is 0.6 to 0.9 MiB above its ten-message
figure and the view 1.1 to 1.4 MiB above its own, so the view is not yet
within 1 MiB. Neither grows with length: a host loaded with 200,000
messages peaked at 1.9 MiB before any reader attached. Live heap is not
the difference. `vmmap` gave the host 249 KiB allocated at both 4,000 and
40,000 against 37 KiB at ten, and the view 352 KiB against 194 KiB. The
rest is pages the allocator keeps after a larger moment: one frame of the
window on attach, 68 KiB page buffers for search and the long item, and
the export's page. Running with one allocator magazine reduced it, which
is an observation and not a setting Roost uses. The view holds
the host's window at about 0.95 KiB a message. A smaller message record,
or a window of its own below the host's 512, would bring it within 1 MiB.

**Limits.** Two runs after and one before. Timings are descriptive. No
search answered in under 0.147 s on either build at any length. A page of a long item is still laid out whole, so a view inside one holds
a few 64 KiB pages. The file of earlier entries is not synced and does
not outlive its host. `show`, `events` and the graphical view get the
window under a line that counts the earlier entries. [Terminal
cases](../tests/reads.py) cover 4,000 entries crossed by scrolling, search
and Keep on old ones, an entry changed after it left the window, a second
reader on an older piece, a killed host's files and an unrelated directory
under the old and new names. `mixed`, `late` and `shelf` fail on `93a7ad3`.

## Saved sessions and editing · 2026-12-18

On macOS 26.6.2 arm64, release based on `e83ee25`, `python3 -IB
research/loopback.py 2` found the isolated app-server threads in both
directory scopes and resumed history on a fresh host. `gui/check` and
`python3 -IB tests/smoke.py` checked saved session browsing and slot reuse
with a scripted provider. The terminal test edited a partial transcript
before its final revision and checked the copied result. `python3 -IB
tests/voicecore.py` exercised the voice protocol. No physical microphone
or personal conversation was used.

## Repeat

From the Roost directory with Rust, Python 3.11+, local sockets and PTYs.
The last command also needs `cdx` or a compatible `ROOST_CODEX`.
Each driver keeps any files in the checkout's default target. Successful
runs remove their private fixture directories. The loopback driver supplies a
fresh home, a read-only Codex configuration and a scripted localhost Responses
endpoint. It uses no account. Omit `--tool` to omit the single printf probe.

```sh
mkdir -p target
export TMPDIR="$PWD/target"
cargo test --workspace --locked --offline --quiet
cargo clippy --locked --offline --all-targets -- -D warnings
cargo build --release --locked --offline
python3 -IB tests/smoke.py
python3 -IB research/history.py 60
python3 -IB research/typing_latency.py
python3 -IB research/typing_latency.py --record
python3 -IB research/tool_switch.py
python3 -IB research/loopback.py 60 --tool
```

From the parent workspace, run `cargo test --locked --offline -p lodestone-json`
for the shared parser and `python3 -IB tests/boundaries.py` for dependency edges.

## Graphical view · 2026-12-18

Can a host retain its own references, layout and navigation while reusing the
same view on web and desktop? Repeat with [`gui/check`](../gui/check) from
Roost. On a working tree based on `d981289`, macOS 26.6.2 arm64, Rust
1.100.1 release, Node 26.13.1, Swift 6.3.2 and Chrome 159.0.8154.108,
the [two-mount checks](../gui/tests/embed.mjs) exercised different views
using identical keys, reordering, stale text, source punctuation, malformed
drops and a table exhausting its presentation budget. A selection in a
streaming paragraph initially disappeared when the next text arrived.
The test checks that it survives plain appends and formatted replacements,
then ceases to match after the selected text changes.

The [standalone check](../gui/tests/integration.mjs) drove the actual release
through a fresh private host and scripted provider. It covered Unicode
submission, active turn queueing and interruption, a 60-slot roster, a
pointer drag from a selected substring, links across conversations,
eviction, request handling, draft retention and refusal to attach to a
replacement host. The [AppKit check](../gui/tests/WebKit.swift) exercised
offline updates, syntax, a Unicode range, native event delivery, source
geometry and live WebKit attachment. A host-level collapsed selection
initially lost a real WebKit range. The regression now checks both ends
in the composed range. The Mac save panel and physical Mac dragging still
need an interactive check.

One Chrome run at 900 × 720 loaded 512 rows of 504 ASCII characters into
the offline embed and replaced only the final row 120 times. The initial
synchronous insert and scroll took 7.4 ms. Updating and reading the tail's
layout took 0.1 ms at the median and 0.2 ms at p95. All 511 other body nodes
survived. After forced collections Chrome reported 601, 1436 and 755 KiB
of used JS heap before, during and after the view, with 19, 9747 and 19
DOM nodes. These timings exclude presentation to the display. Heap figures
exclude native browser, adapter and provider costs. The structural assertions
are the guard. Timing and heap samples are descriptive.

## Voice while working · 2026-12-18

Can a terminal keep a microphone helper open without waking to poll it?
Finishing should insert text into the original draft even after a switch.
Reject a missing selection, an automatic read of the draft, a lost terminal,
a premature or partial transcript, audio sent without the selected handshake,
an automatic send or leaked text in the timing trace.

From Roost on macOS with Swift, run the standard checks above and

```sh
plugins/voicecore/check
python3 -IB research/voice_latency.py 10
python3 -IB research/loopback.py 60 --tool --dictate
```

The [offline check](../plugins/voicecore/check) uses the installed helper,
a local WebSocket fixture, the real PCM converter, private terminals and a
manual AVAudioEngine. Test the 1 kHz tone at 8, 16, 24, 44.1, 48 and 96 kHz.
Check the packet sizes, final duration, zero crossings and RMS at 16 kHz.
Exercise a mismatched ID, non-finite and incomplete audio, missing and
numeric private acknowledgements, multiple finals, wrong words, interrupted
recognition and cancellation. The mixer must return 115,200 samples in order
and close with pending buffers. Offline mode reports rendered buffers. Only
a real device can report played-back buffers. A borrowed semaphore permit
previously trapped when an interrupted engine discarded its callback.

On Apple M5 Pro, macOS 26.6.2, rustc 1.100.1, release builds based on
`129b6e2`, use the same 96 × 22 PTY and Python speech double. Wait for the
helper to signal ready. Time Ctrl-W d through visible insertion, including
process exit. Discard the warmup and measure 40 takes. The ten-second idle
interval samples just the foreground renderer with proc_pid_rusage.

| Variant | Idle CPU ms | Finish median ms | p95 ms | RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| Voice integration still polling every 32 ms | 5.55 | 34.23 | 34.32 | 2,112 |
| Wake on output and paint on insertion | 0.00 | 3.13 | 3.36 | 2,096 |

The two binaries had SHA-256 prefixes `a9169b0eeacc` and `baa20877f54f`.
Polling after a pipe closes is still bounded by the helper deadline.
Recognition time, microphone startup and physical display lag are outside
this measurement. The near-zero CPU reading applies only to a quiet helper
and a settled host.

The longer checks below deliberately run in real time, outside the quick
suite. The previous five-minute kill lost the entire take. Ask for the
words after 270 seconds, keeping the original 300-second hard limit for
an unresponsive process. Require no submitted message in either case.

```sh
python3 -IB research/voice_latency.py 240
python3 -IB research/voice_latency.py --limit
python3 -IB research/voice_latency.py --stall
```

On the final release the four-minute run recorded 0.00 ms additional
renderer CPU, 2,112 KiB RSS and 2.72 / 2.88 ms median / p95 Finish time.
The automatic finish returned text at 269.98 seconds. With the helper
deliberately ignoring Finish the client reaped it at 299.99 seconds and
the earlier typed draft still survived a stash and restore.

During 60 concurrent loopback Codex streams with a local dictation double,
one RSS sample in KiB was 2,688 host, 2,144 terminal owner, 2,224 renderer
and 210,944 app server. These are separate resident sets with possible
shared pages. The speech double is excluded. Twelve key-to-PTY observations
ranged from 0.06 to 0.20 ms. With 490 settled display items and no recording,
the typing driver measured 0.073 ms p95 for 160 keys. Timing is descriptive.

The live `roost voice verify --shared` run returned the expected words with
the numeral 7 from 2.325 seconds of synthetic speech. The deployed private
recognition route was unavailable. Repeat the private check after a service
change and test hardware only from an interactive session.

## Input during long conversations · 2026-12-17

Does a settled prompt pay the stream timer or the cost of laying
out the entire retained transcript? Require exact draft and cursor bytes,
visible page markers, all events after submitting the paste, restoration
and no initial layout of off-screen history. Reject a fast partial frame.
[Window tests](../terminal/ui/window.rs) compare sparse IDs, clipping, held
positions, short pages, folds and extreme deltas with a fully measured
QAT viewport. Cold layout on 512 items touches at most five in the
18-row fixture. A visible large item still needs its own layout.

On macOS 26.6.2 arm64, dirty worktree based on `9b45ffa`, release LTO,
96 × 22 foreground PTY. Both releases include earlier UI work absent
from that commit. Use `ROOST_TEST_BINARY` for each driver. Compared
`target/roost-pre-record` (SHA-256 prefix `dd2bfd3bfa38`) with
`target/release/roost` (`504d4ef9a651`) in new, old, old, new order,
one [typing](typing_latency.py) and [tool switching](tool_switch.py) run
at each step. Fresh isolated hosts, settled scripted peer, warm local
binaries, system load averages 5.46–6.05. Ranges below are per-run medians,
except the single paste per run. Key timing includes the PTY round trip
and Python observation. The recorder was off.

| Probe | Previous ms | Updated ms |
| --- | ---: | ---: |
| 160 keys, 2 items, 823 bytes | 9.063–9.065 | 0.055–0.060 |
| 160 keys, 490 items, 201,635 bytes | 9.068 | 0.055 |
| Page up and down, long history | 9.090–9.125 | 0.118–0.122 |
| 80-byte burst, long history | 9.303–9.363 | 1.714–1.787 |
| 1,022-byte bracketed paste, long history | 24.664–24.909 | 18.407–19.460 |
| Switch across 60 slots with folded tool results, four laps | 9.444–9.470 | 0.420–0.459 |

Long-history p95 went from 9.098–9.115 to 0.062–0.066 ms. Terminal owner
plus renderer CPU over 160 keys and two clears went from 12.38–12.42 to
7.46–7.52 ms. Combined endpoint RSS went from 5,200 to 4,816–4,832 KiB.
Short-history RSS rose from 3,872 to 4,080 KiB. The long typing phase sent
11,526 PTY bytes, previously 10,692. The native cursor requires positioning.
Release size rose from 1,018,416 to 1,150,992 bytes. End-of-second-lap
host plus owner and renderer RSS on the tool fixture rose from
23,824–23,984 to 24,256–24,272 KiB. RSS can count shared pages twice.

A separate `--record` run checked the first 160 frames for no rewrapping,
the trace for zero dropped records and absence of fixture text, and the
offline summary. Long-history median was 0.055 ms. Renderer CPU was 3.85 ms
versus 1.81–1.86 ms without capture, and renderer RSS 2,480 versus 2,064 KiB.
Capture has a cost. Keep it off except when diagnosing a slowdown.

A 60-stream localhost run of `loopback.py 60 --tool` used the real Codex
app server. Sampled RSS in KiB was 2,816 host, 2,128 terminal owner,
2,096 renderer and 210,128 app server. The 12 key samples ranged from
0.08 to 0.63 ms. A new skill initially invalidated the listing during
discovery. [The fixture](../tests/fake_codex.py) forces that event before
the first response. The host discards the obsolete path and reads the
changed list once under the same deadline. The real app server returned
the new skill and models. Local fixtures exercise invocation and model
selection. No remote inference, physical Mac keyboard, display latency or
multi-hour growth was measured. The earlier gradual slowdown remains
unreproduced. Use `/record` around it if it recurs.

## Pointer input · 2026-12-17

The [terminal suite](../tests/smoke.py) sends SGR mouse reports to a
96 × 22 foreground PTY. The previous header click left the transcript
open. The picker now handles filtered and scrolled rows, including the
attention filter. Checks also cover editing around a wide character,
multiline drafts, message details, split coordinates in both layouts,
release over a different pane, wheel focus and turning capture off.

Exiting on mouse-down leaked the release report into the shell's next
read. Detach now consumes a matching release. The test verifies cancellation
off the button, repeated clicks with an unsent draft, restored terminal
settings and the exact next input received by the shell. These are protocol
tests. Physical mouse gestures intercepted by a terminal emulator or its
window manager remain outside their coverage.

## Formatted blocks and attention · 2026-12-17

The previous client exposed fence punctuation and could not draw a
flowchart. The [terminal check](../tests/smoke.py) now checks a mixed
message, toggles back to source and reattaches with diagrams disabled.
An 18-column split rejected a four-column grid until the renderer shed
padding. The app tests cover a wide cell, wrapped highlighted code,
branch and join placement, incomplete fences, cycles and graph limits.
The picker starts without unread history. It takes a snapshot to keep
the intended destination steady while other slots change.

One paired run on the same Mac and release settings as below compared
the previous switching build with release SHA-256
`b22d936da96e1e9d83d957242f5a9da120810bad1c245926d10ec7e8b1f3d720`.
The binary grew from 985,344 to 1,001,904 bytes. The 60-stream loopback
sample was 6,672 KiB combined Roost RSS in both builds. Median key to PTY
was 9.18 and 9.205 ms across 12 keys each. All replies completed. The
updated run logged a Codex shell snapshot error as described below.
The second lap of the separate 960-result switching test measured
9.696 and 9.663 ms median, with 24,992 and 25,040 KiB of Roost RSS.
These workloads check ordinary streaming and folded output. They do
not measure sustained diagram rendering or establish a latency bound.

## Returning to a busy conversation · 2026-12-17

The [terminal test](../tests/smoke.py) caught a 240-row tool opening at
row 226. It now checks row 000, pages forward, switches slots and verifies
the same text, item ID and draft on return. A second fixture evicts the
selection while away. Details previously opened on the newest reply.
Selection-dependent actions now require clearing the expired selection.
The request test covers an unsent draft and a second client resolving a
request during typing.

The same machine and release settings as below were used for three
alternating pairs of the identity release and the updated client. Both
executables were 985,344 bytes. The updated SHA-256 was
`470c67644e1560f8215407aa623f8e85ade3303837319f934a54828c5f7cc831`.

**Large tool results.** [Tool switching](tool_switch.py) feeds each of
60 slots sixteen 30,000-byte command results through the local stdio
fixture. It checks the eight retained bodies in every slot. A 96 × 22
terminal visits all slots twice, waiting for the correct slot-specific
final reply after each Tab. Each lap measures 60 switches. This isolates
switching through settled output with tools folded. The provider is a
scripted peer. Its memory is excluded.

| Measurement | Previous | Updated |
| --- | ---: | ---: |
| Median of six lap medians, ms | 9.52 | 9.60 |
| Slowest switch out of 360, ms | 10.05 | 18.09 |
| Median host RSS after lap two, KiB | 19,184 | 19,248 |
| Median terminal pair RSS after lap two, KiB | 5,776 | 5,728 |
| Median combined Roost RSS after lap two, KiB | 24,976 | 24,960 |

The updated renderer grew 48, 32 and 32 KiB from lap one to lap two.
The largest delay occurred in the first updated trial. The next two
updated trials peaked at 10.01 and 10.04 ms. The cause of the outlier
remains open. Two laps do not establish a long-run memory plateau.

**Streaming.** The separate 60-stream Codex loopback below yielded 9.10
and 9.09 ms median key-to-PTY time (36 keys per build). Combined Roost
RSS medians were 6,672 and 6,576 KiB. One updated trial logged the
intermittent Codex shell snapshot error. All six runs completed. A
separate four-stream run verified tool output through the app server.

## Identity and tool folding · 2026-12-17

**Short live conversation.** One sample from the previous release after a
greeting and a few reads. Terminal owner 1,264 KiB, renderer 2,064 KiB,
host 2,416 KiB, Codex app server 254,560 KiB. That gives 3.25 MiB for the
terminal pair and 5.61 MiB including the host. This is a young session.
Its content, tools and configuration differ from the controlled workload.

**Controlled comparison.** Three runs per build, alternating old and new on
the same Apple M5 Pro, Darwin 25.6, Rust 1.100.1, Codex Channels 0.177.2.
Each run used `python3 -IB research/loopback.py 60` with a fresh isolated
home and 60 simultaneous scripted responses. To compare a preserved release,
set `ROOST_TEST_BINARY` to its absolute path for both host and terminal.
No status helper was configured. One terminal typed 12 keys, switched slots
and returned to its draft. The driver sampled RSS at this point during the
burst, then checked scrolling, detach and isolation of the final replies.

| Metric | 9b45ffa | Updated release |
| --- | ---: | ---: |
| Binary bytes | 886,032 | 985,344 |
| Host before attach, 60 streams, KiB | 2,512 | 2,544 |
| Host during burst, KiB | 2,624 | 2,704 |
| Terminal owner, KiB | 1,952 | 2,032 |
| Renderer, KiB | 1,792 | 1,920 |
| Terminal pair, KiB | 3,744 | 3,952 |
| Roost total, KiB | 6,368 | 6,656 |
| Separate Codex app server, KiB | 212,464 | 213,888 |
| Key to PTY median, ms | 9.12 | 9.14 |
| Key to PTY range, ms | 8.13–9.76 | 8.15–9.34 |

RSS rows are medians of three samples. Roost totals in order were
6,416 / 6,368 / 6,336 and 6,656 / 6,672 / 6,656 KiB. Summing RSS can
double-count shared pages. These samples exclude the terminal emulator,
fixture and descendants of the app server. Key times pool 36 observations
per build. The experiment does not measure display latency, peaks, long
histories or sustained tool output. All six runs finished. The first old
run logged Codex shell snapshot errors as described below.

Release SHA-256 values, old then new.

```text
854d456edd2323ac75783d35a4ffb669aa7686df42d47896e95d03f4c8fae216
f766664d988118c6b0473315f7037f669ee77772c41b3534a30f2c4a4b1fc287
```

**Regression checks.** Seven app tests and 97 rendering tests passed.
Private terminals caught a status helper launched before the terminal
fork. The renderer now starts it. A delayed first reply was held through
a slot change to check stale output. Other checks covered names across
restore, click expansion of an MCP table, the detail panel, source cursor
mapping and a 13-column grid with wide characters. A separate two-way
compatibility check attached old and new clients to opposite-version
hosts and exchanged messages through the fixture.

Parent `just check` passed all 589 tests. The Cargo guard rejected the 12
injected edges under each of normal, build and development declarations.
The QAT page-reuse test passed independently in `just bench-switches`.
Across three passes of 4,096 switches each, all frames matched. Each pass
ended at 2,654,736 bytes of physical footprint for the pager pair. Median
switch times were 0.0774, 0.0741 and 0.0767 ms. This checks the specific
file-switch path. The QAT shipping sources were unchanged.

## Earlier observations on 2026-12-17

Mac arm64, Apple M5 Pro, Darwin 25.6, Rust 1.100.1 release, Python 3.14.10,
Codex 0.177.2, checkout based on `cfb441b72436` with local library and client
changes. Release executables measured 886,032 bytes for Roost and 88,880 for
the optional Swift helper. The Rust release uses only local dependencies.

- [Loopback](loopback.py) held 60 distinct response streams open after
  3.031 s on the final run. Host RSS moved from 2,000 to 2,512 KiB. Its
  direct child moved from 57,536 to 210,912 KiB. These are samples before
  attaching, excluding the view, fixture, grandchildren and later peak memory.
  The terminal typed, switched, scrolled, returned to live output and detached
  while streams updated. Twelve sequential key-to-PTY observations ranged
  from 8.82 to 9.80 ms. An earlier 60-way run saw 7.50 to 18.20 ms.
  The physical display and actual model latency are outside those timings.
- All 60 streams ended with the expected reply and no cross-slot text. A new
  host resumed a saved thread. The test paged eleven turns, branched at the
  first, saved and restored two IDs, reopened the last user message and then
  edited a paged-out message by ID. The earlier draft survived in its slot.
- [History](history.py) streamed one synthetic 60 MiB record through stdin
  with an escaped Unicode match across buffers and the ID after the body.
  The final sample took 0.125 s including generation, pipes and process launch.
  Child maximum RSS was 1,982,464 bytes. This checks normalized JSONL search.
  Codex RPC pages and export still have separate 16 MiB ceilings.
- [Terminal checks](../tests/smoke.py) exercised two private terminals,
  split focus and independent drafts, eight concurrent cold starts, terminal
  restoration, interrupt, steer, stale and pasted approval rejection, saved
  conversations, tool folding, rendering, external history, clipboard, speech
  doubles and the Claude adapter against a scripted CLI.
- Four app tests and 96 shared rendering tests passed. The parent
  lodestone-json suite passed 56 tests including field decoding at different
  buffer cuts. The adapter uses QAT's 16 KiB input windows after the shared
  oversized Markdown test caught a mismatch. Other reproduced failures now
  covered include a disconnected view after `/save`, lost draft when submitting
  a recalled prompt, and the old single-record size rejection in search.

## Open cases

Some 60-way starts logged Codex shell snapshot validation failures. The
missing path was a pending snapshot in the isolated Codex home. The driver
matches the reported thread ID to a live slot before choosing where to run
`printf roost-command-ok`. On one affected run, slot 3 returned the expected
tool output in both the app-server view and the follow-up model request.
The final run had no such error. The cause and effects on environment-dependent
commands remain open. No Codex policy or snapshot setting changed.

The Swift helper built and launched with `--check`. Check real microphone
permission, audio quality, on-device language availability and speech playback
in an interactive user session. Live Claude and paid model calls, sustained
tool workloads, long-context app-server memory and provider rate limits remain
unmeasured. The standalone client checks do not cover the whole QAT workspace.
