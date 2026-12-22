//! Session-local changes, not another history of the conversation. Keep only
//! replaced bytes. A run of typing needs two offsets and no copy of the note.
use super::{Draft, PROMPT};
use std::ops::Range;

#[expect(
    clippy::disallowed_types,
    reason = "only displaced bytes, bounded across both stacks"
)]
struct Change {
    at: usize,
    inserted: usize,
    before: Vec<u8>,
}

impl Change {
    fn cost(&self) -> usize {
        self.inserted + self.before.len()
    }
    fn reverse(self, draft: &mut Draft) -> Self {
        let end = self.at + self.inserted;
        let inserted = self.before.len();
        let before = draft.text.splice(self.at..end, self.before).collect();
        draft.caret = self.at + inserted;
        Self {
            at: self.at,
            inserted,
            before,
        }
    }
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "at most 128 changes totalling 256 KiB in either direction"
)]
pub(super) struct Undo {
    past: Vec<Change>,
    future: Vec<Change>,
    pub(super) typing: bool,
}

impl Undo {
    pub(super) fn record(&mut self, draft: &Draft, range: Range<usize>, inserted: usize) {
        self.future.clear();
        if self.typing
            && range.is_empty()
            && let Some(last) = self.past.last_mut()
            && last.at + last.inserted == range.start
        {
            last.inserted += inserted;
        } else {
            self.past.push(Change {
                at: range.start,
                inserted,
                before: draft.text[range].into(),
            });
        }
        // Count both directions so even redoing a large insertion fits.
        while self.past.len() > 128
            || self.past.iter().map(Change::cost).sum::<usize>() > 2 * PROMPT
        {
            self.past.remove(0);
        }
    }
    pub(super) fn step(&mut self, draft: &mut Draft, redo: bool) {
        let (from, to) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        if let Some(change) = from.pop() {
            to.push(change.reverse(draft));
        }
    }
}
