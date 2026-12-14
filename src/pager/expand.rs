//! Formatting state for the single active value. The source selection
//! remains in Scratch. Only positions inside that value need checkpoints.

use super::document::{Document, Scratch};
use super::search::Hit;
use super::syntax::{Budget, content};
use crate::out::Layout;
use qat_source::pages::Pages;
use std::io;

#[derive(Clone, Copy, Default)]
pub(super) struct Point {
    at: u64,
    layout: Layout,
}

/// Keep the current top separate from the small ring of recent pieces.
/// Painting a tall viewport must not evict its own restart.
#[derive(Default)]
pub(super) struct Expansion {
    pub top: Point,
    replay: Point,
    recent: [Point; 8],
    next: usize,
}

impl Expansion {
    /// A prompt can be dismissed immediately before the next movement.
    /// Keep the exact top ready even if replay would take several grants.
    pub fn resume(top: Point) -> Self {
        Self {
            top,
            ..Self::default()
        }
    }

    pub fn entry(&self, at: u64, start: u64) -> io::Result<Layout> {
        if at <= start {
            return Ok(Layout::default());
        }
        self.recent
            .iter()
            .chain([&self.top])
            .find(|p| p.at == at)
            .map(|p| p.layout)
            .ok_or_else(|| io::Error::other("missing JSON layout checkpoint"))
    }

    pub fn remember(&mut self, at: u64, layout: Layout) {
        if !self.recent.iter().any(|p| p.at == at) {
            self.recent[self.next] = Point { at, layout };
            self.next = (self.next + 1) % self.recent.len();
        }
    }

    fn recover(
        &mut self,
        pages: &mut Pages,
        hit: Hit,
        target: u64,
        budget: &mut Budget,
    ) -> io::Result<bool> {
        if target <= hit.start || target >= hit.end || self.top.at == target {
            return Ok(false);
        }
        let mut cursor = self
            .recent
            .iter()
            .chain([&self.top, &self.replay])
            .filter(|p| p.at > hit.start && p.at <= target)
            .max_by_key(|p| p.at)
            .copied()
            .unwrap_or_else(|| Point {
                at: hit.start,
                layout: Layout::default(),
            });
        while cursor.at < target {
            if !budget.available() {
                self.replay = cursor;
                return Ok(true);
            }
            let piece = pages.at(cursor.at)?.ok_or(io::ErrorKind::UnexpectedEof)?;
            let n = piece
                .bytes
                .len()
                .min(usize::try_from(target - cursor.at).expect("64-bit position"));
            cursor.layout.advance(content(&piece.bytes[..n]));
            cursor.at += n as u64;
            budget.charge(n as u64);
            self.remember(cursor.at, cursor.layout);
        }
        self.top = cursor;
        Ok(false)
    }
}

impl Document {
    /// Share the existing per-turn replay allowance with the lexer.
    pub(super) fn prepare(
        &mut self,
        file: usize,
        at: u64,
        budget: &mut Budget,
        buf: &mut Scratch,
    ) -> io::Result<bool> {
        if self.recover(at, budget)? {
            return Ok(true);
        }
        if let Some(expansion) = &mut buf.expansion
            && let Some(hit) = buf.hit.filter(|h| h.file == file)
        {
            return expansion.recover(&mut self.pages, hit, at, budget);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qat_source::pages::LIMIT;

    #[test]
    fn replay_shares_the_remaining_byte_and_line_allowance() {
        // A full window of room admits one more piece, even a short
        // one. A grant exhausted by the lexer must not admit anything.
        let input = format!("{{\"k\":[\r\n{}1]}}", "0,\r\n".repeat(256));
        let mut pages = Pages::live().expect("history");
        pages.ingest(&mut input.as_bytes(), 0).expect("read");
        let hit = Hit {
            file: 0,
            start: 5,
            end: pages.end() - 1,
        };
        let target = hit.end - 2;
        let mut state = Expansion::default();
        let mut budget = Budget::new();
        for _ in 0..3 {
            budget.charge(LIMIT as u64);
        }
        assert!(
            state
                .recover(&mut pages, hit, target, &mut budget)
                .expect("yield")
        );
        assert_eq!(state.replay.at, 8);
        assert!(
            state
                .recover(&mut pages, hit, target, &mut budget)
                .expect("yield")
        );
        assert_eq!(state.replay.at, 8);
        let mut cold = Expansion::default();
        assert!(
            cold.recover(&mut pages, hit, target, &mut Budget::new())
                .expect("line cap")
        );
        assert_eq!(cold.replay.at, target - 4);
        assert!(
            !state
                .recover(&mut pages, hit, target, &mut Budget::new())
                .expect("resume")
        );
        assert_eq!(state.top.at, target);
    }
}
