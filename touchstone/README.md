# Touchstone

Pick a sentence from an earlier conversation. Keep it. Later you can ask
a question of it, make a plan or bring one finding back. Anyone should be able to
open the files afterwards and establish which version each person received.

Conversation branches stay independent. [Read across them](SPEC.md#read-across-branches)
by reference. Taking a finding into your own document records a local edit
and a link to its source.

[Specification](SPEC.md) · [Plan](PLAN.md) · [Discussion](guiding-light-context.md) · [Shared example](fixtures/README.md)

## Sessions

Touchstone owns the history. [Home and profiles](tools/README.md#home-and-profiles)
covers settings, embedded defaults, overrides and the Git worktrees.
[Use Roost as a client](tools/README.md#from-roost) with Codex or Claude Code
as the inference provider, or use the same tools directly.

## Try the tools independently

[Try Shell, Agent, Bind and Follow](tools/README.md) with JSON and Unix pipes.
Run independent pipelines and follow their shared links. Shell, Bind and
Follow work offline. Agent inherits the active provider. The [default
prompt](tools/system.md) and [profiles](tools/profiles) stay outside the reader.

## Hand out the work

Send one brief per contributor. All three start in the same qat checkout.
Only the execution brief also covers the separate Codex Channels checkout.

```text
Take the history assignment in /Users/deanwhiting/Developer/seats/astra/qat/touchstone/history/BRIEF.md. Read it and the linked conventions, then carry the assignment through its acceptance cases.
```

```text
Take the scoped execution and Codex assignment in /Users/deanwhiting/Developer/seats/astra/qat/touchstone/execution/BRIEF.md. Read it and the linked conventions, then carry the assignment through its acceptance cases.
```

```text
Take the Roost integration assignment in /Users/deanwhiting/Developer/seats/astra/qat/touchstone/roost/BRIEF.md. Read it and the linked conventions, then carry the assignment through its acceptance cases.
```

| Owner | Write here | First handoff |
| --- | --- | --- |
| [History](history/BRIEF.md) | `touchstone/history/` | Recover the pinned B passage after C exists. |
| [Execution](execution/BRIEF.md) | `touchstone/execution/`, Roost's Codex adapter and its focused tests, necessary Codex fork changes | Compare the child request with the next parent request. |
| [Roost](roost/BRIEF.md) | `touchstone/roost/`, shared files at this level, workspace integration and Roost outside the adapter | Select B, preview a proposal, accept it and return to the draft. |

## Try the existing Codex recording integration

Start with a shell in the project. With recording enabled, you can find
an ordinary message before anyone chooses to keep it.

```sh
find "${TOUCHSTONE_HOME:-$HOME/.touchstone}/sessions" -name '*.md'
```

Choose **Keep as Touchstone** on selected text. In **Touchstone history**,
open the reference, ask for isolated text or start a working agent.
A full Git revision and dated path can also be used directly. Accepting creates another document. Appending requires an explicit
recipient. See [Roost commands](../roost/COMMANDS.md#touchstone) for
recording defaults, editing and examples.

The [daemon](../roost/daemon/host/documents.rs) uses [history](history/README.md)
for dated Markdown, background Git commits and linked worktrees.
[Execution](execution/README.md) prepares the child request. Both use the [shared values](lib.rs). The [dependency
guard](../tests/boundaries.py) keeps these libraries out of the renderer.

From qat, `just check-touchstone` checks the libraries and shared contracts.
`just check-roost` runs the [terminal exercise](../roost/tests/touchstone.py)
with a scripted provider. To inspect the actual model inputs using the
fork's standalone app-server binary and a loopback HTTP peer, run

```sh
cd roost
python3 -IB tests/touchstone_codex.py target/release/roost /path/to/codex-app-server
```

These checks need no provider credentials. The first loop covers ordinary
turns observed by the enabled host and the recent resume page. Older unseen
pages, automatic incorporation into chat and a model-facing Touchstone tool
remain outside this slice.
