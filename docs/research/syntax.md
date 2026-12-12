# Syntax recovery

[Research index](../research.md)

## Experiment R5

**Can a reader skip bytes inside a nested comment without storing a table
for every depth?** [Rust block comments](https://doc.rust-lang.org/reference/comments.html)
can nest. Given a known open comment, treat each nonoverlapping opener as
+1 and closer as −1. For each possible incoming unmatched byte (none,
`/`, `*`), summarise a block by its outgoing unmatched byte, net change
and lowest prefix sum, including zero.

For adjoining blocks use the first output byte state to select the second
summary. If changes are x and y and minima are a and b, the combined change
is x+y and the minimum is min(a, x+b). For entry depth d > 0 the whole
block stays in the comment exactly when d plus that minimum stays positive.
Otherwise descend or replay to find the first exit and resume the actual
language rules there. For example, at depth one, `*//*` exits before a new
opener even though the net change is zero. A cut between `*` and `/` can
hide an exit if the pending byte is forgotten.

Run [the model](../../research/comments.py) with `python3 research/comments.py`.
Python 3.14.10, every string of length zero through eight over slash, star
and x. Composition agreed with a direct summary at all 83,653 cuts including
empty sides. For all three incoming byte states and depths 1–5, all 147,615
skip decisions and continuing states agreed with an independent whole-string
tokenizer. Dropping the minimum produced 2,916 unsafe skips. Dropping the
pending byte at depth one changed 5,429 cut decisions. Eight additional
cases straddled an exit at depths 255, 256, 257 and 65,536.

The model uses exact integers. A native implementation needs checked depth
and signed range bounds. This establishes a candidate shortcut **inside an
already identified comment**. It cannot classify an unknown suffix, handle
strings in code or establish a complete Rust lexer. [R7](#experiment-r7)
counts qualifying blocks on ordinary source.

### A limit on streaming Markdown

For the [Markdown link recogniser](../../src/markdown.rs), consider an opening
bracket and an arbitrarily long label over a and b. A later `](u)` makes a
link. A newline instead leaves the opener literal. Until the suffix arrives
the first character's final display is unknown. With B bits of total
retained state there are more possible labels of length B+1 than states.
Two prefixes must collide. Given the same completion, the reader cannot
reproduce both exact labels from that state alone.

This argument assumes no replay, external storage or readable output history.
It limits a proposed unfragmented parser, independent of the current carry
size. Keep literal progress, retained source and settled classifications
separate. A bounded reader can expose an incomplete answer honestly.

## Experiment R7

**Is R5 worth computing eagerly?** Run [comment_corpus.py](../../research/comment_corpus.py)
with `python3 -B research/comment_corpus.py` from the project root.
Requires cached, lockfile-verified proptest 1.12.0 and regex-syntax 0.8.12
source archives. The script reads the [baseline fixture](../baseline.md) and checks the
original source digest before measuring. Across 133 files and 2,593,572 bytes, manual classification
identified 15 non-nested block comments among 41 opener spellings. All nine
local spellings were string content. Compare R5 with the labelled ends.

| Aligned block bytes | Whole blocks skippable / available | Bytes skipped in one full traversal | Eager state-byte steps |
|---:|---:|---:|---:|
| 256 | 55 / 10,067 | 14,080 | 7,731,456 |
| 1,024 | 8 / 2,471 | 8,192 | 7,590,912 |
| 4,096 | 0 / 575 | 0 | 7,065,600 |
| 16,384 | 0 / 121 | 0 | 5,947,392 |

The last column models three passes per full block for all pending-byte
states. Tails and metadata are excluded. This specific corpus gives no
reason to pay that cost at 4 KiB. It says little about generated source
with huge comments. The labels supply context, so this is an opportunity
count, not validation of a general Rust lexer.

## Experiment R12

Can reverse paging reproduce exact styled rows within 64 saved lexer states?
On Darwin 25.6 arm64 build with `cargo build --release --locked`. Run
`python3 -IB research/scroll.py target/release/qat` or pass multiple binaries
to the [probe](../../research/scroll.py). In a 35 × 80 PTY jump into 105,000
Rust functions, then page down four times and back four times. Repeat five
times per starting line. Compare every row including SGR on each return.

| Policy and release SHA-256 prefix | Exact returns | Median µs at line 35 / 5,000 / 100,000 | Owner RSS (KiB) |
|---|---:|---:|---:|
| FIFO `14b1e20a95c0d042` | 0/15 | 64 / 59 / 60 | 1776 |
| Recent and widening grid `fbbba275c0374c86` | 15/15 | 114 / 145 / 397 | 1808 |
| Add local grid `f877d15f472d8ae6` | 15/15 | 113 / 106 / 118 | 1792–1808 |

One paired run. Times include keyboard delivery and Python frame collection
through status output, excluding the jump. The FIFO omits styling on return
and does less work. RSS samples exclude the renderer. The local grid reduces
repeated replay when the viewport exceeds recent capacity. The separate
[PTY suite](../../tests/pager.py) covers off-screen openers, nested comments,
Markdown fences and raw strings.
