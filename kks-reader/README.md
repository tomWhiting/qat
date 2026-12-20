# kks-reader

Listen to a document with local Kokoro speech and follow the original or
the spoken text. Press `t` to switch views, `i` to toggle word emphasis,
and `w` to save. Scroll at your own pace and press `f` to follow again.

From the repository root, `just listen` sends one clipboard snapshot to
Haiku for rewriting. Use `just listen read FILE` for local reading.
For the Mac desktop app, see [KKS Dictate](#kks-dictate-for-mac).

## Run

The Mac app includes the current terminal reader. To use it from your shell,
add its helpers to your path or link just the reader into a directory on
your path. For example, if you use `~/.local/bin` and have no existing link,

```sh
mkdir -p "$HOME/.local/bin"
ln -s "$HOME/Applications/KKS Dictate.app/Contents/Helpers/kks-reader" "$HOME/.local/bin/kks-reader"
```

For a standalone installation, run `cargo install --offline --locked --path .`
from `kks-reader/`. Local playback needs `koko`, `mpv` and
`~/.kokoro/models/{kokoro-v1.0-timestamped.onnx,voices-v1.0.bin}`.

```sh
kks-reader      # clipboard, once -> Haiku full rewrite -> Kokoro -> mpv
kks-reader --mode summary        # the same with a summary (also key-points, untagged)
kks-reader --consent no          # clipboard read as written, nothing leaves the machine
kks-reader read FILE             # a file as written, entirely local
cat FILE | kks-reader read -     # standard input as written
kks-reader read FILE --mode full # a file through the rewrite
kks-reader read FILE --session DIR   # w saves there
kks-reader open DIR              # reopen: no model, no synthesis, kept audio through mpv
kks-reader legacy FILE.json      # a kept kks-live recording (needs its .wav)
kks-reader help
```

Nothing is asked and nothing is printed before the reader opens. The first
frame is the original document. The first sentence plays as soon as Kokoro
has made it, while later ones are still being made.

Rewriting is the one step that leaves the machine: the whole document goes
to `claude -p --model haiku` at once, as `kks-live` does. `--mode direct`
(the default for `read`) and `--consent no` send nothing.

## Look back at a saved message

Press Tab while anything is being read, or press the `›` at the left edge.
A list of saved messages slides out and playback carries on. `▶` marks the
one being read and the message before it is selected.

| In the list or a message | Does |
|---|---|
| `j` `k`, arrows, wheel, PgUp PgDn, `g` `G` | move |
| Enter, or a press on a line | read that message |
| `o` | answer it in a new Rex pane |
| `q`, or a press on the title | back one step, then close |
| Tab, or a press on the reading | give the keys back to the reading |
| a press on the divider | put the panel away |

From 100 columns the list or message sits beside the reading. The wheel
scrolls whichever one is under the pointer. In a narrower terminal the panel
covers the reading and Tab switches between them. Both keep their place. The
scrub bar stays full width and keeps working, and Space, `[`, `]`, `h`, `l`
and the other playback keys work from either side. Below 24 columns or 7
rows there is no panel.

`o` opens Recent on that message, ready for step 2 below. The microphone is
off until you press `m` there. The reading keeps playing, so pause it with
Space before you dictate or the microphone will hear it. Outside Rex, the
reader shows the command to run in another terminal.

The edge answers a press, not a hover. Terminals only report hovering by
sending every mouse movement, and the reader leaves that off. The list is
read again each time it takes the keys. It holds messages that were saved,
so a bare clipboard reading is missing until something saves it.

## Reply to a message

Press `o` on a message in the reader, as above. To start from the shell
instead, open your saved messages from the repository root in Rex.

```sh
kks-reader recent --side --messages
```

Or press `h` in Recent. The list includes the Markdown files already saved
by **Read Clipboard Aloud (KKS)** under
`<workspace>/notes/daily/YYYY-MM-DD/transcripts/` when the reader runs
under `<workspace>/projects/`. Set `KKS_DAILY_DIR` to specify the daily
notes root for any installation. Use `p` in the list to save the current
clipboard text as a separate private Markdown file in
`$XDG_STATE_HOME/kks-reader/messages` (default `~/.local/state/kks-reader/messages`).
Only explicit saves read the clipboard here. Each copy has its own identity.

1. Browse by wheel or arrows. Press `s` to reverse the date order and
   Enter to open a message. To open a particular file directly, add
   its path after `--messages`. Messages must be UTF-8, at most 1 MiB.
2. Click a paragraph or drag across the words you want to answer.
   `n` and `N` select the next and previous Markdown blocks.
3. Press `m` to dictate, then `m` to stop. Space replays the take.
   Press `w` to keep the reply. If text is incomplete, wait for recognition
   or use `W` to keep the audio with an incomplete-text marker.
   `x` returns without keeping. Unkept audio ages out as usual.
4. Repeat for other passages. Press `v` to review the combined Markdown
   draft in source order. `y` copies that draft for editing or pasting.
   Nothing sends it. `q` backs out one view.

Each kept reply is a Recent session. Its `link.json` includes the exact
quote, start and exclusive end byte offsets, and the KKS document fingerprint.
The source file stays untouched. A changed file cannot accept a reply to the
previous version. The draft includes only matching versions. Earlier clips
remain accessible through `recent --list` and `open DIR`. Clipboard commands
default to `pbpaste` and `pbcopy` and accept `KKS_CLIPBOARD_CMD` and
`KKS_COPY_CMD` overrides.

## KKS Dictate for Mac

Editing the app? The [desktop code map](desktop/README.md) points to the
settings, panels, key bindings and dictation pipeline.

Open `~/Applications/KKS Dictate.app`. The menu bar icon is
a mic when idle, a red waveform when recording and an ellipsis during
transitions. Opening the menu starts no recording. The field access line
sits immediately above **Floating draft**. Under **Field access needed**,
request access for this copy and allow KKS Dictate in macOS
Accessibility settings. If it already appears enabled, choose **Show this
build in Finder**, remove the stale entry from Accessibility and drag
this copy into the list. Reopen the menu to check **Field access granted**.
**Check current field** reports the available insertion method without
starting a take. The first dictation requests microphone permission. After
granting it, return to your field and start again.

**Settings…** has a searchable sidebar.

- **Mic & service** picks the input device and This Mac or Rocket Fish. The selection persists across launches. The model
  list comes from the selected listener. **Apply** changes transcription
  for everyone using that listener. Wait for the live name to change before
  starting. Refresh reads the current state without requesting a switch.
- **Indicator** chooses text cursor or pointer, size and a meter-only view.
- **Mic menu** starts **Stream to field · no AI**, **Clean as I speak**
  or **Floating draft · no AI** in one selection. Under **Presets**, choose
  **Insert in field at stop** for a single field insertion, or choose a
  saved preset. **Default for Start and Dictate** remembers the next mode.
  **Turn off AI edits for this take** stops further transformations and
  keeps the current draft. Speech recognition continues.
- **Keyboard shortcuts… → Dictation → Recording** lets you bind Start,
  Stop, Pause, Resume and Stop and insert independently. **Draft and
  insertion** includes Insert draft when ready. Press Stop once to finish
  a floating draft for review, or Stop and insert once with the destination
  focused. The latter waits for final speech and any edits. Separate keys
  start unassigned. The original Dictate and Pause toggles remain under
  **Combined shortcuts**. Each row shows when the action is available.
  To use one key for Start and Stop, record it on both rows. The same
  works for Pause and Resume. If the key already belongs to a combined
  action, confirm **Move shortcut** once to free it. The prompt names
  every overlapping binding. Cancel keeps all the original shortcuts.
  An unavailable saved shortcut still shows its keys. Search by context
  (for example, "Paused") to see when a binding works. Use distinct first
  keys for actions in the same context to avoid chord waits.
- **Dictation → Combined shortcuts → Start / Pause / Resume** uses one
  shortcut. Tap once to start, then tap to pause or resume. While recording
  or paused, tap twice within 340 ms to stop and insert once the text is
  ready. A single tap in those states waits for the double-tap interval.
  In a finished floating draft, tap once to insert. This binding starts
  unassigned and needs its own first stroke.
- **Pause / Resume · Dictation or Reader** controls the open dictation
  first. Otherwise it pauses or resumes active Reader playback if the key
  is free. A shortcut already in use when idle keeps priority.
- **Shortcuts** searches actions, presets and key labels across all five
  categories. Click Record once. Start with a
  modified key or function key, then type up to three more strokes.
  Wait 1.4 seconds to finish or press Escape to cancel. A shared prefix
  shows its choices by the cursor. Waiting runs the shorter binding if
  there is one. For example, assign ⌃⌥D to Dictate and ⌃⌥D then C to
  Start without cleanup or additions. Clear or reset a shortcut on its row.
  Keep as draft is active only during a take.
- **Dictation → New preset** creates a named configuration. Choose Field
  for unprocessed text, streamed or inserted when you stop. Choose Floating
  draft to build a sequence. **Add step** offers the library and your own
  instructions at each stage. Choose the output and timing on each row.
  Reorder within a stage, turn steps off independently, or add guidance
  specific to this preset. The editing model is optional. Field skips the
  sequence and switching back to Floating draft restores it.
- **Copy steps from** starts an independent sequence from the current
  defaults or a saved arrangement. Existing linked shortcuts keep following
  their source until you choose **Edit a copy**. Changes to a shared prompt
  still apply on the next take.
- **Reader → New preset** pairs a selection or clipboard with a reading
  prompt. Record a shortcut on any preset or under **Shortcuts**. You can
  also run it from **mic menu → Presets** without assigning keys. The
  **Default for Start and Dictate** picker also offers the built-in modes.
- **Quick finish** is on by default for a repeated Dictate or profile trigger.
  For example, record ⌥; twice. Use both strokes to start. While recording,
  press once to finish or twice within 480 ms to finish and insert once the
  draft is ready. Place the cursor first. Changing destination or editing
  disarms the pending insertion. A direct field take already inserts as it
  goes. Other profile shortcuts can be repeated in full to finish. A single
  shortcut on that key takes precedence. Binding Stop or Stop and insert
  disables the repeated preset finish gesture.
  The shortcut hint shows the next keys. Esc cancels a pending sequence.
- **Reader** sets the speech engine, voice or blend, speed and wording for the next
  read. As written reads the original. Choosing a transformation sends the
  selection or document to Claude. Reader keeps the original in place.
- **Workspace** controls clipboard history for this session, the minimum
  number of characters to remember, app exclusions and Liminal widgets.

### If a shortcut stops responding

In Console, filter on process **Dictate** and category **Shortcuts**.
For the last ten minutes in Terminal, use

```sh
/usr/bin/log show --last 10m --style compact --predicate 'process == "Dictate" AND subsystem == "au.ablative.kks.dictate" AND category == "Shortcuts"'
```

**Press** means KKS received a registered shortcut. **Dispatch** identifies
the action or preset type selected. A dispatch alone cannot confirm that
playback or insertion succeeded. **Recovered missing release** means the
key was up when KKS checked. The log omits key names, preset names and text.

### Transformations

In **Settings → Transformations**, choose Haiku, Sonnet, Opus or enter a
model ID. Adaptive thinking and the thinking token limit each default to
inheriting the launch environment. Set either explicitly if the model supports
it. Settings apply to the next transformation. In a floating draft, choose
**… → Model for this dictation** for a one-off override without changing
Reader or other drafts.

Choose an operation and **Edit**,
**Duplicate** it as a starting point, or choose **New**. Set where it
appears with **Dictation**, **Reader** or **Both**. For example, duplicate
[Explain](desktop/Transformations/explain.md), name it “Brief a colleague”
and ask for the decision, its reason and one example. Add “Assume the
reader already knows the project” as optional guidance.

**System prompt** defines what the operation does. The app adds instructions
shared by all operations to preserve meaning, figures and attribution and
to treat source material as data. For Dictation it also preserves voice
and corrections. For Reader it makes structure and notation clear by ear.
The operation goes into Claude’s `--system-prompt`. Guidance goes on
standard input with the source and context. Floating drafts return Markdown.
Reader and Field preview return passages linked to numbered source blocks.
Open **Effective system prompt** to compare what each destination sends.
Both Claude paths use `--safe-mode` and an empty `--setting-sources`.

**Add from…** copies another compatible operation’s prompt and guidance into
the editor. You can then edit the combination as one job. For separate passes,
arrange the operations in a floating draft. **Save Markdown…** and **Import…**
share editable operations without a transcript, attachments or history.
Import opens a draft for review. Save to make it available. The bundled
[examples](desktop/Transformations) use the same format.

### Dictating into a floating draft

Choose **Settings → Dictation → Floating draft**. This is the default
for a new installation. A saved Field or panel position still applies.
Reader starts on the left and Dictation on the right. Words grow up from
the controls at the bottom. Use **Settings → Appearance**, choose Reader
or Dictation, then **Position** to change sides. Choose the same edge for
both to share one sidebar. With both available, use the book or waveform
button to switch between them. The active take keeps receiving speech.

Drag the grip halfway down the inner edge to resize. Double-click to
reset the width or right-click for docking options. The **×** at the
bottom hides just that sidebar. Use **⌃⌥B** to bring Reader back and
**⌃⌥⇧D** for Dictation. To finish a take use Dictate or Save to history.

**Bottom right** keeps a shorter backdrop that grows with the words.
It meets the bottom and right edges of the usable display. Hover at the top to
reveal the grip. Drag the centre to set a minimum height, double-click to
fit the text again, drag either side to move, or secondary-click to dock.
The draft fades over at most 24 points at the exposed top or bottom.
At full height the backing reaches both edges of the usable display.
Choose **Rewrite** or **Add**, then **Appearance & settings…** while speaking.
This jumps to **Settings → Appearance** with Dictation selected. Pause
before changing the microphone or transcription service.

#### Appearance

Choose **Reader** or **Dictation**. Changes apply to open overlays. Each
side remembers its values for each look. **Match both** copies the visible
choice and its values to the other side. **Reset** restores the current
preset on the selected side. Existing blur and tint preferences carry over
to Frost. The shared text defaults to 16 pt Palatino. Code stays monospaced.

- **Frost** spreads detail evenly.
- **Bokeh** gives points of light a circular shape. **Bloom** changes their emphasis.
- **Liquid** bends the image towards the interior. **Bend** adjusts refraction.
- **Veil** follows lines of text and controls, leaving the gaps clearer.

**Defocus** sets the optical radius in points. **Feather** sets how far
the effect fades along an exposed edge. **Strength** mixes in the effect.
**Tint** adds darkness independently. The built-in preview uses a generated
scene and needs no access to your desktop.

For adjustable Defocus, Bloom and Bend on the overlays, turn on
**Settings → Appearance → Live desktop optics**. Check for **Live optics
active** beside the selected overlay. **Preview only** means the full
effect is shown on the sample. Without a live stream, the desktop uses
macOS material with fixed softness, including clear glass for Liquid on
macOS 26. Feather, Strength and Tint still work.

Enabling Live desktop optics
requests Screen Recording access. The setting persists and applies to both
overlays. The app filters the area behind each visible overlay locally.
It excludes its own windows and the pointer, requests no audio for the
effect and does not save or send the frames. The filter keeps the last
input in memory during capture so you can tune a still background without
restarting the stream.

The app falls back to Mac materials during a resize, when a panel spans
displays or when a stream is unavailable. Reduce Transparency leaves just
the tint. Turn off Live desktop optics to stop both streams.

| While | Dictate (⌃⌥D) | Pause (⌃⌥P) |
| --- | --- | --- |
| Idle | Start | Pause or resume active Reader playback |
| Speaking | Finish | Stop capture and finish this segment |
| Paused | Finish the take | Continue in the same take |
| Finishing transcription or edits | Request one insertion here when ready | Cancel the request and hold the draft |
| Reviewing | Insert the combined document at the current cursor | Hold or resume the countdown |

Use **⌃⌥⇧D** (Show / Hide Dictation) or the mic menu to put the overlay
away while speaking and bring it back. This leaves the microphone, editing
and countdown alone. Set shortcuts or chords in **Settings → Shortcuts**.
The transcript grows upward until it fills the available height. Further
speech scrolls above the controls. Drag a sheet’s inside edge to set its width.
In **Settings → Reader** and **Settings → Dictation**, choose All desktops,
This desktop or Hide on outside click separately. Hiding leaves speech
and recording running.

After processing,
a ring counts down from five seconds by default. Click in the destination
and press Dictate. The view menu (Text or Combined) offers the original,
transcript, individual results and separate copy commands. Choosing a **New version** result selects it for insertion.
Other views default to the combined document. Toggle **Insert only this
view** to change that choice. Nothing presses
Return. At zero, the draft goes to history. Choose **Insert and keep** in
**Settings → Floating draft** to also insert at the countdown’s original
destination. A change of focus or intervening typing or clicks can hold
the draft for manual insertion instead.
Esc saves without inserting. A rejected insertion keeps the panel open.
Check terminal input before retrying because a terminal can accept just
part of a write.

Place the cursor **before** pressing Dictate. An early insertion request
waits for the current recording and its edits to finish. It stays bound
to that destination. Clicking or typing elsewhere invalidates the request.
Editing the draft or pressing Pause cancels it. A fresh explicit Insert
replaces the earlier destination. An open options popover alone only holds
automatic insertion. If field access fails, look for the reason by the
cursor and in the draft. While waiting for edits,
choose **Stop processing and insert current draft** in the menu bar to use
the last committed text immediately. Streaming previews stay out of insertion.

After an interruption or incomplete reply, automatic insertion stops.
Press Dictate again to insert the draft as it stands, or copy it.
**… → Retry processing** retries unfinished transformations on the current
draft. In a completed multi-part response, valid parts are kept if another
is missing. Failed additions wait for retry while independent versions can
still finish. A missing rewrite blocks stages that depend on it.

Edit while speaking, or pause for a longer change. When recognition revises
already edited words, check Original for any differences. Select words in
the transcript, choose the pencil, type a direction or record it with the small mic,
then apply. Recording a direction pauses the main take. Finish the direction
with the mic again or Dictate. Resume the take with Pause. Use **…** for
Markdown source or preview, undo, redo, reading and saving.

Click once in the formatted text to edit the underlying Markdown, or drag
to select. Typing in a sentence protects it from automatic cleanup. If a
reply is already on the way, the editor keeps your change and continues on
the next passage. An earlier edit moves the pending passage with the text.
Choose **Original** to inspect the recognition or **Transcript** to edit
the working copy. Click an added section to edit it independently. Use
**…** to return to formatted Markdown. Copying the whole preview keeps its
Markdown syntax.

Open **Transform** to choose instructions for the draft. The two quick
switches independently suspend rewrites and additions. Finished edits stay
in the transcript. Suspended additions are omitted from Combined.

1. **As I speak** combines editing instructions in one model request for
   each passage. Try Clean with a custom style or translation. Live editing
   waits for eight substantive words or three at a pause. Shorter fragments
   can finish at stop. Filler alone stays out of the editing request.
   The model receives surrounding context and can reconsider up to two
   earlier sentences by default. Manual edits and paragraphs already handed
   to the next stage stay outside that overlap.
2. **Paragraphs** follows the cleaned text. Choose a group size from 1 to
   50. Blank lines, paragraph separators and sustained pauses divide groups.
   Finish processes the last short group. Add Structure and Key points to
   the same group to request a rewrite and a separate addition together.
3. **Sections** splits on Markdown headings starting with one to six
   hashes and a space outside fenced code. The next heading closes the
   preceding section. Finish closes the last one.
4. **Whole document** runs at finish. **New version** generates a separate
   result from the processed transcript. Up to two versions run concurrently.
   Choose one in the text menu to copy or insert it.

Only configured stages run. **Transform** replaces the target passage.
**Prepend** and **Append** collect additional text above or below the
transcript, keeping each operation available separately. Instructions with
the same target share one request, except for independent new versions.
While stopped, configure the stages and choose **Run**.

Each request is a new conversation. It names the operation and carries
its guidance, the surrounding text, your attachments and your own
corrections. A Transform added while you speak joins its stage where
that stage has reached. Text the stage already released stays as it is.
For a single rewrite, a recognised refusal leaves the words in place
and the stage moves on. In a combined reply KKS checks each part, keeps
the usable results and holds insertion for review if a part is missing
or declined. Use **Retry** for the incomplete work. Refusal detection
uses wording and can miss a bad edit. Original and earlier versions
remain available in Recent Dictations.

In **Recent Dictations**, select a revision and choose **Transform…**.
The editor opens a separate copy of the selected text without its previous
attachments. For example, choose **Whole document → New
version → Project requirements** and **Run**. The saved source stays intact.

If recognition changes across a manual edit and the join is uncertain,
the draft keeps the edit. Check **Original** for alternative wording.
Processing can still finish. The app waits for an explicit insert.
Editing during a document rewrite discards the pending reply. Retry on
the edited draft. The light behind the words marks the passage being
edited. Single-output previews update at most once every 150 ms.
Reduce Motion and multi-part replies wait for the completed result.

Use the active row’s pencil to change the current draft. Choose **Use for
new dictations** to save the operations, order, placement and timing.
In **Settings → Floating draft → Saved arrangements**, name these defaults
and choose **Save**. Choose **Use for new drafts** to switch back to that
arrangement. Arrangements refer to library operations. Updating one affects
future drafts. Previous revisions retain the prompts used to produce them.
Words and attachments stay with their dictation. **Dictate a reply to selection** starts with the selected
passage attached and no automatic operations.
Automatic operations start off. Enabling them sends relevant text and
attached context to Claude. The app retains local revision history.

Each clipboard attachment gets its own number and preview. Use the paperclip
to inspect or remove attachments. Attach clipboard text,
paths copied as text, a file chosen by name or dropped on the draft, or
passages from previous reads and dictations. Use up to 12 references and
128 KiB of UTF-8 text in total. The saved snapshot is independent of later
file changes. Removing an attachment excludes it from future reference lists.
In Reader, use the action menu on a selection or clear the selection to use
the full text. A selection without usable text stops the action.
Ask, explain, check for conflicts, draft a reply or supply your own
instruction. Attach other sources before applying. The answer stays
open for review. Dictate a reply to selection starts a new dictation
with the selected source attached and rewrites off.

For **Field** mode, follow these steps.

1. Place the caret or select the words to replace. Press **Control–Option–D**
   by default, or choose **Dictate** in the mic menu. Wait for **Listening**.
2. **Stream into field** is on by default. At an insertion point in a
   supported editor, words appear as Voicecore produces drafts. They may
   change as you speak. A field can act on interim text, for instance by
   starting a search. Turn streaming off in the mic menu to wait for Stop.
3. Press the shortcut again to finish. In editable fields the final wording replaces only
   the changed ending. Nothing presses Return. **Escape** keeps a draft
   and withdraws the provisional words if they are still intact at the
   original field and caret. During finishing, Escape keeps the latest
   available draft without waiting for more words.

The chip wraps status messages. The latest alert remains in the mic menu
until the next take. During speech it shows the latest words and nine recent microphone peaks on a
decibel scale. Ordinary live insertion has no heading. The chip follows the
caret, tries the adjacent character if the app cannot locate an empty
range, then falls back to the pointer. Mouse mode always follows the pointer.
Neither mode redirects insertion. Moving the caret, changing focus or editing
the drafted words stops further field updates once detected. Text already in
the field can remain. Copy the full draft from the mic menu if needed.

**At stop** means a single final insertion. This covers selected text,
including formatted selections, and writable editors without the range
access needed to check and revise drafts.

In Rex and other apps without a writable selection, KKS uses the app’s
**Edit → Paste**. Each paste borrows the clipboard for half a second.
KKS restores the previous contents unless you copied something newer.
A protected or oversized clipboard, unavailable Paste action or changed
destination can stop insertion. The draft remains in **Recent dictations**.

- **Insert** from a draft or History pastes the whole text once, including
  Markdown line breaks and tabs. Use a prompt that handles multiline paste
  safely. The receiving terminal decides how to interpret pasted lines.
- **Field** pastes complete words shared by two successive drafts and the
  remaining words on Pause or Stop. While one paste is in flight the newest
  draft supersedes any unsent words. With streaming off, the whole field
  insertion waits for Stop. Field turns line breaks and control characters
  into spaces. KKS sends no Return or Backspace.

Finish with the shortcut because mouse clicks disarm this path. Avoid
changing panes or typing while dictating. A terminal can move the cursor
without exposing a focus change. Use this only at a text prompt. Escape
cannot withdraw earlier pastes. If recognition changes earlier words, KKS
looks for matching words on either side of the cut. It leaves earlier
wording in place. **Typing paused** means the match is ambiguous. Capture
continues and typing can resume when the wording settles. **Draft only**
means no more words will be typed into this field during this take. **Recent
dictations** holds the corrected text. To keep streaming into editable
fields while typing only final text in terminals, enable **Wait for Stop**
under Dictation.

**Draft only** means no insertion. Choose **Copy last dictation** and
paste it yourself. This also works without Accessibility access. **Copy when
insertion unavailable** opts into replacing the clipboard if there was
no writable target at the outset. The preference persists across launches.
The chip then says **Clipboard**.
Changing apps disarms that copy. Neither an insertion failure nor a
change of field triggers a paste elsewhere.

**Recent dictations** searches original text, versions, instructions and
references. Filter by time, source or transformation. Select a version
or Original, then open it for editing, resume speaking, branch, restore,
read, copy Markdown or insert. Details shows instructions and references.
An interrupted recording may have several recognitions. Check the earlier
draft and last update before assuming words are gone.

Foreground sessions are checkpointed on this Mac under
`$XDG_STATE_HOME/kks-reader/dictations` (default
`~/.local/state/kks-reader/dictations`). If an edit reached disk ahead
of its named revision, History reopens it as **Recovered draft** with
the previous revision still available. A crash can still lose changes
since the last checkpoint. Text, reference snapshots and versions stay until deletion
by default. Set a number of days in Settings → History for expiry.
Deleting a session also removes its recovery audio. It does not delete
separately saved Reader items, clipboard copies or Claude's session files.

Foreground audio recovery defaults to 15 minutes after the last write.
Set 0 to disable it for new recordings, or choose 1–60 minutes. The
history **…** menu can keep an individual recording until deletion, remove
it or retry on the currently selected service. An expired file is removed
on the next launch if the app was closed. Recovery is limited to an hour
of mono audio per take. Retrying creates a new version. Words at the
boundaries of long recordings can differ. The mic is never opened by retry.

A fresh installation uses the local Voicecore realtime listener on port 47444.
**Transcription service → Rocket Fish** selects the GPU for subsequent
takes. The choice stays in macOS preferences when replacing the app under
the same bundle identifier. Dictate connects directly through the private SSH
forward on 127.0.0.1 port 47443. The Mac Voicecore listener can be offline.
The tunnel must point to the trusted Rocket Fish listener. If it goes
down, select **This Mac** to use the local service again. There is no
automatic switch. Recent still uses the Mac relay for remote sessions
unless you set `KKS_VOICE_TUNNEL_PORT` to a trusted local forward.
If Voicecore has no free slot or refuses a private session, Dictate retries
on the selected service up to five times, replaying the buffered audio
for that item. If admission still fails, the message identifies the service.
For “Missing or ambiguous selected transcript” it replays the current
item once on the same service. If the listener reports an audio overrun,
KKS replays the current item once using the buffered samples on the same
service. It requests text alone during recovery. Measurements for that item
may be missing. The next item uses the selected channels again. Catch-up
is paced at up to four times real time. Shorter drafts wait until they
catch up or the item settles. If recovery fails, the draft remains available.
To recover missing words from retained audio use **Recent Dictations → … →
Retry transcription**. This creates a separate revision.

**Edit replacements** opens the same vocabulary as
Recent. Changes apply to the next take. Audio goes to the selected listener.
Listening starts with the first audio block. A silent input warning clears
when signal returns. A stopped stream ends the take.

Build on macOS 14 or later with Swift 6.2 or newer and the same prerequisites as
Recent. Run `sh desktop/build.sh` from `kks-reader`. The app and its helpers
use a [pinned signing certificate](desktop/README.md#local-signing). See
[offline speech files](desktop/README.md#offline-speech-files) before the first build.
The first switch from ad hoc signing may require granting access once
more. Keep the same certificate and bundle identifier across rebuilds.
Copy any wanted drafts before quitting and reopening after an update.
[Chip timing and live field checks](../docs/research/dictate.md) cover
generated speech and a separate AppKit editor. Microphone capture,
shortcuts, permission prompts, individual third-party editors and
caret tracking across displays await live use.

### Speech detection and tuning

Settings has separate pages for voice input, writing, reading and display,
and general preferences. Search by topic (such as VAD, Rocket Fish or
contrast) and press Return to open the first matching page. Mic & service
selects the input and listener. Voicecore controls signal subscriptions.
History holds retention and background limits.

Open **Settings → Speech detection**. WebRTC Quality is the default.
**Both** runs WebRTC and Silero on the same microphone samples.
**Either hears it** accepts a frame if either detector flags it. **Both
agree** requires both, which can reject more noise and lose soft speech.
The two meters show independent decisions. Teal means speech. The orange
line is the WebRTC level threshold or Silero's current probability threshold.

1. Choose **Meter only** while idle. It stays local and restarts as you
   tune. **Check room noise** samples four seconds. Stay quiet for that
   interval. The advice uses the time each detector flagged speech.
2. Stop the meter and choose **Test with words**. This sends one stream
   to the selected listener on This Mac or Rocket Fish. The tester shows
   raw drafts and corrections before vocabulary changes or rewriting.
   The six-second chart aligns input peaks, detector readings and returned
   word intervals. ≈ marks estimated timing. Scrub back after stopping.
   Compare a familiar sentence spoken normally and softly. **Stop test**
   requests the final words. A failed final leaves the last draft visible.
3. A test lasts up to one minute. The word test uses no saved voice
   references and creates no app history entry. Leaving the page, closing
   Settings or starting dictation clears the preview and stops the test.
   Changing tuning ends a word test. During dictation the meter follows
   the active detector. Changes apply on the next start.

- WebRTC offers four modes, noise margin and two controls for how quickly
  the background estimate adapts.
- Silero v5.1 and ONNX Runtime ship inside the signed app. Old automatic
  paths migrate without resetting tuning. Under **Thresholds and model
  files**, choose trusted files outside build folders or select **Use
  bundled files** to clear overrides. Adjust the
  onset and release probabilities and hold time. Release must be lower.
- Muting keeps the sample clock intact. It replaces excluded microphone
  samples with silence in the outgoing copy. The default lead-in of 160 ms
  delays transmission to preserve starts. The tail keeps 300 ms. Recovery
  and timeline audio remain original. Disable muting for timing cues alone.
- **Service only** leaves detection to the listener. The local detectors
  apply to microphone input on either route. Mac playback uses the listener.
  Cleanup defaults to 800 ms for a pause and 1,800 ms for a paragraph.

### Voicecore controls

Under **Settings → Mic & service**, select This Mac or Rocket Fish. Refresh to
see the live words model, runtime, last reported reader availability and
session use. **Model catalogue** searches the listener’s published files
by name, family and reader ID. It shows file sizes and any matching readers.
Only configured transcription IDs in the listener’s model list are selectable.
Custom IDs without a catalogue entry still appear in the model picker.
Choose **Select**, then **Apply** to change the shared listener while idle.
Discovery is a snapshot and reserves no session.

If the listener advertises downloads, choose **Download** on an absent
model or **Verify** for files already present. Watch verification through
**Installed**. A complete byte count can still fail. Only one job can run
per host. Hiding the catalogue stops local polling. Reopen to check the
server. Installing a model leaves the active recogniser alone. Some files
have no configured reader.

**Listener performance** shows shared timing samples, including first draft,
draft gaps, commit, queue time and reader work. These clocks can overlap.
First draft starts at the first append and ends at the server send.
KKS sends 40 ms audio packets and still requires 100 ms for a commit.
A skipped or failed supplementary reading appears in **Voice timeline →
Signals** with its reader and time range. Dictation continues.

Open **Settings → Voicecore** while idle. The first visit discovers signals
automatically. **Discover signals** refreshes the list. A failed refresh
retries twice and preserves the last result from that listener.
This negotiates a private session without opening a recording device,
sending voice references or appending samples. Each take discovers again.
New installations request available channels. Existing choices stay in place.
Choose individual channels, **Text only**, **Text & timing** or **All available**.
**Save selection** remembers a separate choice per transcription service.
**Apply to take** also updates the active microphone or Mac playback
subscription. Check **Receiving** for the last acknowledged set. If a change
is refused, the previous set remains active. Some channels can be selected
and still produce no observations. An older listener may only support
the compatible startup selection. Text always stays on. Anonymous tracks
are requested by default. To restore them after choosing fewer channels,
use **Settings → Speakers → Detect anonymous voices**. You can label a
voice in this item without a reference. For automatic matching across
future Mac takes use **Name & remember** with the speaker’s agreement.

**Service readers** changes computation for everyone using the listener.
Finish capture first, then confirm the individual switch. Check the returned
reader flag. A busy service can refuse and a timed-out change can still
finish later. Fixed listeners have no switch controls. Client delivery choices
do not enable or disable shared readers.

Under **Settings → Reader → Speech engine**, keep **Local Kokoro** (default)
or choose **Voicecore Mouth**. Enter the local Mouth port and choose
**Discover voices** to see the published models, runtime and styles.
Choose a voice, leave the style empty for the service default or type a
same-model blend such as `af_aoede.8+af_heart.2`. The first voice selects
the model. Speed applies to both engines. Play a new reading to hear changes.
Replay can use audio already in memory.

Mouth receives the spoken text even in **As written** mode. It uses IPv4
loopback and requires a separate, trusted forward for remote speech.
The suggested port 8098 is on the machine running Mouth. Enter the Mac end
of the forward when they differ. The transcription tunnel does not carry
speech synthesis. No automatic route change or retry follows a failed say.
The desktop helper uses the native Voicecore client and passes each complete
sentence to the existing playback queue with its word marks.

When authentication is configured, supply the appropriate raw bearer in
the launching process environment. `KKS_VOICE_TOKEN` is for local realtime
transcription, `KKS_VOICE_TUNNEL_TOKEN` for a direct transcription forward
and `KKS_MOUTH_TOKEN` for Mouth. The optional `KKS_MOUTH_PORT` supplies the
initial port. Trusted management routes remain separate from the realtime
credentials. Downloads and listener timings use the transcription key.
For independently keyed downloads on a keyless listener, set
`KKS_VOICE_DOWNLOAD_TOKEN` or `KKS_VOICE_TUNNEL_DOWNLOAD_TOKEN` on the
corresponding route. No tokens belong in style fields or voice reference files.

Operators can publish a curated list of replacement speech models for a
specific forwarded port. Set `KKS_MOUTH_PROFILES_47445` (substitute the
actual port) to a JSON array of declarations from that host. Each object
contains `styles` and a full `voice` Kokoro configuration, including the
default admission style, verified files and admission bounds. After
**Discover voices**, **Replace shared speech model** requires confirmation
because it replaces every resident model for everyone on that port. For a
one-off voice change choose a style instead.

### Voice timeline

Choose **Transcribe microphone in background** for the mic or **Transcribe
Mac playback** for what the Mac plays. Only one source runs
at a time. Background takes never type into a field. Mac audio needs
Screen & System Audio Recording access and may exclude protected audio.
It receives audio from other apps, including external players. Use only
with permission. The shortcuts for these actions start unassigned.

Open **Voice timeline** from the mic menu. **Last 30s** follows the live
edge. Drag either end of the selection or use the arrows for tenths of a
second. Select up to two minutes. **Copy live draft** takes the provisional
words. Background text settles in 30-second sections or when stopped.
Use **Copy** for settled text, the waveform button for the original sound,
or **Read aloud** for a new reading. Ordinary field dictation keeps text
and timing without a replayable recording.

**Words**, **Speakers**, **Signals** and **Timing** show what the listener
returned. In **Speakers**, choose a numbered voice and **Name & remember…**.
**Name only** labels this item. Leave it blank to remove the label. Anonymous
numbers can restart in another item. When at least two seconds of uncontested
audio are available, **Name & remember** can save a 2–3 second sample with
the speaker’s permission. **Remember clip** also accepts a manual selection
in background audio. Up to four named clips can be saved locally.
**Settings → Speakers** lets you forget a voice or import
a list in the format described below. Rocket Fish receives no reference clips.
**Cleaned** is an optional listener text suggestion. App rewrites can work
independently of speaker matching. Emotion labels are estimates. The
face button removes them for that take. An inconclusive reading has no
accepted label. Provisional speaker assignments can change on a later
window. Concurrent sound labels can share the same time. Earlier copies remain unchanged.
If an optional measurement fails, the worker can retry that section with
fewer channels on the same listener.

Background sound stays in memory for the selected window (15 minutes by
default, adjustable from 1 to 60). Capture stops on sleep or after one
hour. The timeline holds up to two rolling sessions among 12 takes.
**Open in Reader** makes a separate temporary copy of the chosen clip.
**Keep** or saving a note there saves its sound, words and timing in the
workspace library. Clearing voice history leaves these copies alone.

The worker pipe between `desktop/Worker.swift` and `recent/src/desktop.rs`
is private. Reader and dictation share the bounded message reader in
`desktop/EventPipe.swift`. An editor can expose its selection through macOS Accessibility
and leave capture, shortcuts and streaming insertion to Dictate. An editor
that owns provisional text, Finish and Cancel can use Voicecore realtime
directly. Use one writer per draft.

### Reading contrast and live rewrites

**Settings → Appearance** has separate Reader and Dictation text colours,
accents, shadows, glow and edge softness. In Reader set the current word
colour, underline, background and fill independently. **High contrast**
gives the word white lettering on a dark backing. **Reset text** restores
the selected overlay’s defaults. Exact timing follows words in Spoken.
A linked paraphrase can illuminate several passages in Original.

During rewriting, Reader shows incoming words below the document. Complete
sentences acquire links and enter the speech queue. Only complete rows are
available for replay. In Dictation the working text appears in place or in a
short caption while editing another view. Unconfirmed previews stay out of
the insertion payload.

### Desktop workspace

**⌃⌥B** shows or hides Reader without stopping speech. It slides in from
the left by default. Use **…** then the dock icon or **Settings → Reader** to
choose the left edge, right edge or a floating panel. The sheet uses
the available display height. Resize its width by dragging the inner grip.
The **×** hides Reader. **…** reveals history, source, keep, remove, input, comments and docking.

Highlight a paragraph in your current app and press **⌃⌥R**. Reader opens
beside it and reads it aloud. KKS asks Accessibility for selected text or
the text at the selected range. If those fail, it tries the foreground
app’s enabled **Edit → Copy** command. This replaces the clipboard just
like a normal copy. It accepts a fresh plain text result only while focus
remains on that target. Secure fields, excluded apps and protected copies
are ineligible for the fallback. No keystrokes go to the terminal.

If a terminal program owns its selection and the host has no enabled Copy
command, use the program’s own copy action, then **⌃⌥⇧R** or **Read clipboard**.
This works with clipboard history off. A shortcut conflict appears in
the mic menu. Reassign it under **Settings → Shortcuts**.

Use the picker beside **Original / Spoken** to change how this item sounds.
**As written** uses the selected speech engine directly. **Rewrite**, **Abridged** and
**Spoken key points** are among the available Claude operations. During a reading,
changing the mode restarts the same passage with the new wording. While
idle choose a mode and press Play. The choice also updates **Settings → Reader** for future documents.
**Manage reading prompts…** opens Transformations for custom prompts.
Original renders Markdown headings, emphasis, quotes, lists, links,
code and pipe tables with a separator row. Source text, speech references
and annotations retain the original Markdown offsets. The copy button
uses the source. Documents over 256 KiB open as plain text. Tables are
limited to 16 columns and 1,024 cells, with consistent row widths.
Code fences use local syntax colours. Up to eight Mermaid fences can render
as native flowcharts and basic sequence diagrams. Unsupported syntax stays
as code. No browser, external script or diagram service is involved.

**Settings → Transformations** lists the operations for Reader and
the **Field operation** picker. Existing Reader system overrides keep
their full instructions until restored. **Field cleanup · full override**
remains available for the original Field cleanup. With a full override,
include the link format yourself. Numbered `<b>` blocks arrive inside
`<source_text>`. Each returned passage cites the blocks it draws on.

- `<p from="2">Reworded text.</p>` cites one block.
- `<p from="2 5">Combined finding.</p>` links two separate blocks.
- `<p from="2"/>` reuses one block without asking Claude to repeat it.

Old `<s id="2">` and `<s refs="2 5">` responses still work. Missing blocks
are never automatically read. Valid edits apply to the next generation.
The system prompt must be nonempty and fit in 32 KiB, the task and
additions together in 16 KiB. **Restore** resets a bundled operation. A blank model uses `KKS_REWRITE_MODEL` or Haiku.
**As written** bypasses Claude.

**Preview Claude rewrites in Field mode** is off by default. Select
**Only at stop** to send the final transcript or **As I speak** to send
drafts too. Neither option includes background history or Mac audio.
In Field mode the usual transcript goes to the destination and the
separate preview has a **Copy rewrite** button. A Field preview closes at the
next take or 15 minutes after finishing. Rewriting accepts up to
64 KiB of source.

The preview waits for a pause or up to ten seconds of continuous changes,
with at least six seconds between draft submissions. Final text can run
immediately. Only the new suffix is sent when the preceding text still
matches at a word boundary. A correction to earlier text clears the old
rewrite and rebuilds the links. At finish Claude sees the whole take
to reconcile corrections across pauses. If one request already covered
that exact text, its result is reused.

**Both** puts the original above the streaming transcript. In **Abridged**
and **Key points**, the teal line and highlight show the sources of the
current sentence. If a point uses two passages, both light up and the gap
stays clear. Each key point starts on a separate line.

Press Play again to replay the open reading from memory without another
rewrite or synthesis. If the rewrite stream breaks after producing audio,
the remaining audio plays and stays available. **Partial reading** means
completion was unconfirmed. Stop cancels any unfinished generation and
retains just the audio already made.

If the audio helper exits, Play can rebuild audio locally from the
displayed spoken sentences and their original source links. This recovery
does not call Claude. The backup is limited to 16,384 sentences and 4 MiB
of encoded script. A new item, mode or different selected passage starts
a new reading. Both caches end when you leave the item or quit, even if
you kept the original.

Click a word in **Spoken** or in an **As written** reading to listen from
there. In a rewrite, click **Original** to hear the most specific sentence
citing that passage. If several are equally specific, the first plays.
An omitted passage has no audio. A click while paused resumes playback.

In **Abridged** and **Key points**, Option-click a sentence in **Spoken**
to open **Both** at its first cited passage without seeking. You can also
drag to select transcript text and inspect its sources after playback.
Use the crosshair (**Follow speech**) to return to the current sentence.
Claude chooses the references. Missing or unknown IDs leave no matching
highlight for those IDs.

**Rewrite** keeps a running teal line beside cited blocks. Switch
**Original / Spoken / Both** during playback without seeking. Spoken shows
the words sent to Kokoro. A faint glow tracks the passage. Only a precisely
timed word changes colour, and Original only accents a word on an exact match. Use Original to attach notes. Both Read clipboard and the
view switch can be rebound in Settings. Local speech is the default.
Select a shorter passage in Original to play just those words. The slider covers audio generated
so far. Scroll to look elsewhere, then click the crosshair to follow again.
For Markdown that changes in speech, a highlight may cover a whole source row.

**⌃⌥W** hides the visible panels or restores them together. The first
workspace opens History and Reader. For floating panels drag a title,
resize an edge, or use the split rectangle to dock in a corner. The × hides one panel. Reopen it
from **Context & widgets** or **Show Reader**. Hiding Reader lets speech continue. Use the
mic menu to pause or stop it. **Settings → Shortcuts** changes both shortcuts.
Panels float independently across Spaces so the gaps remain usable.
Clicking a search or comment field takes keyboard input.

- **History** shows the latest 200 saved KKS message previews alongside
  recent and kept items. Open an entry to read its text. Use the copy icon
  for all or a selection. The clock opens History directly from Reader.
  Search covers previews, loaded text, sources, comments and tags.
- **Remember new copies** opts in for this launch. It samples the general
  pasteboard every 650 ms and can miss quick changes. It skips text marked
  concealed, transient or auto-generated. The `excludedClipboardApps`
  defaults array holds bundle IDs to skip when frontmost. That is a
  heuristic. Pause it before copying sensitive material. No history is
  collected while closed. **Add last dictation** imports one draft.
- **Keep documents I read aloud in History** is on by default. Starting
  playback saves the original document locally, even when listening to
  one passage. This does not archive the generated audio or rewrite.
  Turn it off under **Settings → Reader** for temporary reading. Unplayed
  copies, protected clipboard items, excluded app captures and voice
  clips still require an explicit keep or annotation.
- **Keep** saves a snapshot. Select words and click the speech bubble to
  comment or add a `#tag`. Press Return to save, or **Link to…** to save
  the note with a second item. Open both sources in History first. Saving
  a link keeps both snapshots. Click a note to select the exact words,
  ↗ to follow a link, or ↙ to return to the passage that linked here.
  Removing the target preserves the comment on the other item.
  If an automatic save is in progress, notes and removals wait their turn.
  Quit waits up to five seconds for pending changes. If a write fails
  during quit or needs longer, the app stays open.
- **Take screenshot…** and **Record screen region…** hide the panels and
  use the system region selector. Screen Recording access may be required.
  Successful captures are kept as PNG or MOV. Video is limited to two
  minutes. The command requests no microphone. Use the trash button to
  remove a kept item and its local media. Source Markdown is untouched.

The context store runs inside Dictate. Temporary text ages out after
30 minutes, 100 entries or 8 MiB, whichever comes first. **Clear recent
context** drops it immediately. Kept text and annotations live in
`$XDG_STATE_HOME/kks-reader/workspace/library.json` (default under
`~/.local/state`). The 32 MiB index limit excludes media stored alongside
it. Items accept up to 1 MiB of text. Speech takes up to 64 KiB per read
and 128 MiB of generated audio. Passage anchors use up to 8,192 UTF-16
units and include the exact quote.

### Liminal panels

Choose **Context & widgets → Liminal services** and click Refresh to
list services. **Edit widgets…** opens `~/.config/kks-reader/widgets.json`
(respects `XDG_CONFIG_HOME`). Add up to 12 entries, save, then **Reload
widgets**. Replace the illustrative subject with a trusted read operation.

```json
[{"title":"Departures","subject":"example.departures","input":{"limit":5}}]
```

Each refresh makes one call to the local exchange on 127.0.0.1 port 7900.
The configured input is the entire payload. Choose read-only operations
carefully, since the service determines side effects. The panel shows
the first 64 KiB of formatted JSON, rejects replies over 512 KiB and
discards the view on dismissal. There is no background refresh. The
build requires Go 1.27 and the local Liminal Go SDK at the path in
[`desktop/liminal/go.mod`](desktop/liminal/go.mod).

## Recent voice

From the repository root, open a side pane alongside your work in Rex.

```sh
kks-reader recent --side
```

Leave out `--side` to use the current terminal. Give it a document now
with `recent --side notes.md` or copy a file path and press `l` later.
The file stays untouched. The mic starts off.

Press `m` to listen and `m` again to stop. Click a timed word to
seek to its start, even on a wrapped line. Drag the track or
use `[` and `]` to move five seconds at a time. Use `k` and `j` for one second.
Space plays from the cursor or pauses. At the live edge it replays the
last ten seconds. Stop the mic first to keep the speaker out of the input.

To keep a thought, mark its start with `a`, move to its end and press
`b`. Space at the end replays the selection. Press `w` to keep it with
the linked document. A missing or replaced file, an expired range or a
gap between takes requires a fresh link or selection. `x` clears marks.
`f` returns to the live edge. `?` shows keys.

Unkept audio and words age out in memory even with the mic off. The
window is 15 minutes. `--minutes` takes 1 through 60. Marks never extend
it. Escape leaves the history alone. With audio present press `q` twice
to exit. Closing the pane or interrupting the process loses unkept history.

Voicecore captures all voices in range. Only enable it with everyone's
agreement. Speaker estimates never filter the recording.

### Dictation and signals

Local uses the Voicecore realtime listener at `127.0.0.1:47444`. It opens
only after `m`. Press `m` again to cancel a pending connection. A new draft
replaces the previous one in place. Stop to let the decoder finish the tail.
On interruption, the mic stops and the last draft stays in rolling history.
With the mic off, `y` copies the marked passage or the take at the cursor.
Use `W` on a linked selection to keep an incomplete result. Late words
never change saved clips. An entire item carries the transcript. A cut
through one includes only measured words wholly inside the selection.

| Before capture | Effect |
|---|---|
| `Tab` | Switch between Local and Offline, or return from Remote to Local. |
| `R` | Choose Remote explicitly, or return to Local. The Mac listener relays speech to the configured second service. |
| `KKS_DICTATION` | Set the starting choice to `local`, `offline` or `remote`. `KKS_VOICE_PORT` selects a different loopback port. |

Offline uses native Whisper in five-second windows with estimated word
boundaries. Its model defaults to `~/.models/whisper/ggml-base.en.bin`.
`--model FILE` selects Offline. `KKS_EARS_MODEL` selects Offline unless
`KKS_DICTATION` is also set. If that model fails, capture continues as audio
only. A realtime failure never switches services automatically.

Press `i` to inspect signals and `n` or `N` for details. The overview shows
recent observations with their time ranges in seconds from the item's
start. Voice activity, pitch, energy, pace, rhythm, sound, turns, speaker
estimates and mood depend on the selected reader. Press `e` to dismiss
emotion estimates for the item. Press `i` again to return. Signals stay in
memory. Kept sessions contain audio, text and word timings.

To narrow the request, set `KKS_VOICE_CHANNELS` to a comma-separated list,
for example `words,activity,prosody`. Text is always requested. The default
asks for all standard tester channels, dropping anonymous tracks if
unconfigured. If a reader is missing, Recent requests the optional
channels individually to keep the rest working. The inspector lists
unavailable channels. You can also request `values` and `combinations`
on listeners configured for them.
Each item lasts at most three minutes or half the rolling window, whichever
is shorter. The mic continues into the next item while the first finishes.
Voice tracks and anonymous speaker numbers are local to an item.

Named matching is optional and local only. Set `KKS_CONSENTED_VOICES` to
a file listing one to four speakers who have agreed to this use. Each
line contains a distinct name, a tab and a path to a 2–3 second mono
16 kHz PCM16 WAV, relative to that file or absolute. This authorises
uploading those references to the local listener for each item. Matching
requires server support. An uncertain match can remain unnamed.

For realtime wording corrections put one `pattern => replacement` per line
in `~/.config/kks-reader/replacements` (or under `XDG_CONFIG_HOME`).
`KKS_REPLACEMENTS` overrides the path. Press `r` to reload and reapply the
rules to retained drafts. Whole items preserve changed original wording
in `link.json`. A partial clip uses the original timed words.

```sh
kks-reader recent --list notes.md
kks-reader open DIR
```

Use a directory printed by the first command. Omit the file to list all
clips, including ones whose target has moved. Each clip is a KKS session
in `$XDG_STATE_HOME/kks-reader/recent` (default `~/.local/state/kks-reader/recent`).
Its link records a canonical path, device and inode, plus the selected
sample interval. The link identifies a file, not a version of its contents.
Editing the file in place keeps the link. Replacing it may change the inode.

### Building the side pane

The companion uses the adjacent Voicecore checkout in
`projects/voice/voicecore` and its pinned nightly. Build from this directory.

```sh
cargo install --locked --path . -j1
(cd recent && cargo install --locked --path . --bin kks-recent -j1)
```

The launcher looks for `kks-recent` beside itself, then inside the Mac app
in `~/Applications`, then on `PATH`. `KKS_RECENT_CMD` overrides discovery.

The pane uses `qat_terminal::Control::poll_many` to wait for input,
resize and recognition together. Only the transcript scrolls inside the
`qat_view` screen region. The header, selection and track stay fixed.
Clicks use `Line::hit` on the last displayed text so new words cannot
move the target of a click already in flight.

## Choosing the parts

Every part is an option or an environment variable. Defaults in brackets.

| Part | Option | Variable |
|---|---|---|
| Clipboard | `--clipboard-cmd` | `KKS_CLIPBOARD_CMD` (pbpaste) |
| Rewrite command | `--rewrite-cmd` | `KKS_REWRITE_CMD` (claude) |
| Rewrite model | `--rewrite-model` | `KKS_REWRITE_MODEL` (haiku) |
| Recorded reply instead of a model | `--deltas FILE.jsonl` | |
| Speech adapter | `--engine koko\|exec` | `KKS_SPEECH` (koko) |
| koko program, model directory | `--koko-cmd`, `--koko-home` | `KKS_KOKO_CMD`, `KKS_KOKO_HOME` (koko, ~/.kokoro) |
| Voice, speed | `--voice`, `--speed` | `KKS_VOICE`, `KKS_SPEED` (af_aoede.6+af_heart.2+ff_siwis.2, 1.3) |
| Any speech program | `--engine exec --speech-cmd P` | `KKS_SPEECH=exec KKS_SPEECH_CMD=P` |
| Player | `--player mpv`, `--mpv-cmd` | `KKS_PLAYER`, `KKS_MPV_CMD` (mpv) |
| Extra mpv arguments | | `KKS_MPV_ARGS`, e.g. `--ao=null` or `--audio-device=…` |

Adapter contracts, exactly:

- **koko**: one run per sentence, `koko --model HOME/models/kokoro-v1.0-timestamped.onnx
  --data HOME/models/voices-v1.0.bin --style V --speed S --mono --timestamps
  text -o DIR/speech.wav -- SENTENCE`. Reads `DIR/speech.wav` (mono 32-bit
  float, 44-byte header) and `DIR/speech.tsv` (`word`, `start_sec`,
  `end_sec`). Markdown marks (`` ` `` `*` `_` `#` `|` `~`) are blanked first.
  A line with nothing to pronounce makes no run.
- **exec**: one run per sentence, `P OUT.wav`, sentence on standard input.
  `P` writes `OUT.wav` and `OUT.tsv` in the same two formats and exits 0. No
  Kokoro model is looked for.
- **mpv**: started as `P --no-config --idle=yes --no-video --no-terminal
  --keep-open=yes --keep-open-pause=no --gapless-audio=yes --pause=yes
  --demuxer=lavf --demuxer-lavf-format=wav
  --input-ipc-client=fd://0 [KKS_MPV_ARGS]`. Its standard input is a socket
  carrying mpv's JSON commands: `loadfile`, `playlist-play-index`, `seek`,
  `set_property pause`, `get_property` of `playlist-pos`, `time-pos`,
  `eof-reached`, `seeking`, `idle-active`, `path`, and `quit`. Each sentence
  is a 16-bit WAV. Specifying the format prevents the player from guessing
  from the samples. An `end-file` error stops playback with a message.
  Another player must speak that interface. There is no second player
  adapter and no clock other than the player's.
- **rewrite**: `P -p --model M --output-format stream-json
  --include-partial-messages …`. Reader, Field preview and the floating
  editor pass `--safe-mode --setting-sources ""` with tools disabled.
  The empty string is a separate argument. The task and source travel
  on standard input, with text deltas as
  `kks-live` reads them. A successful live rewrite ends with a
  `result` record with subtype `success`. The reader reports interrupted
  streams even if the process exited successfully. It reads the reply
  while writing the prompt so the two pipes cannot block each other.

## Keys

| Key | Does |
|---|---|
| Space, `p` | pause or resume |
| `i` | toggle individual word emphasis while keeping the section marked |
| `t` | switch between the original and the spoken text |
| `f` | follow the voice again |
| `j` `k`, ↓ ↑, wheel | scroll (wheel: three rows) |
| PgDn PgUp, `b` | one page |
| `g` `G` | top, bottom |
| `h` `l`, ← → | previous, next sentence |
| `r` · `a` | replay this sentence · start again |
| `[` `]` | back, forward five seconds |
| click | the bar, or a word that has been spoken, to jump there |
| `n` | next rendition |
| `w` | save the current session |
| Tab, press the left edge | [saved messages](#look-back-at-a-saved-message) |
| `?` · `q` | help · quit |

Scroll to hold your place. Each spoken rendition remembers its own place
while you resize, switch views with `t` or visit another rendition with
`n`. Press `f` to follow the voice again in the current view. Switching
views leaves playback alone. When a highlighted word wraps, all visible
parts of the word light up.

Quitting stops the sound first, then kills any running koko or rewrite,
joins the worker and removes the private audio files, whether playing,
paused or still generating.

## Save and reopen

The first `w` creates a private session folder under
`$XDG_STATE_HOME/kks-reader` or `~/.local/state/kks-reader`. Further saves
update that folder. Choose a different destination with `--session DIR`.
The directory contains the original source, rendition data, timing,
playback position and available audio. Saves made while generation is
in progress are marked incomplete. Open a trusted saved directory with
`just listen open DIR` from the repository root. Manual scroll positions
last for the current session. Reopening follows the saved playback position.

## Checks

Run `just check-listener` at the repository root for the Rust suite.
The playback tests require mpv. For native checks with the installed
Kokoro model, from this directory run

```sh
cargo build --release --locked
python3 -IB tests/owner_pty.py --exe target/release/kks-reader
python3 -IB tests/held_pty.py
python3 -IB tests/native_pty.py run
python3 -IB tests/native.py pcm
python3 -IB tests/native.py long
```

The owner test needs no model or player: it uses the offline stand-ins
in `tests/stubs2`. It checks that Ctrl-Z leaves mouse reports off in the
shell and resume turns them on again, that every key, wheel and click
reaches its command, and that the terminal is restored after a renderer
kill or Ctrl-C. A build whose terminal profile does not turn mouse
reports off fails it.
The `frames` case checks five completed movements, including two wheel
reports, against five paints with playback stopped. It checks the return
to the original top after scrolling between fixed controls.

The held-place test saves two renditions with synthetic speech, opens
them in a foreground terminal and checks the first visible word across
an 80-to-60-column resize and a round trip through the other rendition.
It also checks that `f` returns to the paused word. It needs mpv only.

The native tests use a disposable foreground terminal. The player
uses null output or writes a PCM file. The long case streams generated
Markdown with a stand-in rewrite command and accelerates playback.
The tests supply synthetic clipboard content. No model account is needed.

## Layout

| File | Holds |
|---|---|
| `src/native.rs` | `Kokoro`, `ExecSpeech`, the mpv `Queue`, job cancellation |
| `src/main.rs`, `src/tui.rs` | command line and choices · the terminal host, its `Host` profile and key table (binary only) |
| `src/history.rs`, `src/messages.rs` | the saved message panel (binary only) · finding and reading saved messages, shared with Recent |
| `src/document.rs` | original bytes, blocks, `Segmenter`, the Markdown subset |
| `src/transform.rs` | `Direct` (sentences, table rows), `Model`, prompts, `produce` |
| `src/protocol.rs`, `src/sentence.rs` | tag contract and parser · sentence buffer |
| `src/speech.rs`, `src/clock.rs` | the two traits, WAV, and the doubles used by checks |
| `src/rendition.rs`, `src/reader.rs` | script, references, timing · state and commands |
| `src/render.rs` | layout and painting through qat-view |
| `src/store.rs`, `src/source.rs` | sessions, legacy import · file, stdin, clipboard |
| `src/adapters.rs` | `claude -p`. Read the reply while the prompt is being written |
| `src/check.rs` | comparison with `expected.json` |

The library forbids unsafe code. The binary has one unsafe
block: the call to `qat_terminal::Terminal::run`, made before any thread or
child process exists. The `Host` profile declares the alternate screen,
hidden cursor and SGR mouse reports, so the terminal owner switches all of
them off on exit and suspend and on again on resume. Keys are decoded by
`qat_terminal::input::Decoder`. Partial reports keep the next playback
deadline. The reader uses `qat_view::viewport` for position lookup and
keeps follow mode, table cells and speech timing here.

[Display](src/render/cache.rs) shares the active layout across scrolling,
clicks and paints. The TUI retains up to 8 MiB of vector capacity for one
layout. A width, rendition or view change discards it. Speech additions
refresh the affected tail and word changes refresh affected groups. Cold
layout still walks the active document and can exceed that budget temporarily.
The [direct row path](../crates/qat-view/src/screen.rs) keeps audio controls
fixed. The host switches to streaming for oversized frames.
The frame budget is 48 KiB so two texts fit side by side in a large window.

The panel lends its rows to the painter as `Reader::side`, which `RowSink`
puts before each body row. An open message is a second `Reader` without
audio. It is laid out when you act on the reader, never on a playback tick.

The clipboard is read before entry. koko, mpv and the
rewrite start inside the renderer.

## Limits

- The spoken view uses the actual player position and Kokoro timestamps.
  A rewrite links to source sections. Exact words can differ, so the
  original can lack a matching word even when its section is known.
- Each sentence starts a synthesis process. A slow provider can cause
  gaps. A failed or interrupted response can leave a partial recording.
- The reader holds the document, renditions, timing and PCM in memory.
  Saving also needs disk space. Session directories contain readable
  text and audio. Keep them private.
- Each key press lays out the open saved message again. Near the 1 MiB
  limit that can make scrolling slow.
- Clipboard and rewrite defaults use macOS `pbpaste` and Claude Code.
  Configure other providers using the options above.
- The player adapter speaks mpv IPC. A hard process kill can leave
  scratch files in the temporary directory.
