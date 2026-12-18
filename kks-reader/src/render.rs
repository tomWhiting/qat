//! Layout and painting for both views.
//!
//! qat-view does the display work: `rows::Line` measures every token
//! (`append_stream`), paints wrapped rows (`paint`) and inverts the current
//! word (`select`); `screen::Screen` in the host repaints only what changed.
//! `Viewport` maps cached rows for scrolling, painting and hit testing.
//! The reader owns word wrapping (LFs honoured by `Line::with_breaks`),
//! voice tracking, view switching and the scrub bar. A prose
//! token wider than a row breaks where qat-view would wrap it
//! (`Line::offset`). Each piece keeps exactly the source bytes it paints,
//! and the heard word is inverted on every row that holds a piece of it.
//! Table cells use the same boundaries when a token exceeds its column.

use std::io::{self, Write};
use std::ops::Range;

use qat_view::rows::{Addressed, Label, Line, RowSink};
use qat_view::viewport::Viewport;

use crate::document::{Block, Kind};
use crate::reader::{Anchor, Now, Reader, View, ViewState};
use crate::rendition::{PromptMode, State, tokens};

mod cache;
#[cfg(test)]
mod cache_tests;
pub(crate) use cache::Cache;
pub use cache::Display;

const RESET: &[u8] = b"\x1b[0m";
const BOLD: &[u8] = b"\x1b[0;1m";
const CODE: &[u8] = b"\x1b[0;36m";
const DIM: &[u8] = b"\x1b[0;2m";
const MARK: &str = "\x1b[0;33m▌\x1b[0m ";
const FLAG: &str = "\x1b[0;31m!\x1b[0m ";
const MAX_TEXT: usize = 78;

/// Display width, as qat-view will paint it.
fn width(bytes: &[u8]) -> usize {
    Line::plain(bytes, 1 << 20, Label::Off)
        .append_stream(&mut io::sink(), None, usize::MAX)
        .ok()
        .flatten()
        .map_or(bytes.len(), |(_, column)| column)
}

/// A token's place in the source text and on the screen.
#[derive(Clone, Debug)]
pub struct Tok {
    /// Bytes of the item's own text painted by this piece.
    pub src: Range<usize>,
    /// Bytes of the styled, wrapped item.
    pub out: Range<usize>,
    pub row: usize,
    /// Zero-based screen columns.
    pub cols: Range<usize>,
}

/// One block, or one group of sentences sharing their references.
#[derive(Default)]
pub struct Item {
    pub bytes: Vec<u8>,
    pub toks: Vec<Tok>,
    /// Source offset at which each wrapped row starts.
    pub row_src: Vec<usize>,
    pub marked: bool,
    /// First highlighted fragment for callers using the single-row API.
    pub select: Option<Range<usize>>,
    /// One styled range per row of the current word, excluding padding.
    #[expect(
        clippy::disallowed_types,
        reason = "only rows touched by the timed word"
    )]
    pub highlights: Vec<(usize, Range<usize>)>,
    /// Spoken view: (sentence index, offset of its text in the group).
    pub sentences: Vec<(usize, usize)>,
}

struct Builder {
    item: Item,
    cols: usize,
    used: usize,
    fresh: bool,
    style: Vec<u8>,
    pad: String,
}

impl Builder {
    fn new(cols: usize, left: usize) -> Self {
        #[cfg(test)]
        cache_tests::BUILDS.update(|count| count + 1);
        Self {
            item: Item::default(),
            cols,
            used: 0,
            fresh: true,
            style: RESET.to_vec(),
            pad: " ".repeat(left),
        }
    }

    /// Start a row: left pad, two gutter cells, then `indent` spaces.
    fn row(&mut self, src: usize, mark: &str, indent: usize) {
        // Leave space for a double-width character after the gutter.
        let indent = indent.min(self.cols.saturating_sub(self.pad.len() + 4));
        if !self.item.row_src.is_empty() {
            self.item.bytes.push(b'\n');
        }
        self.item.row_src.push(src);
        self.item.bytes.extend_from_slice(self.pad.as_bytes());
        self.item.bytes.extend_from_slice(mark.as_bytes());
        self.item.bytes.extend_from_slice(&self.style);
        self.item.bytes.extend(std::iter::repeat_n(b' ', indent));
        self.used = self.pad.len() + 2 + indent;
        self.fresh = true;
    }

    fn style(&mut self, sgr: &[u8]) {
        self.style = sgr.to_vec();
        self.item.bytes.extend_from_slice(sgr);
    }

    fn put(&mut self, text: &[u8], cells: usize, src: Range<usize>) {
        let start = self.item.bytes.len();
        self.item.bytes.extend_from_slice(text);
        self.item.toks.push(Tok {
            src,
            out: start..self.item.bytes.len(),
            row: self.item.row_src.len() - 1,
            cols: self.used..self.used + cells,
        });
        self.used += cells;
        self.fresh = false;
    }

