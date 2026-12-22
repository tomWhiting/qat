//! Hard wrapping for one rendered source line.
//!
//! Offsets address bytes in the
//! supplied line, including style transitions. Layout, anchors and painting
//! all walk the same cells and require constant auxiliary space.

use std::io::{self, Write};
use std::ops::Range;

mod cells;
use cells::{Cells, Paint};
pub use cells::{cell, suffix};

/// Destination for complete lines. Acquire rows in ascending, zero-based
/// order. The writer receives only that row's text and style changes.
pub trait RowSink {
    /// # Errors
    /// The destination can reject a position or fail to start the row.
    fn writer(&mut self, index: usize) -> io::Result<impl Write + '_>;
}

/// Encode row starts as one-based terminal cursor addresses.
pub struct Addressed<W>(pub W);

impl<W: Write> RowSink for Addressed<W> {
    fn writer(&mut self, index: usize) -> io::Result<impl Write + '_> {
        let row = index.checked_add(1).ok_or(io::ErrorKind::InvalidInput)?;
        write!(self.0, "\x1b[{row};1H")?;
        Ok(&mut self.0)
    }
}

struct Stream<W>(W);

impl<W: Write> RowSink for Stream<W> {
    fn writer(&mut self, index: usize) -> io::Result<impl Write + '_> {
        if index != 0 {
            self.0.write_all(b"\n")?;
        }
        Ok(&mut self.0)
    }
}

/// Number shown on the first row. Subsequent rows reserve the same margin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Label {
    Off,
    Unknown,
    Number(u64),
    /// A later fragment of an oversized physical line.
    Continuation(u64),
}

impl Label {
    fn digits(self) -> usize {
        match self {
            Self::Number(n) | Self::Continuation(n) => {
                n.checked_ilog10().map_or(1, |d| d as usize + 1)
            }
            Self::Unknown => 1,
            Self::Off => 0,
        }
    }

    /// Write the label into a reserved margin or pad a continuation row.
    /// The margin is the screen width less [`content_width`].
    ///
    /// # Errors
    /// Rejects margins wider than a decimal `u64` and one separator.
    /// Propagates device errors.
    pub fn write(self, out: &mut impl Write, margin: usize, first: bool) -> io::Result<()> {
        if margin == 0 || self == Self::Off {
            return Ok(());
        }
        if margin > 21 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if !first || matches!(self, Self::Continuation(_)) {
            return out.write_all(&[b' '; 21][..margin]);
        }
        let width = margin - 1;
        match self {
            Self::Number(n) if self.digits() <= width => write!(out, "{n:>width$} "),
            _ => write!(out, "{:>width$} ", '?'),
        }
    }
}

/// Reserve at least one content cell. Below three columns omit the margin.
#[must_use]
pub fn content_width(columns: usize, label: Label) -> usize {
    if columns < 3 || label == Label::Off {
        return columns.max(1);
    }
    columns.saturating_sub(label.digits().max(4) + 1).max(1)
}

/// A physical line without its terminating newline. Empty lines occupy one row.
pub struct Line<'a> {
    bytes: &'a [u8],
    label: Label,
    margin: usize,
    width: usize,
    styled: bool,
    breaks: bool,
    words: bool,
    selection: Range<usize>,
}

impl<'a> Line<'a> {
    /// Accept the renderer's trusted, self-contained SGR style changes.
    /// Escape document controls before mixing them with generated styles.
    #[must_use]
    pub fn new(bytes: &'a [u8], columns: usize, label: Label) -> Self {
        let width = content_width(columns, label);
        Self {
            bytes,
            label,
            width,
            margin: columns.saturating_sub(width),
            styled: true,
            breaks: false,
            words: false,
            selection: 0..0,
        }
    }

    /// Interpret renderer-inserted LFs as hard row breaks. All other
    /// controls retain their usual escaping, including in plain text.
    #[must_use]
    pub const fn with_breaks(mut self) -> Self {
        self.breaks = true;
        self
    }

    /// Prefer breaking after spaces and tabs. A word wider than a row
    /// still wraps at cell boundaries. Source byte offsets never change.
    #[must_use]
    pub const fn with_word_wrap(mut self) -> Self {
        self.words = true;
        self
    }

    /// Treat every byte as document data, even a well-formed SGR sequence.
    #[must_use]
    pub fn plain(bytes: &'a [u8], columns: usize, label: Label) -> Self {
        Self {
            styled: false,
            ..Self::new(bytes, columns, label)
        }
    }

    /// Highlight cells touching this byte range, including style bytes in
    /// the offsets. Only screen paint uses the selection. Empty clears it.
    pub const fn select(&mut self, styled_bytes: Range<usize>) {
        self.selection = styled_bytes;
    }

