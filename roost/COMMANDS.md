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