    /// Add one token after `gap` spaces, wrapping first if it does not fit.
    fn word(&mut self, token: &str, src: Range<usize>, gap: usize, mark: &str, indent: usize) {
        let clean = sanitize(token);
        let gap = if self.fresh { 0 } else { gap };
        if !self.fresh && !fits(&clean, self.cols.saturating_sub(self.used + gap)) {
            self.row(src.start, mark, indent);
        } else {
            self.item.bytes.extend(std::iter::repeat_n(b' ', gap));
            self.used += gap;
        }
        // Wider than the room left breaks where qat-view wraps, so joined
        // and combining sequences stay whole. Each piece and each
        // continuation row records its own source bytes. Every probe stops
        // at the first wrapped row, and both cursors only move forward.
        let (mut at, mut from) = (0, src.start);
        while at < clean.len() {
            let rest = &clean[at..];
            let room = self.cols.saturating_sub(self.used);
            let cut = piece_len(rest, room);
            let piece = &rest[..cut];
            let to = from + source_len(&token[from - src.start..], cut);
            self.put(piece.as_bytes(), width(piece.as_bytes()), from..to);
            at += cut;
            from = to;
            if at < clean.len() {
                self.row(to, mark, indent);
            }
        }
    }

    /// Reflowed prose. `hang` indents continuation rows.
    fn prose(&mut self, text: &str, base: usize, mark: &str, indent: usize, hang: usize) {
        for range in tokens(text) {
            let src = base + range.start..base + range.end;
            self.word(&text[range], src, 1, mark, indent + hang);
        }
    }

    /// The row that keeps paragraphs apart.
    fn spacer(&mut self, src: usize) {
        self.style(RESET);
        self.row(src, "  ", 0);
    }

    /// A table as aligned columns under a ruled header. Cells wrap inside
    /// their own column and each row carries its own mark. Returns the
    /// first marked screen row, or `None` when the columns cannot fit and
    /// nothing was written.
    fn table(&mut self, text: &str, rows: &[Vec<Range<usize>>], marks: &[bool]) -> Option<usize> {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let origin = self.pad.len() + 2;
        let avail = self.cols.saturating_sub(origin);
        let gaps = 2 * (columns - 1);
        if columns * 3 + gaps > avail {
            return None;
        }
        let mut widths = vec![1_usize; columns];
        for row in rows {
            for (c, cell) in row.iter().enumerate() {
                if !cell.is_empty() {
                    let wide = width(sanitize(&text[cell.clone()]).as_bytes());
                    widths[c] = widths[c].max(wide);
                }
            }
        }
        while widths.iter().sum::<usize>() + gaps > avail {
            let Some(widest) = widths.iter_mut().max_by_key(|w| **w).filter(|w| **w > 3) else {
                break;
            };
            *widest -= 1;
        }
        let starts: Vec<usize> = widths
            .iter()
            .scan(origin, |at, w| {
                let start = *at;
                *at += w + 2;
                Some(start)
            })
            .collect();
        let wrapped: Vec<Vec<Vec<Vec<Piece>>>> = rows
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .map(|(c, cell)| wrap(&text[cell.clone()], cell.start, widths[c]))
                    .collect()
            })
            .collect();
        // Once any cell wraps, a blank row keeps the table rows apart.
        let loose = wrapped.iter().flatten().any(|lines| lines.len() > 1);
        let total = widths.iter().sum::<usize>() + gaps;
        let mut first = None;
        let mut src = 0;
        for (r, cells) in wrapped.iter().enumerate() {
            let on = marks.get(r).copied().unwrap_or(false);
            let mark = if on { MARK } else { "  " };
            src = rows[r].first().map_or(src, |c| c.start.max(src));
            if loose && r > 1 {
                self.style(RESET);
                // The separator owns the byte before the row's first cell.
                self.row(src.saturating_sub(1), "  ", 0);
            }
            self.style(if r == 0 { BOLD } else { RESET });
            let height = cells.iter().map(Vec::len).max().unwrap_or(0).max(1);
            for k in 0..height {
                let leading = cells.iter().find_map(|lines| lines.get(k)?.first());
                self.row(leading.map_or(src, |piece| piece.2.start), mark, 0);
                if on && first.is_none() {
                    first = Some(self.item.row_src.len() - 1);
                }
                for (c, lines) in cells.iter().enumerate() {
                    let Some(line) = lines.get(k) else {
                        continue;
                    };
                    for (n, (piece, wide, at)) in line.iter().enumerate() {
                        let to = if n == 0 { starts[c] } else { self.used + 1 };
                        let fill = to.saturating_sub(self.used);
                        self.item.bytes.extend(std::iter::repeat_n(b' ', fill));
                        self.used = self.used.max(to);
                        self.put(piece.as_bytes(), *wide, at.clone());
                    }
                }
            }
            if r == 0 {
                self.style(DIM);
                self.row(text.find('\n').map_or(src, |end| end + 1), "  ", 0);
                self.item
                    .bytes
                    .extend_from_slice("─".repeat(total).as_bytes());
                self.used += total;
            }
        }
        self.style(RESET);
        Some(first.unwrap_or(0))
    }
}

/// A piece of a table cell: its text, its width in cells and the source
/// bytes it came from.
type Piece = (String, usize, Range<usize>);

