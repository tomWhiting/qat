//! Only the assertion horizon survives a read. The caller owns the source
//! and any replay needed to display a result.
use super::{GROUP_LIMIT, Order, Progress, Regex, machine::State};
use std::ops::RangeInclusive;

pub struct Input<'a> {
    base: usize,
    prior: (&'a [u8], &'a [u8]),
    bytes: &'a [u8],
    pub eof: bool,
    observed: usize,
}

impl<'a> Input<'a> {
    pub const fn closed(bytes: &'a [u8]) -> Self {
        Self {
            base: 0,
            prior: (&[], &[]),
            bytes,
            eof: true,
            observed: 0,
        }
    }

    pub const fn end(&self) -> usize {
        self.base + self.bytes.len()
    }

    pub fn byte(&mut self, pos: usize) -> Option<u8> {
        if pos >= self.base {
            let byte = *self.bytes.get(pos - self.base)?;
            self.observed = self.observed.max(pos + 1);
            return Some(byte);
        }
        let (a, b) = self.prior;
        let back = self.base - pos;
        Some(if back <= b.len() {
            b[b.len() - back]
        } else {
            a[a.len() + b.len() - back]
        })
    }
}

/// A rejected feed leaves the cursor unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputError {
    Offset { expected: usize },
    Overflow,
    ChangedEnd,
}

/// A resumable search over contiguous reads in one immutable byte domain.
/// The compiler selects the register count `N`, zero for [`Regex`] or
/// [`GROUP_LIMIT`] for [`crate::CaptureRegex`].
pub struct Stream<const N: usize = 0> {
    re: Regex,
    state: State<N>,
    offset: usize,
    final_end: Option<usize>,
    #[expect(
        clippy::disallowed_types,
        reason = "only fixed assertion context, at most twice LIMIT plus one byte"
    )]
    prior: std::collections::VecDeque<u8>,
}

impl Regex {
    /// Restrict eligible starts, keeping absolute anchors and assertion context.
    /// Use an unbounded upper endpoint (`usize::MAX`) for an open forward search.
    #[must_use]
    pub fn stream(&self, order: Order, starts: RangeInclusive<usize>) -> Stream {
        Stream::new(self, order, &starts)
    }
}

impl Stream<GROUP_LIMIT> {
    /// Read a group after a settled hit. The range uses original byte
    /// offsets even when the stream no longer holds the corresponding bytes.
    /// See [`crate::CaptureCursor::get`].
    #[must_use]
    pub fn get(&self, index: usize) -> Option<std::ops::Range<usize>> {
        self.state.get(index)
    }
}

impl<const N: usize> Stream<N> {
    #[expect(
        clippy::disallowed_types,
        reason = "empty history allocates only when assertion bytes cross reads"
    )]
    pub(super) fn new(re: &Regex, order: Order, starts: &RangeInclusive<usize>) -> Self {
        let state = State::new(re, order, starts);
        Self {
            offset: state.position().saturating_sub(re.left),
            state,
            re: re.clone(),
            final_end: None,
            prior: std::collections::VecDeque::new(),
        }
    }

    /// Begin a separate search with the same pattern and a new step cap.
    ///
    /// Discard any pending result, history and end marker. Retain scratch
    /// capacity. Supply the new domain starting at [`Self::next_offset`],
    /// including any left context. To continue a yield, use [`Self::feed`].
    pub fn restart(&mut self, order: Order, starts: RangeInclusive<usize>, budget: usize) {
        self.state.reset(&self.re, order, &starts);
        self.state.cap(budget);
        self.offset = self.state.position().saturating_sub(self.re.left);
        self.final_end = None;
        self.prior.clear();
    }

    /// Cap total machine steps. Input stalls spend no steps.
    #[must_use]
    pub fn with_budget(mut self, limit: usize) -> Self {
        self.state.cap(limit);
        self
    }

    /// First unconsumed byte. Initially includes required left context.
    #[must_use]
    pub const fn next_offset(&self) -> usize {
        self.offset
    }

    /// Bytes retained from prior reads, excluding machine scratch.
    #[must_use]
    pub fn retained(&self) -> usize {
        self.prior.len()
    }

    /// Conservative lower bound for a pending result's start. A bounded
    /// source can use this to protect display bytes while paused.
    #[must_use]
    pub fn earliest_start(&self) -> usize {
        self.state.earliest()
    }

    /// Offer bytes beginning at `next_offset()`. Set `eof` only for the true
    /// end. On yield, reoffer any suffix beyond the new offset. `NeedInput`
    /// consumes the entire offer. Drop the stream to cancel.
    ///
    /// # Errors
    /// Reports gaps, overlaps, offset overflow or a conflicting end signal.
    pub fn feed(
        &mut self,
        offset: usize,
        bytes: &[u8],
        eof: bool,
        mut grant: usize,
    ) -> Result<Progress, InputError> {
        self.feed_with_grant(offset, bytes, eof, &mut grant)
    }

    /// Like [`Self::feed`], returning unused steps in `grant` so that
    /// independent inputs can share a single scheduling interval.
    /// Only executed steps consume grant. Waiting for a byte is free.
    ///
    /// # Errors
    /// Rejects the same inputs as [`Self::feed`] without spending grant.
    pub fn feed_with_grant(
        &mut self,
        offset: usize,
        bytes: &[u8],
        eof: bool,
        grant: &mut usize,
    ) -> Result<Progress, InputError> {
        if offset != self.offset {
            return Err(InputError::Offset {
                expected: self.offset,
            });
        }
        let end = offset
            .checked_add(bytes.len())
            .ok_or(InputError::Overflow)?;
        if let Some(final_end) = self.final_end
            && (end > final_end || (eof && end != final_end))
        {
            return Err(InputError::ChangedEnd);
        }
        if eof {
            self.final_end = Some(end);
        }
        let mut input = Input {
            base: offset,
            prior: self.prior.as_slices(),
            bytes,
            eof: self.final_end == Some(end),
            observed: offset,
        };
        let empty = *grant == 0;
        let result = self.state.run(&self.re, &mut input, grant);
        let pos = self.state.position();
        let through = match result {
            Progress::NeedInput => end,
            Progress::Yield if empty => offset,
            _ => input.observed.max(pos.min(end)),
        };
        // Retain through the furthest assertion probe, including a possible
        // end check one byte beyond its fixed width. Never copy a whole page.
        let keep = pos.saturating_sub(self.re.left);
        let discard = self.prior.len().saturating_sub(offset.saturating_sub(keep));
        self.prior.drain(..discard);
        if through > keep.max(offset) {
            self.prior
                .extend(&bytes[keep.saturating_sub(offset)..through - offset]);
        }
        self.offset = through;
        Ok(result)
    }
}