    /// Total number of display rows.
    #[must_use]
    pub fn count(&self) -> usize {
        self.count_up_to(usize::MAX)
    }

    /// Stop as soon as `limit` rows have been found.
    #[must_use]
    pub fn count_up_to(&self, limit: usize) -> usize {
        if limit <= 1 {
            return limit;
        }
        let mut count = 1;
        for cell in Cells::new(self) {
            count = cell.row + 1;
            if count == limit {
                break;
            }
        }
        count
    }

    /// Input byte range under a zero-based display cell, counting the label
    /// margin. Labels, padding and zero-width bytes have no hit. All columns
    /// of a tab, escaped byte or wide unit refer to the same input range.
    /// Walks only as far as the requested cell using the paint rules.
    #[must_use]
    pub fn hit(&self, row: usize, column: usize) -> Option<Range<usize>> {
        let col = column.checked_sub(self.margin)?;
        if col >= self.width {
            return None;
        }
        Cells::new(self).hit(row, col)
    }

    /// Byte offset of a zero-based wrapped row, or line length past the end.
    #[must_use]
    pub fn offset(&self, row: usize) -> usize {
        if row == 0 {
            return 0;
        }
        Cells::new(self)
            .find(|c| c.row == row)
            .map_or(self.bytes.len(), |c| c.offset)
    }

    /// Zero-based wrapped row containing this byte. EOF maps to the last row.
    #[must_use]
    pub fn row(&self, offset: usize) -> usize {
        Cells::new(self)
            .take_while(|c| c.offset <= offset)
            .last()
            .map_or(0, |c| c.row)
    }

    /// Paint at most `max_rows` rows after skipping `skip` wrapped rows.
    /// Screen coordinates begin at one. Returns the number of rows written.
    ///
    /// # Errors
    /// Returns write failures and rejects unrepresentable screen coordinates.
    pub fn paint(
        &self,
        out: &mut impl Write,
        skip: usize,
        first_screen_row: usize,
        max_rows: usize,
    ) -> io::Result<usize> {
        if max_rows == 0 {
            return Ok(0);
        }
        let first = first_screen_row
            .checked_sub(1)
            .ok_or(io::ErrorKind::InvalidInput)?;
        self.paint_rows(&mut Addressed(out), skip, first, max_rows)
    }

    /// As [`Self::paint`], with zero-based row indices and a typed row
    /// destination such as [`crate::screen::Deferred`].
    ///
    /// # Errors
    /// Propagates row, capacity, position and write failures.
    pub fn paint_rows(
        &self,
        out: &mut impl RowSink,
        skip: usize,
        first: usize,
        max_rows: usize,
    ) -> io::Result<usize> {
        self.draw(out, skip, first, max_rows, true)
    }

    /// Paint a plain preview, marking omitted rows or an omitted byte suffix
    /// (`more`) with an ellipsis on the last visible row. Screen coordinates
    /// begin at one. Returns the number of rows written.
    ///
    /// Document controls remain inert even on a styled line. Explicit line
    /// breaks follow [`Self::with_breaks`]. Selection styling is omitted.
    ///
    /// # Errors
    /// Returns write failures and rejects unrepresentable screen coordinates.
    pub fn paint_preview(
        &self,
        out: &mut impl Write,
        first_screen_row: usize,
        max_rows: usize,
        more: bool,
    ) -> io::Result<usize> {
        if max_rows == 0 {
            return Ok(0);
        }
        let plain = Self {
            bytes: if more {
                retained(self.bytes)
            } else {
                self.bytes
            },
            styled: false,
            selection: 0..0,
            ..*self
        };
        // A single extra row distinguishes an exact fit from clipping.
        let rows = plain.count_up_to(max_rows.saturating_add(1));
        let clipped = more || rows > max_rows;
        let last = rows.min(max_rows) - 1;
        let screen = Some(first_screen_row);
        plain.begin(out, screen, 0, true)?;
        let mut row = 0;
        let mut cells = Cells::new(&plain);
        while let Some(cell) = cells.next() {
            if cell.row > last {
                break;
            }
            if cell.row != row {
                row = cell.row;
                plain.begin(out, screen, row, false)?;
            }
            if clipped && row == last && cells.column() == plain.width {
                // Runs of ASCII or tab spaces can give up one column.
                // Drop a wide glyph or escaped control as a whole.
                match cell.paint {
                    Paint::Text(run) if run.is_ascii() => out.write_all(&run[..run.len() - 1])?,
                    Paint::Spaces(n) => Paint::Spaces(n - 1).write(out)?,
                    _ => {}
                }
                break;
            }
            cell.paint.write(out)?;
        }
        if clipped {
            out.write_all("…".as_bytes())?;
        }
        Ok(row + 1)
    }