/// One table cell as lines of pieces no wider than `room` cells.
fn wrap(text: &str, base: usize, room: usize) -> Vec<Vec<Piece>> {
    let mut lines: Vec<Vec<Piece>> = Vec::new();
    let mut used = 0;
    for range in tokens(text) {
        let src = base + range.start..base + range.end;
        let token = &text[range];
        let clean = sanitize(token);
        let mut from = src.start;
        let mut rest = clean.as_str();
        while !rest.is_empty() {
            if lines.is_empty() || (used > 0 && !fits(rest, room.saturating_sub(used + 1))) {
                lines.push(Vec::new());
                used = 0;
            }
            let gap = usize::from(used > 0);
            let cut = piece_len(rest, room.saturating_sub(used + gap));
            let (head, tail) = rest.split_at(cut);
            let to = from + source_len(&token[from - src.start..], cut);
            let cells = width(head.as_bytes());
            if let Some(line) = lines.last_mut() {
                line.push((head.to_owned(), cells, from..to));
            }
            from = to;
            used = if tail.is_empty() {
                used + gap + cells
            } else {
                room
            };
            rest = tail;
        }
    }
    lines
}

/// The cells of a pipe table as byte ranges of `text`, one list per row,
/// without the delimiter row. `None` unless the first line has a pipe and
/// the second is a delimiter row.
fn grid(text: &str) -> Option<Vec<Vec<Range<usize>>>> {
    let mut lines = Vec::new();
    let mut at = 0;
    for line in text.split('\n') {
        lines.push((at, line));
        at += line.len() + 1;
    }
    let rule = lines.get(1)?.1.trim();
    if !lines[0].1.contains('|')
        || !rule.contains('-')
        || !rule
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
    {
        return None;
    }
    let mut rows = Vec::new();
    for (i, (base, line)) in lines.iter().enumerate() {
        if i != 1 {
            rows.push(cells(line, *base));
        }
    }
    Some(rows)
}

/// One table line split at unescaped pipes, each cell trimmed.
fn cells(line: &str, base: usize) -> Vec<Range<usize>> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    for i in 0..=bytes.len() {
        if i == bytes.len() || (bytes[i] == b'|' && (i == 0 || bytes[i - 1] != b'\\')) {
            let raw = &line[start..i];
            let lead = raw.len() - raw.trim_start().len();
            let from = base + start + lead;
            out.push(from..from + raw.trim().len());
            start = i + 1;
        }
    }
    // Outer pipes leave an empty cell at each end.
    if line.trim_end().ends_with('|') {
        out.pop();
    }
    if line.trim_start().starts_with('|') && !out.is_empty() {
        out.remove(0);
    }
    out
}

/// Letters and digits of a token in lower case, for literal comparison.
fn plain(token: &str) -> String {
    token
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Which table rows carry the mark. A direct reading knows the row of the
/// word it speaks. A rewrite is mapped to the whole table, so the rows
/// sharing the most words with the sentence being spoken are marked, and
/// every row when none shares any.
fn row_marks(
    text: &str,
    rows: &[Vec<Range<usize>>],
    exact: Option<&Range<usize>>,
    sentence: &str,
) -> Vec<bool> {
    if let Some(word) = exact {
        let at = rows
            .iter()
            .rposition(|row| row.first().is_some_and(|c| c.start <= word.start))
            .unwrap_or(0);
        return (0..rows.len()).map(|r| r == at).collect();
    }
    let said: Vec<String> = tokens(sentence)
        .into_iter()
        .map(|t| plain(&sentence[t]))
        .filter(|w| w.len() > 1)
        .collect();
    let scores: Vec<usize> = rows
        .iter()
        .map(|row| {
            let have: Vec<String> = row
                .iter()
                .flat_map(|cell| {
                    let cell = &text[cell.clone()];
                    tokens(cell).into_iter().map(move |t| plain(&cell[t]))
                })
                .collect();
            said.iter().filter(|w| have.contains(w)).count()
        })
        .collect();
    let best = scores.iter().copied().max().unwrap_or(0);
    scores.iter().map(|s| best == 0 || *s == best).collect()
}

/// The one token inside `within` that is literally the word being spoken.
/// Nothing when the word is absent or appears more than once: a rewrite
/// has no word positions in the original, so none is guessed.
fn literal(text: &str, within: &[Range<usize>], spoken: &str) -> Option<Range<usize>> {
    let want = plain(spoken);
    if want.is_empty() {
        return None;
    }
    let mut found = None;
    for area in within {
        let part = &text[area.clone()];
        for t in tokens(part) {
            if plain(&part[t.clone()]) == want {
                if found.is_some() {
                    return None;
                }
                found = Some(area.start + t.start..area.start + t.end);
            }
        }
    }
    found
}

fn piece_len(rest: &str, room: usize) -> usize {
    let cut = Line::plain(rest.as_bytes(), room.max(1), Label::Off).offset(1);
    if cut == 0 {
        // Even if a single cluster is too wide, make progress.
        rest.chars().next().map_or(rest.len(), char::len_utf8)
    } else {
        cut
    }
}

/// Source bytes of `token` whose sanitized form is the first `clean` bytes.
fn source_len(token: &str, clean: usize) -> usize {
    let mut seen = 0;
    for (i, c) in token.char_indices() {
        if seen >= clean {
            return i;
        }
        seen += if c == '\u{1b}' {
            '\u{241b}'.len_utf8()
        } else {
            c.len_utf8()
        };
    }
    token.len()
}

/// Whether `clean` fits in `room` cells without wrapping. The probe stops
/// at the first wrapped cell, so its cost is bounded by `room`.
fn fits(clean: &str, room: usize) -> bool {
    room > 0 && Line::plain(clean.as_bytes(), room, Label::Off).offset(1) == clean.len()
}

/// Keep document bytes from acting as terminal controls or styles.
fn sanitize(token: &str) -> String {
    token
        .chars()
        .map(|c| if c == '\u{1b}' { '\u{241b}' } else { c })
        .collect()
}

pub struct Layout {
    pub items: Vec<Item>,
    /// Flat row index at which each item starts.
    pub starts: Vec<usize>,
    pub total: usize,
    /// Item and row of the passage being heard.
    pub current: Option<(usize, usize)>,
    pub body: usize,
}

impl Layout {
    fn viewport(&self) -> Viewport<'_> {
        Viewport {
            starts: &self.starts,
            total: self.total,
            height: self.body,
        }
    }
}

