# Within · Sheet

Can you go somewhere else in a file, change it and return to the words you
were holding? Use an ordinary file. There is no prepared route through it.

Run `./build.sh` here with Rust's `wasm32-unknown-unknown` target and Node.
Open `target/within.html` directly in a browser. This single offline file
includes the module and a copy of the repository README. **Open** or drop
a UTF-8 file up to 2 MiB to replace it. **Save copy** downloads a new file.
Edits live in the tab. A UTF-8 BOM and uniform CRLF survive export.
Mixed line endings become LF.

1. Select a few words. Drag **Text** toward **Context** or hold Option
   or Alt and scroll down. Stop anywhere. The working line stays readable.
   When the caret is off screen the middle visible line holds the page.
2. Press and drag vertically to read another line. Release to work there.
   Up and Down also move the reading line, and Enter opens it.
   **Find** searches for exact text. In context the arrows beside Find
   move between matches and Enter opens the preview.
3. Insert a line above your original passage. Use **Back** or Escape.
   Check the words, the active end of the selection and its screen position.
   Escape during inspection cancels the trip.

## What moves

Rust indexes UTF-16 offsets in the native input's units. One distance
sets the spacing on each side of the working line. As the space contracts,
letters flatten along their baseline into marks separated by actual gaps.
Below one pixel per line, groups of lines share a width estimate and a
search indicator. Pointer picks always use the sheet before expansion.
Otherwise opening a line can change which line the same pointer picks.

The Rust module emits one reusable batch of text ranges and rectangles.
The browser supplies editing, font metrics, Canvas 2D, file access and input.
Dragging directly sets distance. Releasing a line settles into native editing
over 180 ms, or immediately with reduced motion. There is no idle frame loop.

## What the checks establish

Run `cargo test --locked --offline` and, after building,
`node check.mjs /path/to/chromium` with a recent Node. The latter runs the
generated page in an isolated profile under this crate's target directory.
It intercepts the download and compares its bytes.

The Rust cases cover literal search, line positions, inverse picking,
word gaps, and draw counts at 100,001 lines and a million characters on
one line. The browser check includes a backwards selection and a multiline
edit. Chromium delivered two input events for one such edit. Clearing the
return point on the second lost the selection. The test now verifies both
the adjusted offsets and the scroll position.

There is one return point. An overlapping edit, composition or undo can
invalidate it. Below a pixel per line, use Find to reach an exact match.
The overview assumes fixed cells and four-column tabs. Wide, combining
and bidirectional text can diverge from native layout. The page keeps
the whole document and rebuilds its index after an editing pause.
The checks bound example draw batches. They establish neither frame time
nor suitability for giant files. Try the same navigation in a familiar
file before deciding whether the compression earns its place.
