//! Exact names at any object depth. A single candidate survives until
//! validation finishes, even if the same decoded name occurs many times.
use super::{Error, Grammar, Observer, text::Part};
use std::collections::TryReserveError;
use std::ops::Range;

/// A decoded name, compared by UTF-16 units without normalisation.
///
/// Escaped surrogate pairs compare equal to literal scalars. An unpaired
/// surrogate cannot match any Rust string, even the replacement character.
#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one unit per query byte at most, independent of input size"
)]
pub struct Key(Vec<u16>);

impl Key {
    /// Change the name between scans, retaining storage for prompt edits.
    ///
    /// # Errors
    /// Reports failure to reserve the query buffer before changing the name.
    pub fn replace(&mut self, name: &str) -> Result<(), TryReserveError> {
        self.0
            .try_reserve_exact(name.len().saturating_sub(self.0.len()))?;
        self.0.clear();
        self.0.extend(name.encode_utf16());
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyOrder {
    First,
    Last,
}

/// One JSON value, fed in source order. Only a successful finish can
/// release a match. Drop between chunks to cancel without publishing.
pub struct KeyScan {
    grammar: Grammar,
    invalid: Option<Error>,
    state: State,
}

struct State {
    starts: Range<u64>,
    order: KeyOrder,
    found: Option<Range<u64>>,
    start: u64,
    matched: Option<usize>,
    part: Part,
}

impl KeyScan {
    /// Restrict eligible starts to byte offsets in the input. The first
    /// byte of the key interior is its start, including for an empty key.
    #[must_use]
    pub fn new(starts: Range<u64>, order: KeyOrder) -> Self {
        Self {
            grammar: Grammar::new(),
            invalid: None,
            state: State {
                starts,
                order,
                found: None,
                start: 0,
                matched: None,
                part: Part::default(),
            },
        }
    }

    /// Supply consecutive chunks with the same key throughout the scan.
    ///
    /// # Errors
    /// Syntax and depth errors persist through later calls and finish.
    pub fn feed(&mut self, key: &Key, bytes: &[u8]) -> Result<(), Error> {
        if let Some(error) = self.invalid {
            return Err(error);
        }
        self.grammar
            .feed(bytes, &mut Names(&mut self.state, &key.0))
            .inspect_err(|e| self.invalid = Some(*e))
    }

    /// Earliest source position still needed to display a possible result.
    /// Release earlier bytes only if replay will not be needed. This can
    /// point to an unfinished name. Only finish establishes a match.
    #[must_use]
    pub fn retain_from(&self) -> Option<u64> {
        self.state
            .found
            .as_ref()
            .map(|r| r.start)
            .or_else(|| self.state.matched.map(|_| self.state.start))
    }

    /// Return the original source range, excluding the enclosing quotes.
    ///
    /// # Errors
    /// Reject invalid or incomplete input, including after a matching name.
    pub fn finish(mut self) -> Result<Option<Range<u64>>, Error> {
        if let Some(error) = self.invalid {
            return Err(error);
        }
        // Only a trailing number can complete at EOF. Every key needs a
        // closing quote, so all comparisons have already run during feed.
        self.grammar.finish(&mut Names(&mut self.state, &[]))?;
        Ok(self.state.found)
    }
}

struct Names<'a>(&'a mut State, &'a [u16]);

impl Observer for Names<'_> {
    fn key_start(&mut self, _: usize, pos: u64) {
        let s = &mut *self.0;
        s.start = pos + 1;
        s.matched = (s.starts.contains(&s.start)
            && (s.order == KeyOrder::Last || s.found.is_none()))
        .then_some(0);
        s.part = Part::default();
    }

    fn key_byte(&mut self, byte: u8) {
        let s = &mut *self.0;
        if let Some(index) = &mut s.matched
            && !s.part.push(byte, || {
                let unit = self.1.get(*index).copied();
                *index += 1;
                unit
            })
        {
            s.matched = None;
        }
    }

    fn key_end(&mut self, _: usize, end: u64) {
        let s = &mut *self.0;
        if s.matched.take() == Some(self.1.len()) && s.part.is_empty() {
            s.found = Some(s.start..end - 1);
        }
    }

    fn begin(&mut self, _: usize, _: bool, _: u8, _: u64) {}
    fn end(&mut self, _: usize, _: u64) {}
}
