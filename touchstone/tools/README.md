# Shell, Agent, Bind and Follow

The [four tools](../SPEC.md#four-tools) share one Git history. Each call
takes a JSON object with a brief `description`. The executable runs locally.
Shell commands and configured launchers have your account's permissions.
Use a private history for the experiment. Keep it separate from running
Roost sessions and from the project's own Git repository.

## Try it

From `qat/touchstone`, build once and create an empty history. Keep the
same two exports on subsequent visits and skip `init`.

```sh
cargo build --release --offline --locked -p touchstone-tools
export TS="$PWD/target/release/ts"
export TOUCHSTONE_HISTORY="$PWD/target/inquiry/prime"
mkdir -p "$PWD/target/inquiry"
"$TS" init
```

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
| `shell` | `command`, optional `background` | Run Bash in the current project directory. Piped items arrive as JSON Lines on stdin. |
| `agent` | `prompt`, optional `anchor` and `profile` | Commission a background task through the selected executable. |
| `bind` | `refs` array or pipe, optional `name` | Keep an ordered association of pinned commits. No inference or rewriting. |
| `follow` | `ref` string, array or pipe, optional `input` | Inspect. Only explicit input to a single advertised action can launch work. |

A receipt has a `ref`, `links`, `actions` and `items`. Items retain their own
references, links and actions. Only relevant items carry status. Follow
`messages`, `actions`, `agents` or `bindings` individually for a page of up to
32 summaries. Use the last item's `next` reference for another page. Follow
up to 64 individual references in one call to inspect them in order.
`member_of` links show bindings on this branch. Where `more_bindings` appears,
follow it to inspect older bindings.

A run has a separate result reference. The original stdout, stderr and exit
status remain available there even when a filter returns only a few rows.
Commands inside one Bash invocation can discard data before capture. Use
separate calls where the intermediate evidence matters.

Follow an advertised retry reference to inspect its schema. Pass a new
command or prompt as `input` to start a fresh, linked attempt. A retry uses
the current working directory, launcher and named profile. To start from
the original agent's exact history, use its pinned anchor explicitly.
The following uses `jq` to select the action actually offered.

```sh
receipt=$("$TS" shell '{"description":"Try a lookup","command":"grep missing README.md"}')
retry=$(printf '%s' "$receipt" | jq -r '.actions[0].ref')
"$TS" follow "{\"description\":\"Inspect the action\",\"ref\":\"$retry\"}"
"$TS" follow "{\"description\":\"Correct the search\",\"ref\":\"$retry\",\"input\":{\"command\":\"grep Touchstone README.md\"}}"
```

## Pipes and parallel work

Use Unix pipes between processes or put the next call in `pipe`.
`run` is the CLI wrapper for one call or an array of up to four independent
pipelines. Each can have up to 16 stages. Results keep request order.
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

Set `TOUCHSTONE_AGENT` to a trusted executable path. It runs in the project
directory with the prompt as its sole argument. The child has a separate
history checkout at `TOUCHSTONE_HISTORY` on a retained branch. The explicit
anchor sets the branch origin, otherwise a single piped reference or the
current tip supplies it. Piped rows supply stdin. With only an anchor, the
launcher receives its contents. The launcher returns text on stdout.

```sh
"$TS" agent '{"description":"Review the decision","prompt":"What evidence is missing?","profile":"reviewer","anchor":"REPLACE_WITH_BINDING_ID"}'
```

Read the default [system prompt](system.md) with `"$TS" --prompt`.
The built-ins [author](profiles/author.md) and [reviewer](profiles/reviewer.md)
request no tools. Add a local profile as `.touchstone/profiles/NAME.md` or
choose a directory with `TOUCHSTONE_PROFILES`. Names use up to 64 ASCII letters,
digits, underscores or hyphens. Files are UTF-8 Markdown up to 16 KiB.
Optional front matter uses `---` delimiters. The only interpreted header
is a plain top-level `tools: []`. Other metadata passes through verbatim.

The harness freezes the selected profile at dispatch and records it on
the child branch. The launcher receives `TOUCHSTONE_PROFILE` (verbatim file)
and `TOUCHSTONE_SYSTEM_PROMPT` (body replacing the default). With tools
enabled, `TOUCHSTONE_TOOLS` points to this executable. With `tools: []` it
is withheld and `TOUCHSTONE_PROFILE_TOOLS` is set to `[]`. **The launcher
must enforce the policy** when configuring its model. These variables
provide no filesystem sandbox. No provider is configured by default.

## Limits

Use a private checkout. Prompts, commands and captured results can contain
sensitive information. Keep input and encoded events within 1 MiB. Large
or non-UTF-8 output can produce an incomplete receipt. Unknown means no
completion was observed, including after interruption. Inspect before
retrying. The CLI has no command timeout or automatic retry of execution.

Run `cargo test --offline --locked -p touchstone-tools` to exercise the
[public CLI](tests/pipes.rs), [navigation](tests/navigation.rs) and
[profile boundary](tests/profiles.rs) with local fixtures. No live model
calls are required.
