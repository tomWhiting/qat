# Starting context

Choose a profile per provider before starting its host. A smaller request can
skip project rules. Check what the provider sends before relying on it.
These controls make no change to Roost approval handling.

## Codex context for new threads

Roost normally sends no instruction or context overrides. To start a fresh
project host with a smaller prompt, set the profile **before** opening Roost.

```sh
export ROOST_CODEX_CONTEXT=minimal
roost --provider codex
```

To keep Codex's usual features and supply just your own instructions, start
a fresh host with the following settings instead.

```sh
export ROOST_CODEX_CONTEXT=inherit
export ROOST_CODEX_BASE_INSTRUCTIONS='Answer in plain English.'
export ROOST_CODEX_DEVELOPER_INSTRUCTIONS='Explain any changes to the file format.'
roost --provider codex
```

| Host environment | Behaviour |
| --- | --- |
| `ROOST_CODEX_CONTEXT` | Unset or `inherit` leaves the native configuration intact. `minimal` requests the reductions below. Other values fail startup. |
| `ROOST_CODEX_BASE_INSTRUCTIONS` | Literal `baseInstructions` text sent with a new thread. |
| `ROOST_CODEX_DEVELOPER_INSTRUCTIONS` | Literal `developerInstructions` text sent with a new thread. |

Each instruction accepts up to 64 KiB of UTF-8, including line breaks.
Setting a variable to an empty string explicitly sends an empty string.
An unset instruction stays absent in `inherit` and becomes empty in
`minimal`. Explicit text works with either profile. Keep secrets out of
these variables. Roost removes them from the provider process environment,
but the instructions go to Codex and can be recorded in its thread history.

The host reads this once. Managed hosts check the launch profile on reuse.
Keep the same settings when reconnecting. To switch an existing project,
stop its idle host with `roost --provider codex stop` under its original
settings, then change the environment. To return to defaults, run
`unset ROOST_CODEX_CONTEXT ROOST_CODEX_BASE_INSTRUCTIONS ROOST_CODEX_DEVELOPER_INSTRUCTIONS`
before launching again. Detaching leaves the current host running.

### What minimal changes

Roost adds per-thread config to its built-in Codex `thread/start` request.
It sets the project document budget to zero, suppresses automatic skills,
environment, permissions, collaboration and app instructions, and disables
web search. It also requests that Codex disable shell, image viewing and
generation, goals, apps, multi-agent v1 and v2, code mode, plugins, memories,
tool search, hooks and experimental user input.

**Use this only where skipping project instructions and hooks is appropriate.**
It leaves authentication, approval policy, sandbox and the model catalogue
alone. It does not enforce tool restrictions. The server, model and managed
configuration determine what survives. Existing threads, resumes, forks,
later turns and raw RPC requests receive no extra overrides from Roost.
Codex controls which settings persist on the thread.

### Verify locally

From this directory, use an existing debug build or run
`cargo build --locked --offline -p roost`. The first check uses a fixture
app server. The second uses an installed Codex binary with an isolated home,
a private project and a loopback Responses endpoint that returns a fixed reply.

```sh
python3 -IB tests/context_codex.py target/debug/roost
python3 -IB tests/context_codex.py target/debug/roost "$(command -v codex-channels)"
```

On codex-channels 0.177.2 with the bundled catalogue, the GPT-5.5 fixture
went from four input items to the user message alone. It still advertised
`apply_patch`. The GPT-6.3 Astra fixture went from seven items to four,
including three developer items, even though it had no top-level tools
array. Both omitted the fixture's project and skills instructions and
kept read-only sandboxing and on-request approval. These checks inspect
the outgoing request. They do not measure token billing or model behaviour.

## Claude context for CLI workers

The adapter applies the same settings to discovery, warm-up, fresh and
resumed workers. Resuming keeps the conversation history. Keep the same
environment on reconnect. To change settings, let the existing work finish
and stop the idle Claude host under its original settings first.

```sh
export ROOST_CLAUDE_CONTEXT=minimal
export ROOST_CLAUDE_SYSTEM_PROMPT='Answer in plain English.'
export ROOST_CLAUDE_TOOLS=Read
roost --provider claude
```

| Option | Behaviour |
| --- | --- |
| `inherit` or unset | Keep the usual launch. Prompt and tool overrides can still be set individually. |
| `minimal` | Use Claude's safe mode and leave its usual authentication path available. Subscription use still needs verification. |
| `bare` | Explicitly request Claude's bare mode. Supply compatible API or provider credentials. Do not rely on a saved subscription login. |

Both reduced profiles request an empty system prompt and empty tool list,
disable slash commands and tool search, clear setting sources and request
strict MCP configuration. They can skip project instructions, integrations
and hooks. The CLI may still add system text. A tool list controls tool
availability and never grants permission to execute a tool.

`ROOST_CLAUDE_SYSTEM_PROMPT` accepts up to 64 KiB of literal UTF-8.
`ROOST_CLAUDE_TOOLS` accepts up to 4096 bytes of comma-separated names
using ASCII letters, digits and underscores. Use an empty string for no
tools. Keep secrets out of these values as they appear in process arguments.
Unset all three variables for the ordinary launch.

### Verify locally

Build both executables with `cargo build --workspace --locked --offline`.
The optional second argument exercises the installed Claude CLI with
a private home, a test key and a loopback Messages endpoint.

```sh
python3 -IB tests/context_claude.py target/debug/roost "$(command -v claude)"
```

Claude Code 2.1.352 sent no tools in either reduced profile. Both retained
two system blocks of 74 and 62 characters. Adding the literal instruction
and `Read` sent one extra block and only that tool. The project marker in
`CLAUDE.md` was absent. This checks the request shape only.
