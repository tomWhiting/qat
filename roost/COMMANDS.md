# Roost commands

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
text. Pressing **Enter** on a pasted `/allow 7` in the message field sends
it as a message. Type request replies directly, preferably in the separate
**Ctrl-G** reply field. To paste a thread ID, first type `/resume` and a
space, then paste the ID alone.
