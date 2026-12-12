//! Strict comma or tab separated records. Fields are opaque bytes. A quote
//! opens only at field start, a doubled quote encodes one literal quote,
//! and LF or CRLF ends a record only outside quotes. No implicit trimming,
//! header, character conversion or fixed column count.
//!
//! A scanner carries constant state across borrowed reads. A completed field
//! can precede a malformed suffix in the same row. Publish a row only once
//! its last field arrives. Stop at the first error, since a raw LF cannot
//! establish a safe restart after malformed quoting.

#![forbid(unsafe_code)]

use std::fmt;
use std::ops::Range;

mod decode;
pub use decode::{Decoder, Part};

#[cfg(test)]
mod tests;

/// TSV uses the same quoting and record grammar as CSV.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dialect {
    Csv,
    Tsv,
}

impl Dialect {
    #[must_use]
    pub const fn separator(self) -> u8 {
        match self {
            Self::Csv => b',',
            Self::Tsv => b'\t',
        }
    }
}

/// The separator immediately following a field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    Delimiter,
    Lf,
    CrLf,
    Eof,
}

impl End {
    const fn width(self) -> u64 {
        match self {
            Self::Delimiter | Self::Lf => 1,
            Self::CrLf => 2,
            Self::Eof => 0,
        }
    }
}

/// One settled field. The half-open span includes any outer quotes and
/// excludes its separator. A zero-length span is a present empty field.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Field {
    pub span: Range<u64>,
    pub quoted: bool,
    pub end: End,
}

impl Field {
    /// True when the record is complete. Its payload ends at `span.end`.
    #[must_use]
    pub const fn last(&self) -> bool {
        !matches!(self.end, End::Delimiter)
    }

    /// Position immediately after the separator, or the input length at EOF.
    #[must_use]
    pub const fn next_offset(&self) -> u64 {
        self.span.end + self.end.width()
    }

    /// Source bytes inside the outer quotes, including doubled quotes.
    #[must_use]
    pub const fn payload(&self) -> Range<u64> {
        if self.quoted {
            self.span.start + 1..self.span.end - 1
        } else {
            self.span.start..self.span.end
        }
    }
}

/// The first structural error. Offsets are absolute and zero-based.
/// Missing closing quotes report the exclusive end of the input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Error {
    pub offset: u64,
    pub kind: ErrorKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    QuoteInBareField,
    AfterQuote,
    BareCr,
    Unterminated,
    UnpairedQuote,
    OffsetOverflow,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.kind {
            ErrorKind::QuoteInBareField => "quote in unquoted field",
            ErrorKind::AfterQuote => "unexpected data after closing quote",
            ErrorKind::BareCr => "CR outside quotes requires LF",
            ErrorKind::Unterminated => "unterminated quoted field",
            ErrorKind::UnpairedQuote => "unpaired quote in decoded payload",
            ErrorKind::OffsetOverflow => "source offset exceeds u64",
        };
        write!(f, "{reason} at byte {}", self.offset)
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Record,
    LaterField,
    Bare,
    Quoted,
    AfterQuote,
    Cr { quoted: bool },
    Failed(ErrorKind),
}

/// Clone to retain a complete restart at the next unread byte. A restart
/// does not retain the field bytes themselves.
#[derive(Clone, Debug)]
pub struct Scanner {
    offset: u64,
    start: u64,
    state: State,
    separator: u8,
}

impl Scanner {
    #[must_use]
    pub const fn new(dialect: Dialect) -> Self {
        Self::at(dialect, 0)
    }

    /// Start at a known record boundary. Arbitrary byte cuts need a saved
    /// scanner from the same source and dialect.
    #[must_use]
    pub const fn at(dialect: Dialect, offset: u64) -> Self {
        Self {
            offset,
            start: offset,
            state: State::Record,
            separator: dialect.separator(),
        }
    }

    /// Absolute position at which the next input slice must begin.
    #[must_use]
    pub const fn offset(&self) -> u64 {
        self.offset
    }

