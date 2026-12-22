# Roost commands

## Find an action

With an empty draft, tap **Space** and pause for [seven shortcuts](KEYS.md#empty-draft-shortcuts).
**Space a** opens device sessions. **Space f** filters conversations on this host.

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

Longhand is the provider's public name. A Touchstone is a kept reference.
`roost touchstone`, `--provider touchstone` and `/touchstone` remain valid.
The storage, environment keys and machine-readable provider ID are unchanged.

Run `roost longhand` to open or rejoin Longhand directly.
Use **Ctrl-P** for open slots. Run `roost browse longhand` or use
`/resume` in Longhand for saved sessions in this project. Press **Enter**
to read the conversation. The next message continues on the same ID.
After a failed turn, check the recorded work before requesting another attempt.
You can also run `roost` and select **New Longhand session**. If a conversation
opens directly, press **:** at an empty prompt to find the same action.
Open `/model` to search models from both providers. Pick one with Enter
or use `/model ID` with an ID from the list. Longhand routes the next
turn to the provider that advertised the model. See
[provider selection and switching](../touchstone/tools/README.md#from-roost).
**Longhand Shell runs under your account without a permission prompt.**
The native Agent tool works in the project and inherits the root tools.
Roost displays the conversation. Longhand records it, even before
anything is selected. For slot 1 use
`roost longhand 1 path` to find its checkout.

These actions belong to the Longhand backend. Roost asks for them and
shows the reply. It keeps no history of its own. A conversation driven
directly on Codex or Claude is not recorded in Longhand's format, and
every action there answers `codex does not offer Touchstone actions` or
the same for `claude`. Nothing is sent. Check `roost capabilities` for
`references`.

Drag over an earlier message and press **Ctrl-W g**, or press **Ctrl-W c**
and choose **Keep as Touchstone**. Selections refer to conversation text,
not an unsent draft or the formatted contents of a tool call. With no drag, Roost uses the selected message. With nothing
selected, Longhand keeps the final answer of the newest turn. If that
turn failed or was cut short it keeps nothing and says so. It never
substitutes an earlier answer, commentary or partial text. Select the
message you want instead. Selecting a failed turn's partial reply is
refused too. Its prompt and any earlier answer remain choices, and a dated
path still names the partial text exactly. If another view has moved the
conversation on, Keep asks you to select again.
To comment instead, **highlight the words**, type `/comment Why this number?`
and press Enter. Type the command directly; pasted commands are refused.
This requires an explicit selection, never a fallback to the newest reply.
The comment stays in the draft on refusal. A successful result gives you a
binding ID, the Markdown revision and a file path. Use [the note editor](#editing-a-comment)
or open the file in any editor. `/longhand messages` records saved changes.
**Ctrl-W v** still opens the selected passages followed by the original
comment. No model is called.
The note is in the session history, not a secret from other readers of it.

The result is an ID you can keep and share within this history. Keeping a
passage sends nothing to a model. A selection can span multiple complete
messages. Use plain text if formatting obscures the range.

**Ctrl-W v**, **Touchstone history** or `/longhand` lists references. Choose a row to
read it. **Review Touchstone** opens the latest one. **Esc** stops waiting
for a slow reply. The backend can still finish, so list before retrying.
To start work from a kept reference, ask in the conversation. Longhand's
own Agent tool takes the reference from there.

For more control, use `/longhand ACTION` or `roost longhand SLOT ACTION`.
In the following examples substitute IDs from the picker.

| Action | Effect |
| --- | --- |
| `keep` | Pin selected text, or the final answer of the newest turn. |
| `path` | Print this slot's conversation checkout for shell use. |
| `messages` | Record saved edits and list the checkout path and 32 originals. Use `messages 32` for the next page. |
| `keep 2026/12/19/084200.md:0..50` | Pin an original passage even after editing or display eviction. Omit the range for the whole message. |
| `list` | Browse recent entries. Add a hexadecimal ID prefix to narrow the list. |
| `open ID` | Read the pinned text. |
| `comments` | In the terminal, list comments on the exact selection. No selection means no lookup. |
| `find-comments TEXT` | Search this branch's comments for literal text. The terminal shortcut is `/comments TEXT`. |
| `older-comments ID TEXT` | Continue the same search at the `older` ID, inclusive. |
| `read-note ID` | Read the working file of a comment or a single original note binding without recording it. The ID still names the original binding. |
| `new-note TEXT` | Save standalone Markdown immediately. For a local buffer that starts unsaved, use `/note` instead. |
| `edit ID` | In the terminal, edit the current Markdown of a comment or a whole note. The CLI returns its revision and text. |
| `branch ID` | From one kept message or passage, create a separate Longhand session through that message. Open the returned session with `/resume ID`. No model runs until you send. |
| `preview ID` | Read the reference. Omit the ID for the latest. |
| `append SOURCE DESTINATION` | Add exact text to the current whole document with a citation. The source can include a range. Supply any needed line breaks. |

Longhand refuses `work`, `agent`, `cancel`, `accept`, `decline` and
`draft` by name. Only the earlier direct Codex integration offered them.
See [the decision](../docs/decisions.md#2026-12-20--d96--roost-asks-the-backend-for-touchstone-actions).

**Choosing a starting point.** Use a Touchstone ID, a dated path for
its original text, or a full `REV:PATH` from `messages` or Git. Append
`:15..44` for a UTF-8 byte range. These references work with `open`,
`keep` and the source of `append`. Keeping is not required to use a Git
reference.

From the project shell, find a revision and inspect the corresponding
passage without starting a model. For example, with a Longhand
conversation in slot 1

```sh
history_dir=$(roost longhand 1 path)
git -C "$history_dir" log --branches --graph --oneline
roost longhand 1 messages
ref=$(roost longhand 1 messages | awk 'NR==2 {print $1}')
git -C "$history_dir" show "$ref"
```

The first column of each message row is a reusable Git reference.

Open the Longhand checkout under `~/.touchstone/sessions/<id>/prime/`
with any editor or shell. An absolute `TOUCHSTONE_HOME` overrides the home.
Messages appear automatically. Use `path` to identify the exact directory
for a slot. Inside that directory you can run

```sh
find . -name '*.md'
git log --branches --graph --oneline
git status --short
```

Longhand writes each prompt to the history before delivery and the reply
when the turn ends. Use `git show REV:PATH` to read an earlier version
without moving any branch. Edit the dated files directly. `messages`
with a valid offset records saved edits across the conversation. Opening an
`@current` reference or using `append` captures only the named current files.
Protect the entire checkout. History can contain sensitive prompts, request
details, tool output and replies. See [recovery](../touchstone/history/README.md#observations).

Histories written by the earlier direct Codex integration stay on disk
under the same home. Roost no longer opens them or adds to them. Read them
with Git and an editor. `ROOST_CODEX_TOUCHSTONE` is no longer read.

### Finding a comment

Remember just a few words? Type `/comments amber lantern`. With an unsent
chat draft, press **F11** for the command palette instead. Choose **Search
comments**, press Enter, then type the words. Both routes check the
original note, the working Markdown file and the selected passages.
**Ctrl-F** searches the conversation, not private notes. To look up a
specific selection, highlight the original words and type `/comments`
without an argument. This still checks the same messages and byte ranges
in the same order. Similar words in another message don't count.

A text search is case-sensitive, literal, one line, at most 1,024 UTF-8
bytes. No regex or ranking. Each page checks 32 comments, newest first.
**Search older comments** continues even if the current page has no hits.
Typing in the results filters that page; it doesn't run a new search.

- **note**, **original** or **passage**: Enter opens the pinned binding.
- **current**: only the working note supplied the matching note text.
  Enter reads the file as it is now, without capturing a save. Press
  **o** or click **original** for the pinned binding. The file may have
  changed again since lookup; the displayed ID always names the binding.
- Missing, unstable, linked, invalid or over-1-MiB working files are
  counted as unavailable. Their originals are still searchable. Intermediate
  edits, unsaved editor buffers and separate copies aren't searched.

### Writing a standalone note

In a saved Longhand conversation, type `/note` for a blank Markdown buffer.
Or highlight text and type `/note selection` to start with a **copy** of
what Ctrl-Y would copy. Rich text copies the words you see, not hidden
Markdown marks. For literal `**bold**` and other source syntax, press **F9**
to switch to **Plain text** *before* making the selection.
That copy is independent; use `/comment TEXT` if
you want to attach a note to the original passage instead. With a draft in
progress, press **F11** and choose **New Markdown note** or **Copy selection
to new note**. The chat draft stays where it was.

Click **Save** or press **Shift-Tab**, release, then **s**. Nothing is
recorded until you save. **Esc** backs out (press again to discard
changes). The first save writes a Markdown note and lists it in `/longhand`
as **Note** followed by the start of its original revision ID. On an empty
draft press **Space** then **n** to browse and filter that list. Choose the
row to see its pinned first version. **w** reads the working file without
recording external changes; **o** returns to the original. This also works
on pinned comments. **e** opens the working file for editing and can record
external changes to that file. Later saves leave the original intact.
**Copy ID** copies the current saved revision for `longhand text ID` in that
session. No chat turn or inference is involved. The controls and limits
below apply to standalone notes too.

### Editing a comment

Open a result or choose a saved comment in `/longhand`. Press **e** or
click **edit current note** for the **working file**.
This also works directly from the comment receipt. Other bindings, message
bodies and snippets are not editable notes. `/longhand edit ID` goes directly
to the editor.

Click a button on the bottom row or open **Actions** with **Shift-Tab**.
Choose a letter: **s** save, **u** undo, **r** redo, **v** view saved.
**Esc** cancels the menu without closing the note. [All note actions](KEYS.md#in-a-markdown-note)
also have the original shortcuts below.

The chat draft stays separate. **Enter** inserts a newline; slash commands
are just text here. Drag or use Shift with the arrows to select, **Ctrl-Y**
to copy a selection. Scroll with the wheel or Page Up/Down. **F7** undoes and
**F8** redoes local changes (up to 128 changes or 256 KiB, until you exit).
The note must be nonblank UTF-8, at most 128 KiB. Use a file editor for larger
notes. Nothing is autosaved while typing.

- **View saved** (F3) temporarily shows the editor's baseline, not the first
  version or a fresh read from disk. A pending save changes the baseline
  only on confirmation. A new, unsaved note has none. Scroll with arrows,
  Page Up/Down or the wheel. **Edit** (F3) or **Esc** returns to your draft,
  selection and undo history. On the read-only original and working
  pages, F3 and F4 do not act on hidden chat controls. Use **Esc** to
  return to chat before starting dictation.
- **F4** or **Ctrl-S** saves. **F5** copies the saved revision ID, not the group
  ID. If you have unsaved changes, save first. Footer actions are clickable.
- If another editor changed this file, Roost keeps your draft and refuses to
  overwrite it. **F6** explicitly saves a separate note with its own binding.
  Reopening the old comment still leads to the other editor's file.
- **Esc** returns to chat. If modified, press **Esc** again to discard. A save
  already in progress must finish first. If its outcome is uncertain, check
  the file and history before trying again.

### A note saved but not listed

The Markdown and its listing are separate writes. If the second fails,
**Copy reported ID** (F5) copies the revision from the diagnostic, not
unsaved edits. Ordinary Save won't submit another document. Keep the
editor open while checking the original in a second terminal in the same
project. Substitute the correct slot and full reported ID:

```sh
slot=1
id=PASTE_REPORTED_REVISION
roost longhand "$slot" open "$id"
```

Check `/longhand` for an existing listing. If the bytes and conversation
are right and the listing is missing, bind just the original, once:

```sh
history_dir=$(roost longhand "$slot" path) &&
  TOUCHSTONE_HISTORY="$history_dir" longhand bind "$id"
```

The returned ID names the new listing. This does not capture changes or
save subsequent typing. **Save a copy** (F6) explicitly creates another
note instead. A lost or malformed acknowledgement without a reported
revision is different: don't guess an ID or blindly repeat the save.
