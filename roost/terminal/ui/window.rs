//! Walk from the held row or the tail, never the beginning of scrollback.
//! Only crossed and visible items need wrapping. IDs can have gaps.
use super::*;
use std::ops::Bound::{Excluded, Unbounded};

#[expect(
    clippy::disallowed_types,
    reason = "borrow the existing bounded view, no index allocation"
)]
pub(super) struct Page<'a> {
    messages: &'a mut BTreeMap<u64, Message>,
    cols: usize,
    rich: bool,
    trace: &'a mut trace::Recorder,
}

impl<'a> Page<'a> {
    #[expect(
        clippy::disallowed_types,
        reason = "borrow the existing bounded view, no index allocation"
    )]
    pub(super) fn new(
        messages: &'a mut BTreeMap<u64, Message>,
        cols: usize,
        rich: bool,
        trace: &'a mut trace::Recorder,
    ) -> Self {
        Self {
            messages,
            cols,
            rich,
            trace,
        }
    }

    fn span(&mut self, id: u64) -> usize {
        let m = self.messages.get_mut(&id).unwrap();
        if m.cols != self.cols {
            self.trace.wrap(id, m.bytes());
            m.prepare(self.cols, self.rich);
        }
        m.span()
    }

    /// The row a call's own line holds within its group at this width.
    pub(super) fn row(&mut self, id: u64, call: Option<u64>) -> Option<usize> {
        self.messages.contains_key(&id).then(|| {
            self.span(id);
            call.map_or(0, |call| self.messages[&id].row_of(call))
        })
    }

    // Count back from an exclusive boundary. A short page starts at row zero.
    fn back(&mut self, mut id: u64, mut rows: usize) -> (u64, usize) {
        loop {
            let span = self.span(id);
            if span >= rows {
                return (id, span - rows);
            }
            rows -= span;
            let Some((&prev, _)) = self.messages.range(..id).next_back() else {
                return (id, 0);
            };
            id = prev;
        }
    }

    pub(super) fn locate(
        &mut self,
        anchor: Option<(u64, usize)>,
        delta: i64,
        height: usize,
    ) -> (u64, usize, bool) {
        debug_assert!(height > 0);
        let last = *self.messages.last_key_value().unwrap().0;
        let distance = delta.unsigned_abs() as usize;
        let (mut id, mut offset) = if let Some((id, row)) = anchor {
            if self.messages.contains_key(&id) {
                (id, row.min(self.span(id) - 1))
            } else {
                (*self.messages.first_key_value().unwrap().0, 0)
            }
        } else {
            if delta >= 0 {
                let (id, row) = self.back(last, height);
                return (id, row, true);
            }
            self.back(last, height)
        };
        if delta < 0 {
            let back = self.span(id) - offset;
            (id, offset) = self.back(id, back.saturating_add(distance));
        } else {
            offset = offset.saturating_add(distance);
        }
        // Walk forward until the page is full. Reaching the end exactly
        // resumes follow mode, including when resizing or folding a tool.
        let mut start = None;
        let mut remaining = height;
        loop {
            let span = self.span(id);
            if offset >= span {
                offset -= span;
            } else {
                let (first, skip) = *start.get_or_insert((id, offset));
                let available = span - offset;
                if available > remaining || (available == remaining && id != last) {
                    return (first, skip, false);
                }
                remaining -= available;
                offset = 0;
            }
            let Some((&next, _)) = self.messages.range((Excluded(id), Unbounded)).next() else {
                let (id, row) = self.back(last, height);
                return (id, row, true);
            };
            id = next;
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "reference index and deterministic 512 item test fixture"
)]
mod tests {
    use super::*;
    use qat_view::viewport::Viewport;

    fn item(n: usize) -> Message {
        Message {
            body: "row\n".repeat(n),
            folded: n == 0,
            ..Message::said(
                0,
                "tool".into(),
                String::new(),
                String::new(),
                String::new(),
            )
        }
    }
    #[test]
    fn lazy_rows_match_fully_measured_scroll() {
        let mut m: BTreeMap<_, _> = [0, 1, 4, 0, 0, 7]
            .into_iter()
            .enumerate()
            .map(|(i, n)| (2 * i as u64 + 3, item(n)))
            .collect();
        let mut starts = vec![];
        let mut total = 0;
        for v in m.values_mut() {
            v.prepare(8, false);
            starts.push(total);
            total += v.span();
        }
        for height in 1..=total + 2 {
            let full = Viewport {
                starts: &starts,
                total,
                height,
            };
            for (index, &start) in starts.iter().enumerate() {
                let id = 2 * index as u64 + 3;
                for row in [0, 1, usize::MAX] {
                    for anchor in [None, Some((id, row)), Some((1, 0))] {
                        let origin = match anchor {
                            None => full.bottom(),
                            Some((1, _)) => 0,
                            _ => start + row.min(m[&id].span() - 1),
                        };
                        for delta in [i64::MIN, -11, -2, -1, 0, 1, 2, 11, i64::MAX] {
                            let top = full.scroll(origin, delta).min(full.bottom());
                            let (ix, offset) = full.locate(top).unwrap();
                            let expected = (2 * ix as u64 + 3, offset, top == full.bottom());
                            let actual =
                                Page::new(&mut m, 8, false, &mut trace::Recorder::default())
                                    .locate(anchor, delta, height);
                            assert_eq!(
                                actual, expected,
                                "height={height} anchor={anchor:?} delta={delta}"
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn first_frame_leaves_cold_history_unformatted() {
        let mut m: BTreeMap<_, _> = (1..=512).map(|id| (id, item(3))).collect();
        for width in [80, 42, 80] {
            Page::new(&mut m, width, true, &mut trace::Recorder::default()).locate(None, 0, 18);
            assert!(m.values().filter(|v| v.cols != 0).count() <= 5);
        }
    }
}
