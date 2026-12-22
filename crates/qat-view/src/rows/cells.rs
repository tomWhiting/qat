//! Display units. A tab advances to the next eight-column stop, clipped to
//! the right margin. Only a subsequent printable unit starts another row.

use std::io::{self, Write};
use std::ops::Range;

use super::Line;

pub(super) enum Paint<'a> {
    Text(&'a [u8]),
    Style(&'a [u8]),
    Spaces(usize),
    Control(u8),
    Invalid(u8),
}

impl Paint<'_> {
    pub(super) fn write(&self, out: &mut impl Write) -> io::Result<()> {
        match *self {
            Self::Text(s) | Self::Style(s) => out.write_all(s),
            Self::Spaces(n) => out.write_all(&b"        "[..n]),
            Self::Control(b) => out.write_all(&[b'^', b ^ 0x40]),
            Self::Invalid(b) => write!(out, "\\x{b:02x}"),
        }
    }
}

pub(super) struct Cell<'a> {
    pub(super) selected: bool,
    pub(super) row: usize,
    pub(super) offset: usize,
    pub(super) paint: Paint<'a>,
}

pub(super) struct Cells<'a> {
    selection: Option<&'a Range<usize>>,
    line: &'a Line<'a>,
    row: usize,
    offset: usize,
    column: usize,
}

impl<'a> Cells<'a> {
    pub(super) const fn new(line: &'a Line<'a>) -> Self {
        Self {
            selection: None,
            line,
            row: 0,
            offset: 0,
            column: 0,
        }
    }

    pub(super) fn painting(line: &'a Line<'a>, screen: bool) -> Self {
        Self {
            selection: (screen && !line.selection.is_empty()).then_some(&line.selection),
            ..Self::new(line)
        }
    }

    pub(super) fn resume(line: &'a Line<'a>, column: usize) -> Self {
        Self {
            column: column.min(line.width),
            ..Self::new(line)
        }
    }

    pub(super) const fn column(&self) -> usize {
        self.column
    }

    pub(super) fn hit(mut self, row: usize, col: usize) -> Option<Range<usize>> {
        while let Some(unit) = self.next() {
            if unit.row > row {
                break;
            }
            if unit.row == row && col < self.column {
                // Printable ASCII runs batch one byte per column.
                if matches!(self.line.bytes[unit.offset], b' '..=b'~') {
                    let at = self.offset - (self.column - col);
                    return Some(at..at + 1);
                }
                return Some(unit.offset..self.offset);
            }
        }
        None
    }

    // Look ahead only at a word start and at most one row of cells. Use
    // the same widths as painting, independent of selection run boundaries.
    fn wrap_word(&self, mut bytes: &[u8]) -> bool {
        let mut width = 0;
        while let Some(&b) = bytes.first() {
            let (n, columns) = match b {
                b' ' | b'\t' => break,
                b'\n' if self.line.breaks => break,
                b'!'..=b'~' => (1, 1),
                0x1b if self.line.styled
                    && let Some(style) = sgr(bytes) =>
                {
                    (style.len(), 0)
                }
                0..=0x1f | 0x7f => (1, 2),
                _ => {
                    let (n, columns, _) = unicode(bytes, false);
                    (n, columns)
                }
            };
            width += columns;
            if width > self.line.width {
                return false;
            }
            bytes = &bytes[n..];
        }
        width > self.line.width - self.column
    }

    fn unit(&self, bytes: &'a [u8]) -> (usize, usize, Paint<'a>) {
        let b = bytes[0];
        let remaining = self.line.width - self.column;
        let space = if remaining == 0 {
            self.line.width
        } else {
            remaining
        };
        match b {
            b' '..=b'~' => {
                let mut limit = bytes.len().min(space);
                if let Some(range) = self.selection {
                    for edge in [range.start, range.end] {
                        if edge > self.offset {
                            limit = limit.min(edge - self.offset);
                        }
                    }
                }
                let prefix = &bytes[..limit];
                let n = if self.line.words {
                    // End the batch immediately after a word separator.
                    prefix
                        .iter()
                        .position(|b| !matches!(b, b'!'..=b'~'))
                        .map_or(limit, |i| i + usize::from(prefix[i] == b' '))
                } else {
                    printable(prefix)
                };
                (n, n, Paint::Text(&prefix[..n]))
            }
            b'\t' => {
                let col = if remaining == 0 { 0 } else { self.column };
                let n = (8 - (self.line.margin + col) % 8).min(space);
                (1, n, Paint::Spaces(n))
            }
            0x1b if self.line.styled
                && let Some(style) = sgr(bytes) =>
            {
                (style.len(), 0, Paint::Style(style))
            }
            0..=0x1f | 0x7f => (1, 2, Paint::Control(b)),
            _ => unicode(bytes, self.column == 0),
        }
    }
}

