# Within VI · Page

Can the distance from a point to a letter end exactly where you can type?

Run `./build.sh` here with Rust's `wasm32-unknown-unknown` target and Node.
Open `target/within.html` directly. The offline page starts with the caret
at the beginning of [a 500-word document](ferry.txt). Type anywhere. Drag
across paragraphs, double-click a word or triple-click a paragraph.
Enter inserts a line break.

- Scroll to read. Option or Alt with scroll changes distance. The bottom
  slider also moves between the point and the working page.
- Select *hinge* and press Command-F or Control-F. Find marks literal
  matches. Pull back until the whole document fits, then click a marked
  line to edit a match. Editing one occurrence leaves the others alone.
- New starts an empty page. Open or drop a local UTF-8 file. Save copy
  downloads the text. Command-S or Control-S does the same. The original
  file stays untouched. Unsaved edits live in this tab.
- Undo and redo keep up to 256 edits, including selection direction.
  A document can contain 65,536 UTF-16 units. Uniform CRLF and a UTF-8
  BOM survive export. Mixed line endings become LF.

## What changed

The connected-word experiment stays in [V](../v/README.md). This study
uses the same [ink](../kernel/ink.rs) for the point, the lines and the
editable page. At reading distance the visible lines scroll through the
window at a fixed type size. Further out their gaps close, the letters
flatten, and lines meet in paragraphs and then a single point. There is
no extra step to extract a word.

[Rust](src/lib.rs) wraps graphemes, maps document offsets to visual rows,
picks caret positions and paints the visible rows in WebAssembly.
The [browser](host.js) captures each distinct glyph, keeps the native
text area for input and clipboard operations, records edits and displays
the resulting pixels. Edits resegment the changed paragraphs and adjust
later addresses. Wrapping, word count and search still visit the text.
The [kernel](../kernel/README.md) repaints only the area covering changed
marks. Open `target/within.html?gpu` to try the optional WebGPU presenter.
It uses the same Wasm raster and falls back to Canvas on device loss.
This study assumes left-to-right text. Shaping across graphemes and
composition previews need further work.

## Checks

Run `cargo test --locked --offline`. After building, run
`node check.mjs /path/to/chromium` with a recent Node. The browser
profile stays under this directory's target folder. The driver intercepts
the download and checks the actual bytes.

Checks include wrapped caret positions, empty rows, selection across a
paragraph break, word replacement, Enter, undo and redo, search, reflow,
file bounds, and the same rendered pixels at seven distances in both
directions. A click immediately after undo once picked the last row because
it used coordinates from an unpainted frame. Picks use the current layout.
The next checks are native IME and complex text on a physical device.
