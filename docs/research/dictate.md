# Following the insertion point

18 December 2026 · Apple silicon, macOS 26.6.2, Apple Swift 6.3.2,
-O, macOS 14 deployment target. Working tree over 129b6e2d6c98.
The desktop files were new. The original Chip.swift was saved locally
as `kks-reader/target/measure/Before.swift` before editing (SHA-256
22c54f8afcc4a8228a08d25f6a9917d4915c52bf86bd47d123c38f77cb4b09d0).

## Why the chip felt behind

One timer did two jobs. Every 160 ms it checked the other app's text
selection and moved the panel. Even a zero-cost renderer could only pick
up 6.25 pointer positions per second. A display link now samples the
pointer while following it. A stationary anchor skips placement work.
Accessibility selection notifications move the chip in text mode. A
250 ms check covers scrolling and focus changes, or 160 ms if observation
is unavailable. No display link runs while the text cursor has geometry
or after the take. A moved cursor can disarm insertion without retargeting
the pending words.

A visible three-second run moved the chip along a generated sine path on
a 120 Hz display. The app sampled 361 positions including initial placement.
After a quarter second of warmup, 332 intervals had a median of 8.33 ms,
95th percentile 8.54 ms and maximum 18.10 ms. No further samples arrived in
200 ms after stop. This measures callback spacing. Physical input latency,
frame presentation, the GPU and Accessibility latency remain unmeasured.

## Where the time went

The hidden-window driver checks final displacement, warms each case with
240 calls and measures five batches of 6,000. Same coordinates and levels,
same screen, optimized builds. Final pair ran updated then original.
Median microseconds per call follow.

| Action | Original wall | Updated wall | Original CPU | Updated CPU |
|---|---:|---:|---:|---:|
| Move by a generated offset | 53.85 | 34.94 | 31.96 | 22.49 |
| Update five bars | 2.69 | 2.47 | 2.81 | 2.59 |

The repeated-position case took 60 µs wall originally. The new early
return was at the few-nanosecond floor of the synthetic loop. It excludes
asking the system for the pointer. Peak process RSS was 61,603,840 and
56,557,568 bytes respectively in this pair. The two processes have different
window sizes. No memory win can be attributed to one change. A higher
update rate can increase total CPU even with cheaper individual calls.

One rejected change replaced five layer-backed views with five direct
CALayers and an explicit transaction per update. Median CPU rose from
2.80 to 8.94 µs per level in that pair. Retain the views. Revisit if a
visible workload shows rendering is limiting actual delivery.

