# Shell, Agent, Bind and Follow

The [four tools](../SPEC.md#four-tools) share one Git history. Each call
takes a JSON object with a brief `description`. The executable runs locally.
Shell commands and configured launchers have your account's permissions.
The project and the session checkout are separate.

## Home and profiles

Touchstone uses `~/.touchstone` or an absolute `TOUCHSTONE_HOME`. Its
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

Touchstone appends these preferences after a Markdown divider below the
compiled runtime instructions. The first launch pins the exact result as
a Git blob shared by the entire conversation. Forks, including work from
older bindings, and resumed sessions keep those bytes across settings
and binary changes. Existing native conversations without a pin use the
last recorded root prompt, including any old full override.

Run `ts --prompt` to preview the default or inspect the session selected
by `TOUCHSTONE_HISTORY` without pinning anything. To read the exact bytes
after launch, use `git -C "$TOUCHSTONE_HISTORY" cat-file blob refs/touchstone/system`.

A profile is an ordinary
Markdown file. Write `~/.touchstone/profiles/reviewer.md` to replace the
built-in reviewer, or `~/.touchstone/profiles/critic.md` to add a new name.
Lookup uses the first matching file in this order.

1. The project's `.touchstone/profiles/` or its explicit replacement `TOUCHSTONE_PROFILES`.
2. The Touchstone home's `profiles/`.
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
export TS="$PWD/target/release/ts"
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

## Calls and receipts

| Tool | Beyond description | Behaviour |
| --- | --- | --- |
| `shell` | `command`, optional `background` | Run Bash in the current project directory. Piped items arrive as JSON Lines on stdin. [Output](#output-of-any-size) is kept as files. |
| `agent` | `prompt`, optional `anchor` and `profile` | Commission background work through the same provider. |
| `bind` | `refs` array or pipe, optional `name` | Keep an ordered association of pinned commits. No inference or rewriting. |
| `follow` | `ref` string, array or pipe, optional `input` | Inspect. Only explicit input to a single advertised action can launch work. |

A receipt has a `ref`, `links`, `actions` and `items`. Items retain their own
references, links and actions. Only relevant items carry status. Follow
`messages`, `actions`, `agents` or `bindings` individually for a page of up to
32 summaries. Use the last item's `next` reference for another page. Follow
individual references in one call to inspect them in order.
`member_of` links show bindings on this branch. Where `more_bindings` appears,
follow it to inspect older bindings.

A run has a separate result reference. The original stdout, stderr and exit
status remain available there even when a filter returns only a few rows.
Commands inside one Bash invocation can discard data before capture. Use
separate calls where the intermediate evidence matters.

## Output of any size

Shell keeps everything a command prints and holds none of it. Both streams
go to files as they arrive, through one 64 KiB buffer each.

Text of up to 32 KiB per stream reaches the model whole in `text` and
`stderr`. It is recorded with the result event as before, at no further
cost in Git. Anything larger, or any output that is not UTF-8, is committed
as files. Git hashes them from disk into an output commit with the paths
`stdout` and `stderr`. The result event names that commit and takes it as
a second parent, so the bytes travel with the branch. Its message then
holds only the status, exit and sizes.

A committed output arrives as its first lines in `text` (up to 16 KiB) and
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
half-open byte range `:START..END`. `ts read` writes the bytes unchanged to
its standard output and records nothing. Inside a Shell command use
`"$TOUCHSTONE_TOOLS" read`. Follow returns a passage as text in a recorded
receipt, at most 32 KiB per call, with the total size and a `next` reference
for the remainder. A range outside the output is refused.

Every finished Shell call also has `output.stdout.file` and
`output.stderr.file` with `bytes` beside each. `file` is an absolute path
to a read-only plain copy of the stream under the shared Git directory.
Its bytes in `0..bytes` are exactly what the command printed and never
change. Open it directly for a pager, a search or a display. The copy is
a cache. Touchstone reads it only as a regular file in real directories.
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

Agent runs in the project using the same provider as the root.
For a custom launcher, set `TOUCHSTONE_AGENT` to a trusted executable path.
It takes precedence over the built-ins and receives the prompt as its sole argument. The child has a separate
history checkout at `TOUCHSTONE_HISTORY` on a retained branch. The explicit
anchor sets the branch origin, otherwise a single piped reference or the
current tip supplies it. Piped rows supply stdin. With only an anchor, the
launcher receives its contents. The launcher returns text on stdout.

```sh
"$TS" agent '{"description":"Review the decision","prompt":"What evidence is missing?","profile":"reviewer","anchor":"REPLACE_WITH_BINDING_ID"}'
```

Both built-ins inherit the parent's tools. Only an explicit `tools: []`
in custom front matter requests no tools. This restriction passes to
descendants. Other metadata passes through verbatim.

The harness freezes the selected profile at dispatch and records it on
the child branch. The child's first user message contains the profile
body, a Markdown divider and the assignment. A custom launcher gets this
assembled message as its single argument. Use it once. The verbatim
`TOUCHSTONE_PROFILE` is metadata. Keep `TOUCHSTONE_SYSTEM_PROMPT` unchanged
and leave the literal `$TOUCHSTONE_HISTORY` in it. Each subprocess gets
the path to its own checkout in its environment. With tools
enabled, `TOUCHSTONE_TOOLS` points to this executable. With `tools: []` it
is withheld and `TOUCHSTONE_PROFILE_TOOLS` is set to `[]`. **The launcher
must enforce the policy** when configuring its model. These variables
provide no filesystem sandbox.

## From Roost

Run `roost --provider touchstone` from a trusted project. Open `/model`
before sending or between turns. Search by name or ID and press Enter.
The picker asks Codex app-server for `model/list` and Claude Code for
the models in its initialization reply. It combines the results, resolves
Claude aliases and displays each model's provider. A working provider
remains usable if the other is unavailable. A complete listing is reused
for 30 seconds. Discovery sends no prompt. Without a selection, a new
conversation uses the configured default (normally Codex).

Sign in through the relevant CLI. The session starts
without a model call. Sending text or dispatching Agent uses that account.
**Touchstone Shell runs commands under your account without a confirmation
dialog.** Use only trusted projects, profiles and inputs.

Roost starts `ts --stdio` automatically. It looks for `roost-touchstone`
beside the Roost binary, then for the matching debug or release build
of `ts` in the sibling Touchstone workspace. Set `ROOST_TOUCHSTONE` to
an absolute executable path for another layout. No separate launcher is
required. The ordinary Roost Codex and Claude modes remain independent.

- Run `roost --provider touchstone catalog 1` for the available model IDs.
  Select one with `roost --provider touchstone model 1 ID`.
- Use `roost --provider touchstone touchstone 1 path` for slot 1 and
  `roost --provider touchstone list --json` for IDs. Resume in the original
  project with `roost --provider touchstone open ID`. The checkout survives
  a change of provider.

Roost Keep and Bind both return Git references. Follow a binding to see
its member links. Follow a member for the exact message or passage. Roost
can list, open and preview those bindings. Older short job IDs still open
in Roost.

Roost reads no history itself. `ts --stdio` advertises `references` and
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

A conversation keeps its provider process and native thread between turns.
Only the next prompt is sent. On a continued turn the provider can read
it and [the client can see the answer](tests/publication.rs) while every
Git command is blocked. The answer item follows the dated Markdown write.
Only `done` confirms both commits. A later error can leave a visible answer
with an uncertain delivery record. Never retry it automatically.

For replies over 16 KiB the item gives the absolute UTF-8 `file` and the
half-open byte range `start` to `end` in place of `text`. Short replies
and paths outside the bridge contract use text. Replay uses the same rule
and sends pinned text if the file has changed.

After a restart, Touchstone recovers the
provider and requested model from the conversation unless you select another.
It records the provider’s resolved model separately.
On a provider change or cold resume, Touchstone reconstructs the conversation from pinned user and assistant messages in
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
from Codex and Claude. Each tool result joins its call by ID. A Follow of one
recorded message or Agent answer over 16 KiB can name its dated file
when the bytes match. Compound results and unverified files keep the
structured preview, marked when clipped. The model gets the original
receipt. Large text previews use successive deltas under the same ID.
[Measurements](../history/research/reply.md) include the memory cost
of receiving and recording a complete native reply.
Claude identifies the final text only at the end, so its last preview is
cleared when the saved answer arrives. Only the [completed answer](tests/codex.rs)
enters conversation history and replay. Custom launchers send the final reply
only. Interruption, approval prompts and saved-session enumeration are outside
this bridge today.

Touchstone runs `cdx` by default. Set `codex_command` in `~/.touchstone/settings.json`
to a command name or an absolute executable path. For example, `{"codex_command":"codex"}`
selects the stock CLI. `TOUCHSTONE_CODEX` overrides this setting. Model discovery,
catalogue export and agent launches use the same selection. Start a new
runtime to apply the change to existing connections.

At Codex startup, Touchstone reads `cdx debug models` once, keeping model
IDs, reasoning options and context limits. A private catalogue under Git’s
metadata directory selects direct tools and drops provider instructions and
tool declarations. Touchstone disables configured MCP servers for its thread.
Ordinary Codex configuration stays unchanged. The adapter declines native
approvals and refuses profiles requiring a tool-free Codex session.

Claude uses a private MCP server and checks its tool list. With an API key,
Touchstone uses [bare mode](https://code.claude.com/docs/en/headless#start-faster-with-bare-mode).
Subscription login requires ordinary mode. Both receive Touchstone's prompt
and tools. The installed Claude CLI adds its SDK identity even in bare mode
and sends environment guidance in ordinary mode. Keep secrets out of
preferences because the CLI receives the system prompt as an argument.

Touchstone writes the user prompt before launch and the captured reply
on return. Both root and child turns use ordinary Markdown and Git.
The prompt commit runs alongside the native launcher. Tool calls wait
for a committed reference. Receipts preserve the Codex call ID or Claude
MCP request ID. The latter identifies a request within one connection.
For the same session and run ID, a repeated send returns the recorded result.
Missing completion reports uncertainty. Start a new attempt explicitly.
The history retains reported failures and omits those exchanges from automatic
reconstruction. Workers commit observed edits to tracked Markdown on their own branch
before reporting completion. The separate Codex recorder also queues
commits. Neither can recover unseen provider events. Inspect the branch
before retrying an interrupted turn.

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
