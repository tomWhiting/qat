# Roost keys

**Enter** sends or steers. **Ctrl-Q** or **Ctrl-Enter** queues. Insert a
line break with **Shift-Enter**, **Option-Enter** or **Ctrl-O**. **Ctrl-S**
stashes the draft. Press it in an empty composer to recover a stash.

Press **Ctrl-W**, release it, then type one letter to use any of the
function-key actions in the composer.

| Letter | Action name | Other key | Result |
| --- | --- | --- | --- |
| c | `palette` | Ctrl-/ or F11 | Find and run [commands](COMMANDS.md) |
| h | `help` | F1 | Show keys |
| r | `read` | F2 | Read a selection or reply, or stop reading |
| d | `dictate` | F3 | Start or finish dictation across panes. Esc cancels |
| a | `auto-read` | F4 | Toggle speech for new replies |
| t | `fold` | F5 | Fold or expand tool output |
| s | `split` | F6 | Cycle pane layouts |
| f | `focus` | F7 | Switch pane |
| m | `mouse` | F8 | Switch between Roost and native mouse selection |
| p | `rich` | F9 | Switch between plain and rich text |
| l | `recent` | F10 | Browse saved threads |
| e | `select-all` | Ctrl-Space | Select the entire draft |

Drag in the draft or hold **Shift** with arrows, Home or End. Type or
paste to replace the selection, or copy it with **Ctrl-Y**. Ctrl-Space
depends on the terminal delivering NUL. Use Page Up/Down in the slash
menu to move five choices at a time.

From **Ctrl-P** press **Ctrl-G** for live sessions across this device,
**Ctrl-F** for saved sessions, or use **Ctrl-W l**
directly. Type to filter the current page. **Tab** switches between this
directory and all projects. **Ctrl-N** loads older results and **Ctrl-B**
returns to a newer page. **Ctrl-F** searches saved titles for the typed
text. **Ctrl-R** resets the search and **Ctrl-P** returns to live slots.
Use arrows and **Enter** to open a result, or click it. **Ctrl-O** in
either list opens the selection beside your current conversation.
**Ctrl-W f** swaps focus. **Esc** closes the picker.

## Change the keys for one terminal

Save a UTF-8 text file and set `ROOST_KEYS` to its path when attaching.
For example, run `ROOST_KEYS="$HOME/.roost-keys" roost attach`. Reattach
to reload. This example swaps send and queue and adds two chords.

```text
# Press Ctrl-W, then v, then r to start or stop reading.
Ctrl-W v r = read
Ctrl-W v d = dictate
Enter = queue
Ctrl-Enter = send
Ctrl-Q = send
```

For a multiline-first composer, try this file instead.

```text
Enter = newline
Ctrl-Enter = send
Ctrl-W Enter = send
Option-Enter = queue
```

The extra send chord works even when the terminal reports Ctrl-Enter as
ordinary Enter. Roost recognises distinct Enter reports from the kitty
keyboard protocol and xterm modifyOtherKeys. It also treats Escape followed
immediately by Return or line feed as Option-Enter. If the terminal sends
the same byte for two keys, they share a binding. Ctrl-I shares Tab,
Ctrl-J and Ctrl-M share Enter. Use Ctrl-O and Ctrl-Q as portable defaults.

## Rules

- Use one `key key … = action` per line. Blank lines and lines starting
  with `#` are ignored. Named keys ignore case. Action names are lowercase.
- Start with a control or named key so ordinary typing stays available.
  Later keys can also be single printable ASCII characters, including
  uppercase letters, or `Space`. There is no separate chord length limit
  or typing deadline. The whole file must fit in 64 KiB.
- Use `Ctrl-A` through `Ctrl-Y`, `Ctrl-]`, `Ctrl-/`, `Ctrl-Space`, `Esc`, `Backspace`,
  `Tab`, `Shift-Tab` and `Enter`. The terminal supervisor intercepts the
  raw Ctrl-Z and Ctrl-backslash bytes for suspend and emergency exit
  before Roost sees them, even during a paste. These two shortcuts
  require raw control bytes. Encoded kitty reports for them are ignored.
- For `Enter`, `Up`, `Down`, `Left`, `Right`, `Home`, `End`, `PageUp`,
  `PageDown`, `Insert`, `Delete` and `F1` through `F12`, use modifiers
  `Ctrl-`, `Shift-` and `Option-` (also `Alt-`) when the terminal reports them.
- A custom binding replaces any conflicting default. Use `ignore` to
  disable a key. A file with unknown names, duplicate bindings or a chord
  that is also the beginning of another custom chord fails at load time.
- Esc cancels a pending chord. An unmatched continuation cancels it too.
  Ordinary text still enters the draft. An unmatched control key cannot
  send or discard a draft. Mouse events and bracketed paste cancel chords.
  Pasted bytes never participate in bindings. Terminals without bracketed
  paste cannot distinguish a paste from typing.
- These settings apply to the message composer. Dialogs, search, pickers
  and approval replies keep their own controls. A detach confirmation
  still requires Ctrl-D. On-screen shortcut references show the defaults.

## Other action names

| Default keys, in order | Action names |
| --- | --- |
| Enter, Ctrl-Q, Ctrl-O, Ctrl-S | `send`, `queue`, `newline`, `stash` |
| Ctrl-N, Ctrl-P, Tab, Shift-Tab, Ctrl-] | `new`, `picker`, `next`, `previous`, `back` |
| Ctrl-G, Ctrl-C, Ctrl-D, Esc | `reply`, `interrupt`, `detach`, `cancel` |
| Ctrl-F, Ctrl-L, Ctrl-Y, Ctrl-X, Ctrl-B | `search`, `details`, `copy`, `edit`, `fork` |
| Ctrl-A or Home, Ctrl-E, Ctrl-U | `start`, `end`, `clear` |
| Ctrl-R, Ctrl-T | `older`, `newer` |
| Backspace, Delete | `backspace`, `delete` |
| Left, Right, Up, Down | `left`, `right`, `up`, `down` |
| PageUp, PageDown, End | `page-up`, `page-down`, `follow` |
| Ctrl-K | `record` |
