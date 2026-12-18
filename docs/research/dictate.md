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
input was used.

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
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors -Onone -module-cache-path ../target/swift-modules FieldStream.swift Target.swift ClipboardPolicy.swift Selection.swift ../../research/reader-copy.swift -o ../target/measure/CopyTrial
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
