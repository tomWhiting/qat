//! Ordered byte regular expressions over slices or contiguous reads. Anchors and
//! assertions refer to the original domain, even for a single start.
//! [`Regex`] groups without capturing. Use [`CaptureRegex`] to extract byte
//! spans. Either cursor can suspend inside an assertion.
#![forbid(unsafe_code)]

mod capture;
mod compile;
mod machine;
mod parse;
mod stream;
pub use capture::{CaptureCursor, CaptureRegex, CaptureStream, GROUP_LIMIT};
pub use machine::matches::{CaptureMatches, Matches, Overlap};
pub use stream::{InputError, Stream};

use compile::Op;
pub use machine::{Cursor, Order, Progress};
use std::ops::Range;

/// Maximum source and expanded instruction counts, independently.
pub const LIMIT: usize = 4096;

/// A compile failure, located in the original pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub span: Range<usize>,
    pub kind: ErrorKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Syntax,
    Unsupported,
    VariableWidth,
    Limit,
}

/// Immutable, reusable byte program. Scratch belongs to each cursor.
#[derive(Debug, Clone)]
#[expect(
    clippy::disallowed_types,
    reason = "shared program capped at LIMIT instructions"
)]
pub struct Regex {
    code: std::sync::Arc<[Op]>,
    left: usize,
    entry: usize,
}

impl Regex {
    /// Compile an ordered byte expression.
    ///
    /// # Errors
    /// Rejects malformed or unsupported syntax, variable-width lookaround
    /// and patterns exceeding the parse or expansion budgets.
    pub fn new(pattern: &[u8]) -> Result<Self, Error> {
        compile::program(&parse::parse(pattern)?, pattern.len())
    }

    /// Start a resumable search in a complete input domain.
    #[must_use]
    pub fn scan<'a>(&'a self, input: &'a [u8], order: Order) -> Cursor<'a> {
        Cursor::new(self, input, order)
    }

    /// Find the first successful start, preferring earlier branches.
    #[must_use]
    pub fn find(&self, input: &[u8]) -> Option<Range<usize>> {
        self.scan(input, Order::Forward).finish()
    }

    /// Find the last successful start with the same branch priorities.
    #[must_use]
    pub fn rfind(&self, input: &[u8]) -> Option<Range<usize>> {
        self.scan(input, Order::Backward).finish()
    }

    /// Match only at this boundary. The terminal boundary is eligible.
    #[must_use]
    pub fn at(&self, input: &[u8], start: usize) -> Option<Range<usize>> {
        self.scan(input, Order::At(start)).finish()
    }
}
