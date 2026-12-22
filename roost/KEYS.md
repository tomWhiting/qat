# Roost keys

**Enter** sends or steers. **Ctrl-Q** or **Ctrl-Enter** queues. Insert a
line break with **Shift-Enter**, **Option-Enter** or **Ctrl-O**. **Ctrl-S**
stashes the draft. Press it in an empty composer to recover a stash.

## Empty-draft shortcuts

Tap **Space**, release it and type a letter. Pause for 300 ms to see the
menu. There is no timeout. **Esc** cancels it, **Space Space** inserts one
leading space, and other printable pairs go into the draft as typed.

| After Space | Action |
| --- | --- |
| `a` | Agents across this device |
| `d` | Start dictation (use F3 or Finish to stop) |
| `r` | Read the selection or reply, or stop playback |
| `t` | Fold or expand tools |
| `s` | Cycle split layouts |
| `f` | Find a conversation on this host |
| `b` | Branch at the selection or tip, when supported |
| `n` | Browse notes and references on Longhand hosts with a document browser |

These shortcuts never apply in existing text, during dictation in that draft,
in dialogs, or inside bracketed paste. Search **?** for `leader` to see them.
In `/keys`, set `Leader = ;` to use a different prefix or `Leader = off` to
keep leading spaces literal. Use `Leader = Space` to restore it. Choose Space
or one ASCII punctuation character except `?`, `:` or `/`. Save and `/reload`.
Terminals without bracketed paste report pasted text as keystrokes.

## In a Markdown note

Click **Save** or **Actions** at the bottom. For the keyboard, press
**Shift-Tab**, release it, then press a letter. No timeout. **Esc** cancels
the menu. Plain **Tab** inserts a tab; spaces and slash commands are text.

| Letter | Action | Original shortcut |
| --- | --- | --- |
| `s` | Save without closing | Ctrl-S or F4 |
| `b` | Back to chat (confirm separately to discard) | Esc |
| `u` / `r` | Undo / redo | F7 / F8 |
| `c` | Copy selected text | Ctrl-Y |
| `v` | View the saved baseline; Esc returns to the draft | F3 |
| `i` | Copy saved ID or the reported ID after a listing failure | F5 |
| `a` | Save a separate copy after a conflict or listing failure | F6 |

The menu only shows applicable actions. See [notes and revisions](COMMANDS.md#writing-a-standalone-note).

## Other shortcuts

Press **Ctrl-W**, release it, then type one letter to use any of the
function-key actions in the composer.

| Letter | Action name | Other key | Result |
| --- | --- | --- | --- |
| c | `palette` | Ctrl+:, Ctrl-/ or F11 | Find and run [commands](COMMANDS.md) |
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
| k | `tool-previous` | | Select the previous tool row |
| j | `tool-next` | | Select the next tool row |
| g | `keep-touchstone` | | Keep selected conversation text, or the newest turn’s final answer if nothing is selected |
| v | `list-touchstones` | | Browse the conversation’s saved references without sending the draft |
| b | `tool-result` | | Open the previous completed or failed call in the loaded window. Esc resets to the newest. |

Use **Option-Left** and **Option-Right** to cross a word. Add **Shift**
to select it. **Option-Delete** on the Mac backspace key removes the
previous word. Option with forward Delete removes the next one. Words
are separated by Unicode whitespace, including line breaks. Punctuation
and emoji stay with the surrounding word.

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

On an empty draft, **:** opens Commands and **?** opens Help. Double the
character to start a message with it. Bracketed paste always inserts text.
**Ctrl+:** is a separate binding. It requires a terminal that reports the
modified key, for example through CSI u or xterm modifyOtherKeys. To
reassign it, use a line such as `Ctrl-: = stash`.

## Change the keys for one terminal

Open **Commands** with **Ctrl-W c**, choose **Edit keybindings** and
save your changes. Then choose **Reload keybindings** in the same
palette. Both panes pick up the new map, including the shortcuts in
help and the palette. Other terminals keep their own maps. A failed
reload keeps the last working bindings and reports the problem.
The typed commands are `/keys` and `/reload`.

Roost reads `$HOME/.roost-keys` if present. **Edit keybindings** creates
it if needed with a commented list of composer shortcuts. To use a
different existing UTF-8 file, run `ROOST_KEYS=/path/to/keys roost attach`.
Relative paths use the launch directory even after switching projects.
Roost opens the file with the macOS text editor or Linux `xdg-open`.
Set `ROOST_KEYS_EDITOR` to a graphical editor launcher that takes one file
path and returns promptly. It runs without a shell. An empty value
disables opening. Editing the file externally and reloading still works.

This example swaps send and queue and adds two chords.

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
- Bind the Mac Option-Delete key as `Option-Backspace`. `Option-Delete`
  names the separate forward Delete key. Roost recognises modified
  arrow and Delete reports, Escape followed by `b`, `f` or `d`, and
  Escape followed by the backspace byte (DEL or BS). A terminal that
  sends only ordinary arrows cannot distinguish Option-arrow.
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
  still requires Ctrl-D. Help and palette entries show the first matching
  custom binding, then a remaining default, or `Unbound`. With a custom
  map the composer toolbar uses the same hints, with `^` for Ctrl. A button
  without a binding stays clickable. Reloading updates both panes.

Open help and type an action name, key or phrase such as `stash` or
`previous word`. The footer shows the binding syntax for the selected
action. Use `/keys` to edit the file and `/reload` to apply changes.
Help never runs the action you are looking up.

## Other action names

| Default keys, in order | Action names |
| --- | --- |
| Enter, Ctrl-Q, Ctrl-O, Ctrl-S | `send`, `queue`, `newline`, `stash` |
| Ctrl-N, Ctrl-P, Tab, Shift-Tab, Ctrl-] | `new`, `picker`, `next`, `previous`, `back` |
| Ctrl-G, Ctrl-C, Ctrl-D, Esc | `reply`, `interrupt`, `detach`, `cancel` |
| Ctrl-F, Ctrl-L, Ctrl-Y, Ctrl-X, Ctrl-B | `search`, `details`, `copy`, `edit`, `fork` |
| Ctrl-A or Home, Ctrl-E, Ctrl-U | `start`, `end`, `clear` |
| Ctrl-R, Ctrl-T | `older`, `newer` |
| Backspace or Ctrl-H, Delete | `backspace`, `delete` |
| Option-Left, Option-Right | `word-left`, `word-right` |
| Option-Backspace, Option-Delete | `backspace-word`, `delete-word` |
| Shift-Left, Shift-Right | `select-left`, `select-right` |
| Shift-Up, Shift-Down | `select-up`, `select-down` |
| Shift-Home, Shift-End | `select-start`, `select-end` |
| Shift-Option-Left, Shift-Option-Right | `select-word-left`, `select-word-right` |
| Left, Right, Up, Down | `left`, `right`, `up`, `down` |
| PageUp, PageDown, End | `page-up`, `page-down`, `follow` |
| Shift-PageUp | Oldest row of the conversation. Fixed. |
| Enter in a call's details | The call's whole output, when its backend keeps it in a file. Fixed. |
| Ctrl-K | `record` |
