//! Decode lazily from the original source. Preserve the two-byte origin
//! of an escaped quote even when the two bytes arrive in different reads.

use std::ops::Range;

use super::{Error, ErrorKind, Field, bounded_len};

/// A borrowed run of literal data or a single decoded quote. A run of
/// literal data maps one-to-one to its source range.
#[derive(Debug, Eq, PartialEq)]
pub struct Part<'a> {
    pub bytes: &'a [u8],
    pub span: Range<u64>,
}

/// Position within a settled field. No decoded data is retained.
#[derive(Clone, Debug)]
pub struct Decoder {
    cursor: Range<u64>,
    quoted: bool,
    pending: bool,
}

impl Field {
    /// Start at the first byte inside any outer quotes.
    #[must_use]
    pub const fn decoder(&self) -> Decoder {
        Decoder {
            cursor: self.payload(),
            quoted: self.quoted,
            pending: false,
        }
    }
}

impl Decoder {
    /// Absolute source position of the next payload byte.
    #[must_use]
    pub const fn offset(&self) -> u64 {
        self.cursor.start
    }

    /// True when the whole field payload has been decoded.
    #[must_use]
    pub const fn done(&self) -> bool {
        self.cursor.start == self.cursor.end
    }

    /// Feed source bytes starting at [the next unread byte](Self::offset).
    /// Consume one part, leaving bytes after the payload untouched. `None`
    /// means that the supplied slice is exhausted or the field is complete.
    ///
    /// # Errors
    /// Rejects an unmatched quote within a quoted payload. Use the same
    /// unchanged source as the scanner. This cannot detect arbitrary edits.
    pub fn next<'a>(&mut self, bytes: &mut &'a [u8]) -> Result<Option<Part<'a>>, Error> {
        let input = *bytes;
        let at = self.cursor.start;
        let n = bounded_len(input, self.cursor.end - at);
        if n == 0 {
            return Ok(None);
        }
        let literal = if self.pending {
            0
        } else if !self.quoted {
            n
        } else {
            input[..n].iter().position(|&b| b == b'"').unwrap_or(n)
        };
        if literal != 0 {
            self.cursor.start += literal as u64;
            *bytes = &input[literal..];
            return Ok(Some(Part {
                bytes: &input[..literal],
                span: at..self.cursor.start,
            }));
        }

        let start = at - u64::from(self.pending);
        let width = if self.pending { 1 } else { 2 };
        if self.cursor.end - start < 2 || input[n.min(width) - 1] != b'"' {
            return Err(Error {
                offset: start,
                kind: ErrorKind::UnpairedQuote,
            });
        }
        let used = n.min(width);
        self.cursor.start += used as u64;
        *bytes = &input[used..];
        self.pending = used != width;
        if self.pending {
            return Ok(None);
        }
        Ok(Some(Part {
            bytes: &input[..1],
            span: start..self.cursor.start,
        }))
    }
}
