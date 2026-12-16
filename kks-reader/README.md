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
- Clipboard and rewrite defaults use macOS `pbpaste` and Claude Code.
  Configure other providers using the options above.
- The player adapter speaks mpv IPC. A hard process kill can leave
  scratch files in the temporary directory.
