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
        m.current(self.cols);
        if m.cols != self.cols {
            self.trace.wrap(id, m.bytes());
            m.prepare(self.cols, self.rich);
        }
        m.span()
    }

    /// Hold the text of every page a frame starting here will paint, and
    /// return the last of them.
    pub(super) fn show(&mut self, first: u64, offset: usize, height: usize) -> u64 {
        let mut rows = 0;
        let mut id = first;
        loop {
            let m = self.messages.get_mut(&id).unwrap();
            if m.file.is_some() && !m.held() {
                m.cols = 0;
            }
            rows += self.span(id);
            if rows >= height + offset {
                return id;
            }
            let Some((&next, _)) = self.messages.range((Excluded(id), Unbounded)).next() else {
                return id;
            };
            id = next;
        }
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
        if delta == i64::MIN {
            // The oldest row needs nothing measured on the way there.
            (id, offset) = (*self.messages.first_key_value().unwrap().0, 0);
        } else if delta < 0 {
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
    fn kept(path: &str, page: std::ops::Range<u64>, item: std::ops::Range<u64>) -> Message {
        let mut message = Message::said(
            0,
            "agent".into(),
            "answer".into(),
            "run".into(),
            String::new(),
        );
        message.file = Some(message::Held::new(roost_core::source::Source {
            path: path.into(),
            page,
            item,
        }));
        message
    }

    /// A page kept in a file is read when a frame reaches it, let go when it
    /// leaves the screen, and laid out again when the file has changed.
    #[test]
    fn file_pages_are_read_on_reaching_them_and_again_after_an_edit() {
        let dir = std::env::temp_dir().join(format!("roost-window-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("answer").into_os_string().into_string().unwrap();
        let text: String = (0..20_000).map(|n| format!("row {n:05}\n")).collect();
        std::fs::write(&path, &text).unwrap();
        let item = 0..text.len() as u64;
        let mut m: BTreeMap<u64, Message> = roost_core::source::pages(&item)
            .enumerate()
            .map(|(n, page)| (n as u64 + 1, kept(&path, page, item.clone())))
            .collect();
        assert_eq!(m.len(), 4);
        let mut trace = trace::Recorder::default();
        // Following the newest row reads the last page only.
        let (first, offset, following) =
            Page::new(&mut m, 40, false, &mut trace).locate(None, 0, 12);
        assert_eq!((first, following), (4, true));
        assert_eq!(m.values().filter(|v| v.held()).count(), 1);
        let last = Page::new(&mut m, 40, false, &mut trace).show(first, offset, 12);
        assert_eq!(last, 4);
        assert!(m[&4].body.ends_with("row 19999\n") && m[&4].body.len() <= 68 * 1024);
        // The oldest row is reached without measuring what lies between.
        let top = Page::new(&mut m, 40, false, &mut trace).locate(Some((4, 3)), i64::MIN, 12);
        assert_eq!(top, (1, 0, false));
        assert_eq!(m.values().filter(|v| v.cols != 0).count(), 2);
        assert!(m[&1].body.starts_with("row 00000\n"));
        // Every row of the item is shown once across its pages. The item
        // ends with a line feed, which is one empty row as it is for text.
        let mut rows = 0;
        for id in 1..=4 {
            rows += Page::new(&mut m, 40, false, &mut trace).span(id);
        }
        // One heading above the first page and one gap below the last.
        assert_eq!(rows, 20_001 + 2);
        assert_eq!(
            (m[&1].head(), m[&1].tail(), m[&2].head(), m[&2].tail()),
            (1, 0, 0, 0)
        );
        assert_eq!((m[&4].head(), m[&4].tail()), (0, 1));
        // Text that left the screen is given back. Its height is kept.
        let height = m[&2].span();
        m.get_mut(&2).unwrap().release();
        assert!(m[&2].body.is_empty() && !m[&2].held());
        assert_eq!(Page::new(&mut m, 40, false, &mut trace).span(2), height);
        assert!(m[&2].body.is_empty(), "a known height needs no read");
        Page::new(&mut m, 40, false, &mut trace).show(2, 0, 5);
        assert!(m[&2].held() && m[&2].span() == height);

        // The file is edited between two draws: same length, other rows.
        let before = Page::new(&mut m, 40, false, &mut trace).span(4);
        let edited = text.replace("row 19999\n", "row\n19999\n");
        assert_eq!(edited.len(), text.len());
        std::fs::write(&path, &edited).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_eq!(Page::new(&mut m, 40, false, &mut trace).span(4), before + 1);
        assert!(m[&4].body.ends_with("row\n19999\n"));
        // A released page with a cached height is measured again as well.
        assert!(
            !m[&3].held() || {
                m.get_mut(&3).unwrap().release();
                true
            }
        );
        std::fs::write(&path, edited.replace("row 12000\n", "row\n12000\n")).unwrap();
        let changed: usize = (1..=4)
            .map(|id| Page::new(&mut m, 40, false, &mut trace).span(id))
            .sum();
        assert_eq!(changed, 20_003 + 2);
        // The range no longer fits: one line says so, in every page.
        std::fs::write(&path, "short").unwrap();
        for id in 1..=4 {
            let rows = Page::new(&mut m, 200, false, &mut trace).span(id);
            assert_eq!(rows, 1 + m[&id].head() + m[&id].tail());
            assert!(m[&id].body.starts_with("[Cannot read bytes 0..200000 of "));
        }
        std::fs::remove_dir_all(dir).unwrap();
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