impl<'a> Iterator for Cells<'a> {
    type Item = Cell<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let offset = self.offset;
        let rest = &self.line.bytes[offset..];
        if rest.is_empty() {
            return None;
        }
        if self.line.breaks && rest[0] == b'\n' {
            self.row += 1;
            self.column = 0;
            self.offset += 1;
            return Some(Cell {
                selected: false,
                row: self.row,
                offset,
                paint: Paint::Text(b""),
            });
        }
        if self.line.words && self.column != 0 && offset != 0 {
            let separator = matches!(self.line.bytes[offset - 1], b' ' | b'\t');
            if separator && self.column < self.line.width && self.wrap_word(rest) {
                self.row += 1;
                self.column = 0;
            } else if !separator && self.column == self.line.width && rest[0] == b' ' {
                // A separator just past the margin must not indent the next row.
                self.offset += 1;
                return self.next();
            }
        }
        let (n, mut width, mut paint) = self.unit(rest);
        if width > self.line.width {
            width = 1;
            paint = Paint::Text(b"?");
        }
        if width > self.line.width - self.column {
            self.row += 1;
            self.column = 0;
        }
        self.column += width;
        self.offset += n;
        Some(Cell {
            selected: self.selection.is_some_and(|range| {
                offset < range.end && self.offset > range.start && !matches!(paint, Paint::Style(_))
            }),
            row: self.row,
            offset,
            paint,
        })
    }
}

fn printable(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|c| !matches!(c, b' '..=b'~'))
        .unwrap_or(bytes.len())
}

/// Paint an untrusted field into exactly `width` columns, padding on the right.
///
/// Show embedded line endings and tabs as escapes. If the field overflows
/// or `more` indicates omitted source bytes, reserve one column for an ellipsis.
/// A zero-width cell emits nothing. Uses the same Unicode widths as [`Line`].
///
/// # Errors
/// Propagates output failures.
pub fn cell(out: &mut impl Write, mut bytes: &[u8], width: usize, more: bool) -> io::Result<()> {
    if width == 0 {
        return Ok(());
    }
    let mut room = width;
    while let Some(&head) = bytes.first() {
        let (n, columns, paint) = match head {
            b' '..=b'~' => {
                // Leave the last column separate until truncation is known.
                let limit = bytes.len().min((room - 1).max(1));
                let n = printable(&bytes[..limit]);
                (n, n, Paint::Text(&bytes[..n]))
            }
            b'\t' => (1, 2, Paint::Text(b"\\t")),
            b'\r' => (1, 2, Paint::Text(b"\\r")),
            b'\n' => (1, 2, Paint::Text(b"\\n")),
            0..=0x1f | 0x7f => (1, 2, Paint::Control(head)),
            _ if matches!(bytes, [0xe2, 0x80, 0xa8 | 0xa9, ..]) => (3, 2, Paint::Text(b"\\n")),
            // A byte budget can cut a valid scalar. Don't report corruption
            // for a missing suffix when more source bytes are known to exist.
            _ if more
                && bytes.len() < 4
                && str::from_utf8(bytes)
                    .is_err_and(|e| e.valid_up_to() == 0 && e.error_len().is_none()) =>
            {
                break;
            }
            _ => unicode(bytes, room == width),
        };
        if columns >= room {
            if columns == room && !more && only_marks(&bytes[n..]) {
                paint.write(out)?;
                return out.write_all(&bytes[n..]);
            }
            break;
        }
        paint.write(out)?;
        room -= columns;
        bytes = &bytes[n..];
    }
    if more || !bytes.is_empty() {
        out.write_all("…".as_bytes())?;
        room -= 1;
    }
    while room > 0 {
        let n = room.min(64);
        out.write_all(&[b' '; 64][..n])?;
        room -= n;
    }
    Ok(())
}

// The only units allowed after an exact fit are intact zero-width text.
fn only_marks(mut tail: &[u8]) -> bool {
    while !tail.is_empty() {
        let (n, width, paint) = unicode(tail, false);
        if width != 0 || !matches!(paint, Paint::Text(_)) {
            return false;
        }
        tail = &tail[n..];
    }
    true
}

