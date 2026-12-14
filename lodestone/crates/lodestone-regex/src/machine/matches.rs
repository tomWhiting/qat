//! Reuse one searcher's queues for successive starts in the same domain.
use super::{Cursor, GROUP_LIMIT, Input, Order, Progress, Regex};
use crate::CaptureRegex;
use std::ops::Range;

/// Which of the winning spans at distinct starts to return.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Overlap {
    /// Visit every successful start, including overlapping spans.
    Allow,
    /// Keep the first hit in search order. Skip later winners crossing
    /// the previous hit. Adjacent spans may share a boundary.
    Disallow,
}

/// Resumable iteration over a borrowed slice. Each hit keeps the original
/// branch priority, anchors and assertion context. Empty matches visit
/// each boundary once at most, including the end of the input.
///
/// One cursor retains scratch capacity across hits. Replaying earlier
/// starts in reverse or scanning long overlapping spans can take quadratic
/// work. Use [`Self::with_budget`] to limit total steps. Drop to cancel.
pub struct Matches<'a, const N: usize = 0> {
    cursor: Cursor<'a, N>,
    overlap: Overlap,
    // Right edge for a disjoint reverse match, even after skipped hits.
    fence: usize,
}

/// A [`Matches`] cursor that exposes captured spans after each hit.
pub type CaptureMatches<'a> = Matches<'a, GROUP_LIMIT>;

impl Regex {
    /// Iterate in ascending or descending start order. [`Order::At`]
    /// returns at most one hit. A winning span crossing a disjoint
    /// boundary suppresses that start, including shorter alternatives.
    ///
    /// ```
    /// use lodestone_regex::{Order, Overlap, Progress, Regex};
    /// let re = Regex::new(b"aa|a").unwrap();
    /// let mut walk = re.matches(b"aaa", Order::Backward, Overlap::Disallow);
    /// assert_eq!(walk.resume(512), Progress::Hit(2..3));
    /// assert_eq!(walk.resume(512), Progress::Hit(0..2));
    /// assert_eq!(walk.resume(512), Progress::Miss);
    /// ```
    #[must_use]
    pub fn matches<'a>(&'a self, input: &'a [u8], order: Order, overlap: Overlap) -> Matches<'a> {
        Matches::new(self.scan(input, order), overlap)
    }
}

impl CaptureRegex {
    /// Like [`Regex::matches`], with [`CaptureMatches::get`] for the
    /// participating groups of each hit.
    #[must_use]
    pub fn matches<'a>(
        &'a self,
        input: &'a [u8],
        order: Order,
        overlap: Overlap,
    ) -> CaptureMatches<'a> {
        Matches::new(self.scan(input, order), overlap)
    }
}

impl<'a, const N: usize> Matches<'a, N> {
    const fn new(cursor: Cursor<'a, N>, overlap: Overlap) -> Self {
        Self {
            fence: cursor.input.len(),
            cursor,
            overlap,
        }
    }

    /// Cap the remaining work across all hits, skipped candidates and
    /// yields. Reapplying the cap can only lower it.
    #[must_use]
    pub fn with_budget(mut self, limit: usize) -> Self {
        self.cursor.state.cap(limit);
        self
    }

    /// Each [`Progress::Hit`] is delivered once. Resume after a hit for
    /// the next result or after [`Progress::Yield`] to continue the same
    /// search. [`Progress::Miss`] ends the sequence. It and
    /// [`Progress::Exhausted`] are final. A slice never needs more input.
    pub fn resume(&mut self, mut grant: usize) -> Progress {
        self.resume_with_grant(&mut grant)
    }

    /// Like [`Self::resume`], deducting only executed VM steps. A call,
    /// even with zero grant, releases the previous hit. When no further
    /// start is eligible the cursor can finish without a step.
    pub fn resume_with_grant(&mut self, grant: &mut usize) -> Progress {
        loop {
            self.advance();
            let state = &mut self.cursor.state;
            let mut input = Input::closed(self.cursor.input);
            let result = state.run(self.cursor.re, &mut input, grant);
            if let Progress::Hit(span) = &result
                && state.order == Order::Backward
                && self.overlap == Overlap::Disallow
            {
                // Keep the original program's winner even if a shorter
                // branch could have fitted. Retry strictly earlier starts.
                if span.end > self.fence {
                    continue;
                }
                self.fence = span.start;
            }
            return result;
        }
    }

    fn advance(&mut self) {
        let state = &mut self.cursor.state;
        let Some(Progress::Hit(span)) = &state.done else {
            return;
        };
        let starts = match state.order {
            Order::Forward if span.start < self.cursor.input.len() => {
                let next = if self.overlap == Overlap::Disallow && !span.is_empty() {
                    span.end
                } else {
                    span.start + 1
                };
                next..=self.cursor.input.len()
            }
            Order::Backward if span.start != 0 => 0..=span.start - 1,
            _ => {
                state.done = Some(Progress::Miss);
                return;
            }
        };
        let remaining = state.remaining;
        state.reset(self.cursor.re, state.order, &starts);
        state.remaining = remaining;
    }
}

impl Matches<'_, GROUP_LIMIT> {
    /// Read the latest hit until the next resume call. Index zero is
    /// the entire span. See [`crate::CaptureCursor::get`].
    #[must_use]
    pub fn get(&self, index: usize) -> Option<Range<usize>> {
        self.cursor.get(index)
    }
}

#[cfg(test)]
mod tests {
    use crate::machine::{Machine, State};
    use crate::{CaptureRegex, GROUP_LIMIT, Order, Overlap, Progress};

    fn buffers<const N: usize>(m: &Machine<N>) -> [*const (); 4] {
        let mut queues = [
            m.current.as_ptr().cast(),
            m.next.as_ptr().cast(),
            m.stack.as_ptr().cast(),
            m.seen.as_ptr().cast(),
        ];
        // The frontiers exchange roles at a byte boundary.
        queues[..2].sort_unstable();
        queues
    }

    #[test]
    fn repeated_equal_work_reuses_both_sets_of_buffers() {
        let data = &[b'a'; 4096];
        let re = CaptureRegex::new(b"(?=a)((a)|b)").expect("compile");
        let mut walk = re.matches(data, Order::Forward, Overlap::Allow);
        let scratch = |state: &State<GROUP_LIMIT>| (buffers(&state.main), buffers(&state.sub));
        // Warm both frontiers before observing their backing storage.
        for i in 0..2 {
            assert_eq!(walk.resume(100), Progress::Hit(i..i + 1));
        }
        let before = scratch(&walk.cursor.state);
        for i in 2..data.len() {
            assert_eq!(walk.resume(100), Progress::Hit(i..i + 1));
            assert_eq!(scratch(&walk.cursor.state), before);
        }
    }
}
