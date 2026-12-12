//! Exact literal search over a bounded range of source byte positions.
//!
//! A bounded endpoint filter accelerates Knuth–Morris–Pratt in either
//! direction. Preparation and scanning take linear time. Only the range
//! and partial match survive between windows.

#![deny(unsafe_code)]

use std::io;
use std::ops::Range;

mod evidence;
mod filter;
pub use evidence::Evidence;

/// Order of candidate start positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

/// A nonempty literal, prepared once for repeated searches in either direction.
#[derive(Debug)]
pub struct Pattern {
    forward: Machine,
    backward: Machine,
}

impl Pattern {
    /// The caller sets the query limit before construction. Each direction
    /// stores one byte and one prefix length per query byte.
    ///
    /// # Errors
    /// Returns invalid input for an empty literal or out of memory if either
    /// table cannot be reserved.
    pub fn new(needle: &[u8]) -> io::Result<Self> {
        let mut pattern = Self {
            forward: Machine::default(),
            backward: Machine::default(),
        };
        pattern.replace(needle)?;
        Ok(pattern)
    }

    /// Reuse both tables after an edit. Start fresh scans after replacement.
    ///
    /// # Errors
    /// An empty literal or a failed reservation leaves the old pattern valid.
    pub fn replace(&mut self, needle: &[u8]) -> io::Result<()> {
        if needle.is_empty() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.forward.reserve(needle.len())?;
        self.backward.reserve(needle.len())?;
        self.forward.prepare(needle, Direction::Forward);
        self.backward.prepare(needle, Direction::Backward);
        Ok(())
    }

    /// The exact query in source order.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.forward.bytes
    }
}

#[derive(Debug, Default)]
#[expect(
    clippy::disallowed_types,
    reason = "reusable tables proportional to the longest accepted query, independent of source length"
)]
struct Machine {
    bytes: Vec<u8>,
    fallback: Vec<usize>,
}

impl Machine {
    fn reserve(&mut self, len: usize) -> io::Result<()> {
        let extra = len.saturating_sub(self.bytes.len());
        self.bytes
            .try_reserve(extra)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        self.fallback
            .try_reserve(extra)
            .map_err(|_| io::ErrorKind::OutOfMemory.into())
    }

    fn prepare(&mut self, needle: &[u8], direction: Direction) {
        self.bytes.clear();
        self.fallback.clear();
        self.bytes.extend_from_slice(needle);
        if direction == Direction::Backward {
            self.bytes.reverse();
        }
        self.fallback.push(0);
        for i in 1..needle.len() {
            let prefix = self.advance(self.fallback[i - 1], self.bytes[i]);
            self.fallback.push(prefix);
        }
    }

    /// Every fallback shortens the prefix. Each new byte can grow it by at most one.
    fn advance(&self, mut matched: usize, byte: u8) -> usize {
        while self.bytes[matched] != byte {
            if matched == 0 {
                return 0;
            }
            let shorter = self.fallback[matched - 1];
            debug_assert!(shorter < matched);
            matched = shorter;
        }
        matched + 1
    }

    fn accepts(&self, matched: &mut usize, byte: u8) -> bool {
        *matched = self.advance(*matched, byte);
        if *matched < self.bytes.len() {
            return false;
        }
        // The longest proper border may already start an overlapping hit.
        *matched = self.fallback[*matched - 1];
        true
    }
}

/// Incremental search for a single pattern over an unchanged byte source.
#[derive(Debug)]
pub struct Scan {
    direction: Direction,
    remaining: Range<u64>,
    needle_len: usize,
    matched: usize,
}

impl Scan {
    /// Visit matches starting in `starts`. The caller must supply the final
    /// `needle_len - 1` bytes of right context, even in reverse. Empty ranges,
    /// empty patterns and starts whose match end cannot fit in u64 are excluded.
    #[must_use]
    pub fn new(direction: Direction, starts: Range<u64>, needle_len: usize) -> Self {
        let mut remaining = starts.start..starts.start;
        if needle_len != 0 && !starts.is_empty() {
            let tail = (needle_len - 1) as u64;
            if starts.start < u64::MAX - tail {
                remaining.end = starts.end.saturating_add(tail);
            }
        }
        Self {
            direction,
            remaining,
            needle_len,
            matched: 0,
        }
    }

    /// Next byte range to fetch in ascending order. A zero budget returns
    /// `None` without progress. With a positive budget, `None` means exhausted.
    #[must_use]
    pub fn next_window(&self, max: usize) -> Option<Range<u64>> {
        if max == 0 || self.remaining.is_empty() {
            return None;
        }
        let Range { start, end } = self.remaining;
        let size = (max as u64).min(end - start);
        Some(match self.direction {
            Direction::Forward => start..start + size,
            Direction::Backward => end - size..end,
        })
    }

    /// Supply the requested window in source order, or a prefix for forward
    /// search and a suffix for backward search. Keep using the same pattern.
    /// On a hit, stop at its completing byte. Ask for the next window to
    /// resume. A miss consumes the supplied bytes, keeping any partial match.
    ///
    /// # Panics
    /// Panics if the pattern length changes or the window exceeds the scan.
    pub fn feed(&mut self, pattern: &Pattern, bytes: &[u8]) -> Option<u64> {
        assert_eq!(self.needle_len, pattern.bytes().len());
        assert!(bytes.len() as u64 <= self.remaining.end - self.remaining.start);
        let matched = &mut self.matched;
        match self.direction {
            Direction::Forward => {
                let hit = filter::find::<false, { filter::WIDTH }>(pattern, matched, bytes);
                self.remaining.start += hit.map_or(bytes.len(), |i| i + 1) as u64;
                hit.map(|_| self.remaining.start - self.needle_len as u64)
            }
            Direction::Backward => {
                let hit = filter::find::<true, { filter::WIDTH }>(pattern, matched, bytes);
                self.remaining.end -= hit.map_or(bytes.len(), |i| i + 1) as u64;
                hit.map(|_| self.remaining.end)
            }
        }
    }
}

#[cfg(test)]
mod tests;