/// Return a printable prompt suffix fitting `cols` display columns. Discard
/// everything through the last unsafe unit and omit leading combining marks.
#[must_use]
pub fn suffix(text: &str, cols: usize) -> &str {
    let mut rest = text;
    let mut tail = text;
    let mut width = 0;
    while !rest.is_empty() {
        let (n, columns) = prompt_unit(rest.as_bytes());
        rest = &rest[n..];
        if let Some(w) = columns {
            width += w;
        } else {
            tail = rest;
            width = 0;
        }
    }
    while !tail.is_empty() {
        let (n, columns) = prompt_unit(tail.as_bytes());
        let w = columns.unwrap_or(0);
        if width <= cols && w > 0 {
            break;
        }
        tail = &tail[n..];
        width -= w;
    }
    tail
}

fn prompt_unit(bytes: &[u8]) -> (usize, Option<usize>) {
    if bytes[0].is_ascii() {
        return (1, (!bytes[0].is_ascii_control()).then_some(1));
    }
    let (n, width, paint) = unicode(bytes, false);
    // A substituted '?' is shorter than any non-ASCII scalar.
    let safe = matches!(paint, Paint::Text(s) if s.len() == n);
    (n, safe.then_some(width))
}

// qat emits a full replacement beginning with reset into a 64-byte buffer.
fn sgr(bytes: &[u8]) -> Option<&[u8]> {
    let params = bytes.get(..bytes.len().min(64))?.strip_prefix(b"\x1b[0")?;
    let stop = params
        .iter()
        .position(|b| !matches!(b, b'0'..=b'9' | b';'))?;
    (params[stop] == b'm').then(|| &bytes[..stop + 4])
}

fn scalar(bytes: &[u8]) -> Option<(char, usize)> {
    let n = match bytes.first()? {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return None,
    };
    Some((
        std::str::from_utf8(bytes.get(..n)?).ok()?.chars().next()?,
        n,
    ))
}

// Keep common pictographs, variation selectors, skin tones and joined
// pictographs in one cell pair. Stop at a bounded prefix. An unpaired
// joiner outside this prefix is printed visibly.
fn emoji_end(bytes: &[u8], mut end: usize) -> usize {
    while end < 64 {
        match scalar(&bytes[end..]) {
            Some(('\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}', len)) => end += len,
            Some(('\u{200d}', len)) => {
                let Some(('\u{2600}'..='\u{27bf}' | '\u{1f300}'..='\u{1faff}', next)) =
                    scalar(&bytes[end + len..])
                else {
                    break;
                };
                end += len + next;
            }
            _ => break,
        }
    }
    end
}

// A deterministic terminal heuristic, independent of process locale. Count
// common combining marks as zero, East Asian and emoji blocks as two, and
// ambiguous characters as one. This is not a complete grapheme segmenter.
fn unicode(bytes: &[u8], leading: bool) -> (usize, usize, Paint<'_>) {
    let Some((c, n)) = scalar(bytes) else {
        return (1, 4, Paint::Invalid(bytes[0]));
    };
    let value = u32::from(c);
    if c.is_control() || matches!(value, 0x200b..=0x200f | 0x202a..=0x202e | 0x2066..=0x2069) {
        return (n, 1, Paint::Text(b"?"));
    }
    if (0x1f1e6..=0x1f1ff).contains(&value)
        && let Some(('\u{1f1e6}'..='\u{1f1ff}', next)) = scalar(&bytes[n..])
    {
        return (n + next, 2, Paint::Text(&bytes[..n + next]));
    }
    if matches!(value, 0x2600..=0x27bf | 0x1f300..=0x1faff) {
        let end = emoji_end(bytes, n);
        if end > n {
            return (end, 2, Paint::Text(&bytes[..end]));
        }
    }
    let width = match value {
        0x300..=0x36f
        | 0x1ab0..=0x1aff
        | 0x1dc0..=0x1dff
        | 0x20d0..=0x20ff
        | 0xfe00..=0xfe0f
        | 0xfe20..=0xfe2f
        | 0x1f3fb..=0x1f3ff => 0,
        0x1100..=0x115f
        | 0x2329..=0x232a
        | 0x2e80..=0xa4cf
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe10..=0xfe19
        | 0xfe30..=0xfe6f
        | 0xff01..=0xff60
        | 0xffe0..=0xffe6
        | 0x1f300..=0x1faff
        | 0x20000..=0x3fffd => 2,
        _ => 1,
    };
    if width == 0 && leading {
        return (n, 1, Paint::Text(b"?"));
    }
    (n, width, Paint::Text(&bytes[..n]))
}