#[must_use]
pub const fn body_rows(rows: usize) -> usize {
    if rows >= 5 {
        rows - 2
    } else {
        rows.saturating_sub(1)
    }
}

fn geometry(cols: usize) -> (usize, usize) {
    let text = cols.saturating_sub(2).clamp(8, MAX_TEXT);
    let left = cols.saturating_sub(text + 2) / 2;
    (left, left + 2 + text)
}

fn note(text: &str, cols: usize) -> Item {
    let (left, right) = geometry(cols);
    let mut b = Builder::new(right, left);
    b.style(DIM);
    b.row(0, "  ", 0);
    b.prose(text, 0, "  ", 0, 0);
    b.spacer(text.len());
    b.item
}

// Layout a single independently wrapped unit. Playback changes can
// replace its marks without touching the rest of the document.
fn original(reader: &Reader, block: &Block, now: &Now) -> (Item, usize) {
    let (left, right) = geometry(reader.body_cols());
    let word = source_word(reader, now);
    let said = reader
        .rendition()
        .and_then(|r| r.sentences.get(now.sentence?))
        .map_or("", |s| s.text.as_str());

    let marked = now.blocks.contains(&block.id);
    let mark = if marked { MARK } else { "  " };
    let text = String::from_utf8_lossy(reader.doc.raw(block));
    let exact = word
        .as_ref()
        .filter(|w| w.start >= block.span.start && w.end <= block.span.end)
        .map(|w| w.start - block.span.start..w.end - block.span.start);
    let grid = if matches!(block.kind, Kind::Paragraph) {
        grid(&text)
    } else {
        None
    };
    let marks: Vec<bool> = match &grid {
        Some(rows) if marked => row_marks(&text, rows, exact.as_ref(), said),
        Some(rows) => vec![false; rows.len()],
        None => Vec::new(),
    };
    // The word inverted in the text itself: the exact source
    // word on a direct reading, otherwise only a literal,
    // unambiguous occurrence of the spoken word.
    let target = if !marked {
        None
    } else if exact.is_some() {
        exact.clone()
    } else {
        let within: Vec<Range<usize>> = match &grid {
            Some(rows) => rows
                .iter()
                .zip(&marks)
                .filter(|(_, on)| **on)
                .flat_map(|(row, _)| row.iter().cloned())
                .collect(),
            None => vec![0..text.len()],
        };
        literal(&text, &within, &now.word_text)
    };
    let mut b = Builder::new(right, left);
    let table = grid.as_ref().and_then(|rows| b.table(&text, rows, &marks));
    let lead = table.unwrap_or(0);
    if table.is_none() {
        match block.kind {
            Kind::Heading(_) => {
                b.style(BOLD);
                b.row(0, mark, 0);
                b.prose(&text, 0, mark, 0, 0);
            }
            Kind::Paragraph => {
                b.row(0, mark, 0);
                b.prose(&text, 0, mark, 0, 0);
            }
            Kind::ListItem { depth, .. } => {
                let indent = usize::from(depth.min(6)) * 2;
                let hang = text
                    .trim_start()
                    .split_whitespace()
                    .next()
                    .map_or(0, |m| width(m.as_bytes()) + 1)
                    .min(6);
                b.row(0, mark, indent);
                let mut first = true;
                for range in tokens(&text) {
                    let hang = if first { 0 } else { hang };
                    first = false;
                    b.word(&text[range.clone()], range, 1, mark, indent + hang);
                }
            }
            Kind::Code => {
                b.style(CODE);
                let mut at = 0;
                for line in text.split('\n') {
                    let lead = line.len() - line.trim_start().len();
                    b.row(at, mark, 2 + lead.min(40));
                    let mut end = lead;
                    for range in tokens(line) {
                        let gap = line[end..range.start].chars().count();
                        end = range.end;
                        let src = at + range.start..at + range.end;
                        b.word(&line[range], src, gap, mark, 2);
                    }
                    at += line.len() + 1;
                }
            }
        }
    }
    b.spacer(text.len());
    let mut item = b.item;
    item.marked = marked;
    if marked {
        if let Some(range) = target {
            highlight(&mut item, 0, &text, 0, range);
        }
    }
    (item, lead)
}