Swift's [ownership modifiers](https://www.swift.org/blog/swift-5.9-released/)
let a function borrow a value for the call or consume ownership. A practical
use for this chip is more basic. Its five levels always have the same size.
[InlineArray](https://www.swift.org/blog/swift-6.2-released/) puts them
inside the chip's storage. The chip is still a reference object, and
the views still allocate. The timing trial did not isolate storage.

## Local speech

The Mac listener at 127.0.0.1 port 47444 reported distil-large-v3.5 on
CPU. The release replay injects generated PCM at the device boundary of
the desktop worker. It uses the live local connection, resampler, drafts
and commit path. It never opens a microphone. In both runs all words
matched on inspection, ignoring initial capitalization. The driver requires
four keywords and a single final. First drafts arrived at 2.491 and
2.647 seconds. In the second run the listener was ready at 46 ms, the
driver requested stop at 6.491 seconds and final text arrived at 7.184
seconds, 693 ms later. The first run timestamped the last level instead
of stop. The file is 5.53 seconds long. The timed feed includes scheduling
and processing, so elapsed time is longer than file duration.

## Rocket Fish after restart

The existing December 17 listener on the RTX 2080 Ti reported CUDA
Distil Large v3.5. The Mac relay run produced a draft at 2.484 s and
finished 542 ms after stop. The direct tunnel run produced a draft at
2.458 s and finished 529 ms after stop. Both transcribed both sentences
correctly on inspection. The direct run set the ordinary service port
to zero so that attempting to use the relay would fail before connection.
One sample per path establishes reachability, not a reliable speed ranking.

## Repeat from kks-reader

Use a logged-in Mac with the local listener available. The frame driver
briefly displays a non-interactive chip. The original comparison needs the
saved baseline above. The other runs only need the checkout.

```sh
mkdir -p target/measure
for variant in Before After; do
  source=desktop/Chip.swift
  if [ "$variant" = Before ]; then source=target/measure/Before.swift; fi
  MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O \
    -module-cache-path target/measure/modules "$source" ../research/dictation-chip.swift -o "target/measure/$variant"
done
/usr/bin/time -l target/measure/After
/usr/bin/time -l target/measure/Before
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O \
  -module-cache-path target/measure/modules desktop/Chip.swift ../research/dictation-frames.swift -o target/measure/Frames
target/measure/Frames

say -v Samantha -o target/measure/garden.wav --file-format=WAVE --data-format=LEI16@16000 \
  'The yellow bicycle is waiting by the garden gate. Please bring the blue umbrella when you walk to the station.'
export KKS_GARDEN_WAV="$PWD/target/measure/garden.wav"
cd recent
cargo test --offline --release --locked -j1 --bin kks-recent --no-run
# Use the test executable path printed above for TEST_BINARY.
env -u KKS_CONSENTED_VOICES KKS_VOICE_PORT=47444 KKS_VOICE_CHANNELS=text \
  "$TEST_BINARY" --ignored --exact desktop::replay::garden --nocapture
# Direct to the trusted Rocket Fish forward, even when the Mac listener is down.
env -u KKS_CONSENTED_VOICES KKS_VOICE_PORT=0 KKS_VOICE_TUNNEL_PORT=47443 KKS_VOICE_CHANNELS=text \
  "$TEST_BINARY" --ignored --exact desktop::replay::garden_remote --nocapture
```

## From the pipe to a text field

The desktop worker produced four drafts during playback of the phrase.
The original Swift reader delivered all four together at EOF. A second
case removed both Voicecore and the network. Two writes separated by
600 ms and a final 700 ms later still arrived within 1 ms of one another.
Replacing Foundation's 16 KiB read with a single blocking POSIX read per
iteration delivered the three events at 145, 753 and 1,461 ms in that case.
JSON lines can still cross reads or share one read.

**FieldTrial** used an isolated NSTextView. Its controls exercised a
correction across emoji and composed accents, shrinking text, a duplicate,
withdrawal, editors that retain a selection, cursor movement, an equal-length
manual edit, refusal and lost focus during a correction. Through the Mac
listener, the view received drafts at 2.57, 3.70, 4.86 and 6.02 s after
Listening, then the final at 7.01 s. The phrase changed “gate. Please” to
“gate, please” and back. Each field state matched the incoming text.

**AXTrial** used the shipping pipe reader, field adapter and revision code
with a separate AppKit process as the only permitted target. The unbundled
editor failed to acquire foreground focus and received no writes. Launching
it as a bundle worked. Rocket Fish produced drafts at 2.65, 3.81, 4.95
and 6.07 s on the worker clock. Edits and readback took 7–8 ms per draft
and 39 ms for the final in the last run. Both surrounding strings and the
final caret matched. The driver also withdrew a revised phrase and refused
a late write after moving the caret away and back, with an intervening
attempt while away.

These isolate the editing and transport paths. They do not exercise physical
keys, the actual menu app's permission grant, the mic or arbitrary editors.
Accessibility provides separate reads and writes. A simultaneous external
edit between the last check and a write is still possible. The app stops
editing on a detected mismatch. It never retries an uncertain write.

From `kks-reader/recent` after the build and fixture generation above,
run the following on a logged-in Mac. The external case briefly brings a
disposable editor forward and needs existing Accessibility access. No test
changes permissions. Use a shell with pipefail and line-buffered ripgrep.

```sh
sh ../../research/dictation-ax-build.sh
set -o pipefail
env -u KKS_CONSENTED_VOICES KKS_REPLAY_EVENTS=1 KKS_VOICE_CHANNELS=text KKS_VOICE_PORT=47444 \
  "$TEST_BINARY" --ignored --exact desktop::replay::garden --nocapture |
  rg --line-buffered '^\{"kind":' | ../target/measure/FieldTrial
env -u KKS_CONSENTED_VOICES KKS_REPLAY_EVENTS=1 KKS_VOICE_CHANNELS=text KKS_VOICE_PORT=0 \
  KKS_VOICE_TUNNEL_PORT=47443 "$TEST_BINARY" --ignored --exact desktop::replay::garden_remote --nocapture |
  rg --line-buffered '^\{"kind":' | ../target/measure/AXTrial
```

## Context workspace, 18 December 2026

Can someone read a passage, mark the exact words and find them again
without switching apps? Working tree over 129b6e2, same Mac and Swift
settings as above. From the repository root run
`sh research/context-workspace.sh`. The isolated AppKit accessory builds
the workspace sources at -O and uses release KKS, real Kokoro timings
and mpv with null audio. Its state, synthetic view images and audio
scratch are under `kks-reader/target/measure`. It uses its own defaults.

- Opening the panels from the trial's menu preserved the foreground
  process at the checkpoints. Moving the Reader frame, hiding, restoring
  and docking it recovered both positions. Restoring a set of panels
  left the dismissed reader closed.
- Select “yellow bicycle” inside a longer generated draft. The two UTF-16
  ranges were (10, 6) and (17, 7). The comment field action saved the
  exact quote and #travel. A link added through the store survived
  reload. Removing its target retained the comment. In a separate
  desktop-read pipe run, pause at 703 ms then seek to 200 ms returned
  the first word and resumed at 200 ms. The two sentences totalled 3300 ms.
- One run from workspace initialization through the call opening the
  third panel took 134 ms, including the trial's store readiness wait.
  Synchronous hide and restore of two warm panels took 3.2 ms. Neither
  timing measures a painted frame. 105 synthetic additions left the
  newest 100, each about 81,600 bytes. Sending four consecutive query
  changes took 0.83 ms on the main thread. The trial observed one row
  after 116 ms including the 65 ms debounce and a 10 ms sampling interval.
  Clearing recent items dropped the result and left both saved items.
  This single run establishes no upper bound.

Unexercised paths include active keyboard shortcuts, physical drag,
full-screen Spaces, focus during editing, third-party text selection,
real clipboard timing and exclusions, region capture, system permissions,
audible output, the link picker and live Liminal calls. For the next
desktop check, select a paragraph in a full-screen editor, trigger Read
selection, drag Reader aside, pause and verify the editor still accepts
typing at the intended selection before clicking into any text field.

## Cursor and previous takes, 18 December 2026

0.5 working tree over 129b6e2, same Mac. In the first controls run the
new cursor path held back “next” for an extra draft in “the new” → “the
next” → “the next day”. Accepting a repeated final word when the next
draft confirms its trailing boundary fixed that case. With the Swift 6
optimised build the private pasteboard returned an older take, its selected
emoji and its original wording even after inserting a newer take.
The fixture also covered forgetting, conflicting shortcuts, clearing and
restoring shortcuts, control characters and divergent revisions.

From the repository root, with a disposable AppKit editor as the only
allowed destination for the external input trial, run

```sh
sh research/dictation-ax-build.sh
(cd kks-reader/desktop && MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O -module-cache-path ../target/swift-modules HotKeys.swift Drafts.swift WorkspacePanel.swift FieldStream.swift CursorInput.swift Target.swift ../../research/dictation-controls.swift -o ../target/measure/Controls)
kks-reader/target/measure/Controls
kks-reader/target/measure/AXTrial --cursor
```

The external editor read back 0, 14 and 43 UTF-16 units, including emoji
and the final suffix. The surrounding text and insertion point matched.
This exercises the generic cursor adapter forced on a disposable native
view. It does not establish that a terminal accepts Unicode key events,
that the installed app has Accessibility access or that every change of
pane is visible through AX. No personal clipboard, speech or terminal
input was used. [Terminal field delivery](#terminal-field-delivery-20-december-2026)
replaces this fixture with a receiver that uses the physical keys.

## Corrected prefixes and settings, 18 December 2026

0.6 working tree over 129b6e2. The previous Controls command failed at
the expected continuation “ where it is” after replacing “space and”
with “speech and”. Its exact-prefix check waited for a discarded
transcription to come back. The same case now emits the continuation
once and retains the previous terminal input. Equal words around a small
revision or a unique three-word ending near the old cut can identify
where to resume. No terminal readback is available. A misleading match
can still omit or repeat words. Prefer insertion at Stop where this
matters. The editable-range branch still verifies its prior text.

The optimised controls run also exercised two shortcuts sharing a first
stroke, collision refusal, Escape cancellation and restoration after
reloading preferences. The strokes were dispatched through the handler
logic, without physical input. For the separate window check run

```sh
cd kks-reader/desktop && MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors -Onone -module-cache-path ../target/swift-modules HotKeys.swift WorkspacePanel.swift Settings.swift VoiceModels.swift Contexts.swift ClipboardPolicy.swift ShelfReader.swift Worker.swift EventPipe.swift VoiceHistory.swift ../../research/dictation-settings.swift -o ../target/measure/SettingsTrial
../target/measure/SettingsTrial
```

The fixture read eight models from the Mac listener with distil-large-v3.5
live and rendered its own window into target/measure/Settings.png. A
separate read of the tunnel returned twelve and cuda-distil-large-v3.5.
No model switch, live microphone or typing into a user terminal. The
release app built and passed deep strict code signature verification.

## Input loss and rolling speech, 18 December 2026

0.7 working tree over 129b6e2, same Mac and compiler. Could Dictate
claim to be listening without receiving a single sample? The original
worker did. It now waits for actual frames, warns after three seconds
of zeros and exits on a four-second gap. The Swift side also watches
the worker. Cancelling an unfinished take could leave the listener
occupied. A subsequent field, local rolling and rotation run all failed
on a disposable listener even after backoff. Explicitly clearing the
pending audio on cancellation let the next take start. These are two
reproduced failure modes. The original live incident remains unattributed.

Use the generated garden fixture above, a separate local listener on
47449 and the trusted GPU tunnel. In `kks-reader/recent` run

```sh
cargo test --release --offline --locked -j1 --bin kks-recent --no-run
# Set TEST_BINARY to the test executable printed by Cargo.
env -u KKS_CONSENTED_VOICES -u KKS_VOICE_CHANNELS KKS_VOICE_PORT=47449 \
  KKS_VOICE_TUNNEL_PORT=47443 KKS_REPLAY_EVENTS=1 "$TEST_BINARY" \
  --ignored --test-threads=1 --nocapture desktop::replay
```

Debug and release each passed edges, field, garden, garden_remote and
rotation. Release took 68.55 s. The 25 input cases include device refusal,
absence of frames, unplug, silence and recovery, early stop and cancellation.
Every opened synthetic device dropped once. Six repetitions crossed a
30-second item boundary with 530,574 samples and 120 timed words. First
draft took 2.45–2.47 s. Stop to final on the single rolling phrase took
710 ms locally and 780 ms through the tunnel, with 1.17 s for rotation.
These are individual observations. A repeat with the normal Mac listener
and the isolated field driver received four drafts starting at 2.446 s
and the final revision at 7.159 s. No user field was touched.

Standalone pitch caused measurement failures on both listeners. The
desktop requests pitch via prosody. Forcing the failing channel exercised
same-listener recovery with text, words and activity. The isolated server
lacked tracks. Both regular routes supplied tracks. Named matching and
the accuracy of inferred signals remain unmeasured.

The Swift drivers in `research/dictation-{output,history,panel}.swift`
exercise generated Core Media buffers through the Mac model (20 words,
wrong rate rejected), sample and word clipping, expiry, gaps and clock
rollback, then offscreen trim controls and library recovery. Reader kept
the exact samples, words and timing after Keep. Opening alone wrote no
library and dismissed emotions stayed out of the saved copy. Advancing
one hour of sample positions with a 60-second window took 42–43 ms in
three optimized history replays. This measures only retention work.

Reader library tests passed 28/28. Release desktop playback used real
Kokoro and mpv with null output. Direct and three transformed modes kept
the original Markdown and emoji. Rewrites used recorded synthetic deltas.
The 0.7 bundle passed deep strict signature verification. No physical
input, live system capture, permission prompts, meeting audio, audible
playback, live rewrite provider or hour-long hardware soak was exercised.

## Terminal revisions and workspace reading, 18 December 2026

0.8 working tree over 129b6e2 on the same Mac. The old append-only
cursor stalled when “some terminal” became “some command line” with
“input” still to come. It could also jump over new speech when an old
phrase occurred again. Three of the first nine synthetic cases failed.
The cursor now remembers up to three unsent words to locate a changed
boundary. A nearby unique match lets typing continue. On ambiguity the
indicator reports the pause and the draft remains available. Matching
is heuristic. There is no terminal readback or deletion.

From the repository root use the following for the two focused drivers.

```sh
cd kks-reader/desktop
export MACOSX_DEPLOYMENT_TARGET=14.0
swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O -module-cache-path ../target/swift-modules CursorInput.swift Target.swift FieldStream.swift ../../research/dictation-continuation.swift -o ../target/measure/Continuation
swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O -module-cache-path ../target/swift-modules Chip.swift ../../research/dictation-notices.swift -o ../target/measure/Notices
cd ../target/measure
./Continuation
./Notices
```

Ten continuation cases passed including repeated words, punctuation,
Unicode and refusal of unrelated replacements. Eight generated notices
fit the screen edge, including compact mode and transitions back to the
transcript and meter. The first sandboxed AppKit workspace launch aborted.
On the logged-in desktop, `sh research/context-workspace.sh` passed with
silent mpv and Kokoro. A missing selection opened Reader with zero
clipboard lookups. Read clipboard took one snapshot, switched live views
twice on the same reading and retained both sentences. Inputs came from
disposable providers. A separate `desktop-read --mode full --deltas`
run used recorded rewrite events. Both spoken sentences had progressing
word offsets with original byte ranges 0..11 and 13..31 respectively.
No physical keystrokes, live microphone, real terminal selections or
personal clipboard data were exercised. Recheck in the terminal if a
draft still stops, distinguishing a paused alignment from loss of focus.

## Reader selection and wording, 0.9

On the same host, the original picker failed the abridged-choice case.
An intermediate build tried to equate button widths before they shared a
parent, leaving the app in its event loop. The row now divides space
equally and the trial has a 75 second timeout. An earlier run saw a
foreground change of unknown origin. The final optimised run of
`sh research/context-workspace.sh` opened the panels in 195 ms, retained
the foreground app and reported no trial activation. It rejected stale,
concealed and changed-focus copies. The selection in a Markdown document
survived four changes of wording with the original text and default
intact. A scripted rewrite command required the selected phrase and
rejected a sentinel elsewhere in the document. Local playback used
Kokoro and silent mpv.

From `kks-reader/desktop`, run the native menu check with Accessibility
access for the driver.

```sh
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors -Onone -module-cache-path ../target/swift-modules FieldStream.swift Target.swift ClipboardPolicy.swift Selection.swift CursorInput.swift ../../research/reader-copy.swift -o ../target/measure/CopyTrial
../target/measure/CopyTrial
```

The child's Edit → Copy action delivered the generated selection to a
private pasteboard. No live Claude call or selection inside an active
terminal program was exercised. A program that withholds its selection
and exposes no Copy action still requires manual copy. A concurrent
unrelated clipboard write cannot be attributed to a specific producer.

## Reader sheet, Markdown and source references, 0.10

On the same checkout the 0.9 display failed the new heading and table
case. The optimised `sh research/context-workspace.sh` run passed with
native AppKit table cells, retained source offsets for a cell after an
emoji, both sheet edges, a paired view, and hiding and showing the sheet
during one reading. The synthetic adapter splits the first XML opening
tag across two events. The cited selection gained a line and the other
paragraph stayed unmarked. The original reopened exactly once after all
four modes. Protected and opt-out fixtures stayed out of saved history.
An initial bitmap lacked a visible mark. Restoring the graphics state
around the text drawing and setting the fill colour inside each marked
line produced a visible teal bar in the paired snapshot.

In `kks-reader`, `cargo test --offline --locked -j1 --lib protocol::tests`
passed four cases including broken, unknown and split tags (24 filtered).
One live `desktop-read --mode full` with the installed Claude command,
two generated paragraphs and silent mpv emitted byte spans 0..41 and
43..76. The first playback event preceded the second sentence event.
The audio clock crossed to the second paragraph at 2,375 ms. This
exercises the helper separately from the overlay. Abridged and key
points used the test adapter. No live microphone or user selection.
`sh kks-reader/desktop/build.sh` produced 0.10 and strict signature
verification passed.

## Reading while editing, 0.10.1

18 December 2026, same Mac and checkout. A generated document removed
during automatic saving came back after reopening. A concurrent note
could also fail with a busy error. The store now queues up to 16 explicit
edits and checks them against the latest saved version before writing.
The trial waits for the quit callback, reopens from disk, then tries a
stale link and forces an atomic write failure. At the queue limit, a
rejected removal previously cancelled an accepted save. Only an admitted
removal can now cancel that save. The trial exercises the callback and
timeout cancellation. Logout and forced termination remain untested.

One 4 MiB event followed immediately by another used to be rejected.
A truncated final row looked like a clean close. Reader and dictation now
use EventPipe with independent per-row limits of 1 and 4 MiB including
the newline, and up to 16 deliveries outstanding per stream. The test
also checks ordering over a burst of 160 events.

The last emoji of an unterminated table shared its position with the
synthetic paragraph break. The renderer now maps that break to the end
of the source. A 1,026-line run of two-column dividers previously
rendered a partial table at the tail. The entire oversized table now
stays literal. This driver also covers mismatched emphasis and fences.

From the repository root, with the app build directories present, run

```sh
cd kks-reader/desktop
export MACOSX_DEPLOYMENT_TARGET=14.0
swiftc -swift-version 6 -parse-as-library -warnings-as-errors -Onone -module-cache-path ../target/swift-modules Contexts.swift ClipboardPolicy.swift ShelfReader.swift Worker.swift EventPipe.swift VoiceHistory.swift ../../research/reader-state.swift -o ../target/measure/ReaderState
../target/measure/ReaderState
swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O -module-cache-path ../target/swift-modules Worker.swift EventPipe.swift ../../research/dictation-pipe.swift -o ../target/measure/PipeTrial
../target/measure/PipeTrial
swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O -module-cache-path ../target/swift-modules ReaderMarkdown.swift ../../research/reader-markdown.swift -o ../target/measure/ReaderMarkup
../target/measure/ReaderMarkup
swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O -module-cache-path ../target/swift-modules CursorInput.swift Target.swift FieldStream.swift ../../research/dictation-continuation.swift -o ../target/measure/Continuation
../target/measure/Continuation
```

All 17 state, 6 pipe, 11 Markdown and 10 continuation cases passed.
The state cases include corrected word times, a retry with fewer signals,
invalid speaker numbers and a corrupt timestamp in an otherwise usable
clip. A separate generated event replay into a private NSTextView
delivered two drafts before the final, 1,729 ms from first to final.
The interval includes a deliberate delay. The history driver advanced
36,000 generated packets through a one-minute window.

`sh research/context-workspace.sh` passed using the local rewrite fixture,
silent playback and isolated history. A unique pasteboard rejected all
three protected types, a stale value and a focus change. The child app
menu trial above supplied the exact new selection. Apps that expose
neither a selection nor Copy still need manual copying.

In `kks-reader`, `cargo test --offline --locked -j1 --lib` passed 28/28.
The release app built and passed `codesign --verify --deep --strict`.
Voicecore reported five unused-code warnings. No microphone, live
transcription, external rewrite service or personal clipboard was used.

## Following an individual point, 0.10.2

18 December 2026, same Mac and checkout. A generated ferry and bus
example exposed two independent errors. Three sentences within one
paragraph had only one address. The workspace collected all references
as they arrived, then highlighted only sentences with a single reference.
In the three-point playback the highlighted sentence indices were 0 and
2. Sentence 1 combined the first and third paragraphs.

From `kks-reader`, `cargo test --offline --locked -j1 --lib --bin kks-reader`
passed 28 library and 3 binary cases. The new case checks UTF-8, CRLF,
separate sentences, table rows, and the unchanged block count of direct
and full reads. Smaller anchors apply only to the transient desktop
summary and key points. The text and stored document IDs stay intact.

From the root, `sh research/context-workspace.sh` uses a split XML
reference, a local rewrite fixture and silent playback. Both shortened
modes highlighted the ferry alone, ferry and bus together, then bus alone.
The middle paragraph remained clear. The driver invoked the click handler
during speech, checked the source stayed put, resumed following, and
selected all three points again after the audio finished. An intermediate
run stopped at a foreground assertion after both citation checks passed.
The final run passed both foreground checks. Physical mouse delivery
was not exercised.

Separately, the installed Claude command received three synthetic sections
(footpath, library and reservoir) through `desktop-read --mode summary`
and `desktop-read --mode key-points` with silent mpv. With only a per-sentence
tag rule both modes restated six sentences. Asking for the essential ideas
first yielded three per mode. The summary cited pairs of source offsets
16 and 85, 127 and 178, 225 and 278. Key points cited the same groups
except for the omitted grant at 178. This is one sample, with no guarantee
of compression ratio or semantic accuracy for other inputs. The reader
uses returned IDs and does not guess at uncited relationships.

## Replay and choosing where to listen

18 December 2026, desktop 0.10.3, working tree over 129b6e2. A completed
read used to close the helper. Pressing Play on the same item started a
second rewrite in the abridged trial. The desktop now keeps the current
rendition in memory under the existing 128 MiB PCM limit. The idle helper
closes mpv, drops its temporary files and waits on the input pipe. Closing
the pipe releases the reading. Reopen this decision if keeping other
renditions or replay across launches becomes a requirement.

From `kks-reader`, `cargo test --offline --locked -j1 --lib --bin kks-reader`
passed 28 library and 4 binary cases. A byte inside the é of Café initially
sought to the first word. The regression now rejects that byte and checks
the second word in both ordinary text and a pipe table row.

From the root, `sh research/context-workspace.sh` drives the AppKit views
with generated mouse events, a counting rewrite fixture, local Kokoro
and mpv with null output. In full, summary and key points, the initial
read made one request. Replaying after the end, clicking a spoken word
while paused, stopping and clicking a cited source all reused it. The
uncited paragraph stayed silent. No live provider or microphone was used.

With the packaged helper and the same fixture, Stop during generation
reported a partial reading and replayed 1,625 ms from zero with one call.
Ten repeated direct seeks after playback ended reached the word station
at UTF-8 byte 47 and 2,547 ms in the generated Markdown sample.

One desktop run saw no direct seek position after a generated click.
After instrumenting delivery, the full trial passed including focus.
The subsequent five-click trial reached station five times at byte 47
(UTF-16 index 45 in the Markdown, 41 on screen). It exited 1 because
the foreground app changed during the run. The trial never activated.
Two earlier trials trapped in harness assertions before the replay
checks, one at startup and one after the history search. The driver now
clears earlier selection markers before waiting for clipboard playback.
The original missed click remains unexplained. These are generated AppKit
events and silent playback, without physical mouse or listening evidence.

## Private admission and editable rewrites, 0.11.0

18 December 2026, macOS desktop, working tree over 2b87b90.
Voicecore can report `private admission refused` on first append after
slot admission. The public error does not distinguish the reader's
underlying startup failures. A silent probe succeeded locally and after
five retries on the remote route. That probe did not establish the
cause of the original refusal.

Run `bun research/dictation-admission.mjs` with the release helper path
as its argument. A local scripted listener refused the first append.
The previous build stopped after one attempt. The revised packaged
helper retried the same first packet, delivered 28,800 bytes to the
accepting session and emitted one segment. Six consecutive refusals
ended with an error naming This Mac. The test uses the Mac audio pipe
with generated samples, without opening a device.

Run `sh research/dictation-rewrites.sh` for the AppKit trial. A scripted
Claude command required distinct system replacements for three Reader
modes, a separate task, the selected model and an empty task for Dictation.
The trial used custom preferences in a separate bundle, a copy callback,
the source-click handler and silent playback. Replacing an already
displayed draft removed its previous text and link. When two batches
gave different meeting times, the initial final preview retained both
“Eleven. Noon.”. Reconciling the take at finish produced “Noon.” with
both original passages highlighted. The fixture controls the chosen
words and references. It tests transport and display, not model judgement.

Separately a live Haiku text-only request with generated prose corrected
ten to eleven and kept the umbrella and tickets in separate sentences.
The three UTF-8 source ranges were 0..59, 60..84 and 85..135. The
library and binary unit suites passed 28 and 5 cases. No live microphone,
user text, physical click, settings edit or audible review was exercised.

## Reusing unchanged passages in Haiku replies

18 December 2026. How much must the model repeat to preserve speech
and links? On macOS arm64 over 2b87b90 with the working 0.11.0 prompts,
Claude Code 2.1.352 reported claude-haiku-5-5. Reader release helper
SHA-256 f12d6e1290ac2d4649368aa35241fe4584f5450bc35701313fb9390e02857b4a.
Run from the checkout with a built helper and fresh output names.
These commands make 31 provider calls with invented text.

```sh
node research/reader-formats.mjs trial1
node research/reader-formats.mjs trial2 --revised
node research/reader-formats.mjs trial3 --grounded
```

Round one ran four cases using the existing prompts or replacing their
output rules. Round two repeated them with a common revised brief per
case and added a garden trial. One observation per format per case per
round, sequential, rotating the order. No cache reset or load isolation.
The CLI ran with tools, hooks and session persistence off. Keep JSON
requests, reply deltas and timings in the ignored target/measure folders.

| Rounds one and two, nine replies each | Reply bytes | Reported output tokens | Median first complete passage | Median process exit |
|---|---:|---:|---:|---:|
| Reader sentence XML | 2,668 | 5,802 | 4.19 s | 5.16 s |
| Passage XML with verbatim reuse | 2,125 | 7,413 | 4.53 s | 5.43 s |
| Bracketed sources with verbatim reuse | 1,926 | 8,068 | 5.32 s | 5.96 s |

First complete passage means the first streamed closing tag, self-closing
element or newline measured from CLI launch. No KKS decoding, synthesis,
playback or listening was timed. Output tokens are provider totals. Visible
bytes alone cannot predict them. Timing ranges overlap. Different words
and source choices also affect response length.

Both rounds of the dictation case linked the corrected meeting time to
blocks 1 and 3, leaving the intervening umbrella separate. Identical words
after expansion took 190 bytes with sentence XML, 94 with self-closing
passages and 49 with lines. In the first key-points run the stock reply
cited only the original measurements for two before-and-after comparisons.
Both alternatives included the revised measurements. With a common
brief, sentence XML also got both pairs. The revised passage XML grouped
two different tools into one highlight. A valid reference can still
cover too much or too little.

Asking what remained uncertain elicited unwarranted doubt about a paper
tally. Round three compared sentence XML and lines on two summaries.
Asking to preserve only expressed doubts removed that warning and kept the
garden's competing explanation. Both formats still missed a source for
one ferry time and exceeded the half-length aim. Revisit on longer source
material before changing defaults. Test exact reference support separately
from word count and retain explicit reuse so a truncated reply can never
silently become a request to read the remaining original aloud.

## Floating draft and passage references, 19 December 2026

Desktop 0.12.0 adopts passage XML for explicit reuse and keeps support
for older sentence prompts. The earlier comparison did not establish a
speed improvement. The driver now pins the four original baseline prompts.

Before the change the character-by-character reuse test failed. With the
new parser, 29 library and 5 binary tests passed, as did acceptance cases
sp01 through sp04 and sp07 (18 filtered). A live Haiku text-only run
with generated dictation cited the first and third blocks for the changed
meeting time. The key-points prompt cited both builds for each comparison
and kept the single-file caveat. Neither used personal text or playback.

The disposable AppKit trial in research/dictation-rewrites.sh checked
floating drafts without model use, Finish, failed insertion with recovery,
both insert choices, progressive and final-only rewrites, additional
instructions, reuse and two separate source highlights. It checked the
window could not become key, its controls fit and its borderless blur
layer was separate from the content. The release bundle passed strict
signature verification. Insertion here used a callback. Physical clicks,
a real destination in Rex, live microphone speech and visual contrast
over a user's desktop still need an interactive pass.

## Keeping a reading after an interrupted reply, 19 December 2026

A simulated CLI wrote two complete passages followed by a truncated JSON
result of exactly 6,799 bytes. The 0.12.0 release helper sent both
sentences and synthesised both, but exited 2 while playing the first.
The audio cache died with it. This reproduces the reported symptom.
The original failing event was unavailable, so its cause is unknown.

A separate longstream case held the first sentence in synthesis until
the provider finished a 512 KiB result. It timed out before the change.
A dedicated reader now drains events, forwarding up to 2 MiB of queued
text with an 8 MiB limit per JSON line. The producer is still stopped on
cancellation. The test passed along with the other seven longstream
cases, 29 library tests and five binary tests. This shows a blocked pipe
was possible. It does not establish that it caused the truncated event.

The disposable AppKit trial forced synthesis to fail immediately after
displaying one rewritten sentence. Play launched a local replay using
the exact spoken line and its source. The trial observed one rewrite,
one failed and one successful speech call, one displayed sentence and
a clock event linked to the original passage. No microphone, live model,
personal reading or audible playback was used.

Run `node research/reader-interrupted.mjs 'kks-reader/target/KKS Dictate.app/Contents/Helpers/kks-reader'`.
On the signature-verified 0.12.1 bundle, the cut and clean replies both
reached sentences zero and one twice with only one rewrite and two Koko
calls, using mpv with null output. Only the cut case reported partial
at both idle events. A cut with no speech still failed at byte 6,799.

## Editing sessions and recovery, 19 December 2026

Can a person change earlier words, keep talking and recover both versions
after an interruption? Working tree over `2b87b90`, Darwin 25.6.0 arm64,
KKS Dictate 0.13.0. The original, working version and appended text have
different jobs. A delayed rewrite must leave a newer hand edit alone.
A countdown with no action must leave a saved take and no insertion.

- `sh research/dictation-session.sh` drove the app delegate with synthetic
  speech events, an isolated store and a stand-in for the Claude CLI.
  All 22 observations passed, including editing during capture, simulated
  pause and resume, holding and expiring the clock, branching, progressive
  and whole rewrites, append, selection edits, stale replies, undo and
  redo, reopening an interrupted draft and recovering the agent session ID.
  Inspecting the rendered panel exposed a stray button title and visible
  Markdown delimiters. After correction the panel showed bold text and
  selecting the formatted text returned the Markdown to a private copy
  handler. With both panels visible, Reader filled the left edge and
  the draft grew upwards from the lower right without moving its base.
  Both used active behind-window material without a shadow. The first
  rendering stretched Rewrite across the available space and gave Reader
  a third row for three buttons. The repeat showed a compact Rewrite label
  and two rows below Reader. Panel-only images exclude the desktop, so
  the apparent strength of the blur over other apps remains unmeasured.
- `sh research/dictation-recovery.sh` kept visible and raw words across
  an interrupted preview, empty update and shortened final reply.
  `sh research/context-workspace.sh` covered Reader selections, linked
  replies and replay of a saved version. Foreground application identity
  changed during the first run. The isolated repeat passed including focus.
- In `kks-reader/recent`, `cargo test --locked --offline -j1 desktop::recovery::tests`
  covered complete sample delivery, rejecting expired and malformed audio,
  and minimum commit length on the last window. From the root,
  `bun research/dictation-admission.mjs 'kks-reader/target/KKS Dictate.app/Contents/Helpers/kks-recent'`
  exercised the release helper against a simulated private endpoint.
  Retrying generated PCM delivered 28,800 bytes on the wire.

These runs used no microphone or live transcription or rewrite service.
They do not establish hardware resume, real session continuity, focus
and insertion in another app, or durability of the newest change before
its checkpoint. Recovery audio has a separate lifetime from saved text.
See [the desktop controls](../../kks-reader/README.md) for retention and retry.

## Combined drafts and reading light, 19 December 2026

Working tree over `2b87b90`, Darwin 25.6.0 arm64, desktop 0.14.0.
Can the visible output, insertion and history agree after a revision?
Can the reader keep the eye on one word without claiming an alignment
between a paraphrase and its source?

- `sh research/dictation-session.sh`. The earlier version produced the
  expected list, then failed “default insertion includes additions”.
  The revised driver passed 35 observations. A simulated CLI checked the
  fixed system instructions and session resume. Two serial edits, one
  independent rendition, an introduction and two additions produced the
  intended document. A subsequent hand edit refreshed the three additions
  without changing the independent rendition. An in-flight reply illuminated
  a single range in the live view, left the stored document untouched and
  preserved later speech. Sentence and paragraph modes used distinct cuts.
  A saved set of operations did not carry the generated contents forward.
- `sh research/context-workspace.sh`. With generated inputs and silent
  playback, both words of the two-word selection received a foreground
  accent and neither received an underline. The continuous source light
  stayed over the selection. Abridged and key-point playback kept disjoint
  citations separate, with no claim of word alignment in the paraphrased
  source. Replay, click, focus and dismissal checks passed.
- `research/dictation-glass.swift` caught a saved manual height suppressing
  growth. The repeat grew past the saved height, then returned to it when
  content shrank. The two panels share native behind-window blur. Panel
  images omit the actual desktop, so the visual result over another app
  still needs a human check.
- Compile `research/reader-markdown.swift` and `research/markdown-style.swift`
  separately with `kks-reader/desktop/{ReaderMarkdown,Mermaid}.swift`.
  Both Swift 6 trials passed. Light and dark fixtures included code,
  tables and diagrams. `research/mermaid.swift` with Mermaid.swift rendered
  eight diagrams and rejected fourteen unsupported or malformed inputs.
  Use `-whole-module-optimization` for the case-insensitive filename pair.
  The renderer accepts up to 8 KiB per diagram, 24 flow nodes or eight
  sequence participants, and 32 edges. Layout may cross edges.

These checks exercise generated replies, controlled audio and isolated
AppKit views. They do not establish live transcription quality, long-running
provider context, cross-application insertion or performance on a large
archive. Local history can outlive a Claude session. The normal release
build uses `sh kks-reader/desktop/build.sh`.

## Editing a moving draft, 19 December 2026

Desktop 0.15.0, working tree over `2b87b90`, macOS arm64. Can a speaker
correct a sentence, add sections and keep talking while a response is in
flight? Keep the hand edit. Spend a new turn on changed recognition only
when the old turn covered different words.

- `sh research/dictation-session.sh` drives the delegate with generated
  speech events. Its simulated rewrite process logs each cleanup target
  and waits 530 ms between a preview and the result. The earlier build
  issued three cleanup requests for two sentences after two additions,
  stalled after a recognition or manual correction, and discarded a
  valid reply when text before its target moved.
- The updated driver passed 45 observations. Two cleanup requests covered
  two sentences when adding Key points and Tasks. The changed recognition
  case took three, including the superseded request. A native text view
  edit during a formatted preview kept the typed words and cleaned the
  next sentence. An edit before the target moved it. A change of cadence
  survived the outstanding response. All three took two requests each.
  The short draft's 36 pt text pane began 34 pt above the bottom even
  with 350 pt of reserved height. The controls opened during speech.
- `research/dictation-glass.swift` with WorkspacePanel.swift and Chip.swift
  caught the previous 12 pt inset. With the bottom right dock selected
  both gaps are zero against the visible screen frame. The generated
  mask measured 0, 0.50, 1 across the left fade and 0, 0.47, 1 down the
  top fade. Blur and tint adjust independently. Reduced transparency,
  keyboard focus eligibility, both Reader edges and resizing passed.
- `research/dictation-preferences.swift` with the desktop Swift sources
  except Dictate.swift reproduced the Rocket Fish selection reverting to
  local. A fresh process now reads the explicit selection, field, chip,
  clipboard fallback and exclusions from a disposable preferences suite.
  Unknown providers resolve to local. Monitoring stays off.
- `sh research/dictation-recovery.sh` passed interrupted, shorter, blank
  and replay inputs. `sh research/context-workspace.sh` passed generated
  workspace, Reader playback, selection, focus and dismissal cases.

The Swift trials use Swift 6 with `-parse-as-library`. AppKit and
cross-process preferences require a desktop session. These trials leave
actual desktop compositing, a real reinstall, live services and physical
typing with the microphone open unverified. Sentence protection uses
punctuation and line breaks and can split at abbreviations.

## Glass study, 19 December 2026

Open [the standalone study](../../research/glass-study.html) in a desktop
browser. Can the last word on each line stay legible while detail returns
smoothly beyond the words? Compare Frost, Bokeh, Liquid and Veil over the
same scene. Hold Space to remove the effects. Try the code editor and
light page before choosing a setting. Copy settings includes both sides.
Images dropped onto the page remain local and clear on reload.

On the code backdrop the first fade exposed characters behind line endings.
The revised fade extends beyond the text. Browser samples use a generated
backdrop or local image and simulate the optics. The original macOS
material has no direct conversion from opacity to these radii. See
[Native appearance](#native-appearance-19-december-2026) for desktop controls.

## Native appearance, 19 December 2026

Desktop 0.16.0 over `2b87b90`, macOS arm64. The question from the
[glass study](#glass-study-19-december-2026) was whether moving the
strength slider would ever change the focus radius. The previous
`NSVisualEffectView` path varied alpha alone. The Appearance section
now separates radius, feather, strength and tint. Mac materials remain
the default for the real desktop. Live optical processing requires a
separate choice and Screen Recording access.

- Compile `research/dictation-optics.swift` with
  `kks-reader/desktop/{Glass,LiveGlass,GlassSettings,WorkspacePanel,Chip}.swift`
  under Swift 6 with `-parse-as-library`. The isolated view rendered a
  generated landscape. Against a generated grid of lights, Frost differed
  from zero radius and the extreme Bloom and Bend values produced distinct
  pixels. Switching through three presets retained Reader's custom Bloom
  value and Dictation's independent selection. The Veil mask retained a
  line and cleared a gap. The trial checked a secondary display crop, a
  rejected two-display crop and the 480,000-pixel bound. The stream is
  configured for up to 15 frames per second with no audio or cursor.
- The same compilation with `research/dictation-glass.swift` passed edge,
  resize, tint, reduced transparency, keyboard and countdown cases.
  `sh research/dictation-session.sh` passed 45 observations.
  `sh research/context-workspace.sh` passed the Reader, replay, focus,
  annotation and workspace cases.

The tests ran without desktop sampling. The unverified case is a moving
background under a visible overlay with permission granted. Check image
alignment at both screen scales, slider response, frame cost, clearing on
access loss and stream teardown on dismissal. A changed synthetic image
establishes that the control reaches the filter. Perceptual equivalence
to the browser study remains open.

## Finishing a dictation, 19 December 2026

Desktop 0.17.0 over `2b87b90`, macOS 26.6.2 arm64. Run
`sh research/dictation-session.sh` (Swift 6, unoptimised, isolated state,
no audio, real fields or service). The fixture drives the app delegate and
uses its own process as the rewrite command. Each delayed turn sends a
preview, waits 530 ms and then writes the result. A recording destination
captures the exact string that would be inserted.

Before the change the key was ignored during both transcription settlement
and an active rewrite. A failed command followed by Dictate inserted
`rough`. With one pending request bound at key press, an early press
delivered `Refined rough` once. A press during the preview delivered the
revision with its key point. Refusal, incomplete reply after preview,
interruption, changed destination, Pause, manual editing, Escape, stopping
processing and expiry during transcription all left the destination empty.
The 15-second limit bounds an unattended write without limiting the edit.
The final trial printed 61 passing observations.

For `One. Two. Three. Four.` pending at Stop in sentence mode, four
processes took 2.49 s before the change. One turn for the untouched tail
took 0.62–0.65 s across three runs. These times include up to 50 ms of
observation delay. The last run measured 68 ms from the child starting
its final reply write through process exit and the return of the countdown
callback. This measures scheduling and UI work, not pixels on screen.
The live cadence tests still exercised one sentence and one paragraph
before stopping. Reopen batching if an instruction needs distinct outputs
per sentence. Additions retain their separate calls.

Repeat the native appearance trials above. At maximum feather a 390 pt
wide docked draft faded over 63.9 pt at 142 pt high and 117 pt at full
height. The revised mask measured 24 and 0 pt respectively. The bottom
fade was zero in both. At zero feather the Veil footer's corner alpha was
one when docked and zero when floating. Reader edge checks still passed.

`sh kks-reader/desktop/build.sh` and strict deep signature verification
passed. The release binary is optimised, unlike the fixture. Live model
latency, microphone shutdown, real Accessibility and terminal insertion,
desktop sampling, CPU and memory differences remain unmeasured. Reopen
if a real delay persists after the final reply or the backing still pulls
away from a usable display edge.

## Live optics and progressive cleanup, 19 December 2026

Desktop 0.18.0 over `2b87b90`, macOS 26.6.2 arm64. The Settings
sample applied a filter even when the panels used fixed macOS materials.
The native Bloom control had no effect and Bend changed only a corner
radius. Keep desktop sampling opt-in. Put the switch, permission and
live state before the sample. Within one crop, refilter the latest input
during adjustment. Previously a continuous drag kept postponing capture
startup by 160 ms. Bokeh now uses two disc sizes towards the exposed
edge, and the preview aligns the Liquid displacement with that edge.

Use the native appearance commands above. For the opt-in trial compile
`research/dictation-live-glass.swift` with WorkspacePanel, Glass,
LiveGlass and Chip, Swift 6, unoptimised, `-parse-as-library`. Run in
a graphical session with existing screen access. It places an opaque
generated test card under a 372 × 238 pt panel, uses process-only defaults
and checks the panel's filtered layer in memory. No desktop image files.
The event loop matters. Without it the test window remained occluded.
Comparing frame identities alone also admitted an old frame.

- The first luminance change during a drag was observed around 49 ms
  on both panels in one trial. The standard deviation of 8-bit luminance
  fell from 40.1 to 5.6 for Reader and 39.9 to 5.6 for Dictation when
  Defocus moved from 2 to 38 pt. At fixed radius Bloom changed 87,229
  pixels and Bend changed 2,327 by at least two levels on each panel.
  Turning live optics off cleared the layer. These checks measure filter
  output before the mask, tint and strength. The separate glass and
  optics trials passed. Exact visual parity with the browser, permission
  revocation mid-stream and moving between display scales remain open.
- `sh research/dictation-session.sh` printed 66 passing observations.
  With progressive cleaning, a final recognition that added a space
  and extended the tail invalidated a pending cleanup. The simulated
  retry echoed its input. Dictate inserted the original wording both
  before and after the countdown. Retain a pending edit only if the
  target still matches at its start allowing changed runs of spaces.
  Both timings then inserted the cleaned words plus the tail and kept
  Original separately. Changing blue to green used green. A final echo
  conflicting with the streamed edit held the draft. A genuinely unchanged
  response with no conflicting preview is still valid. Reopen if an
  accepted edit disappears with identical target words.

No microphone or provider run. The external insertion destination in the
session trial was a recording closure. The optimised app built and passed
strict deep signature verification.

## Right edge, 19 December 2026

Desktop 0.19.0 over `2b87b90`, macOS 26.6.2 arm64. A corner dock left
837 points above a short draft on the trial display. Use Reader's sheet
geometry for **Right edge** and let the text grow within it. **Bottom right**
retains the compact window. Revisit if the glass pulls away from a docked
edge when the usable display changes.

- The [native appearance](#native-appearance-19-december-2026) glass trial
  passed after switching from a saved floating position, changing width,
  constructing a fresh window and switching back to the corner. It checks
  the exposed edge mask, Veil margin and independence from Reader width.
- `sh research/dictation-session.sh` passed 68 observations including a
  short draft, a longer continuation with the same lower text boundary
  and unchanged sheet frame, then a return to compact placement.
  The release build passed strict deep signature verification. No live
  microphone, desktop capture or provider was used in these trials.

## Claude settings and guidance, 19 December 2026

Desktop 0.19.1 over `2b87b90`, macOS arm64. The floating editor previously
requested user settings. The bundled Field preview requested neither
safe mode nor an empty settings list. This version kept the fixed editor
prompt on the command line and operation guidance on standard input.
[0.20.0](#transformation-library-19-december-2026) changes the prompt per job. Both launchers
now request `--safe-mode --setting-sources ""`.

- Run the commands in `research/dictation-agent.swift` for the Swift
  transport. A separate synthetic two-turn draft also delivered a saved
  Clean instruction, then a new instruction, prior guidance, a reference
  and the cleaned target on resume with the same session ID.
- From `kks-reader`, run `cargo test --offline --locked -j1 --test acceptance
  sp01_modes_send_distinct_instructions_and_direct_sends_none -- --exact`.
  One passed, 22 filtered. Three recorded calls and zero in Direct.
  The bundled `desktop-read --text-only` recording preserved a custom
  Field system prompt and task and disabled persistence. Keep stdin
  open until the reply arrives or the reader can cancel the child.

Release signing verified. No provider call. Recheck the effective prompt
if a CLI update changes the handling of empty arguments or session resumes.

## Transformation library, 19 December 2026

Desktop 0.20.0 (26) over `2b87b90`, macOS arm64. Can one user-defined
operation edit dictation and produce a linked reading, with the job at
system priority and optional guidance on stdin? Give each destination its
own format and keep cadence and placement outside the shared operation.
The five existing choices retain compatibility keys. Thirteen additional
[examples](../../kks-reader/desktop/Transformations) use the import format.

- `sh research/dictation-session.sh` passed 86 checks. The stand-in
  distinguished the active job in argv from steering on stdin even on
  resume. The trial covered a portable round trip per example, combining
  instructions, prompt size, history and named arrangements.
- `sh research/dictation-rewrites.sh` passed. A renamed operation kept
  its identity, linked to the selected source in Reader and worked in
  Field. Full overrides and replay after an interrupted helper also passed.
- In `kks-reader`, `cargo test --offline --locked -j1 --lib --bin kks-reader`
  passed 30 library and five binary cases. The focused acceptance test
  `sp01_modes_send_distinct_instructions_and_direct_sends_none` passed
  with 22 filtered. A regression for an early position on resume reproduced
  9 ms instead of the requested 2,540 ms before the fix. Skip pre-target
  packets until playback reaches the requested time or EOF.
- `sh research/context-workspace.sh` passed on the final build, including
  Reader updates on add, rename and removal, linked replay across three
  modes and five local clicks through rendered Markdown. Earlier trials
  showed an early position on resume, an external focus change and one
  click with no callback. The position regression above covers the first
  symptom. The missed click remains unexplained. If it recurs, record
  the selection and glyph at mouse-down and release before changing playback.
- `sh kks-reader/desktop/build.sh` initially failed signing with examples
  in the bundle root. After moving them under Contents/Resources, strict
  signature verification passed. All 13 documents matched the source.
  The trials used generated material and local stand-ins. No live provider
  response, personal dictation or microphone input was tested.

## Native Voicecore controls, 19 December 2026

Desktop 0.21.0 (27), macOS arm64 over `2b87b90` with the local Voicecore
checkout. Can delivery change during speech without interrupting the
transcript or changing a shared reader? Can the same Reader follow Mouth
word marks and retain the local Kokoro route?

Build with `sh kks-reader/desktop/build.sh`, then run
`sh research/voice-control.sh`. The Swift trial uses disposable settings.
The [listener](../../research/voice-native.mjs) drives the signed helpers
with generated samples on its own ephemeral loopback port. Playback uses
mpv’s null audio output. No user audio, model or live service is required.

- Authenticated discovery needed no append or reference. The worker used
  the Mac playback pipe. The listener refused a replacement subscription
  with a draft in flight. The draft arrived and the previous channels
  remained confirmed. The next change to text alone succeeded. Explicit
  text measurements did not become additional words. Commit completed.
  A separate listener path declined discovery and the requested extras.
  The text-only fallback still returned the final words.
- The Swift controller showed an unavailable reader despite spare capacity.
  It blocked a shared switch during a take, observed the changed signal flag
  after HTTP 202 while the words model stayed fixed, refreshed on 409 and
  recognised a fixed listener on 501. Both control frame formats passed.
- The timeline kept overlapping sounds, withdrew a provisional speaker,
  displayed abstention and removed emotion estimates on dismissal.
- Mouth received two sentences on one connection with the chosen blend
  and speed. The helper emitted timed positions. The adapter buffers one
  validated sentence at a time before feeding the existing audio queue.
- Standalone library and reader binary tests passed 30 and five cases
  respectively. Recent release tests with `--features mouth-client` passed
  three worker and five shared reader cases. Five listener-dependent tests
  were ignored. Strict bundle signing and the bundled control trial passed.

These checks cover client behaviour. Deployed listener capabilities, actual
voice quality, acoustic latency, hardware capture and the appearance of the
controls in a live session remain to be checked. Revisit on a protocol or
clock change, a missing word highlight or delivery after a refused change.

## Draft viewport and explicit insertion, 0.22

19 December 2026, working tree over 2b87b90, Apple silicon macOS.
Run `sh research/dictation-session.sh` and `sh research/dictation-rewrites.sh`
from the repository root. For the Edit menu check use the CopyTrial command
above. The trials use generated text, disposable preferences, a private
pasteboard and a local replacement for the transformation command.

With 140 lines and a final marker, the 949 pt screen originally held a
2,887 pt window starting at y = −1,938. Give the viewport a preference
below the window sizing priority and cap it to the room above the controls.
The 458 pt right sheet and lower-right draft stayed at y = 0 with an
892 pt viewport. The visible document reached past the last line for
both source and rendered Markdown. A separate hide, update, reveal case
checks that new words stay in the same take. One repeat exposed a move from
the original display to a 1,410 pt display at y = 305 on reveal. Restore the
original display if still connected. Check the revealed frame against its
own earlier frame and measure Reader on its own screen. The trial starts
in the corner before switching to the right sheet so a previous dock
preference cannot turn the growth check into two identical frames.

The two processing switches retain pass IDs, placement and cadence.
The draft child checks a Sonnet override with adaptive thinking enabled
and 8,192 tokens. The Reader and Field fixture checks a custom model with
adaptive thinking disabled and a 6,172 token limit. These observations
cover command arguments and environment. Provider support varies by model.

A separate AppKit child received a heading, blank line, two checklist
items and tab-indented detail through its Edit → Paste menu. Its private
pasteboard returned to the earlier selection. A newer copy takes precedence
over delayed restoration. A missing action and a pasted escape sequence
must fail without typing a flattened substitute. Live typing still uses
stable words. The application owning a terminal decides how it handles
multiline paste. No live shell, personal clipboard or microphone was used.

### 2026-12-19 · Live previews, speech detection and reading contrast

Working tree over 2b87b90, macOS arm64, KKS Dictate 0.23.0 (29).
`sh research/dictation-session.sh` passed 126 checkpoints. A synthetic
provider waited for acknowledgement of two Reader fragments before it
could complete the linked sentence. The trial also observed Dictation
partials, a downstream revision across an overlap, controls remaining
on screen, repaint of the current word and restoration of the previous
word’s passage glow.

From kks-reader, `cargo test --release --locked --offline --bin kks-reader desktop::tests`
passed four cases. From kks-reader/recent, `cargo test --release --locked --offline --bin kks-recent -- --skip desktop::replay --include-ignored`
passed five. WebRTC and Silero both admitted fixture speech and muted
the quiet tail while preserving the original and sample count. Voicecore
used fallback memory estimates for this ONNX Runtime build. The signed
bundle built with `sh kks-reader/desktop/build.sh` passed strict signature
verification. No live microphone, listener, recognition or model timing
trial. Check room noise, soft speech and real provider cadence separately.

### 2026-12-19 · Comparing detectors and hearing the result

Working tree over 2b87b90, macOS arm64. In kks-reader/recent,
`cargo test --release --offline --locked --bin kks-recent desktop::gate::tests -- --include-ignored --nocapture`
first refused the new Both setting as unknown. After the change, both
tests passed. On a 136,446-sample speech and quiet fixture the independent
detectors disagreed at least once. Each combined 20 ms decision equalled
the union or intersection of the two separate runs as selected. The muted
tail, total sample count and replay matched in both modes.

`bun research/dictation-admission.mjs --word-test` drove generated samples
through the test capture loop against a disposable loopback listener.
The listener saw a text-only subscription. Two distinct drafts arrived
before the test sent Stop. The final wording was separate. No audio was
emitted on the recovery pipe even when recovery was requested.

`sh research/dictation-session.sh` passed 135 checkpoints, including
hypothesis replacement, interrupted preview, clearing the tester, timing
of a room-noise suggestion, setting migration and navigation searches.
These trials used no microphone or deployed listener. The loopback
fixture supplies the words. Check actual recognition, quiet speech and
room noise with the selected listener before tuning thresholds.

### 2026-12-19 · Word timing, editing and sheet controls

Working tree over 0bd4a18, macOS arm64. The word test above now requests
text and words. `bun research/dictation-admission.mjs --word-test` passed
with that exact subscription, one timed measurement, two drafts, a final
and no recovery export. In kks-reader/recent, `cargo test --release
--locked --offline --bin kks-recent -- --skip desktop::replay --include-ignored`
passed five tests with six filtered. The detector setup printed an
unmeasured allocation warning. No inference speed or memory claim follows.

The first `sh research/dictation-session.sh` run exposed a partial rewrite
joining a new word to the suffix of an old one. Splicing at a whole-word
boundary fixed that case. Another run timed out after the stop case. The
partial-failure fixture now waits for observed preview before disconnecting.
The rerun passed 146 checks, including revising a word at a nonzero
item offset, preserving an edit over a pause, rejecting overlapping
reference audio, passing two references to a Reader action, checking the
countdown destination, changing the Space policy and locating the resize
edge. The shortcut fixture in research/dictation-controls.swift passed
with four strokes, shared prefix, Escape and saved bindings. Build it
with the desktop Swift sources except Dictate.swift.

No live listener, real speaker, microphone or third-party field was used.
Verify word placement against soft speech, recognition across real takes,
outside clicks across Spaces and visible motion under sustained dictation.

The final app fixture passed 148 checks after adding a mismatched sample
clock and locating word onset inside the third of five 20 ms intervals.
The local 0.25.0 (31) bundle passed strict signature verification.

### 2026-12-19 · Draft edits and ordered transformations

Working tree over 0bd4a18, macOS arm64. Could a late recognition change
across a pasted edit prevent a final addition? Before the change,
`sh research/dictation-session.sh` failed the edited-draft case after
27 successes. The uncertain join now holds automatic insertion and keeps
the alternative in Original. The visible draft remains eligible for editing,
processing and explicit insertion.

The first grouped trial stalled because the synthetic provider matched an
old instruction inside revision context. Matching only the current operation
fixed the fixture. The final run passed 163 checks. It required both style
instructions on the same live request, one grouped heading and addition for
three paragraphs, the final short group, two heading-delimited sections,
and two independent document requests that each waited for the other to
start. It also exercised retry after typing, insertion after a failed edit,
transforming a revision into a new draft, and matching catalogue identifiers
without losing a custom reader.

`sh kks-reader/desktop/build.sh` produced 0.26.0 (32). Strict signature
verification passed. The trial used simulated recognition, model replies
and insertion destinations. Real model adherence to multi-part replies,
live catalogue availability and insertion in a third-party editor remain
unverified. Check those with a live listener and a disposable document.

### 2026-12-19 · Overrun recovery and insertion, 0.26.1 (33)

Working tree over 1053953, macOS arm64. The loopback fixture initially
timed out because it did not answer capability discovery. Once corrected,
an audio overrun ended the take after one attempt. In a separate AppKit
trial a pasted edit followed immediately by a menu change cancelled the
delayed task but left Run disabled. Both cases failed on the checkpoint.

- `bun research/dictation-admission.mjs` exercised both overrun messages
  with one failure and two. The helper replayed identical audio on a new
  connection once. A repeated failure ended the attempt. The existing
  admission, ambiguous transcript and saved recording cases passed.
- `bun research/dictation-admission.mjs --overrun-test` interrupted a
  foreground item during input. The generated device opened once. The
  server received the same prefix again, 72,000 bytes on the second
  connection for 15 input blocks and one final transcript. Recovery used
  only text. The normal word timing fixture passed with `--word-test`.
- `sh research/dictation-session.sh` passed 170 checks. A queued insert
  survived 15.3 seconds before finalisation and used the finished rewrite.
  A moved destination received nothing. Immediate insertion during preview
  used the committed draft. The rapid menu change released Run. An omitted
  task list left key points intact and a separate version available.
  Retry requested the missing list. Long single-line drafts took the paste
  route. Protected clipboard and unavailable Paste had distinct messages.
- The default release tests for kks-recent passed four with eight ignored.
  Two ignored cases ran separately above. The remaining six require model
  or service fixtures. The signed app passed strict signature verification.

These are local synthetic checks. The four-times catch-up rate bounds
bursts on the socket thread. It is not a throughput measurement. Revisit
it with a long backlog on a loaded listener if recovery overruns again.
No live microphone, personal recording, actual model request or paste
into a third-party terminal was used for these regressions.

## Downloads and shortcut profiles

19 December 2026 · KKS Dictate 0.27.0 (34), working tree over 41a6290.
The [controls](../../kks-reader/README.md#kks-dictate-for-mac) separate
file installation, shared model selection and per-take editing. Several
readers can share one download. Only an explicit switch changes the shared
model. A shortcut resolves a saved arrangement on use, preserving the
normal defaults. Revisit the 480 ms double-tap interval if single presses
feel delayed or second presses often miss.

- After `sh kks-reader/desktop/build.sh`, the app passed strict, deep
  signature verification. `sh research/voice-control.sh` compiles the
  client fixture and runs `node research/voice-native.mjs --controls`.
  The disposable listener exercised opaque IDs, separate keys, a 5 GB
  byte count still verifying, reconciliation after a lost POST, a failed
  verification, empty timing series, shared reader conflicts and a
  port-specific Mouth declaration. One missing measurement between two
  consecutive successful sequences left the draft and final intact.
- `bun research/dictation-admission.mjs` passed with 40 ms packets.
  The separate `--overrun-test` recovered all 15 source blocks with one
  final. The `--word-test` received timing, two drafts and completion.
  The queue still holds 1.2 seconds of full packets. The lower packet
  duration does not establish a latency gain on a live deployment.
- Compile `research/dictation-controls.swift` with the same desktop sources
  and flags as the voice-control driver. Its AppKit run passed shared
  prefixes, hint text, profile persistence, single and double finish,
  disabling quick finish and cancellation on a phase change.
  `sh research/dictation-session.sh` passed 176 checks including raw field
  setup, saved steps and model isolation, and an insertion armed before
  final words. The fixture cuts off capture before device and field access.
- `sh research/context-workspace.sh` passed one-shot clipboard summary and
  selected key points, source ranges and replay without another rewrite.
  The old driver omitted VoiceDelivery and expected manual menu changes to
  disappear. The updated test distinguishes saved manual choices from
  per-reading overrides. Tests used generated data and silent playback.
  Real installation, microphone, shared services and physical key delivery
  to another application remain untested.

### Dictation presets, 19 December 2026 · 0.27.1 (35)

An existing shortcut can still follow its saved arrangement. A new preset
owns its steps, local guidance and timing, resolving shared prompts by ID.
An empty list explicitly runs without transformations. Direct field delivery
skips the list without deleting it. Reopen this choice if a field adapter
can safely replace reviewed text in a changing destination.

The AppKit controls fixture above reloaded an independent default preset,
combined two live instructions, resolved an append every three paragraphs
and a separate whole-document version, rejected an empty custom instruction,
and bypassed the steps for Field. Removing the default cleared its selection.
The signed build passed. This did not exercise a live microphone or editing
service or drive the new settings controls with a mouse.

### Separate dictation controls, 20 December 2026 · 0.28.0 (36)

Can a preset start a take without a second press accidentally ending it?
The controls fixture on the original routing failed when the same preset
was pressed again with a separate Stop chord assigned. Dedicated Stop or
Stop and insert now disables both the implicit preset finish and the 480 ms
double-tap decision. Distinct shortcuts do not wait for that decision.
A binding that also begins a longer chord still waits for disambiguation.
The Swift controls fixture passed the repeat case, original combined
gestures, preset persistence and coverage of every action in Shortcuts.

Separate speech finalisation from editing. On the first stop transition the
worker offers the tail immediately instead of first waiting up to 40 ms.
Subsequent passes still block. Without enabled edits the editor no longer
waits for reference files. Neither change bounds service response time.
On macOS arm64, starting from 7a08c96, the local synthetic listener in
`bun research/dictation-admission.mjs --overrun-test` received the replayed
prefix and all 15 blocks with one final. The four Reader desktop tests
passed with `cargo test --locked --offline --release --bin kks-reader
desktop::tests` in kks-reader. These tests do not time live recognition,
exercise physical key delivery or insert into another application.

The first resumed session fixture omitted its second synthetic capture,
so the delegate ignored the final event. Recreating capture on resume in
the fixture, `sh research/dictation-session.sh` passed 186 checks including
switching off edits during capture, repeated Start, Pause and Stop, and
inserting both parts once. In that run the no-edit countdown was active
8.9 ms after entering the simulated final event handler. This excludes the
wait for final words. The release build and strict signature check passed.

### Contextual shortcuts, 20 December 2026 · 0.28.1 (37)

The controls trial on the previous implementation failed when clearing a
working binding produced no observable change for the settings list.
The shortcut table now publishes action changes. The list distinguishes
an unavailable saved key from an empty binding and surfaces combined keys
beside the separate controls.

A shortcut can serve actions whose contexts never overlap. The same
contexts decide which actions register keys, accept strokes and require a
move. Changing context discards an incomplete chord. The AppKit controls
trial passed after reloading Start, Stop and Insert on a single chord and
Pause and Resume on a single stroke. It also exercised unconfirmed and
confirmed transfers, moving a preset shortcut while retaining independent
bindings and keeping longer chords distinct. Generated strokes exercise
the dispatcher without sending keystrokes to another app.

### Explicit insertion with open controls, 20 December 2026 · 0.28.2 (38)

An open transformation popover cancelled an explicit Stop and insert when
the final words arrived. The synthetic AppKit session failed after confirming
that the destination was queued. Explicit requests now take precedence
over automatic countdown holds. A subsequent Insert replaces the pending
destination. A later edit, Pause or changed destination still prevents
delivery. An unavailable field leaves the draft available with an explanation.

On macOS arm64, `sh research/dictation-session.sh` passed 197 checks including
the popover case, unavailable destination then retry, pause and resume,
and explicit retargeting with one insertion. The controls fixture exercised
single and double presses, cancellation across states and playback routing.
The signed app passed strict verification. The tests use generated events
and substitute destinations. They do not establish the running app's
Accessibility grant or verify delivery to a physical terminal.

### Local signing identity, 20 December 2026 · 0.28.3 (39)

The ad hoc build identified the app by its code hash. The local build now
pins the leaf signing certificate outside the checkout and signs all four
helpers before signing the app. Missing fingerprint and unavailable-keychain
runs stopped without publishing. The first staged verification passed the
requirement as a filename. Using the inline `-R=` form corrected that error.

On macOS arm64, the staged build 38 and release build 39 had different code
hashes. Both passed `codesign --verify --deep --strict` with login-keychain
access. For each of the five signed items the designated requirements
from `codesign -d -r-` matched, and each build verified against the other's
requirement in both directions. This covers signing continuity. Live privacy
prompts and grants were not exercised. No system trust change was required.

### Installation and detector recovery, 20 December 2026 · 0.28.4 (40)

macOS arm64, working tree over 7a08c96. With the Voicecore build folder
gone, the old release detector test heard the generated phrase through
WebRTC then failed to open Silero. After [D103](../decisions.md#2026-12-20--d103--install-kks-independently-of-cargo),
`sh research/dictation-speech.sh` checked four combinations of migrated
and custom paths against isolated defaults. It sent the resulting settings
to the release detector test. WebRTC, Silero, either and both each found
one speech span in 136,446 samples. The combined decisions agreed with
the independent detectors. Both tests passed, including invalid settings.
Match both worker environment settings during reproduction. Voicecore
refused to load without telemetry disabled and the large-block cache off.
Its ONNX memory accounting still used fallback estimates.

The first build hit duplicate Swift modules after a cache path change.
The desktop now owns a separate module cache under the reader's Cargo
output. Build 40 passed deep strict signature verification with the same
designated requirement as 39. The directory swap was exercised separately
on two disposable folders. The old staged copies were retired. No live
microphone, terminal paste, privacy prompt or destructive clean trial.

`sh research/dictation-session.sh` passed 197 checks, including explicit
insertion with a popover open and retry after a missing field. The four
Reader desktop tests also passed. These use substitute text destinations.

#### Pacific Rim review · 1 best, 10 worst

- Purpose 2. The installed app can detect speech independently of the checkout.
- Discipline 2. Recovery used the original pinned files and existing detector.
- Craftsmanship 3. Both paths migrate independently. A live permission and
  insertion check is still outstanding.
- Imagination 3. A single link lets the terminal use the Reader shipped with
  every app update without another install.
- Selflessness 3. Existing tuning survives. Preparing a different build machine
  still requires the pinned inputs and a signing identity.

### Stateless transformations, 20 December 2026

Why did a 15 minute draft shrink from 8,265 characters to 148? The saved
take and its Claude Code 2.1.353 session log on macOS arm64 give the
sequence. Every request used `claude-haiku-5-5`. The session held 149
requests, processed 31.9 million input tokens and reached 479,130 tokens
of context. Its own record priced the take at $3.25. Of 137 Clean replies
53 were discarded because recognition revised the words in flight.

A Key points transform was added during speech at "As I speak". It
started at the beginning of text its stage had already released. The
first reply was an apology about cleaning. The editor accepted it as the
replacement, then returned it inside each following target with a request
to keep the beginning unchanged. Six requests in 23 seconds replaced the
draft. The cleaned text survived as a version and the raw text and audio
were intact.

After [D104](../decisions.md#2026-12-20--d104--give-each-dictation-transformation-its-own-conversation),
one request to the installed Claude command with `--no-session-persistence`
and a new `--session-id` returned two supported bullets, the same session
identifier and no saved file. Across 3,435 saved request and reply pairs
from 510 earlier sessions the reply check flagged nine. All nine were
apologies or commentary about the task. It flagged only the first of the
six replies in the take above. The other five targets already began with
that sentence, which the check allows as the author's own words.

`sh research/dictation-session.sh` passed 203 checks. The new cases
return the recorded apology, keep the spoken words, move the stage on
and keep later speech. A transform added during speech takes its stage's
position and shares one request for new words. The agent fixture passed
with a new unsaved conversation per call. The new cases were not run
against the previous code. `sh research/dictation-rewrites.sh` stopped at
"No live output" in Field preview after its transformation cases passed.
The [follow-up trial](#sidebars-and-recovery-20-december-2026) explains the failure. No live microphone,
signed build or installation. Cost and latency after the change are unmeasured.

### Sidebars and recovery, 20 December 2026

Working tree over `7a08c96` on Apple silicon, Swift 6, macOS 14 deployment
target. The [sidebar trial](../../research/kks-sidebars.sh) compiles the
AppKit views and uses a disposable store in the reader build directory.
Run `sh research/kks-sidebars.sh` on a Mac with a graphical session.

- The initial trial failed six checks. In particular, a saved working
  copy said Tuesday while the current version still said Monday. A manual
  edit can be checkpointed at 650 ms before the 700 ms version debounce.
  The trial writes exactly that intermediate state and loads a new store.
  History now selects Tuesday and keeps Monday as its parent. An unchanged
  edit and a deliberately selected Original keep their previous heads.
- Generated mouse events exercise both inward grips, widths after hiding,
  double-click reset and the visible display bounds. Hiding during a take
  used to invoke the finish callback. New words now reach the same draft
  through dismissal and a switch to Reader and back. A whitespace selection
  used to expand to the whole item for an assistant action. It now yields
  no reference. All 32 checks passed.
- `sh research/dictation-session.sh` failed when a synthetic apology
  inside a JSON result replaced a meeting transcript. Checking the decoded
  results individually preserved the source and the useful addition.
  Reversing which result was declined kept the edit and omitted the
  addition. Both held automatic insertion. All 205 session checks passed.
  This covers recognised refusal wording, not the meaning of arbitrary edits.
- The Field preview in `sh research/dictation-rewrites.sh` waited for
  output after three words. Live batches require eight non-hesitation
  words. With a full first and second batch, the fixture also checks the
  earlier context separately from the target. Replay, links across the
  two batches and a two-word final correction passed. The production
  threshold is unchanged. The existing glass trial passed with a saved
  bottom-right position before switching to the right edge.

These are synthetic inputs, local model substitutes, a private pasteboard
and generated AppKit events. No live microphone, physical shortcut, real
target insertion or simultaneous editing on separate machines was exercised.

#### Installed release 0.28.5 (41)

On 20 December, `sh kks-reader/desktop/build.sh` replaced build 40 with
the working tree based on `7a08c96`. The 108 inputs in the local
comparison, including all 48 top-level Swift files, matched before and
after the build. Swift used `-O` and both Rust builds used `--release`.
The installed bundle passed deep strict verification with the previous
identifier and pinned local certificate. Each of the four helpers and
the speech runtime also passed the certificate check. The installed
plist, 14 transformation documents and detector matched their inputs.
The running process stayed open. Live dictation on 41 remains untried.

### Warm spare timing, 20 December 2026

How much of each transformation wait is the Claude command starting? On
macOS arm64 with Claude Code 2.1.353 and `claude-haiku-5-5`, working tree
over 7a08c96, one script sent the same request eight times from `/`. The
request was a Clean operation with about 1,800 characters of earlier text
and a 170 character target. Four calls started `claude -p` with the
desktop's flags and the request on standard input. Four started the same
command with `--input-format stream-json`, completed the `initialize`
control request, waited three seconds and then wrote one user message.

| Start | First text, median | Reply complete, median |
|---|---|---|
| New process per call | 1.93 s | 2.28 s |
| Process already initialised | 0.84 s | 1.15 s |

The provider reported 1.06 to 1.95 s of its own time per call in both
groups. The four warm replies had the same wording. Quality was not
checked against an eval. No direct API call or Codex call was timed. The
desktop still starts a process per call. Its own 350 ms scheduling delay,
eight-word threshold and one call at a time are unchanged and unmeasured.

### Terminal field delivery, 20 December 2026

Could a complete transcript reach a prompt as twelve letters A? On
Darwin 25.6.0 arm64, working tree over `7a08c96`, the old cursor adapter
sent 226 ASCII characters in twelve batches on virtual key zero. A
disposable editor ignoring the attached Unicode received exactly twelve
letters A. The failure affected live Field, Pause, Stop and short one-line
inserts from a draft or History. Writable Accessibility ranges take a
different path. See [D106](../decisions.md#2026-12-20--d106--use-the-receiving-apps-paste-action-for-terminal-dictation).

- `sh research/dictation-ax-build.sh` builds the drivers under
  `kks-reader/target/measure`. `AXTrial --cursor` failed on the old
  sender. With host Paste, the same editor received 0, 226 and 250
  UTF-16 units. The final replaced a queued draft. A delayed final
  following Stop kept the corrected ending. Cancellation and a new take
  suppressed the queued suffix. Both neighbours, the caret and the
  original private clipboard matched.
- Generated listening, two draft and final events passed `FieldTrial`
  and `AXTrial` in a writable editor. A separate run detached before
  the final. A repeat with diagnostics caught foreground loss with no
  visible caret and the previous character count intact.
- `sh research/dictation-session.sh` passed 215 checks, including short,
  long, multiline and overlapping pastes, empty and protected clipboards,
  a newer copy, an escape sequence and payloads over 1 MiB.
- With an operator-approved foreground test, start `RexTrial --receive`
  directly in a disposable Rex tab (`--shell=none --keep-open`). Select
  the tab on the actual client. Run `RexTrial --send` from outside it.
  Both its AX title and text must contain the receiver marker. Check
  the receiver before restoring the previous tab and closing the fixture.
  The original three-paste run matched all 253 bytes. With a separate
  Stop-only case and action status logging, the receiver matched 226,
  241, 253 and finally 265 bytes with no extras. All four AX actions
  returned success. The clipboard types and text matched afterward.
  Other runs stopped early. One reported Paste unavailable before
  byte zero, with no further cause established. Another lost both tab
  markers after 241 bytes and withheld the next insert.

The receiver compares generated UTF-8 in a raw terminal. No microphone,
shell input or personal prompts were used. These tests exercised the
delivery code separately from the installed app’s global shortcut.
The receiving terminal can accept an action without exposing readback.
Reopen if Paste is refused while the target, clipboard and input stay
unchanged. Distinguish a missing menu item from a failed AX action
before considering a retry. An ambiguous retry could duplicate text.

### Shortcut recovery, 20 December 2026

On Darwin 25.6.0 arm64, working tree over `8e74276`, the
[controls fixture](../../research/dictation-controls.swift) delivered
Carbon hot-key events to its own dispatcher. Two downs before release
must run one action. Omit the release, wait 470 ms with the key up and
send another down. Build 42's handler dropped that press. With
[D107](../decisions.md#2026-12-20--d107--recover-a-shortcut-after-a-missing-release),
the log recorded recovery after 214 ms and the next two presses both
dispatched. Reader start and stop preserved unrelated two-stroke chords.
Reactivation cancelled the pending chord. The rest of the controls
fixture passed with isolated preferences and a private pasteboard.

```sh
cd kks-reader/desktop
out=../target/measure/shortcut-index
mkdir -p "$out/modules"
set --
for file in *.swift; do
    if [ "$file" != Dictate.swift ]; then set -- "$@" "$file"; fi
done
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors -module-cache-path "$out/modules" "$@" ../../research/dictation-controls.swift -o "$out/Controls"
"$out/Controls"
```

The prior app had no shortcut trace. The fixture exercises the callback,
not a physical key, sleep cycle or the original intermittent event. On
recurrence check [the shortcut log](../../kks-reader/README.md#if-a-shortcut-stops-responding)
for delivery, chord timeout and dispatch separately.
