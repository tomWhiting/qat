# Roost commands

## Find an action

Press **:** on an empty prompt or click **: commands**. Type **::** for a
literal leading colon. Colons inside a draft or a bracketed paste stay literal.
To search while writing, press **Ctrl+:**. If the terminal cannot distinguish
that chord, press **Ctrl-W**, release it and press **c**. **Ctrl-/** and
**F11** also work. Search, category and result count share one row when
space allows. Type a few words in
any order. For example, search for `rename`, press **Enter**, type
`Rowan` and press **Enter** again. The agent's name changes and your
unfinished message stays where you left it.

Use the arrows, **Page Up/Down** or the wheel. **Tab** and **Shift-Tab**
cycle through all commands, actions, skills and provider calls. Inside a
picker they move by one row. To search help, press **?** on an empty draft.
Press **?** again to type a literal question mark. **Ctrl-W h**, **F1** and
`/help` open the same larger search window with an existing draft.
Press **Enter** or click a result. **Esc** or a click outside dismisses
the palette. **Ctrl-U** clears just its input. Search accepts 128 bytes
and a single-line argument accepts 4096 bytes.

The host advertises which actions it offers. Try `saved session` or
`rate limits` with Codex, or `context usage` with Claude. Search also
finds native method names. **Read** opens a private result. Other native
methods open an argument field. Press **Enter** there to run the request.
Enter a JSON object if needed. An empty field sends `{}`. The provider
can still reject a request. Use [native requests](README.md#native-requests)
for larger inputs or to supply options to a quick read.

### Change provider or project

Search for **New Claude session**, **New Codex session** or **Device
sessions** in a writable Codex or Claude view. Choose with **Enter** or
use **Ctrl-O** for a second pane. The directory variants accept an
absolute path. **Browse Claude sessions** and **Browse Codex sessions**
open saved history. **Open saved session by ID** uses the current host.

The palette exposes all callable protocol routes advertised by this host
and common local actions. **Send current draft** and **Queue current draft**
apply to the current draft immediately on **Enter** or a click. Editor keystrokes and actions specific to an open
dialog remain in that context.

The session browser shows age from the saved transcript modification time
for Claude and the provider update time for Codex. Live rows use the time
of the last entry. For a matched session the newer timestamp wins. A dash
means the time is unknown. The age can stay unchanged while an existing
entry streams.

## Typed shortcuts

Type `/` at the start of a message to see commands above the draft. Keep
typing to narrow the list. Move with **↑** and **↓**, or jump five
choices with **Page Up/Down**. **Enter** or a click runs the highlighted
choice. If an argument is required you can enter it in the draft.
**Tab** fills the choice without running it. **Esc** hides the list and leaves the text editable.
**Ctrl-U** clears the draft.

For example, type `/na`, press **Tab**, type `Rowan` and press **Enter**.
The agent in this conversation now appears as **Rowan**.

| Command | Effect |
| --- | --- |
| `/protocol [TEXT]` | Filter the pinned native methods of the current provider. |
| `/call METHOD [JSON]` | [Make a native request](README.md#native-requests). Can change provider state. The response stays in this view. |
| `/help` | Show keyboard shortcuts. Type to filter or press **Esc** to close. |
| `/keys`, `/reload` | Open or reload [keybindings](KEYS.md). A bad edit leaves the current bindings intact. |
| `/permissions` | Review the active provider, policy and reported access. |
| `/effort [LEVEL]` | Pick or set reasoning effort. Use `default` to reset. |
| `/model [ID [LEVEL]]` | Browse models or select one with optional effort. |
| `/new` | Open a new conversation. |
| `/go N` | Switch to slot N. |
| `/resume`, `/resume ID` | Browse [saved conversations](README.md#continue-a-conversation) or open one by ID. |
| `/name AGENT`, `/me NAME` | Name the agent in this slot or set your display name in this terminal. |
| `/find TEXT` | Search this conversation's history. |
| `/fork`, `/fork TURN` | Branch from the end or through the specified turn. |
| `/save`, `/restore` | Save the workspace or reopen saved conversations. |
| `/voice`, `/voice MODE` | Choose [speech and dictation](README.md#speak-and-listen) independently in this pane. Use `/voice status` to show both. Choosing shared permits service logging. |
| `/record` | Start or stop timing capture for this pane. **Ctrl-K** also toggles capture. |
| `/queue TEXT` | Send a message when the slot is ready. **Ctrl-Q** queues an ordinary draft. |
| `/dequeue`, `/unqueue` | Resume a paused queue or discard waiting messages. |
| `/allow N`, `/deny N` | Approve or decline request N once. |
| `/answer N TEXT` | Reply to request N. Separate multiple answers with `|`. |

## Choose a model or skill

To keep writing a draft, click the model in the header or use **Ctrl-W**
then **c** and choose **Choose model**. Select a model and press **Enter**
to use it for the next message. This works in Codex and Claude Code.

Type `/skills` or `/model` and press **Enter** to ask the active provider
what it offers in this slot. Type part of a name to filter the results.
**Enter** or a click applies the model or runs the skill.
Use **Tab** to fill the draft when adding arguments.

- `/skill NAME` runs the selected skill. Add instructions after the name,
  for example `/skill review Check the last change` if the provider lists
  a skill called `review`.
- `/model ID` selects a model for future turns in this slot.

Type a discovered name directly, for example `/review-work check the tests`.
Roost keeps a short preview of available skills for up to 30 seconds in the
current view. Reopen `/skills` to refresh it. The host checks the name again
before running it. Provider commands use the same `/skill NAME` form,
even when a provider offers a command called `save`. The local `/save`
always saves the workspace.

In the command palette, press **→** at the end of the query to add
instructions to a skill or choose effort alongside a supported model.
Use `/effort` to change just the effort. A header arrow points from the
reported value to a pending choice.
Use `roost settings N` to inspect both. For headless use, `roost catalog N`
lists choices, `roost model N ID [LEVEL]` selects a model and
`roost effort N LEVEL` changes effort.

## Background work

Press **Ctrl-W** then **c** and find **Subagents and background tasks**,
or enter `/subagents`. Escape returns to the draft. The private view shows
up to 64 reported tasks, their status, parent and latest text. Reopen it
to refresh. From the shell use `roost tasks N` for slot N.

The Claude adapter reports child work separately from the main answer.
To request forwarded child text, set `ROOST_CLAUDE_SUBAGENT_TEXT=1` before
starting the host. A provider follow-up has its own completion and cannot
finish a pending user message.

## Permissions and approvals

Use **Permissions** or `/permissions` to see the active slot and its reported
settings. Press **Enter** on a policy or click it to apply it to the
selected conversation. Pending tool requests stay open.
For Codex the sandbox and profile are shown separately and stay unchanged.
For Claude, Roost makes `bypassPermissions` selectable by default. Selecting
it lets Claude run tools without normal permission prompts. To hide this
choice, set `ROOST_CLAUDE_BYPASS=0` before starting the Claude host.
The shell equivalent is `roost catalog N` followed by `roost permission N ID`.
A provider can refuse a change. If a failed change pauses a queue, inspect
the effective setting before using `/dequeue`.

Press **Ctrl-G** to review a waiting request or click the request status.
For recognised approvals, **A** selects Allow once and **D** selects Deny.
**Enter** confirms. A second click on the same action also confirms.
**Ctrl-L** toggles the raw payload. **Ctrl-Y** copies the proposed action
or the raw payload in raw view. **Esc** returns to the draft without answering.
Changing the mode never decides an outstanding request.

## Literal text and paste

Type `//save` to send the text `/save`. An unknown typed command stays in
the draft. Bracketed paste, dictation and recalled messages are literal
text. Native command lines are a special case. Roost refuses a pasted
`/call` or `/protocol` to keep it out of both chat and control dispatch.
Pressing **Enter** on a pasted `/allow 7` in the message field sends
it as a message. Type request replies directly, preferably in the separate
**Ctrl-G** reply field. To paste a thread ID, first type `/resume` and a
space, then paste the ID alone.

## Touchstone

Run `roost --provider touchstone` or select **New Touchstone session**.
Open `/model` to search models from both providers. Pick one with Enter
or use `/model ID` with an ID from the list. Touchstone routes the next
turn to the provider that advertised the model. See
[provider selection and switching](../touchstone/tools/README.md#from-roost).
**Touchstone Shell runs under your account without a permission prompt.**
The native Agent tool works in the project and inherits the root tools.
Roost displays the conversation. Touchstone records it, even before
anything is selected. For slot 1 use
`roost --provider touchstone touchstone 1 path` to find its checkout.

Drag over an earlier message, press **Ctrl-W c** and choose **Keep as
Touchstone**. With no drag, Roost uses the selected message or last reply.
The result is an ID you can keep and share within this history. Keeping a
passage sends nothing to a model. A selection can span multiple complete
messages. Use plain text if formatting obscures the range.

**Touchstone history** or `/touchstone` lists references and
assignments. Choose a row to inspect it. When the host supports scoped work,
choose **Assign from …** and describe what you need. You can ask for a
critique of a proposal before deciding whether to keep it. Only this request
receives the task instructions. **Esc** stops waiting. The host continues for
up to two minutes. You can keep working on your draft.

On the separate Codex integration, choose **Start agent from …** for a working Codex session. It opens a
new slot with the usual tools and approval policy. Its working directory
is a linked checkout of the conversation. Use **Ctrl-P** to switch to the
slot shown on launch. The checkout shares Git history with the parent.
A passage limits the initial prompt. A tool-capable agent can still read
other files and branches allowed by its sandbox. Use **Assign from …**
when you want the isolated, tool-free operation.

**Review Touchstone** opens the latest entry. With a complete proposal,
press **a** to save a new Markdown file alongside the source, **d** to
decline or **Esc** to leave the decision for later. The worker branch
remains readable in all three cases. No original is overwritten. These
actions add nothing to the provider's conversation.

For more control, use `/touchstone ACTION` or `roost touchstone SLOT ACTION`.
In the following examples substitute IDs from the picker.

| Action | Effect |
| --- | --- |
| `keep` | Pin selected text or the last reply. |
| `path` | Print this slot's conversation checkout for shell use. |
| `agent REF TASK` | Start an interactive session with tools in a new linked worktree. |
| `agent REF --from HEAD TASK` | Start from the current commit while supplying the selected reference. |
| `messages` | Wait for queued commits and list the checkout path and 32 originals. Use `messages 32` for the next page. |
| `keep 2026/12/19/084200.md:0..50` | Pin an original passage even after editing or display eviction. Omit the range for the whole message. |
| `list` | Browse recent entries. Add a hexadecimal ID prefix to narrow the list. |
| `open ID` | Read the pinned text. |
| `preview ID` | Inspect the reference, outcome and available evidence. |
| `work ID Find the unanswered question` | Give a worker just the chosen material and a task. |
| `work ID:15..44 Review this line` | Select UTF-8 bytes 15 through 43 from a whole document. |
| `work ID@current Review today's edits` | Capture and use the current editable version for this request. |
| `cancel ID` | Request cancellation. Check the eventual outcome. |
| `accept ID` or `decline ID` | Adopt a separate copy or leave the result on its branch. |
| `append SOURCE DESTINATION` | Add exact text to the current whole document with a citation. The source can include a range. Supply any needed line breaks. |
| `draft` | Inspect a prompt withheld after a recording failure. Nothing is resent. |

**Choosing a starting point.** Use a Touchstone ID, a dated path for
its original text, or a full `REV:PATH` from `messages` or Git. Append
`:15..44` for a UTF-8 byte range. These references work with `open`,
`work`, `agent` and the source of `append`. Neither keeping nor accepting
is required to use a Git reference. Both `work` and `agent` branch from
the first input by default. Use `--from HEAD` or `--from FULL_COMMIT_ID`
immediately after the reference to choose ancestry independently.
Only the selected material and task go into the assignment prompt.
The parent transcript stays in the parent.

From the project shell, find a revision and inspect the corresponding
passage without starting a model. For example, with a recording in slot 1

```sh
history_dir=$(roost touchstone 1 path)
git -C "$history_dir" log --branches --graph --oneline
roost touchstone 1 messages
ref=$(roost touchstone 1 messages | awk 'NR==2 {print $1}')
git -C "$history_dir" show "$ref"
```

The first column of each message row is a reusable Git reference. You can
also get one from another branch with `git rev-parse job-ID` in the
conversation checkout and the dated path from that branch. Ordinary Git
commits on the worker branch leave earlier receipts available.

**Recording.** Check `roost capabilities`. On Codex Channels, recording and
scoped work default on. Set `ROOST_CODEX_TOUCHSTONE` before host startup.
`record` requests capture alone, `scoped` requests isolated work alone,
`on` requests both and `off` disables both. Scoped work requires provider
support. Explicit keeps and local history remain available.

Open the Touchstone checkout under `~/.touchstone/sessions/<id>/prime/`
with any editor or shell. An absolute `TOUCHSTONE_HOME` overrides the home.
Existing project-local checkouts remain accessible in place. Messages appear automatically. Use `messages` to identify
the exact path for a slot. Inside that directory you can run

```sh
find . -name '*.md'
git log --branches --graph --oneline
git worktree list
git status --short
```

The prompt file appears before delivery. Commits and observed replies
follow in the background. Assignments get separate `job-*` branches
and sibling directories. Use `git show REV:PATH` to read an earlier version
without moving any branch. Edit the dated files directly. On macOS the
recorder watches the main checkout. Rapid saves can appear as one revision.

**If recording stops**, check `draft` before restarting. A failed write
also gets a best-effort sibling `.unsent` copy if that name is free.
A prompt on disk can already have run. Check delivery before retrying.

**History may have gaps** means an interruption or publication failure.
Look for untracked prompts and edited files with `git status --short`.
Queued replies or delivery details can be missing. See [recovery](../touchstone/history/README.md#observations).
Protect the entire checkout and its linked directories. History can contain
sensitive prompts, request details, tool output and replies.

If you used the earlier experimental recorder, keep any hidden `.events`
files. This version leaves them untouched and does not import them.
