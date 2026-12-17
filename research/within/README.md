# Within

What has to stay the same for you to come back to something?

## Drawing one change

[The kernel](kernel/README.md) takes the editable page and a field of
10,000 shapes as its first two workloads. Move one mark, then move them
all. Compare each result to drawing the whole picture again.

## VI · Page

[Edit a 500-word passage in place](page/README.md). The page opens at
reading distance. Type, select, find a word or pull the document back
into the point. Build with `./build.sh` in [page](page/) and open
`page/target/within.html` from here.

## V · Through a word

[Within V](v/README.md) follows a word through the page to its source.
Four places say *light*. Three meet as one editable word. The fourth
can stay beside them for comparison. Save the point to reopen the same
connections and selection offline. Run `./build.sh` in [v](v/) and open
`v/target/within.html` from here.

## Earlier studies

Open [index.html](index.html) from the checkout in a browser. It works offline
without a build. Open the point, then open the words in the middle of the ring.

Three windows say *The light stays on.* Change the first one. Watch the last
one change while the middle one stays still. Select a word, switch **By verse**
to **By line**, press Escape twice, then open the point twice. Which of those
three places did you come back to? Which word is selected?

Try changing the relationship. **Separate** gives just this place its own
copy. **Link…** lets you pick another place with the same words and confirm
with **Link here**. Neither action changes the visible words. The next edit
tells you what changed. A place can join a group from either direction.
Two existing groups stay separate until you release a place yourself.

## Sheet · WebAssembly

[Open a real file](wasm/README.md), select a passage, pull back and edit
a different line. Can you get back to the same words in the changed file?
This separate study keeps the browser's native text input.

## IV · Still

Keep reading the sentence in the ring as you move closer. Can you find
your place on the page without having to read the sentence a second time?

Every letter takes its shape from the same distance. Within its share
of the line, each column of ink opens around the middle. Moving the
slider a little changes all the columns a little. There is no lead
letter or lead row. Word and character gaps still open at different scales.

A sentence that fits both views stays legible as it moves into place.
Its curved mark settles beside it. An empty line, a shortened preview
or a horizontally scrolled line still folds back before the full view
opens. These cases need a correspondence between individual ranges of
text before the same treatment would be reliable.

The slider and pixel scrolling control distance directly. Buttons and
keys move to the next whole distance in at most 360 ms. Pointer movement
alone leaves the selection in place. Use the arrow keys or choose a mark.
The title cycles through **IV**, **III** and **II** at the current distance.
All three share the edits, connections and selected place.

## III · Thread

Move the slider slowly through its first half. Before you can read a word,
can you see how many words the sentence holds? Watch the second piece.
It breaks into five. Follow the second of those five into the *i* in *light*.
Reverse at any point. The line is spent in the drawing.

[thread.js](thread.js) starts with one interval. Whitespace opens seams
between words. Each word divides again by grapheme, so an accent stays with
its base and punctuation takes its own piece. The browser shapes the whole
line. Follow each horizontal run of ink to the next row until it forks or
meets another run. Each of these paths takes a share of its letter's interval.
That share turns towards the start of the path and follows both edges down.

This is one interpretation of how to draw type. The scan follows the
printed shape, so its stroke order can differ from handwriting. The cuts
assume left-to-right text separated by spaces. Ligatures, bidirectional
scripts and long clipped lines can cross the estimated boundaries.

## II · Ink

Drag the distance control slowly, then let go partway through a word.
Move it back and forth. Watch the dot over the *i* in *light*.

The point divides. A curved stroke straightens, then parts of it lift off
the line. [ink.js](ink.js) asks the browser to shape the words and cuts
the resulting ink into narrow vertical columns. Reading down a column
through the letter *i* gives two runs. Fold them together and they touch.
Open the space between them and the dot lifts clear. The same operation
opens the hole in an *o*. This is a geometric rule, with no alphabet of
special cases. The amount of screen area covered by ink can change.

The drawing uses Canvas 2D. At full distance the browser takes over with
native text inputs for editing. Their antialiasing can differ slightly,
and colour glyphs take their native colours only then. The unfolding
applies to the piece. The surrounding controls stay ordinary HTML.

## Bring something else

Paste plain text at the point. Every line starts independent. Choose a mark
to descend into its range. Use the centre to follow your current place,
Escape to come back out, or drag the distance control. Up and down move among
siblings. The two arrangements belong to the nine-line example.

Changes live in the tab. **Keep text** downloads the current words in original
order with LF line endings. Links and selections disappear on reload. There is
no history. Import splits the whole paste, up to 1,048,576 UTF-16 units,
100,000 lines and 8,192 units per line. Export also visits the whole piece.
Use a copy.

## Where to push

[grain.js](grain.js) knows how to divide a range, keep a route to a place and
ask which visible places refer to the same source. A place is an occurrence.
The caller supplies the source identity. Inferring that identity from the words
would change all three windows. Keeping only the source would lose which of
the two shared windows you stood at. A screen coordinate fails when they move.

[tide.js](tide.js) supplies one example and its rules for changing connections.
[within.js](within.js) draws one interpretation with the browser.
Nine is this view's budget. A different reader can choose another budget or
another order and ask the same question. No production crate depends on this.

The next interesting failure is insertion. Hold the last window while another
view inserts something before it. Today's place is an index, so it would slip.
Try supplying stable occurrences from outside the view. Can both views follow
the same change, keep different neighbours and never ask about the rest?

## Evidence

Run from this directory with Node 26 and a Chromium executable.

```sh
node --test grain.test.cjs
node check.mjs "$CHROMIUM"
node check.mjs "$CHROMIUM" --thread
node check.mjs "$CHROMIUM" --ink
```

The first test compares every held place in sizes 1–100 with explicit
enumeration at budgets 2, 3 and 9. For the final place in a virtual billion,
the route holds 83 spans across ten levels. The final frame asks for two
identities. This counts visits, without allocating a billion values.

The browser test drives the local page through a change of order, selection
restoration, separation and linking, a narrow viewport and reduced motion.
It compares canvas pixel hashes at thirteen distances in both directions and
five more across a nested division. In Still and Thread it counts the pieces in the
centre scanline at three distances. The refrain goes from one line to four
words to sixteen marks, including the full stop. In Still, it also checks the
heights of matching letters at opposite ends of two rows partway through
opening. That tests for a sweep. Judging the demand on attention still
takes a reader. The test rejects an oversized line, pastes 100,000
numbered lines, and follows
the last mark to 99999 and back with at most nine visible inputs. Pass
`--pictures` for example captures under the checkout's `target/`.

These checks cover identity and bounded view work. Import cost, frame latency,
memory use and other renderers remain open.