fn spoken(reader: &Reader, i: usize, now: &Now) -> Item {
    let (left, right) = geometry(reader.body_cols());
    let sentences = reader.rendition().map_or(&[][..], |r| &r.sentences[..]);

    let mut j = i + 1;
    while j < sentences.len()
        && sentences[j].refs == sentences[i].refs
        && sentences[j].flags.is_empty()
    {
        j += 1;
    }
    let group = &sentences[i..j];
    let marked = now.sentence.is_some_and(|s| (i..j).contains(&s));
    let flagged = group.iter().any(|s| !s.flags.is_empty());
    let mark = if marked {
        MARK
    } else if flagged {
        FLAG
    } else {
        "  "
    };
    let mut b = Builder::new(right, left);
    b.row(0, mark, 0);
    let mut base = 0;
    for (k, sentence) in group.iter().enumerate() {
        b.style(if sentence.timing.is_some() {
            RESET
        } else {
            DIM
        });
        b.item.sentences.push((i + k, base));
        let first = b.item.toks.len();
        b.prose(&sentence.text, base, mark, 0, 0);
        if now.sentence == Some(i + k) {
            let range = now
                .word
                .and_then(|w| sentence.timing.as_ref()?.words.get(w))
                .map(|w| base + w.range.start..base + w.range.end);
            if let Some(range) = range {
                highlight(&mut b.item, first, &sentence.text, base, range);
            }
        }
        base += sentence.text.len() + 1;
    }
    b.spacer(base);
    let mut item = b.item;
    item.marked = marked;

    item
}

fn current_row(item: &Item, lead: usize) -> usize {
    item.highlights.first().map_or(lead, |f| f.0)
}

impl Layout {
    fn push(&mut self, item: Item, lead: usize) {
        if item.marked && self.current.is_none() {
            self.current = Some((self.items.len(), current_row(&item, lead)));
        }
        self.starts.push(self.total);
        self.total += item.row_src.len();
        self.items.push(item);
    }

    fn extend_spoken(&mut self, reader: &Reader, now: &Now, mut i: usize) {
        while reader.rendition().is_some_and(|r| i < r.sentences.len()) {
            let item = spoken(reader, i, now);
            i += item.sentences.len();
            self.push(item, 0);
        }
        if self.items.is_empty() {
            self.push(note("Waiting for the first sentence.", reader.body_cols()), 0);
        }
    }
}

#[must_use]
pub fn layout(reader: &Reader, view: View, now: &Now) -> Layout {
    let mut image = Layout {
        items: Vec::new(),
        starts: Vec::new(),
        total: 0,
        current: None,
        body: body_rows(reader.rows),
    };
    match view {
        View::Original if !reader.doc.available => image.push(
            note(
                "Original unavailable: this session kept only the spoken script.",
                reader.body_cols(),
            ),
            0,
        ),
        View::Original => {
            for block in &reader.doc.blocks {
                let (item, lead) = original(reader, block, now);
                image.push(item, lead);
            }
        }
        View::Spoken => image.extend_spoken(reader, now, 0),
    }
    image
}

/// A speech engine can time parts of a single token separately. Intersect
/// the timing with each piece while its original spelling is available.
fn highlight(item: &mut Item, first: usize, text: &str, base: usize, word: Range<usize>) {
    for t in &item.toks[first..] {
        let start = word.start.max(t.src.start);
        let end = word.end.min(t.src.end);
        if start >= end {
            continue;
        }
        let painted = |at: usize| {
            let prefix = &text.as_bytes()[t.src.start - base..at - base];
            // Each escaped ESC expands from one byte to three.
            t.out.start + prefix.len() + 2 * prefix.iter().filter(|&&b| b == 0x1b).count()
        };
        let range = painted(start)..painted(end);
        if let Some((_, prior)) = item.highlights.last_mut().filter(|(row, _)| *row == t.row) {
            prior.end = range.end;
        } else {
            item.highlights.push((t.row, range));
        }
    }
    item.select = item.highlights.first().map(|(_, range)| range.clone());
}

/// On the direct path a spoken word is an exact run of original bytes.
fn source_word(reader: &Reader, now: &Now) -> Option<Range<usize>> {
    let sentence = &reader.rendition()?.sentences[now.sentence?];
    let source = sentence.source.as_ref()?;
    let word = sentence.timing.as_ref()?.words.get(now.word?)?;
    Some(source.start + word.range.start..source.start + word.range.end)
}

