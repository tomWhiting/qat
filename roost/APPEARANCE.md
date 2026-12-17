# Arrange the two bars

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
Click the recipient to start `/name `, the model to start `/model `, or
your own name to start `/me `. The model menu lists choices when the
provider supplies them. Review the command before sending it.
Click the app name, slot or an activity count to open the conversation
picker. A clipped field loses its underline and its action.

| Field | What you see |
| --- | --- |
| `app` | Roost or demo, with ♪ when automatic reading is on |
| `voice` | VoiceCore mode when enabled. Click to prepare `/voice ` in the composer. |
| `slot` | Current conversation number and total |
| `name`, `user` | The recipient and your display name |
| `state`, `model` | Current state and model, with a `model` link before a model is known |
| `title`, `usage` | Conversation title when different from the name, and provider usage when available |
| `activity` | The group `active waiting queued failed new`. You can also place each count separately. |
| `status` | Plain text from the [status helper](plugins/README.md#status-line) |
| `keys` | The usual shortcuts, shortened below 83 columns |
| `pick`, `find`, `read`, `dictate`, `split`, `focus`, `detach`, `help` | Individual shortcuts |

`queued` counts prompts for this conversation. The other counts cover
all conversations. Zero counts for `queued`, `failed` and `new` disappear.
`ROOST_ACTIVITY=off` hides `failed` and `new`.

The default top row is `app slot voice name state activity model title`.
The default bottom row shows `keys` until a status helper returns text.
If you move `status` to the top, the bottom keeps its shortcuts. To show
both on one row, choose the order explicitly.

```sh
ROOST_STATUS="$HOME/bin/roost-status" ROOST_BOTTOM='pick help status' roost attach 1
```

Roost skips the helper if neither row uses `status`. Helper output is
display-only, even if it looks like a shortcut. Search, replies and
inactive panes have their own bottom hints. The recipient and notices
above your draft remain visible independently of either bar.

Separate names with spaces or commas. Each variable accepts up to 16
distinct names and 256 bytes. An empty value, unknown name, repeated
name or exceeded limit restores the default for that row. Roost reads
the names as a list and evaluates no expressions.
