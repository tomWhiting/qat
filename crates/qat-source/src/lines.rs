//! Physical lines in a sequential byte stream. A read can end anywhere.

#[cfg(verus_only)]
use vstd::prelude::*;

/// How this fragment ends. A CR immediately before LF belongs to the
/// delimiter even when it was the last byte of the preceding fragment.
#[cfg_attr(verus_only, verus_verify)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    /// More input or EOF is needed. A trailing CR is provisional.
    Open,
    Lf,
    CrLf,
    /// Closes an unterminated line without adding any bytes.
    Eof,
}

/// Classify the suffix without looking beyond the supplied read.
#[cfg_attr(verus_only, verus_spec(r =>
    ensures
        (r == End::Open) == (bytes.len() == 0 || bytes[bytes.len() - 1] != b'\n'),
        (r == End::CrLf) == (bytes.len() > 0 && bytes[bytes.len() - 1] == b'\n' &&
            (if bytes.len() == 1 { previous == Some(b'\r') } else { bytes[bytes.len() - 2] == b'\r' })),
        r != End::Eof,
))]
const fn classify(previous: Option<u8>, bytes: &[u8]) -> End {
    let n = bytes.len();
    if n == 0 || bytes[n - 1] != b'\n' {
        return End::Open;
    }
    let before = if n == 1 { previous } else { Some(bytes[n - 2]) };
    if matches!(before, Some(b'\r')) {
        End::CrLf
    } else {
        End::Lf
    }
}

/// A borrowed part of a physical line, including any delimiter bytes.
#[derive(Debug, Eq, PartialEq)]
pub struct Fragment<'a> {
    pub bytes: &'a [u8],
    pub starts_line: bool,
    pub end: End,
}

/// The only state carried across reads is the status of the preceding byte.
#[derive(Default)]
pub struct Lines {
    previous: Option<u8>,
}

impl Lines {
    /// Yield fragments as they arrive. Empty reads have no effect.
    /// Each iteration consumes exactly the bytes returned in that fragment.
    pub fn feed<'a>(&mut self, chunk: &'a [u8]) -> impl Iterator<Item = Fragment<'a>> {
        chunk.split_inclusive(|&b| b == b'\n').map(|bytes| {
            let starts_line = matches!(self.previous, None | Some(b'\n'));
            let end = classify(self.previous, bytes);
            self.previous = bytes.last().copied();
            Fragment {
                bytes,
                starts_line,
                end,
            }
        })
    }

    /// Signal actual EOF once. A final LF already closed its line.
    #[must_use]
    pub const fn finish(self) -> Option<Fragment<'static>> {
        match self.previous {
            None | Some(b'\n') => None,
            Some(_) => Some(Fragment {
                bytes: &[],
                starts_line: false,
                end: End::Eof,
            }),
        }
    }
}