/// First visible flat row of a view.
#[must_use]
pub fn top(reader: &Reader, view: View, lay: &Layout) -> usize {
    let state = &reader.views[view.index()];
    if state.follow {
        if let Some((item, row)) = lay.current {
            let lead = lay.body / 3;
            let target = lay.starts[item] + row;
            let mut top = lay.starts[item].saturating_sub(lead);
            if target + 1 >= top + lay.body {
                top = target.saturating_sub(lay.body / 2);
            }
            return top.min(lay.viewport().bottom());
        }
    }
    if lay.items.is_empty() {
        return 0;
    }
    let index = state.anchor.item.min(lay.items.len() - 1);
    let item = &lay.items[index];
    let rows = &item.row_src;
    let row = state.anchor.row(rows).unwrap_or(0);
    // A wider table can bring an earlier column back onto the held
    // row. In that case the row's leading byte belongs to another cell.
    if rows.get(row) != Some(&state.anchor.offset) {
        if let Some(piece) = item
            .toks
            .iter()
            .find(|t| t.src.contains(&state.anchor.offset))
        {
            return lay.starts[index] + piece.row;
        }
    }
    lay.starts[index] + row
}

#[derive(Clone, Copy, Debug)]
pub enum Scroll {
    Lines(i64),
    Pages(i64),
    Top,
    Bottom,
}

/// Move the shown view and detach it from the voice. Playback is not
/// consulted or changed.
pub fn scroll(reader: &mut Reader, by: Scroll) {
    scroll_with(reader, by, &mut Cache::default());
}

pub(crate) fn scroll_with(reader: &mut Reader, by: Scroll, cache: &mut Cache) {
    if reader.help {
        return;
    }
    let now = reader.now();
    let view = reader.view;
    let lay = cache.get(reader, &now);
    if lay.items.is_empty() {
        return;
    }
    let viewport = lay.viewport();
    let at = top(reader, view, lay);
    let flat = match by {
        Scroll::Lines(n) => viewport.scroll(at, n),
        Scroll::Pages(n) => {
            let page = i64::try_from(lay.body.saturating_sub(1).max(1)).unwrap_or(i64::MAX);
            viewport.scroll(at, n.saturating_mul(page))
        }
        Scroll::Top => 0,
        Scroll::Bottom => viewport.bottom(),
    };
    let Some((item, row)) = viewport.locate(flat) else {
        return;
    };
    let offset = lay.items[item].row_src[row];
    reader.views[view.index()] = ViewState {
        follow: false,
        anchor: Anchor { item, offset },
    };
}

pub struct Bar {
    pub label: String,
    /// Zero-based first column and width of the scrub bar.
    pub col: usize,
    pub width: usize,
    /// Cells that stand for existing audio. While a reply is arriving the
    /// last tenth of the bar stands for audio still to come.
    pub span: usize,
    pub tail: String,
}

fn clock(ms: u64) -> String {
    format!("{:02}:{:02}", ms / 60_000, ms / 1000 % 60)
}

/// The one status row: state, elapsed and total time, scrub bar, place.
#[must_use]
pub fn bar(reader: &Reader, now: &Now) -> Bar {
    let rendition = reader.rendition();
    let generated = reader.generated_ms();
    let live = rendition.is_some_and(|r| r.state == State::Live);
    let icon = if reader.failure.is_some() {
        "✖"
    } else if reader.paused() {
        "⏸"
    } else if now.pos_ms >= generated && live {
        "…"
    } else if now.pos_ms >= generated {
        "■"
    } else {
        "▶"
    };
    // Fixed width: one icon cell, two clocks. Nothing after the track, so
    // the track never moves or resizes as words, pauses or views change.
    let label = format!("{icon} {} / {} ", clock(now.pos_ms), clock(generated));
    let used = label.chars().count();
    let width = reader.cols.saturating_sub(used).max(1);
    Bar {
        label,
        col: used,
        width,
        span: width,
        tail: String::new(),
    }
}

/// The dim line above the bar: failures, messages, what is playing.
fn info(reader: &Reader) -> String {
    if let Some((stage, reason)) = &reader.failure {
        return format!("{stage} failed: {reason} · the text is kept · q quits");
    }
    if !reader.message.is_empty() {
        return reader.message.clone();
    }
    let Some(rendition) = reader.rendition() else {
        return String::new();
    };
    // Only what needs attention. Otherwise the row holds the controls.
    let mut parts = Vec::new();
    match &rendition.state {
        State::Interrupted(_) => parts.push("incomplete reply".to_owned()),
        State::Failed { stage, .. } => parts.push(format!("{stage} failed")),
        State::Live | State::Complete => {}
    }
    let flags = rendition.flags.len()
        + rendition
            .sentences
            .iter()
            .map(|s| s.flags.len())
            .sum::<usize>();
    if flags > 0 {
        parts.push(format!("{flags} mapping problem(s), marked !"));
    }
    if matches!(rendition.mode, PromptMode::Untagged | PromptMode::Legacy) {
        parts.push("unaligned: no source positions".into());
    }
    if reader.simulated() {
        parts.push("simulated playback, no audio device".into());
    }
    parts.join(" · ")
}

