# Roost commands

## Find an action

Click **Commands** or press **Ctrl-W**, release it and press **c**.
**Ctrl-/** also works when your terminal sends it. Type a few words in
any order. For example, search for `rename`, press **Enter**, type
`Rowan` and press **Enter** again. The agent's name changes and your
unfinished message stays where you left it.

Use the arrows, **Tab**, **Shift-Tab**, **Page Up/Down** or the wheel.
Press **Enter** or click a result. **Esc** or a click outside dismisses
the palette. **Ctrl-U** clears just its input. Search accepts 128 bytes
and a single-line argument accepts 4096 bytes.

The host advertises which actions it offers. Try `saved session` or
`rate limits` with Codex, or `context usage` with Claude. Search also
finds native method names. **Read** opens a private result. Other native
methods show their parameter names and wait for **Ctrl-Y** to confirm.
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
require **Ctrl-Y**. Editor keystrokes and actions specific to an open
dialog remain in that context.

## Typed shortcuts

Type `/` at the start of a message to see commands above the draft. Keep
typing to narrow the list. Move with **↑** and **↓**, or jump five
choices with **Page Up/Down**. **Tab** or a click
fills the highlighted choice. **Enter** completes a partial name or runs
a complete command. **Esc** hides the list and leaves the text editable.
**Ctrl-U** clears the draft.

For example, type `/na`, press **Tab**, type `Rowan` and press **Enter**.
The agent in this conversation now appears as **Rowan**.

| Command | Effect |
| --- | --- |
| `/protocol [TEXT]` | Filter the pinned native methods of the current provider. |
| `/call METHOD [JSON]` | [Make a native request](README.md#native-requests). Can change provider state. The response stays in this view. |
| `/help` | Show keyboard shortcuts. Close with **F1** or **Esc**. |
| `/new` | Open a new conversation. |
| `/go N` | Switch to slot N. |
| `/resume`, `/resume ID` | Browse [saved conversations](README.md#continue-a-conversation) or open one by ID. |
| `/name AGENT`, `/me NAME` | Name the agent in this slot or set your display name in this terminal. |
| `/find TEXT` | Search this conversation's history. |
| `/fork`, `/fork TURN` | Branch from the end or through the specified turn. |
| `/save`, `/restore` | Save the workspace or reopen saved conversations. |
| `/voice`, `/voice MODE` | Show or choose [speech and dictation](README.md#speak-and-listen) in this pane. Modes are `local`, `voicecore`, `private` and `shared`. |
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
**Enter** or **Tab** copies the choice into the draft. Review it, then
press **Enter** again.

- `/skill NAME` runs the selected skill. Add instructions after the name,
  for example `/skill review Check the last change` if the provider lists
  a skill called `review`.
- `/model ID` selects a model for future turns in this slot.

After discovery, type either command directly with a listed name. Reopen
the list to refresh it. Provider commands use the same `/skill NAME` form,
even when a provider offers a command called `save`. The local `/save`
always saves the workspace.

## Literal text and paste

Type `//save` to send the text `/save`. An unknown typed command stays in
the draft. Bracketed paste, dictation and recalled messages are literal
text. Native command lines are a special case. Roost refuses a pasted
`/call` or `/protocol` to keep it out of both chat and control dispatch.
Pressing **Enter** on a pasted `/allow 7` in the message field sends
it as a message. Type request replies directly, preferably in the separate
**Ctrl-G** reply field. To paste a thread ID, first type `/resume` and a
space, then paste the ID alone.