    /// Append to a partially published line. The previous column excludes
    /// the gutter. Return new rows and column, or publish nothing on overflow.
    ///
    /// # Errors
    /// Propagates output failures.
    pub fn append_stream(
        &self,
        out: &mut impl Write,
        previous: Option<usize>,
        limit: usize,
    ) -> io::Result<Option<(usize, usize)>> {
        let first = usize::from(previous.is_none());
        if first > limit {
            return Ok(None);
        }
        let start = previous.unwrap_or(0);
        let mut cells = Cells::resume(self, start);
        let mut rows = first;
        for cell in cells.by_ref() {
            rows = first + cell.row;
            if rows > limit {
                return Ok(None);
            }
        }
        if previous.is_none() {
            self.begin(out, None, 0, true)?;
        }
        let mut row = 0;
        for cell in Cells::resume(self, start) {
            if cell.row > row {
                self.begin(out, None, cell.row, false)?;
                row = cell.row;
            }
            cell.paint.write(out)?;
        }
        Ok(Some((rows, cells.column())))
    }

    /// Paint in normal scrollback with LF between wrapped rows.
    /// The caller supplies the final line ending, if present.
    ///
    /// # Errors
    /// Propagates device errors.
    pub fn paint_stream(&self, out: &mut impl Write) -> io::Result<()> {
        self.draw(&mut Stream(out), 0, 0, usize::MAX, false)
            .map(drop)
    }

    fn draw(
        &self,
        out: &mut impl RowSink,
        skip: usize,
        first: usize,
        max_rows: usize,
        screen: bool,
    ) -> io::Result<usize> {
        if max_rows == 0 {
            return Ok(0);
        }
        let mut cells = Cells::painting(self, screen).peekable();
        let mut style: &[u8] = b"";
        while let Some(cell) = cells.next_if(|c| c.row < skip) {
            if let Paint::Style(seq) = cell.paint {
                style = if seq == RESET { b"" } else { seq };
            }
        }
        let mut painted = 0;
        while painted < max_rows && (skip == 0 && painted == 0 || cells.peek().is_some()) {
            let index = first
                .checked_add(painted)
                .ok_or(io::ErrorKind::InvalidInput)?;
            let mut row = out.writer(index)?;
            self.label
                .write(&mut row, self.margin, skip == 0 && painted == 0)?;
            if !style.is_empty() {
                row.write_all(style)?;
            }
            let mut inverse = false;
            while let Some(cell) = cells.next_if(|c| c.row - skip == painted) {
                if inverse != cell.selected {
                    row.write_all(if inverse { NORMAL } else { INVERSE })?;
                    inverse = cell.selected;
                }
                if let Paint::Style(seq) = cell.paint {
                    style = if seq == RESET { b"" } else { seq };
                }
                cell.paint.write(&mut row)?;
            }
            if inverse {
                row.write_all(NORMAL)?;
            }
            if !style.is_empty() {
                row.write_all(RESET)?;
            }
            painted += 1;
        }
        Ok(painted)
    }

    fn begin(
        &self,
        out: &mut impl Write,
        screen: Option<usize>,
        painted: usize,
        start_of_line: bool,
    ) -> io::Result<()> {
        match screen {
            Some(0) => return Err(io::ErrorKind::InvalidInput.into()),
            Some(first) => {
                let row = first
                    .checked_add(painted)
                    .ok_or(io::ErrorKind::InvalidInput)?;
                write!(out, "\x1b[{row};1H")?;
            }
            None if painted > 0 => out.write_all(b"\n")?,
            None => {}
        }
        self.label.write(out, self.margin, start_of_line)
    }
}

// A retained byte prefix can end inside the last scalar. Only that
// incomplete suffix is omitted. Other malformed bytes remain visible.
fn retained(bytes: &[u8]) -> &[u8] {
    for at in bytes.len().saturating_sub(3)..bytes.len() {
        if matches!(bytes[at], 0xc2..=0xf4)
            && str::from_utf8(&bytes[at..])
                .is_err_and(|e| e.valid_up_to() == 0 && e.error_len().is_none())
        {
            return &bytes[..at];
        }
    }
    bytes
}

const RESET: &[u8] = b"\x1b[0m";
const INVERSE: &[u8] = b"\x1b[7m";
const NORMAL: &[u8] = b"\x1b[27m";

#[cfg(test)]
mod tests;