const HELP: [&str; 11] = [
    "Space   pause or resume",
    "t       switch between the original and the spoken text",
    "i       toggle word emphasis within the current section",
    "h  l    previous, next sentence      r  replay this sentence",
    "[  ]    back, forward five seconds   a  start again",
    "j  k    one line, also arrows, wheel PgDn PgUp b  one page",
    "g  G    top, bottom                  f  follow the voice again",
    "click   the bar, or a word that has been spoken, to jump there",
    "n       next rendition               w  save",
    "Tab     saved messages, also a press on the left edge",
    "?       close this help              q  quit",
];

fn clip(text: &str, cols: usize) -> String {
    text.chars().take(cols).collect()
}

/// Paint one whole frame: body rows in order, then the info and status
/// rows. Only cursor addresses and SGR are emitted, as `Screen` requires.
///
/// # Errors
/// Propagates write failures.
pub fn frame(reader: &Reader, out: &mut impl Write) -> io::Result<()> {
    frame_rows(reader, &mut Addressed(out))
}

/// As [`frame`], into typed rows.
///
/// # Errors
/// Propagates row and write failures.
pub fn frame_rows(reader: &Reader, out: &mut impl RowSink) -> io::Result<()> {
    frame_with(reader, out, &mut Cache::default())
}

/// Put the host's side rows before the body. Rows the body skips still
/// show their side, and all of them are written before the info row.
struct Beside<'a, S> {
    out: &'a mut S,
    rows: &'a [Vec<u8>],
    next: usize,
}

impl<S: RowSink> RowSink for Beside<'_, S> {
    fn writer(&mut self, index: usize) -> io::Result<impl Write + '_> {
        while self.next < index.min(self.rows.len()) {
            let at = self.next;
            self.out.writer(at)?.write_all(&self.rows[at])?;
            self.next += 1;
        }
        self.next = index + 1;
        let mut row = self.out.writer(index)?;
        if let Some(side) = self.rows.get(index) {
            row.write_all(side)?;
        }
        Ok(row)
    }
}

fn frame_with(reader: &Reader, out: &mut impl RowSink, cache: &mut Cache) -> io::Result<()> {
    let out = &mut Beside {
        out,
        rows: &reader.side.rows,
        next: 0,
    };
    let now = reader.now();
    let body = body_rows(reader.rows);
    if reader.covered() {
        // The side rows fill the body.
    } else if reader.help {
        for (i, line) in HELP.iter().enumerate().take(body) {
            write!(
                out.writer(i)?,
                "  {}",
                clip(line, reader.body_cols().saturating_sub(2))
            )?;
        }
    } else {
        let lay = cache.get(reader, &now);
        let flat = top(reader, reader.view, lay);
        let (mut index, mut skip) = lay.viewport().locate(flat).unwrap_or_default();
        let mut painted = 0;
        while painted < body {
            let Some(item) = lay.items.get(index) else {
                break;
            };
            // Paint in runs: each emphasised row alone with its own
            // selection, the rows between them without one.
            let mut marks = item
                .highlights
                .iter()
                .filter(|(r, _)| *r >= skip)
                .peekable();
            let mut row = skip;
            while painted < body {
                let next = if reader.emphasize_word {
                    marks.peek().copied()
                } else {
                    None
                };
                let mut line = Line::new(&item.bytes, reader.body_cols(), Label::Off).with_breaks();
                let limit = match next {
                    Some((r, select)) if *r == row => {
                        line.select(select.clone());
                        marks.next();
                        1
                    }
                    Some((r, _)) => r - row,
                    None => body - painted,
                };
                let n = line.paint_rows(out, row, painted, limit.min(body - painted))?;
                painted += n;
                row += n;
                if n < limit {
                    break;
                }
            }
            skip = 0;
            index += 1;
        }
    }
    if reader.rows >= 5 {
        write!(
            out.writer(reader.rows - 2)?,
            "\x1b[0;2m{}\x1b[0m",
            clip(&info(reader), reader.cols)
        )?;
    }
    let bar = bar(reader, &now);
    let generated = reader.generated_ms();
    let span = bar.span;
    let cell = |ms: u64| {
        if generated == 0 {
            0
        } else {
            usize::try_from(ms.min(generated) * span as u64 / generated)
                .unwrap_or(0)
                .min(span - 1)
        }
    };
    let knob = cell(now.pos_ms);
    let heard = cell(reader.played_ms.get(reader.active).copied().unwrap_or(0));
    let mut cells = String::new();
    for i in 0..bar.width {
        cells.push(if i == knob {
            '●'
        } else if i >= span || generated == 0 {
            '·'
        } else if i <= heard {
            '━'
        } else {
            '─'
        });
    }
    write!(
        out.writer(
            reader
                .rows
                .checked_sub(1)
                .ok_or(io::ErrorKind::InvalidInput)?
        )?,
        "{}{}{}",
        bar.label,
        cells,
        bar.tail
    )
}

