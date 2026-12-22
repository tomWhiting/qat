# Arrange the two bars

Roost opens with a state-first header and a short toolbar.
**● working** denotes an active turn and **○ ready** an idle conversation.
While a tool is running, the header shows its purpose even if you scroll up.
With parallel calls it shows the count and the newest still running.
Select text to reveal clickable **Copy** and **Read** in the default
footer. Recording and a custom status line take precedence.
A folded group shows a running call’s purpose, otherwise the last call’s.
Open it to see each reason, with tool names in muted text. **Results**
opens a finished call from the current window without rerunning it.
The optional `ROOST_LAYOUT=classic` restores the older bars and tool labels
for one terminal. There is only one executable. Explicit `ROOST_TOP`
and `ROOST_BOTTOM` still choose the fields for their respective rows.

Put the fields you read most often on the left. This keeps the name and
model visible when you split the terminal into narrow panes.

```sh
ROOST_TOP='name model slot state' \
ROOST_BOTTOM='pick waiting queued help' \
roost attach 1
```

Both panes use the settings from the attaching terminal. Detach and
reattach to change them. Omit a field to hide it, or use `off` to leave
a row blank. Unset the variables to restore the defaults.

**Underlined fields respond to clicks** while Roost has the mouse.
Click the recipient or your name to rename it. Click the model to choose
from the provider’s list. These open directly in the [palette](COMMANDS.md)
and leave your message in place.
Click the app name, slot or an activity count to open the conversation
picker. A clipped field loses its underline and its action.

| Field | What you see |
| --- | --- |
| `app` | Roost or demo, with ♪ when automatic reading is on |
| `voice` | VoiceCore mode when enabled. Click to choose a voice mode. |
| `mic` | Click **Dictate** to start and **Finish** to review. Shows the current binding when it fits. |
| `slot` | Current conversation number and total |
| `name`, `user` | The recipient and your display name |
| `effort`, `permissions` | Current settings with an arrow for pending choices. Click to change. |
| `state`, `model` | Current state and model, with a `model` link before a model is known |
| `running` | Header only: purpose of a tool reported running, or its name if no purpose was supplied. |
| `pulse` | Observed elapsed and update times in the default header of at least 58 columns, if the label fits. |
| `title`, `usage` | Conversation title when different from the name, and provider usage when available |
| `activity` | The group `active waiting queued failed new`. You can also place each count separately. |
| `status` | Plain text from the [status helper](plugins/README.md#status-line) |
| `directory`, `provider` | Current folder name and provider |
| `shortcuts` | Clickable `? help` and, if space permits, `: commands` on an empty draft |
| `keys` | Extended shortcut strip, shortened below 83 columns |
| `pick`, `find`, `results`, `copy`, `read`, `dictate`, `split`, `focus`, `detach`, `commands`, `help` | Individual shortcuts |

`queued` counts prompts for this conversation. The other counts cover
all conversations. Zero counts for `queued`, `failed` and `new` disappear.
`ROOST_ACTIVITY=off` hides `failed` and `new`.

The default top row is `app slot voice name state activity model effort title`.
The default bottom row shows `mic provider directory shortcuts usage`. While
a status helper has output, it shows `mic status provider directory` instead,
unless the top row already contains `status`. Use `ROOST_BOTTOM=keys`
for the extended strip. Empty activity counts disappear.

The editor leaves a blank row above and below the draft in panes at
least ten rows tall. Smaller panes reclaim that space for the conversation.
Choose an explicit order to place shortcuts alongside helper output.

```sh
ROOST_STATUS="$HOME/bin/roost-status" ROOST_BOTTOM='pick help status' roost attach 1
```

Roost skips the helper if neither row uses `status`. Helper output is
display-only, even if it looks like a shortcut. Search and replies have their own bottom hints. The recipient and notices
above your draft remain visible independently of either bar.

Separate names with spaces or commas. Each variable accepts up to 16
distinct names and 256 bytes. An empty value, unknown name, repeated
name or exceeded limit restores the default for that row. Roost reads
the names as a list and evaluates no expressions.