    /// Consume up to one field from the front of `bytes`. Call repeatedly
    /// until `None` (chunk exhausted), then supply another chunk or finish.
    /// No record or field contents are copied. Limit the input slice to
    /// bound the work between opportunities for cancellation.
    ///
    /// # Errors
    /// Reports the first malformed byte or offset overflow. Every subsequent
    /// call returns that same error without consuming further bytes.
    pub fn next(&mut self, bytes: &mut &[u8]) -> Result<Option<Field>, Error> {
        if let State::Failed(kind) = self.state {
            return Err(self.error(kind));
        }
        let input = *bytes;
        let limit = bounded_len(input, u64::MAX - self.offset);
        let mut state = self.state;
        let mut i = 0;
        while i < limit {
            // Scan ordinary runs with no per-byte state dispatch. The
            // terminal quote may turn into a doubled quote in the next read.
            match state {
                State::Record | State::LaterField | State::AfterQuote if input[i] == b'"' => {
                    state = State::Quoted;
                    i += 1;
                    continue;
                }
                State::Quoted => {
                    let Some(n) = input[i..limit].iter().position(|&b| b == b'"') else {
                        break;
                    };
                    i += n;
                    state = State::AfterQuote;
                    i += 1;
                    continue;
                }
                State::Cr { quoted } => {
                    if input[i] != b'\n' {
                        return Err(self.fail(bytes, i, ErrorKind::BareCr));
                    }
                    return Ok(Some(self.emit(bytes, i + 1, End::CrLf, quoted)));
                }
                State::Record | State::LaterField | State::Bare => {
                    state = State::Bare;
                    let Some(n) = input[i..limit]
                        .iter()
                        .position(|&b| b == self.separator || matches!(b, b'\r' | b'\n' | b'"'))
                    else {
                        break;
                    };
                    i += n;
                }
                State::AfterQuote => {}
                State::Failed(kind) => return Err(self.error(kind)),
            }
            let quoted = state == State::AfterQuote;
            let end = match input[i] {
                b'\n' => End::Lf,
                b'\r' => {
                    state = State::Cr { quoted };
                    i += 1;
                    continue;
                }
                b'"' => return Err(self.fail(bytes, i, ErrorKind::QuoteInBareField)),
                b if b == self.separator => End::Delimiter,
                _ => return Err(self.fail(bytes, i, ErrorKind::AfterQuote)),
            };
            return Ok(Some(self.emit(bytes, i + 1, end, quoted)));
        }
        if limit < input.len() {
            return Err(self.fail(bytes, limit, ErrorKind::OffsetOverflow));
        }
        self.state = state;
        self.offset += limit as u64;
        *bytes = &[];
        Ok(None)
    }

    /// Apply true EOF once. Empty input and a final LF create no extra
    /// field. A trailing separator still requires an empty final field.
    ///
    /// # Errors
    /// Reports an unfinished quote or CR, or a previous scan failure.
    pub const fn finish(self) -> Result<Option<Field>, Error> {
        match self.state {
            State::Record => Ok(None),
            State::Cr { .. } => Err(self.error(ErrorKind::BareCr)),
            State::Quoted => Err(self.error(ErrorKind::Unterminated)),
            State::Failed(kind) => Err(self.error(kind)),
            State::Bare | State::LaterField | State::AfterQuote => Ok(Some(Field {
                span: self.start..self.offset,
                quoted: matches!(self.state, State::AfterQuote),
                end: End::Eof,
            })),
        }
    }

    fn emit(&mut self, bytes: &mut &[u8], n: usize, end: End, quoted: bool) -> Field {
        debug_assert_ne!(n, 0);
        *bytes = &bytes[n..];
        self.offset += n as u64;
        let span = self.start..self.offset - end.width();
        self.start = self.offset;
        self.state = if end == End::Delimiter {
            State::LaterField
        } else {
            State::Record
        };
        Field { span, quoted, end }
    }

    fn fail(&mut self, bytes: &mut &[u8], n: usize, kind: ErrorKind) -> Error {
        *bytes = &bytes[n..];
        self.offset += n as u64;
        self.state = State::Failed(kind);
        self.error(kind)
    }

    const fn error(&self, kind: ErrorKind) -> Error {
        let offset = match kind {
            ErrorKind::BareCr => self.offset - 1,
            _ => self.offset,
        };
        Error { offset, kind }
    }
}

fn bounded_len(bytes: &[u8], remaining: u64) -> usize {
    bytes
        .len()
        .min(usize::try_from(remaining).unwrap_or(usize::MAX))
}

#[cfg(kani)]
mod proofs {
    use super::*;

    // Local cut law for the actual scanner. Starting in any nonfailed
    // framing state, the same two bytes must produce the same first
    // event and continuation whether supplied together or separately.
    #[kani::proof]
    #[kani::unwind(4)]
    fn two_byte_cut_preserves_event_and_continuation() {
        let offset: u64 = kani::any();
        let start: u64 = kani::any();
        kani::assume(start <= offset);
        let state = match kani::any::<u8>() {
            0 => State::Record,
            1 => State::LaterField,
            2 => State::Bare,
            3 => State::Quoted,
            4 => State::AfterQuote,
            _ => {
                // In this state the scanner has consumed at least the CR.
                kani::assume(start < offset);
                State::Cr {
                    quoted: kani::any(),
                }
            }
        };
        let separator = if kani::any() { b',' } else { b'\t' };
        let mut whole = Scanner {
            offset,
            start,
            state,
            separator,
        };
        let mut split = whole.clone();
        let bytes: [u8; 2] = kani::any();
        let mut input = &bytes[..];
        let event = whole.next(&mut input);
        let mut first = &bytes[..1];
        let mut second = &bytes[1..];
        let separate = match split.next(&mut first) {
            Ok(None) => {
                assert!(first.is_empty());
                split.next(&mut second)
            }
            done => done,
        };
        assert!(event == separate);
        assert!(input.len() == first.len() + second.len());
        assert!(whole.offset == split.offset && whole.start == split.start);
        assert!(whole.state == split.state);
        assert!(whole.finish() == split.finish());
    }
}
