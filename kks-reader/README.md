# kks-reader

Listen to a document with local Kokoro speech and follow the original or
the spoken text. Press `t` to switch views, `i` to toggle word emphasis,
and `w` to save. Scroll at your own pace and press `f` to follow again.

From the repository root, `just listen` sends one clipboard snapshot to
Haiku for rewriting. Use `just listen read FILE` for local reading.
For a standalone build, run the commands below from `kks-reader/`.

## Run

The binary is `target/release/kks-reader` (`cargo build --offline -j1 --release`
from this directory, builds only into `./target`). It needs `koko`, `mpv` and
`~/.kokoro/models/{kokoro-v1.0-timestamped.onnx,voices-v1.0.bin}`.

```sh
./target/release/kks-reader      # clipboard, once -> Haiku full rewrite -> Kokoro -> mpv
./target/release/kks-reader --mode summary        # the same with a summary (also key-points, untagged)
./target/release/kks-reader --consent no          # clipboard read as written, nothing leaves the machine
./target/release/kks-reader read FILE             # a file as written, entirely local
cat FILE | ./target/release/kks-reader read -     # standard input as written
./target/release/kks-reader read FILE --mode full # a file through the rewrite
./target/release/kks-reader read FILE --session DIR   # w saves there
./target/release/kks-reader open DIR              # reopen: no model, no synthesis, kept audio through mpv
./target/release/kks-reader legacy FILE.json      # a kept kks-live recording (needs its .wav)
./target/release/kks-reader help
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
kks-reader/target/release/kks-reader recent --side --messages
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

Open `target/KKS Dictate.app` from this directory. The mic icon in the
menu bar is the app. Opening it starts no recording. Under **Field access
needed**, request access for this copy and allow KKS Dictate in macOS
Accessibility settings. If it already appears enabled, choose **Show this
build in Finder**, remove the stale entry from Accessibility and drag
this copy into the list. Reopen the menu to check **Field access granted**.
**Check current field** reports the available insertion method without
starting a take. The first dictation requests microphone permission. After
granting it, return to your field and start again.

**Settings…** opens a single scrolling page. The sidebar jumps to a section.

- **Dictation** picks the input device, background history length and
  the Mac or Rocket Fish for this session. The model
  list comes from the selected listener. **Apply** changes transcription
  for everyone using that listener. Wait for the live name to change before
  starting. Refresh reads the current state without requesting a switch.
- **Indicator** chooses text cursor or pointer, size and a meter-only view.
- **Shortcuts** filters by action name. Click a key label or Record for
  a single shortcut. For a chord, click Chord, press a modified key or
  function key, then the second key. For example, assign ⌃⌥K then R to Reader
  and ⌃⌥K then H to History. During use, allow at most 1.4 seconds between
  strokes. Escape cancels a pending chord. A single action cannot share a
  chord prefix. A refused change leaves the old binding intact. Clear or
  reset a shortcut with the buttons on its row. Keep as draft is active
  only during a take.
- **Reader** sets the Kokoro voice or blend, speed and wording for the next
  read. Local reads the original. The three Claude choices send the
  selected passage or document to Claude for a spoken rewrite, an abridged
  version or key points. Reader keeps the original in place.
- **Workspace** controls clipboard history for this session, the minimum
  number of characters to remember, app exclusions and Liminal widgets.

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

When the focused surface has no writable selection, KKS uses the cursor.
With streaming enabled, KKS types complete words shared by two successive
drafts and the remaining suffix on Stop. With streaming off it types once
at Stop. These Unicode events go to the original foreground process.
Line breaks and control characters become spaces. No Return or Backspace
is sent. Finish with the shortcut because mouse clicks disarm this path.
Avoid changing panes or typing while dictating. A custom terminal can
ignore events or change the active cursor without a visible focus change.
Use this only at a text prompt. Earlier words cannot be withdrawn with
Escape. If a recognition correction changes words already typed, KKS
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
no writable target at the outset. The chip then says **Clipboard**.
Changing apps disarms that copy. Neither an insertion failure nor a
change of field triggers a paste elsewhere.

**Recent dictations** opens a floating panel. Pick an earlier take and
click **Copy** for the whole text or select a passage to copy just that
part. **Copy original** is available for corrected takes. The app keeps
up to 12 recent texts in memory for 15 minutes each. Quit or choose
**Forget recent dictations and voice history** to clear them. Unsaved
drafts cannot be recovered after a crash or quit.

The app starts with the local Voicecore realtime listener on port 47444.
**Transcription service → Rocket Fish** explicitly selects the GPU for subsequent
takes in this session. Dictate connects directly through the private SSH
forward on 127.0.0.1 port 47443. The Mac Voicecore listener can be offline.
The tunnel must point to the trusted Rocket Fish listener. If it goes
down, select **This Mac** to use the local service again. There is no
automatic switch. Recent still uses the Mac relay for remote sessions
unless you set `KKS_VOICE_TUNNEL_PORT` to a trusted local forward.
**Edit replacements** opens the same vocabulary as
Recent. Changes apply to the next take. Audio goes to the selected listener.
Listening starts with the first audio block. A silent input warning clears
when signal returns. A stopped stream ends the take.

Build on macOS 14 or later with Swift 6.2 or newer and the same prerequisites as
Recent. Run `sh desktop/build.sh` from `kks-reader`. The build signs the
local bundle ad hoc. A rebuild may require renewed Accessibility access.
Copy any wanted drafts before quitting and reopening after an update.
[Chip timing and live field checks](../docs/research/dictate.md) cover
generated speech and a separate AppKit editor. Microphone capture,
shortcuts, permission prompts, individual third-party editors and
caret tracking across displays await live use.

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
returned. Speaker numbers apply within one section. For optional names on
the Mac, use **Settings → Dictation → Choose consented references** with
the same list format as Recent below. Emotion labels are estimates. The
face button removes them for that take. Earlier copies remain unchanged.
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

### Desktop workspace

**⌃⌥B** shows or hides Reader without stopping speech. It slides in from
the right by default. Use the dock icon or **Settings → Reader** to
choose the left edge, right edge or a floating panel. The sheet uses
the available display height. Resize its width by dragging the edge.
**…** reveals the history, source, keep, remove and input controls.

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
**Local · As written** uses Kokoro directly. **Rewrite**, **Abridged** and
**Key points** send this passage or document to Claude. During a reading,
changing the mode restarts the same passage with the new wording. While
idle choose a mode and press Play. New documents use **Settings → Reader**.
Original renders Markdown headings, emphasis, quotes, lists, links,
code and pipe tables with a separator row. Source text, speech references
and annotations retain the original Markdown offsets. The copy button
uses the source. Documents over 256 KiB open as plain text. Tables are
limited to 16 columns and 1,024 cells, with consistent row widths.

**Both** puts the original above the streaming transcript. In **Abridged**
and **Key points**, the teal line and highlight show the sources of the
current sentence. If a point uses two passages, both light up and the gap
stays clear. Each key point starts on a separate line.

Press Play again to replay the open reading from memory without another
rewrite or synthesis. Stop cancels any unfinished generation. Replay then
covers just the audio already made. A new item, mode or different selected
passage starts a new reading. The audio cache ends when you leave the item
or quit, even if you kept the original.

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
the words sent to Kokoro, with a sentence highlight and the current word
when timed. Use Original to attach notes. Both Read clipboard and the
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
kks-reader/target/release/kks-reader recent --side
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
kks-reader/target/release/kks-reader recent --list notes.md
kks-reader/target/release/kks-reader open DIR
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
cargo build --locked --release -j1
(cd recent && cargo build --locked --release -j1)
```

The launcher looks for `kks-recent` beside itself, then in the companion's
build directory. `KKS_RECENT_CMD` overrides that location.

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
  --include-partial-messages …`, prompt on standard input, text deltas as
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
