# Longhand

Longhand is the harness. A **Touchstone** is an ordinary reference. One
person can work from a whole plan, another from a single task in it.
[Bind references and write extensions](tools/README.md#groups-and-scripts)
with the same CLI.
Use `roost longhand` for the terminal or [the CLI](tools/README.md#text-as-a-variable)
to hold text and commission work from Bash. `ts` and `roost touchstone` still
work. Both names select the same history; no migration or second service.

Pick a sentence from an earlier conversation. Keep it. Later you can ask
a question of it, make a plan or bring one finding back. Anyone should be able to
open the files afterwards and establish which version each person received.

Conversation branches stay independent. [Read across them](SPEC.md#read-across-branches)
by reference. Taking a finding into your own document records a local edit
and a link to its source.

[Specification](SPEC.md) · [Plan](PLAN.md) · [Discussion](guiding-light-context.md) · [Shared example](fixtures/README.md)

[Field notes](NOTES.md) · [What works and what is next](PLAN.md#where-things-stand) · [Return to a job](tools/README.md#come-back-to-a-job)

## Sessions

Longhand owns the history. [Home and profiles](tools/README.md#home-and-profiles)
covers settings, embedded defaults, overrides and the Git worktrees.
[Use Roost as a client](tools/README.md#from-roost) with Codex, Claude Code or
[direct Responses on macOS](tools/README.md#direct-responses-on-macos), or use the same tools directly.

## Try the tools independently

[Try Shell, Agent, Bind and Follow](tools/README.md) with JSON and Unix pipes.
Run independent pipelines and follow their shared links. Shell, Bind and
Follow work offline. Agent inherits the active provider by default. The [default
prompt](tools/system.md) and [profiles](tools/profiles) stay outside the reader.

## Hand out the work

Send one brief per contributor. All three start in the same qat checkout.
Only the execution brief also covers the separate Codex Channels checkout.

```text
Take the history assignment in touchstone/history/BRIEF.md. Read it and the linked conventions, then carry the assignment through its acceptance cases.
```

```text
Take the scoped execution and Codex assignment in touchstone/execution/BRIEF.md. Read it and the linked conventions, then carry the assignment through its acceptance cases.
```

```text
Take the Roost integration assignment in touchstone/roost/BRIEF.md. Read it and the linked conventions, then carry the assignment through its acceptance cases.
```

| Owner | Write here | First handoff |
| --- | --- | --- |
| [History](history/BRIEF.md) | `touchstone/history/` | Recover the pinned B passage after C exists. |
| [Execution](execution/BRIEF.md) | `touchstone/execution/`, Roost's Codex adapter and its focused tests, necessary Codex fork changes | Compare the child request with the next parent request. |
| [Roost](roost/BRIEF.md) | `touchstone/roost/`, shared files at this level, workspace integration and Roost outside the adapter | Select B, preview a proposal, accept it and return to the draft. |

## Try it from Roost

Start `roost --provider longhand` in the project. You can find an ordinary
message from a shell before anyone chooses to keep it.

```sh
find "${TOUCHSTONE_HOME:-$HOME/.touchstone}/sessions" -name '*.md'
```

Choose **Keep as Touchstone** on selected text, or with nothing selected
to keep the final answer of the newest turn. In **Touchstone history**,
open a reference. A full Git revision and dated path can also be used
directly. Appending requires an explicit recipient. See [Roost commands](../roost/COMMANDS.md#touchstone)
for editing and examples.

Roost links none of these libraries. It asks `longhand --stdio` for each action
and [`references.rs`](tools/references.rs) answers from the [history](history/README.md).
The [dependency guard](../tests/boundaries.py) refuses a Touchstone crate
in any Roost manifest. Conversations Roost drives directly on Codex or
Claude are not recorded here.

From qat, `just check-touchstone` checks the libraries, shared contracts
and the [client's requests](tools/tests/references.rs). `just check` also
runs the real binary under Roost with an offline launcher, including
[Keep after a failed turn](../roost/tests/touchstone_keep.py).

These checks need no provider credentials. Automatic incorporation into
chat remains outside this slice.
