//! Negative evidence for successive edits at one fixed origin.
//!
//! If a prefix failed at a candidate start, every extension fails there too.
//! Keep a frontier for each prefix of the latest query. Shortening a query
//! restores its own frontier, never the stronger claim of a longer query.

use super::{Direction, Pattern, Scan};

// A limit on reuse only. Longer literals still search the entire range.
const CAPACITY: usize = 32;

#[derive(Debug, PartialEq, Eq)]
struct Scope {
    generation: u64,
    direction: Direction,
    origin: u64,
    end: u64,
}

/// Bounded preview history for an immutable, zero-based byte source.
#[derive(Debug)]
pub struct Evidence {
    scope: Option<Scope>,
    query: [u8; CAPACITY],
    // Entry i bounds the unexamined starts for query[..=i]. Inclusive
    // lower bound forward, exclusive upper bound backward.
    frontier: [u64; CAPACITY],
    len: usize,
    recording: bool,
}

impl Default for Evidence {
    fn default() -> Self {
        Self::new()
    }
}

impl Evidence {
    /// Empty history with no heap storage.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            scope: None,
            query: [0; CAPACITY],
            frontier: [0; CAPACITY],
            len: 0,
            recording: false,
        }
    }

    /// Forget prior observations on a jump, cancellation or loss of source identity.
    pub const fn clear(&mut self) {
        self.scope = None;
        self.len = 0;
        self.recording = false;
    }

    /// Start a preview from an inclusive origin, with source bytes in `0..end`.
    /// Give each immutable source version a distinct generation. Never use
    /// this with a rolling history or a producer that can still supply bytes.
    #[must_use]
    pub fn scan(
        &mut self,
        generation: u64,
        direction: Direction,
        origin: u64,
        end: u64,
        pattern: &Pattern,
    ) -> Scan {
        let needle = pattern.bytes();
        let limit = end.saturating_sub((needle.len() - 1) as u64);
        let mut starts = match direction {
            Direction::Forward => origin..limit,
            Direction::Backward => 0..origin.saturating_add(1).min(limit),
        };
        if needle.len() > CAPACITY {
            self.clear();
            return Scan::new(direction, starts, needle.len());
        }

        let scope = Scope {
            generation,
            direction,
            origin,
            end,
        };
        let common = if self.scope.as_ref() == Some(&scope) {
            self.query[..self.len]
                .iter()
                .zip(needle)
                .take_while(|(a, b)| a == b)
                .count()
        } else {
            0
        };
        // An edit may add several bytes. Intermediate prefixes inherit only
        // the evidence of the common prefix, including its original extent.
        let inherited = if common != 0 {
            self.frontier[common - 1]
        } else {
            match direction {
                Direction::Forward => origin,
                Direction::Backward => origin.saturating_add(1),
            }
        };
        match direction {
            Direction::Forward => starts.start = inherited,
            Direction::Backward => starts.end = starts.end.min(inherited),
        }
        self.frontier[common..needle.len()].fill(inherited);
        self.query[..needle.len()].copy_from_slice(needle);
        self.scope = Some(scope);
        self.len = needle.len();
        self.recording = true;
        Scan::new(direction, starts, needle.len())
    }

    /// Immediately after each feed of the latest preview, pass its cursor
    /// and returned hit. No evidence crosses a hit, even if scanning continues.
    pub fn record(&mut self, scan: &Scan, hit: Option<u64>) {
        if !self.recording {
            return;
        }
        if scan.needle_len != self.len
            || self
                .scope
                .as_ref()
                .is_none_or(|s| s.direction != scan.direction)
        {
            self.clear();
            return;
        }
        let bound = &mut self.frontier[self.len - 1];
        match scan.direction {
            Direction::Forward => {
                // Starts in the final needle_len - 1 bytes still need suffix bytes.
                let complete = scan.remaining.start.saturating_sub((self.len - 1) as u64);
                *bound = (*bound).max(hit.unwrap_or(complete));
            }
            Direction::Backward => {
                // The right context was supplied first. Each complete candidate
                // is decided as soon as its leftmost byte has been consumed.
                *bound = (*bound).min(hit.map_or(scan.remaining.end, |at| at.saturating_add(1)));
            }
        }
        self.recording = hit.is_none();
    }
}

#[cfg(test)]
mod tests;
