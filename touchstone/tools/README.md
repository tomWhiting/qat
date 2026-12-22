# Longhand CLI

The [four tools](../SPEC.md#four-tools) share one Git history. Each call
takes a JSON object with a brief `description`. The executable runs locally.
Shell commands and configured launchers have your account's permissions.
The project and the session checkout are separate.

## Home and profiles

Longhand uses `~/.touchstone` or an absolute `TOUCHSTONE_HOME`. Its
`sessions/<id>/prime/` holds the Git repository with dated Markdown.
`job-<id>/` directories beside `prime/` are linked checkouts of that
same repository. Leave existing imported histories in place. Moving a
checkout can break Git's links to its worktrees.

The [system prompt](system.md), [author](profiles/author.md) and
[reviewer](profiles/reviewer.md) ship in the executable. No setup files
are required. To add preferences for new conversations, write UTF-8 JSON in
`~/.touchstone/settings.json`, for example

```json
{"system_prompt":"Use Australian spelling."}
```

Longhand appends these preferences after a Markdown divider below the
compiled runtime instructions. The first launch pins the exact result as
a Git blob shared by the entire conversation. Forks, including work from
older bindings, and resumed sessions keep those bytes across settings
and binary changes. Existing native conversations without a pin use the
last recorded root prompt, including any old full override.

Run `longhand --prompt` to preview the default or inspect the session selected
by `TOUCHSTONE_HISTORY` without pinning anything. To read the exact bytes
after launch, use `git -C "$TOUCHSTONE_HISTORY" cat-file blob refs/touchstone/system`.

A profile is an ordinary
Markdown file. Write `~/.touchstone/profiles/reviewer.md` to replace the
built-in reviewer, or `~/.touchstone/profiles/critic.md` to add a new name.
Lookup uses the first matching file in this order.

1. The project's `.touchstone/profiles/` or its explicit replacement `TOUCHSTONE_PROFILES`.
2. The Longhand home's `profiles/`.
3. Compiled defaults.

Use trusted project profiles. Invalid overrides fail before dispatch.
Removing an override reveals the next definition. Profile names use
ASCII letters, digits,
underscores or hyphens. Optional front matter uses `---` delimiters.

## Try it

From `qat/touchstone`, build once. Run `init` from the project where the
work should happen. With no existing selection it creates a new session
and prints the checkout. A client passes this path automatically.

```sh
cargo build --release --offline --locked -p touchstone-tools
export PATH="$PWD/target/release:$PATH"
export TS="$PWD/target/release/longhand"
export TOUCHSTONE_HISTORY="$(env -u TOUCHSTONE_HISTORY "$TS" init)"
```

To reopen it, set `TOUCHSTONE_HISTORY` to that same path. Calling `init`
with an explicit path initialises a new or empty directory there.

Run two independent commands and give the results a single name.
This works offline. Open the group again in another process by following
the bindings collection.

```sh
"$TS" run '[
  {"tool":"shell","description":"Identify the branch","command":"git branch --show-current"},
  {"tool":"shell","description":"Read the revision","command":"git rev-parse HEAD"}
]' | "$TS" bind '{"description":"Keep these together","name":"Starting point"}'

"$TS" follow '{"description":"Find my starting point","ref":"bindings"}'
```

A binding has an identity even without a name. The first call returns its
members with their contents. The second lists bindings and their member
links. Open any item using its full reference. With `jq` installed, try the
following in the same shell after the first example.

```sh
"$TS" follow '{"description":"List bindings","ref":"bindings"}' |
  "$TS" shell '{"description":"Collect the member references","command":"jq -sc \"[.[].links[] | select(.relation == \\\"member\\\") | .ref] | unique\""}' |
  "$TS" follow '{"description":"Read those results"}'
```

## Text as a variable

Inside a Longhand Shell, `"$LONGHAND"` runs this session's CLI. Outside it,
use a built `longhand` with `TOUCHSTONE_HISTORY` selected as above. `ts` is
another entry point to the same implementation, not a separate service.

```sh
# Offline: save a value and recover its exact bytes, including final newlines.
task=$(printf '%s\n' 'Review this paragraph for clarity.' | longhand text -)
longhand text "$task"
```

The shell variable holds a revision, not the body. `text REF` also reads a
message or pinned passage. An edit on disk never changes what REF means.
A note is a dated Markdown file listed by `longhand show messages`, not a
turn or an instruction. Fences, quotes and command substitutions in the
input stay literal. New values and plain task input must be nonblank UTF-8,
without NUL, at most 1 MiB. For binary streams use `tap` and `read`.

```sh
# No model calls. Positions are UTF-8 byte offsets, end excluded.
source=$(printf 'one two three' | longhand text -)
passage=$(longhand passage "$source" 4..7)
longhand text "$passage"  # two, without a newline
rules=$(printf 'Answer in one sentence.' | longhand text -)

# This step starts a background assignment and can incur inference costs.
job=$(longhand agent --profile shell-only --anchor "$passage" --instructions "$rules" --from "$task")
longhand ps             # recent assignments on this branch, not an OS process list
longhand show "$job"    # inspect status and result; unknown is not proof of failure
```

Omit `--anchor "$passage"` to use ordinary conversation context. A range
on a passage counts from its own first byte and cannot reach outside it.
A Roost comment is a binding: `members` lists the selections, then the note.
From the same history, with or without Roost, `longhand find-comments 'amber lantern'`
returns the same [literal matches](../../roost/COMMANDS.md#finding-a-comment)
as `/comments amber lantern`. Each hit begins with the original binding ID.
The `older` line is a cursor, **not a hit**: continue with
`longhand older-comments "$cursor" 'amber lantern'`. A `!` line reports
unavailable files. Nothing is dispatched or recorded by either read.

Use the note ID as data, task or instructions; its origin doesn't decide.
[Edit in Roost](../../roost/COMMANDS.md#editing-a-comment), save and use **F5**
to copy the new ID. `longhand text "$id"` reads those exact bytes. The last ID
from `longhand members "$group"` still reads the original. Pass the desired
ID to `--instructions` explicitly; editing alone never dispatches anything.

`--instructions REF` (JSON `instructions`) inserts pinned Markdown before the
task, after any profile body, with the same divider. It is literal prose,
not a profile: front matter cannot change tool access. A retry keeps the ID.
Later unanchored workers get the plain task in reconstructed context, not
these directions. This scopes automatic delivery, not read permissions.

`agent -` reads a prompt from stdin; `agent -- 'literal text'` takes one
argument. `--description`, `--anchor`, `--instructions`, `--profile`,
`--provider` and `--model` precede the input. Use each option at most once;
repeats are rejected before reading a prompt from stdin. These forms return a bare
assignment ID. JSON calls continue to return the full receipt. Use `show`
on the submitting branch for changing status. To share the original Markdown across
branches, pass back the revision from `answer JOB`, not the job ID or
completion receipt. To share the receipt itself, pass the `result` ID.

The [shell-only profile](profiles/shell-only.md) hides the other native
tools and disallows native chaining through `pipe`. Bash can still launch
programs, including Longhand. This is not a sandbox. The default remains
four tools. Neither the CLI nor the shell requires a layered filesystem.

## Come back to a job

In the submitting history, `longhand ps --brief` lists up to 32 recent
assignments, newest first. Each row is status, full job ID and the
`--description` you gave, separated by tabs. Use distinct descriptions
when launching siblings. There is no preview of their prompts or replies.
`unknown` means no recorded completion here, not proof of a running process.
Plain `ps` still returns the JSON receipt.

```sh
longhand ps --brief
# Set job to the ID in the second column of a done row.
reply=$(longhand answer "$job") && longhand text "$reply"
```

`answer` returns the worker's original Markdown revision, not the job ID
or its completion receipt. Resolve it on the branch that started the job.
Once resolved, that revision can travel anywhere in the same repository.
Neither `ps --brief` nor `answer` creates a history event or dispatches work.
If the job hasn't succeeded, inspect `longhand show "$job"` for details.

With Follow, use `answer:JOB` instead of the bare job ID. For example:

```sh
longhand show "answer:$job"
```

This records a normal Follow receipt. Its outer `ref` identifies the lookup;
`items[0].ref` identifies the original Markdown. Use the latter for `text`,
`bind` or `--anchor`. The lookup takes the full job ID, not a completion
receipt. It never retries a job or substitutes another successful answer.

```sh
# Optional: keep this one reply in the client's list, without inference.
longhand bind --name 'Chosen finding' "$reply"
# Optional: a new assignment, which can incur inference costs.
longhand agent --description 'Check finding' --anchor "$reply" -- 'Check the evidence.'
```

In the same Longhand session in Roost, press **Ctrl-W v** or use `/longhand`
to find **Chosen finding**. Opening it does not start another assignment.
The worker checkout need not be open; its history branch must be retained.

The new worker receives the chosen text as context, not instructions.
It can still use its tools to inspect other files and history. Selection
controls the initial input, not permissions.

## Groups and scripts

In a selected session with at least three messages:

```sh
group=$(longhand bind --last 3) && longhand members "$group"
```

`bind` prints one revision. Open that same ID in Roost or use it as an
anchor. No need to keep it again. `--last N` takes 1–256 original user
and assistant messages on this branch, oldest first. Notes, commentary,
tool calls and later edits don't count. Too few messages means no binding.

For precise inputs, pass full IDs: `longhand bind --name review "$plan" "$task"`.
Names are optional. `members` prints one direct ID per line, preserving
order and duplicates. A group inside a group stays one ID. These forms use
arguments, not stdin. Keep using the JSON form for receipt pipelines.

```sh
# Optional: these start two assignments and can incur inference costs.
longhand agent --description Questions --anchor "$group" -- 'Identify the open questions.'
longhand agent --description Review --anchor "$group" -- 'Check the proposed experiment.'
```

An extension is an executable file. On Unix, `longhand ext` lists the
names without executing anything. `longhand ext NAME [ARG ...]` runs one
in the current directory with the caller's streams, arguments and exit
status. `"$LONGHAND"` inside it points to the invoking CLI. No manifest,
registration or server restart. No session is needed for discovery.

To try [join](examples/join), from `qat/touchstone` with a selected session:

```sh
# Inspect the script first. Choose an unused name in your own trusted directory.
dir="${TOUCHSTONE_HOME:-$HOME/.touchstone}/extensions"
mkdir -p "$dir" && cp -n tools/examples/join "$dir/join"
longhand ext
longhand ext join "$group"
```

`join` emits direct Markdown bodies in order without inserting separators.
A non-Markdown member (including a nested group) stops the script with a
nonzero status. Earlier bytes may already have been written. Check success
before using the output as a new value or prompt.

Only install trusted programs. Extensions have your account's access and
inherit the environment, including any selected history. Longhand does not
search the project or `PATH` for them. Use a real directory and executable
regular files, not symlinks. Start scripts with an absolute interpreter,
e.g. `#!/bin/sh`. Names are 1–64 ASCII letters, digits, dots, underscores or
hyphens, starting with a letter or digit. Listing fails rather than returning
a partial result above 256 directory entries, including hidden files.

## Calls and receipts

| Tool | Beyond description | Behaviour |
| --- | --- | --- |
| `shell` | `command`, optional `background`, `brief` or `refs_only` | Run Bash in the current project directory. Piped items arrive as JSON Lines on stdin. [Output](#output-of-any-size) is kept as files. |
| `agent` | `prompt`, optional `anchor`, `instructions`, `profile`, `provider` and `model` | Commission background work on its own branch. |
| `bind` | `refs` array or pipe, optional `name` and `brief` | Keep an ordered association of pinned commits. No inference or rewriting. |
| `follow` | `ref` string, array or pipe, optional `input` | Inspect. Only explicit input to a single advertised action can launch work. |

A receipt has a `ref`, `links`, `actions` and `items`. Items retain their own
references, links and actions. Only relevant items carry status. Follow
`messages`, `actions`, `agents`, `bindings`, `taps` or `feedback` individually for a page of up to
32 summaries. Use the last item's `next` reference for another page. Follow
individual references in one call to inspect them in order.
`member_of` links show bindings on this branch. Where `more_bindings` appears,
follow it to inspect older bindings.

To return to a discussion, Follow `messages`, then the message’s `ref` for
its original text. Follow its `revisions` value for saved versions of the
same Markdown file on this branch, newest first. Each row has an exact
`ref` you can read, Bind or pass to Agent as an anchor. Use `next` for
another page of 32. An edit on disk appears after Longhand observes it,
for example on the next turn. Earlier bindings still resolve to their
original bytes.

A run has a separate result reference. The original stdout, stderr and exit
status remain available there even when a filter returns only a few rows.

### Choosing a receipt

With no options, Shell and Bind return the usual receipts. The CLI, Codex,
Claude MCP and Responses accept the same options per call. No setting or
previous call changes the next one.

Set `"brief":true` on Shell for an inline success without the retry schema,
file paths or link lists. Both streams, exit status and references remain.
Failures, filtered rows and file-backed output still use full receipts.
Follow the action `ref` for details. On Bind the same option returns the
ordered member links with empty `items`. Piping either receipt still passes
the original rows by reference, not this shorter presentation.

Set `"refs_only":true` on Shell to get **no preview of either stream**.
A finished command still reports `status`, its exit, the action and result
IDs, and `items[0].output.stdout` and `.stderr` with `bytes` and `ref`.
This includes nonzero exits. An incomplete or pending command still gives
its ordinary diagnostic or pending receipt. Follow the action ID for the
usual view, including retry information. Reading never retries the command.
For example, with `$TS` pointing to `longhand` in a private session:

```sh
receipt=$("$TS" shell '{"description":"Keep a listing","command":"seq 1 50000","refs_only":true}')
stream=$(printf '%s' "$receipt" | jq -r '.items[0].output.stdout.ref')
"$TS" follow "{\"description\":\"Read six bytes\",\"ref\":\"$stream:0..6\"}"
"$TS" read "$stream" | wc -l
```

`refs_only` commits even small or empty streams as files so the references
work after cache eviction. This costs extra Git work for small commands.
The option only changes what comes back immediately, not which bytes are
kept or which rows reach a later pipe. It does **not** redact sensitive
output. Both options are booleans. Asking for both at once is an error.

`read` takes exactly one argument. Put a byte range inside the reference,
e.g. `"${stream}:1..3"`. A separate argument is rejected without output.

### Feedback

To leave feedback, name a binding `feedback: NOTE` and include the result
refs that show the problem. Follow `feedback` for the notes and their member
links. These are ordinary session bindings, not telemetry or a new service.

```sh
"$TS" bind '{"description":"Flag an issue","name":"feedback: first warning is missing","refs":["RESULT_ID"],"brief":true}'
"$TS" follow '{"description":"Review issues","ref":"feedback"}'
```

## Keep an intermediate stream

Bash cannot recover bytes a filter has already discarded. Put a tap *before*
the filter in a Shell command. For example, to see five matches now and
search the same compiler output later without rebuilding:

```bash
set -o pipefail
cargo check 2>&1 | "$TOUCHSTONE_TOOLS" tap --drain | grep -m 5 warning
# In a later Shell call, substitute the reference from stderr or Follow taps:
"$TOUCHSTONE_TOOLS" read COMMIT:stdout | grep error
```

The tap forwards raw bytes with backpressure, spools to disk and prints the
byte count and `COMMIT:stdout` to stderr. Follow `taps` if stderr was hidden.
Use `read` for exact bytes or Follow `COMMIT:stdout:START..END` for a range.
`done` means the tap reached EOF, not that the producer succeeded. Bash
`pipefail` surfaces failures (including a filter stopped early by `head`).

By default a downstream broken pipe stops capture with a nonzero exit and
an `incomplete` reference to the prefix already read. For finite producers,
`--drain` continues reading up to 64 MiB **more** after the reader closes.
If more remains it also reports `incomplete`. This can wait on a slow or
idle producer. Like ordinary Shell output, data is retained in the session's
Git history and uses disk. Do not tap a stream if the filter removes secrets.

## Output of any size

Shell keeps everything a command prints and holds none of it. Both streams
go to files as they arrive, through one 64 KiB buffer each.

By default, text of up to 32 KiB per stream reaches the model whole in `text` and
`stderr`. It is recorded with the result event as before, at no further
cost in Git. Anything larger, or any output that is not UTF-8, is committed
as files. Git hashes them from disk into an output commit with the paths
`stdout` and `stderr`. The result event names that commit and takes it as
a second parent, so the bytes travel with the branch. Its message then
holds only the status, exit and sizes.

A full receipt shows long output as its first lines in `text` (up to 16 KiB) and
its last in `tail` (up to 8 KiB), cut at line ends and never inside a
character. A `note` states the size, the byte ranges shown and how to reach
the rest. `stderr` and `stderr_tail` follow the same rule. Each stream has
a reference and a size under `output`. Nothing is cut from what is kept.
Text shown in part never stands in for the output. A filter's unchanged
rows are read from the whole stream, however stderr was stored, and a
reference array for the next Follow counts only when all of it is shown.

```sh
receipt=$("$TS" shell '{"description":"Count far","command":"seq 1 5000000"}')
out=$(printf '%s' "$receipt" | jq -r '.items[0].output.stdout.ref')
"$TS" read "$out:1000000..1000100"       # exactly those bytes
"$TS" read "$out" | wc -l                # all of it, into any command
"$TS" follow "{\"description\":\"Read a passage\",\"ref\":\"$out:0..4096\"}"
```

A reference is `COMMIT:stdout` or `COMMIT:stderr` with an optional
half-open byte range `:START..END`. `longhand read` writes the bytes unchanged to
its standard output and records nothing. Inside a Shell command use
`"$TOUCHSTONE_TOOLS" read`. Follow returns a passage as text in a recorded
receipt, at most 32 KiB per call, with the total size and a `next` reference
for the remainder. A range outside the output is refused.

A full receipt for a finished Shell call also has `output.stdout.file` and
`output.stderr.file` with `bytes` beside each. `file` is an absolute path
to a read-only plain copy of the stream under the shared Git directory.
Its bytes in `0..bytes` are exactly what the command printed and never
change. Open it directly for a pager, a search or a display. The copy is
a cache. Longhand reads it only as a regular file in real directories.
That guards against links and narrows races. The copy's bytes are not
rehashed, so a regular file put in its place is trusted.
A link or anything else in its place counts as missing. Where it is missing, for example in a clone, the receipt omits
`file`. Recorded text is still in the receipt, and a committed output
streams from the Git object with the bytes before a range discarded as
they pass.

## Pipes and parallel work

Use Unix pipes between processes or put the next call in `pipe`.
`run` is the CLI wrapper for one call or an array of independent
pipelines. Results keep request order.
Only publication to the same branch is serialised. An invalid branch gives
an error in its slot and a nonzero CLI exit. Other branches retain their
receipts. Check shell `status` separately because command failures are data.

```sh
"$TS" run '[
  {"tool":"follow","description":"Read the bindings","ref":"bindings",
   "pipe":{"tool":"shell","description":"Count bindings on this page","command":"wc -l"}},
  {"tool":"follow","description":"Read the actions","ref":"actions",
   "pipe":{"tool":"shell","description":"Count actions on this page","command":"wc -l"}}
]' | "$TS" bind '{"description":"Keep both counts"}'
```

A pipe hands off receipt IDs. The receiver reopens the recorded items.
Unchanged JSON lines keep their references. Rewritten output gets a new
result ID. A successful Shell command can produce a JSON array of reference
strings for the next Follow, as in the [shared-link query](../SPEC.md#follow-a-reference).
Data cannot trigger a retry. For background work, keep the returned call
ID and Follow it later. A batch joins the returned receipts without waiting
for background jobs to finish. There is no deferred pipeline scheduler.

## Agent launchers and profiles

Agent inherits the calling session’s provider and model. Set `provider`
to `claude`, `codex` or, on macOS, `responses` to switch for that assignment.
A different provider uses its own default unless you supply `model`.
Responses uses the first listed ChatGPT plan model when switching without a model.
The child gets the selected rows in order. Its profile and model choice
stay local to its branch. An explicit retry preserves the overrides.
A custom launcher refuses native route overrides.

```sh
"$TS" agent '{"description":"Check the original claim","provider":"claude","anchor":"REPLACE_WITH_BINDING_ID","profile":"reviewer","prompt":"What did the measurements show?"}'
```

For a custom launcher, set `TOUCHSTONE_AGENT` to a trusted executable path.
It takes precedence over the built-ins and receives the prompt as its sole argument. The child has a separate
history checkout at `TOUCHSTONE_HISTORY` on a retained branch. The explicit
anchor sets the branch origin, otherwise a single piped reference or the
current tip supplies it. Piped rows supply stdin. With only an anchor, the
launcher receives its contents. The launcher returns text on stdout.

```sh
"$TS" agent '{"description":"Review the decision","prompt":"What evidence is missing?","profile":"reviewer","anchor":"REPLACE_WITH_BINDING_ID"}'
```

The author and reviewer profiles inherit the parent's tools. `tools: [shell]`
exposes only Shell and `tools: []` requests no tools. This restriction passes to
descendants. Other metadata passes through verbatim.

The harness freezes the selected profile at dispatch and records it on
the child branch. The child's first user message contains the profile
body, a Markdown divider and the assignment. A custom launcher gets this
assembled message as its single argument. Use it once. The verbatim
`TOUCHSTONE_PROFILE` is metadata. Keep `TOUCHSTONE_SYSTEM_PROMPT` unchanged
and leave the literal `$TOUCHSTONE_HISTORY` in it. Each subprocess gets
the path to its own checkout in its environment. With tools
enabled, `TOUCHSTONE_TOOLS` points to this executable. With `tools: []` it
is withheld and `TOUCHSTONE_PROFILE_TOOLS` is set to `[]`. For Shell alone the value is
`[shell]`. **The launcher
must enforce the policy** when configuring its model. These variables
provide no filesystem sandbox.

## From Roost

Run `roost browse longhand` in the project to search saved conversations.
The picker shows the latest user message and matches its title or session ID.
Opening an ID reads original message revisions from the main Git branch.
Agent commentary stays attributed to the agent. Later Markdown edits and
independent worker branches stay separate. Tool receipts remain in Git.
Opening a session never calls a model. A failure stays visible even when
the failed exchange is omitted from the next model request.

Run `roost` from a trusted project and choose **New Longhand session**.
If Roost rejoins a conversation, press **:** on an empty prompt for the
same action. Open `/model`
before sending or between turns. Search by name or ID and press Enter.
The picker asks Codex app-server for `model/list` and Claude Code for
the models in its initialization reply. It combines the results, resolves
Claude aliases and displays each model's provider. A working provider
remains usable if the other is unavailable. A complete listing is reused
for 30 seconds. Discovery sends no prompt. Without a selection, a new
conversation uses the configured default (normally Codex).

For Codex and Claude, sign in through the relevant CLI. The session starts
without a model call. Sending text or dispatching Agent uses that account.
**Longhand Shell runs commands under your account without a confirmation
dialog.** Use only trusted projects, profiles and inputs.

Roost starts `longhand --stdio` automatically. It looks for `roost-longhand` (or `roost-touchstone`)
beside the Roost binary, then for the matching debug or release build
of `longhand` (or `ts`) in the sibling Longhand workspace. Set `ROOST_TOUCHSTONE` to
an absolute executable path for another layout. No separate launcher is
required. The ordinary Roost Codex and Claude modes remain independent.

- Run `roost --provider longhand catalog 1` for the available model IDs.
  Select one with `roost --provider longhand model 1 ID`.
- Use `roost longhand 1 path` for slot 1 and
  `roost --provider longhand list --json` for IDs. Resume in the original
  project with `roost --provider longhand open ID`. The checkout survives
  a change of provider.

Roost Keep and Bind both return Git references. Follow a binding to see
its member links. Follow a member for the exact message or passage. Roost
can list, open and preview those bindings. Older short job IDs still open
in Roost.

Roost reads no history itself. `longhand --stdio` advertises `references` and
[answers](references.rs) each `reference` request with text. The actions
are `list`, `open`, `preview`, `keep`, `path`, `messages` and `append`.
None starts a turn or contacts a provider. A selection names each message
by run and item ID with the text Roost displayed. A difference from the
recording is refused. An item sent without text names the recorded file
itself, so only its byte range is checked against that file. With no selection, `keep` takes the run Roost names
as newest and requires the reply that run recorded under `answer` with a
successful exit. A failed turn records a receipt or partial output under
the same key, so the key alone proves nothing. Keep then refuses. It never
looks back to an earlier run. The same rule applies to an `answer` item
in a selection. A prompt, or the answer of a turn that succeeded, stays
a valid choice. `work`, `agent`, `cancel`, `accept`, `decline`
and `draft` are refused by name. The [client test](tests/references.rs)
drives each request through the binary.

A conversation keeps its provider process between turns. Codex and Claude
continue a native thread. [Responses](#direct-responses-on-macos) sends
the ordered input with each request. On a continued turn the provider can read
it and [the client can see the answer](tests/publication.rs) while every
Git command is blocked. The answer item follows the dated Markdown write.
Only `done` confirms both commits. A later error can leave a visible answer
with an uncertain delivery record. Never retry it automatically.

For replies over 16 KiB the item gives the absolute UTF-8 `file` and the
half-open byte range `start` to `end` in place of `text`. Short replies
and paths outside the bridge contract use text. Replay uses the same rule
and sends pinned text if the file has changed.

After a restart, Longhand recovers the
provider and requested model from the conversation unless you select another.
It records the provider’s resolved model separately.
On a provider change or cold resume, Longhand reconstructs the conversation from pinned user and assistant messages in
order, subject to provider context capacity. A [cold send](../history/research/record.md#cold-send-and-publication)
batches Git reads for the entire conversation. The prompt commit records
those revisions in `Context-Refs`. Continued turns record `Context: continued`.
For earlier assignments the task comes from the recorded call so its skill
stays local. An explicit selection (`Context: selected`) supplies the child's
input instead, even when empty. Further delegation without a new anchor
starts from that same selection and carries forward the intervening tasks.
Follow the assignment's `Input` references for the selection. Older material
remains in Git and reachable through Follow. The provider sees reconstructed
text, with no guarantee of exact native replay or cache reuse.
Roost shows [commentary, tool calls, results and reply text as they arrive](tests/stream.rs)
from Codex, Claude and Responses. Each tool result joins its call by ID. A Follow of one
recorded message or Agent answer over 16 KiB can name its dated file
when the bytes match. Compound results and unverified files keep the
structured preview, marked when clipped. The model gets the original
receipt. Large text previews use successive deltas under the same ID.
[Measurements](../history/research/reply.md) include the memory cost
of receiving and recording a complete native reply.
Claude identifies the final text only at the end, so its last preview is
cleared when the saved answer arrives. Only the [completed answer](tests/codex.rs)
enters conversation history and replay. Custom launchers send the final reply
only. Interruption and approval prompts are outside this bridge today.

Longhand runs `cdx` by default. Set `codex_command` in `~/.touchstone/settings.json`
to a command name or an absolute executable path. For example, `{"codex_command":"codex"}`
selects the stock CLI. `TOUCHSTONE_CODEX` overrides this setting. Model discovery,
catalogue export and agent launches use the same selection. Start a new
runtime to apply the change to existing connections.

At Codex startup, Longhand reads `cdx debug models` once, keeping model
IDs, reasoning options and context limits. A private catalogue under Git’s
metadata directory selects direct tools and drops provider instructions and
tool declarations. Longhand disables configured MCP servers for its thread.
Ordinary Codex configuration stays unchanged. The adapter declines native
approvals and refuses profiles requiring a tool-free Codex session.

Claude uses a private MCP server and checks its tool list. With an API key,
Longhand uses [bare mode](https://code.claude.com/docs/en/headless#start-faster-with-bare-mode).
Subscription login requires ordinary mode. Both receive Longhand's prompt
and tools. The installed Claude CLI adds its SDK identity even in bare mode
and sends environment guidance in ordinary mode. Keep secrets out of
preferences because the CLI receives the system prompt as an argument.

Longhand writes the user prompt before launch and the captured reply
on return. Both root and child turns use ordinary Markdown and Git.
The prompt commit runs alongside the native launcher. Tool calls wait
for a committed reference. Receipts preserve the Responses or Codex call ID, or Claude
MCP request ID. The latter identifies a request within one connection.
For the same session and run ID, a repeated send returns the recorded result.
Missing completion reports uncertainty. Start a new attempt explicitly.
The history retains reported failures and omits those exchanges from automatic
reconstruction. Workers commit observed edits to tracked Markdown on their own branch
before reporting completion. The separate Codex recorder also queues
commits. Neither can recover unseen provider events. Inspect the branch
before retrying an interrupted turn.

## Direct Responses on macOS

Run these from the checkout. Approve Longhand in the browser with the
ChatGPT account and workspace whose plan you want to use.

```sh
./touchstone/target/release/longhand login
./roost/target/release/roost longhand
```

In `/model`, choose **Responses** and the model you want. Sign-in saves
Longhand’s own grant and model list in `~/.touchstone/chatgpt/`, outside
the session history. The picker reads that list locally. Run `longhand login` again
to renew approval or update the list. Codex and Claude keep their own sign-ins.
No environment setup is needed.

[ChatGPT plan requests](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference)
use the [Rust SDK](../../responses-sdk/README.md) with
[Foundation](../../responses-sdk/foundation/README.md). HTTP streams by default.
To use one WebSocket per inference session, set `"responses_transport": "websocket"`
in `~/.touchstone/settings.json`. Each socket has one outstanding request at a time.

Longhand sends instructions, ordered input, `store: false` and the available
functions in the `touchstone` namespace. A child with `tools: []` receives
no tools. Results join by call ID. Warm turns replay ordered output including
encrypted reasoning when available. To continue by response ID on the same
WebSocket, set `"responses_previous_response_id": true`. HTTP rejects this
option and both transports reject `"responses_store": true` before sending.
A restart always uses pinned local history and the saved provider and model
unless you choose another.

Roost shows the latest reported input, cached and output token counts.
The answer or failure commit keeps each available request ID, response ID,
model, status and usage under `Responses:`. A one-shot Agent returns these
receipts on its recorded stderr. Incomplete replies and disconnects stop
the session. Inspect history before starting a new attempt.

| Environment setting | Default and scope |
| --- | --- |
| `TOUCHSTONE_RESPONSES_INPUT_BYTES` | 4 MiB for instructions and ordered input items. An over-budget continuation fails without trimming history. |
| `TOUCHSTONE_RESPONSES_REPLY_BYTES` | 16 MiB per stream event or socket message. |
| `TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS` | 300 seconds for the transport. Maximum 3600 seconds. |

Byte settings take positive integer bytes up to 64 MiB. Shell runs as your
user and can read files accessible to your account. Use trusted inputs.

Run `just check-responses-touchstone` at the repository root for the
[offline journeys](tests/responses.rs) and [Roost bridge](../../roost/providers/tests/responses.rs).
The `responses-fixture` feature replaces network I/O with test pipes.
Keep it off for ordinary builds.

## Limits

Use a private checkout. Prompts, commands and captured results can contain
sensitive information. Shell drains stdout and stderr through EOF into
[files](#output-of-any-size) and keeps every byte, including binary data.
Stray non-UTF-8 bytes display as replacement characters in receipt text
and stay exact in the file. Background workers are reaped as they finish.
A kept output uses disk for the plain copy and for Git's compressed object.
Reads of the plain copy are not rehashed. Run `git fsck` to verify objects.
An Agent launcher's reply is still held in memory and recorded as a message.
A reference array for the next Follow must fit in the 32 KiB shown inline.
Tool calls, receipts and provider frames use memory proportional to their
contents, which for Shell output is now bounded.
The OS still governs process creation, argument and environment sizes.
A provider can reject a request that exceeds its context window.

Unknown means no completion was observed, including after interruption. Inspect before
retrying. The CLI has no command timeout or automatic retry of execution.

Run `cargo test --offline --locked -p touchstone-tools` to exercise the
[public CLI](tests/pipes.rs), [navigation](tests/navigation.rs) and
[profile boundary](tests/profiles.rs) with local fixtures. No live model
calls are required.
