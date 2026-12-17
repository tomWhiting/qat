# Within V

Which words will change if you edit this one?

Build with `./build.sh` in this directory and open `target/within.html`.
The build needs Rust with the `wasm32-unknown-unknown` target and Node.
The resulting file works offline. The crate has no external dependencies.

## Through a word

Drag the point to the right. Stop wherever you like and pull back.
The wheel, the distance control and the four named stops follow the same route.
Enter moves in, Escape backs out.

At **Words**, find the four uses of *light*. Follow a blue one.
Three sentences meet at one word. Click the short line just below the middle
to read *You said you would travel light* alongside them. Try typing *lamp*.
Click *home* to come back through the last of the three sentences.
Which sentence still says *light*?

Select just the *i* at **Source**. Pull back through **Words** to **Lines**.
The selected ink travels with each use. Return through a different use
and the selection comes with you. Use **Separate** at **Words** to give
the brighter occurrence its own value. Undo also reverses a connection.

## Try another passage

Paste at the point or open a short UTF-8 file. Occurrences start independent.
At **Words**, use the arrow keys to choose a word, or follow it and press
Escape. Choose **Link…** and click the same text on another line. Follow
either use. Choose any of the folded lines to keep it open for comparison.
Choose it again to put it back.

**Save point** downloads an offline HTML copy with the reader, current
values, connections, chosen place, selection and comparison lines. It opens
at the point. The undo history stays in the original tab. **Text ↓** exports
only the text with LF endings. Closing the tab discards unsaved work.

## How it holds together

The browser supplies an ordered list of places, each referring to a source
and a series of graphemes. It measures the typeface once per distinct
grapheme and passes a small mask to Rust. A source can occupy several places.
Changing one value or moving one reference is enough to reverse an edit.

- [field.rs](src/field.rs) places the same intervals at every distance.
  Paragraphs separate into lines. Empty space opens between words and then
  between letters. Following a source moves its surrounding text apart.
  The two joins start on occupied columns of its outer letters.
- [ink.rs](../kernel/ink.rs) divides each occupied column into its runs of ink.
  Each run owns part of the closed mark. When three uses converge, each
  carries a different horizontal band of the final glyph. The bands meet
  edge to edge. Simply drawing three words over one another produced a
  blur partway through and heavier type at the end.
- [host.js](host.js) handles input, connections and local files. The browser
  blits the RGBA frame from WebAssembly and draws the editing caret and
  selection over it. Dragging sets distance directly. Discrete moves settle in
  at most 700 ms, immediately with reduced motion. There is no idle loop.

## Checks and limits

Run `cargo test --locked --offline` and, after building,
`node check.mjs /path/to/chromium` with a recent Node. The browser test
uses the repository driver and writes an isolated profile and a saved
point under this directory's `target/`.

The Rust checks cover partitioning for one through twelve uses, ordering,
picking, reversal and a comparison that used to fold partway on return.
The browser check matched pixels at fifteen distances in both directions.
It counted one point, three groups and nine lines. The middle line became
four words and sixteen marks including the full stop. It also checked
the independent fourth use, a selection through a different branch, undo,
saving and reopening, narrow layout, reduced motion and fresh text.

This study fits a single view. Import accepts up to twelve nonempty lines
of 64 UTF-16 units each and 2,048 units overall. Each source may occur
once per line. Two existing groups require separating a use before joining.
Editing replaces the text of one source, up to 64 units. An empty source
is marked with a middle dot. The renderer assumes left-to-right text and
measures graphemes separately. Complex shaping, very wide glyphs and the
legibility of dense passages in a narrow view remain open. Pixel checks
establish repeatability on one browser. Ink area varies with distance.
Frame timing remains unmeasured.