/// Where a click lands, as a seek target. Bar cells map to their centre.
#[must_use]
pub fn hit(reader: &Reader, row: usize, col: usize) -> Option<u64> {
    hit_with(reader, row, col, &mut Cache::default())
}

pub(crate) fn hit_with(reader: &Reader, row: usize, col: usize, cache: &mut Cache) -> Option<u64> {
    let now = reader.now();
    let col = col.checked_sub(1)?;
    if row == reader.rows {
        let bar = bar(reader, &now);
        let cell = col.checked_sub(bar.col).filter(|c| *c < bar.width)?;
        let generated = reader.generated_ms();
        return Some(generated * (2 * cell as u64 + 1) / (2 * bar.span as u64));
    }
    if reader.help || row == 0 || row > body_rows(reader.rows) {
        return None;
    }
    if reader.covered() {
        return None;
    }
    let col = col.checked_sub(reader.side.cols)?;
    let lay = cache.get(reader, &now);
    let flat = top(reader, reader.view, lay) + row - 1;
    let (index, local) = lay.viewport().locate(flat)?;
    let item = lay.items.get(index)?;
    let tok = item
        .toks
        .iter()
        .find(|t| t.row == local && t.cols.contains(&col))?;
    let rendition = reader.rendition()?;
    // The sentence the token belongs to, and where its text starts in the
    // token's own coordinates.
    let (sentence, base) = match reader.view {
        View::Spoken => *item
            .sentences
            .iter()
            .rev()
            .find(|(_, base)| *base <= tok.src.start)?,
        View::Original => {
            // Only a direct reading knows which original bytes it speaks.
            let block = reader.doc.blocks.get(index)?.span.start;
            let at = block + tok.src.start;
            let found = rendition
                .sentences
                .iter()
                .position(|s| s.source.as_ref().is_some_and(|r| r.contains(&at)))?;
            let start = rendition.sentences[found].source.as_ref()?.start;
            if start < block {
                return None;
            }
            (found, start - block)
        }
    };
    let timing = rendition.sentences[sentence].timing.as_ref()?;
    let touched = |w: &&crate::rendition::Word| {
        w.range.start + base < tok.src.end && tok.src.start < w.range.end + base
    };
    let before = |w: &&crate::rendition::Word| w.range.end + base <= tok.src.start;
    Some(
        timing
            .words
            .iter()
            .find(touched)
            .or_else(|| timing.words.iter().rev().find(before))
            .map_or(timing.start_ms, |w| w.start_ms),
    )
}

/// One line of facts about what a frame shows, for traces and checks.
#[must_use]
pub fn describe(reader: &Reader) -> String {
    describe_with(reader, &mut Cache::default())
}

fn describe_with(reader: &Reader, cache: &mut Cache) -> String {
    let now = reader.now();
    let lay = cache.get(reader, &now);
    let flat = top(reader, reader.view, lay);
    let state = &reader.views[reader.view.index()];
    let blocks: Vec<String> = now.blocks.iter().map(ToString::to_string).collect();
    format!(
        "view={} pos={} paused={} sentence={} word={} exact={} blocks={} follow={} top={} \
         generated={} played={} rendition={} size={}x{} help={} failure={}",
        reader.view.name(),
        now.pos_ms,
        u8::from(reader.paused()),
        now.sentence.map_or("-".into(), |s| s.to_string()),
        if now.word_text.is_empty() {
            "-"
        } else {
            &now.word_text
        },
        u8::from(now.exact),
        if blocks.is_empty() {
            "-".into()
        } else {
            blocks.join(",")
        },
        u8::from(state.follow),
        flat,
        reader.generated_ms(),
        reader.played_ms.get(reader.active).copied().unwrap_or(0),
        reader.active + 1,
        reader.cols,
        reader.rows,
        u8::from(reader.help),
        reader.failure.as_ref().map_or("-", |f| f.0.as_str()),
    )
}

/// A painted frame as plain rows, with the inverted text of each row.
/// Understands exactly what `frame` emits: row addresses and SGR.
#[must_use]
pub fn rows_of(frame: &[u8], rows: usize) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(frame);
    let mut out = vec![(String::new(), String::new()); rows];
    let mut row = 0;
    let mut inverse = false;
    let mut rest = text.as_ref();
    while let Some(c) = rest.chars().next() {
        if let Some(sequence) = rest.strip_prefix("\x1b[") {
            let end = sequence
                .find(|c: char| !c.is_ascii_digit() && c != ';')
                .unwrap_or(sequence.len());
            let (params, tail) = sequence.split_at(end);
            match tail.chars().next() {
                Some('H') => {
                    row = params
                        .split(';')
                        .next()
                        .and_then(|n| n.parse::<usize>().ok())
                        .map_or(0, |n| n.saturating_sub(1));
                }
                Some('m') if params == "7" => inverse = true,
                Some('m') if params == "27" || params.starts_with('0') => inverse = false,
                _ => {}
            }
            rest = &tail[tail.len().min(1)..];
            continue;
        }
        if let Some(cells) = out.get_mut(row) {
            cells.0.push(c);
            if inverse {
                cells.1.push(c);
            }
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}
