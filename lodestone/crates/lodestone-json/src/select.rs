//! Match a single path during validation. Children of an unmatched value
//! still run through the same lexer and grammar, including depth checks.
use super::{DEPTH, Error, Grammar, Observer, unit};
use std::{ops::Range, str::EncodeUtf16};

/// A path step consumes exactly one container level. An empty path selects
/// the root. Keys compare to decoded text and preserve every occurrence.
#[derive(Clone, Copy, Debug)]
pub enum Step<'a> {
    Key(&'a str),
    Index(u64),
    /// All array elements or object values, in source order.
    Each,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectError {
    Invalid(Error),
    PathDepth,
    OutputLimit,
    Allocation,
}

/// A single record. Only successful completion releases selected spans.
pub struct Selector<'a> {
    grammar: Grammar,
    path: Path<'a>,
    invalid: Option<Error>,
}

impl<'a> Selector<'a> {
    /// Limit retained results to this many spans. The input stays with the caller.
    ///
    /// # Errors
    /// A path may descend at most [DEPTH] levels.
    #[expect(
        clippy::disallowed_types,
        reason = "empty until the first match, bounded by limit"
    )]
    pub const fn new(steps: &'a [Step<'a>], limit: usize) -> Result<Self, SelectError> {
        if steps.len() > DEPTH {
            return Err(SelectError::PathDepth);
        }
        Ok(Self {
            grammar: Grammar::new(),
            path: Path {
                steps,
                matched: 0,
                name: None,
                index: None,
                start: 0,
                limit,
                hits: Ok(Vec::new()),
            },
            invalid: None,
        })
    }

    /// Feed the next consecutive bytes. Drop to cancel between chunks.
    ///
    /// # Errors
    /// Syntax and depth failures are sticky. Validation continues through
    /// output exhaustion so a malformed suffix always takes precedence.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<(), SelectError> {
        if let Some(e) = self.invalid {
            return Err(SelectError::Invalid(e));
        }
        self.grammar.feed(bytes, &mut self.path).map_err(|e| {
            self.invalid = Some(e);
            SelectError::Invalid(e)
        })
    }

    /// Return half-open byte ranges relative to the beginning of the record.
    ///
    /// # Errors
    /// Reject invalid or incomplete input, output overflow or allocation failure.
    #[expect(
        clippy::disallowed_types,
        reason = "transfer the bounded output without copying spans"
    )]
    pub fn finish(mut self) -> Result<Vec<Range<u64>>, SelectError> {
        if let Some(e) = self.invalid {
            return Err(SelectError::Invalid(e));
        }
        self.grammar
            .finish(&mut self.path)
            .map_err(SelectError::Invalid)?;
        self.path.hits
    }
}

struct Path<'a> {
    steps: &'a [Step<'a>],
    // Includes the root. A value at this level is a candidate child.
    matched: usize,
    name: Option<Name<'a>>,
    index: Option<u64>,
    start: u64,
    limit: usize,
    #[expect(
        clippy::disallowed_types,
        reason = "private results until the entire record validates, capped before growth"
    )]
    hits: Result<Vec<Range<u64>>, SelectError>,
}

impl Path<'_> {
    fn accepts(&mut self, level: usize, member: bool) -> bool {
        if level == 0 {
            return true;
        }
        match self.steps.get(level - 1) {
            Some(Step::Each) => true,
            Some(Step::Key(_)) => {
                member
                    && self
                        .name
                        .take()
                        .is_some_and(|mut name| name.expected.next().is_none())
            }
            Some(Step::Index(at)) if !member => {
                let Some(index) = &mut self.index else {
                    return false;
                };
                if *index == *at {
                    return true;
                }
                *index += 1;
                false
            }
            _ => false,
        }
    }

    fn record(&mut self, end: u64) {
        let Ok(hits) = &mut self.hits else {
            return;
        };
        if hits.len() == self.limit {
            self.hits = Err(SelectError::OutputLimit);
            return;
        }
        if hits.len() == hits.capacity() {
            let extra = hits.len().max(4).min(self.limit - hits.len());
            if hits.try_reserve_exact(extra).is_err() {
                self.hits = Err(SelectError::Allocation);
                return;
            }
        }
        hits.push(self.start..end);
    }
}

impl Observer for Path<'_> {
    fn key_start(&mut self, level: usize, _pos: u64) {
        self.name = match self.steps.get(level - 1) {
            Some(Step::Key(key)) if self.matched == level => Some(Name::new(key)),
            _ => None,
        };
    }

    fn key_byte(&mut self, byte: u8) {
        if let Some(name) = &mut self.name
            && !name.push(byte)
        {
            self.name = None;
        }
    }

    fn key_end(&mut self, _level: usize, _end: u64) {}

    fn begin(&mut self, level: usize, member: bool, _b: u8, pos: u64) {
        if level == self.matched && self.accepts(level, member) {
            self.matched += 1;
            self.index = Some(0);
            if level == self.steps.len() {
                self.start = pos;
            }
        }
    }

    fn end(&mut self, level: usize, end: u64) {
        if level + 1 == self.matched {
            if level == self.steps.len() {
                self.record(end);
            }
            self.matched -= 1;
            // An index can enter only one child. Once it returns there
            // is no parent counter to restore. Each and Key need none.
            self.index = None;
        }
    }
}

// Buffer at most one scalar or one escape across arbitrary read cuts.
// Compare UTF-16 units so an isolated surrogate never aliases U+FFFD.
struct Name<'a> {
    expected: EncodeUtf16<'a>,
    buf: [u8; 6],
    len: usize,
}

impl<'a> Name<'a> {
    fn new(key: &'a str) -> Self {
        Self {
            expected: key.encode_utf16(),
            buf: [0; 6],
            len: 0,
        }
    }

    fn push(&mut self, b: u8) -> bool {
        if self.len == 0 && b.is_ascii() && b != b'\\' {
            return self.expected.next() == Some(u16::from(b));
        }
        self.buf[self.len] = b;
        self.len += 1;
        let bytes = &self.buf[..self.len];
        if bytes[0] == b'\\' {
            if self.len < 2 || bytes[1] == b'u' && self.len < 6 {
                return true;
            }
            self.len = 0;
            unit(&mut bytes.iter().copied().map(u16::from)) == self.expected.next()
        } else {
            let Ok(s) = str::from_utf8(bytes) else {
                return true;
            };
            self.len = 0;
            s.encode_utf16().all(|u| Some(u) == self.expected.next())
        }
    }
}
