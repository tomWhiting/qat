//! Walk from the held row or the tail, never the beginning of scrollback.
//! Only crossed and visible items need wrapping. IDs can have gaps.
//!
//! An item whose text is in a file is shown a page at a time. The view
//! holds one page of it, the last, which stands for the item. Any other
//! page is made when a walk reaches it and let go when the screen has
//! moved away, so an item of any length costs what its pages on screen do.
//! The pages of one item have consecutive keys from the item's own.
use super::*;
use std::ops::Bound::{Excluded, Unbounded};

/// How many keys an item has for its pages. Scrolling reaches this many
/// pages of one item, which is 64 TiB of text.
pub(super) const PAGES: u64 = 1 << 30;
/// The key of an item's first page, or of an item that has no pages.
pub(super) fn key(id: u64) -> u64 {
    id.saturating_mul(PAGES)
}
/// The host's number for the item a key belongs to.
pub(super) fn id(key: u64) -> u64 {
    key / PAGES
}

/// Which page of its item a message is, and how many the item has.
fn place(held: &message::Held) -> (u64, u64) {
    let count = held.source.count().min(PAGES);
    (held.source.index().min(count - 1), count)
}

/// The key of page `to` of the item that the message at `key` is a page
/// of. The page is made if it is not held. Nothing is read.
#[expect(clippy::disallowed_types, reason = "the bounded view")]
pub(super) fn page(messages: &mut BTreeMap<u64, Message>, key: u64, to: u64) -> u64 {
    let m = &messages[&key];
    let Some(held) = &m.file else {
        return key;
    };
    let target = key - place(held).0 + to;
    if target != key && !messages.contains_key(&target) {
        let mut made = Message::said(
            m.observed,
            m.kind.clone(),
            m.key.clone(),
            m.turn.clone(),
            String::new(),
        );
        made.file = Some(message::Held::new(held.source.nth(to)));
        messages.insert(target, made);
    }
    target
}

/// Let go of the pages a frame that showed `shown` is not near. The last
/// page of an item stays, since it stands for the item, and so does a page
/// that is chosen or pinned by a short selection.
#[expect(clippy::disallowed_types, reason = "the bounded view")]
pub(super) fn trim(
    messages: &mut BTreeMap<u64, Message>,
    shown: std::ops::RangeInclusive<u64>,
    mut pinned: impl FnMut(u64) -> bool,
) {
    let near = shown.start().saturating_sub(4)..=shown.end().saturating_add(4);
    messages.retain(|key, m| {
        if m.file.is_none() || shown.contains(key) || pinned(*key) {
            return true;
        }
        m.release();
        m.file.as_ref().is_none_or(|held| {
            let (page, count) = place(held);
            page + 1 == count || near.contains(key)
        })
    });
}

#[expect(
    clippy::disallowed_types,
    reason = "borrow the existing bounded view, no index allocation"
)]
pub(super) struct Page<'a> {
    messages: &'a mut BTreeMap<u64, Message>,
    cols: usize,
    rich: bool,
    trace: &'a mut trace::Recorder,
    /// A walk ran out of held messages at the oldest or at the newest.
    /// More of the conversation may be read there.
    pub(super) start: bool,
    pub(super) end: bool,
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
            start: false,
            end: false,
        }
    }

    /// The message read after this one: the next page of its item, or the
    /// first page of the next item.
    fn next(&mut self, key: u64) -> Option<u64> {
        let mut last = key;
        if let Some(held) = &self.messages[&key].file {
            let (at, count) = place(held);
            if at + 1 < count {
                return Some(page(self.messages, key, at + 1));
            }
            last = key - at + count - 1;
        }
        let next = self.messages.range((Excluded(last), Unbounded)).next();
        let Some((&next, _)) = next else {
            self.end = true;
            return None;
        };
        Some(page(self.messages, next, 0))
    }

    /// The message read before this one: the page before it in its item,
    /// or the last page of the item before.
    fn prev(&mut self, key: u64) -> Option<u64> {
        if let Some(held) = &self.messages[&key].file {
            let (at, _) = place(held);
            if at > 0 {
                return Some(page(self.messages, key, at - 1));
            }
        }
        let Some((&prev, m)) = self.messages.range(..key).next_back() else {
            self.start = true;
            return None;
        };
        let last = m.file.as_ref().map_or(0, |held| place(held).1 - 1);
        Some(page(self.messages, prev, last))
    }

    /// The oldest and the newest message held.
    fn first(&mut self) -> u64 {
        let first = *self.messages.first_key_value().unwrap().0;
        page(self.messages, first, 0)
    }
    fn last(&mut self) -> u64 {
        let (&last, m) = self.messages.last_key_value().unwrap();
        let end = m.file.as_ref().map_or(0, |held| place(held).1 - 1);
        page(self.messages, last, end)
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
            let Some(next) = self.next(id) else {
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
            let Some(prev) = self.prev(id) else {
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
        let last = self.last();
        let distance = delta.unsigned_abs() as usize;
        let (mut id, mut offset) = if let Some((id, row)) = anchor {
            if self.messages.contains_key(&id) {
                (id, row.min(self.span(id) - 1))
            } else if let Some((&after, _)) = self.messages.range(id..).next() {
                // The held row has gone. Read on from what followed it.
                (after, 0)
            } else {
                (self.first(), 0)
            }
        } else {
            if delta >= 0 {
                self.end = true;
                let (id, row) = self.back(last, height);
                return (id, row, true);
            }
            self.back(last, height)
        };
        if delta == i64::MIN {
            // The oldest row needs nothing measured on the way there.
            (id, offset) = (self.first(), 0);
            self.start = true;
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
            let Some(next) = self.next(id) else {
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

    fn said(kind: &str, key: &str, body: &str) -> activity::Row {
        activity::Row {
            id: 0,
            observed: 0,
            kind: kind.into(),
            turn: "run".into(),
            key: key.into(),
            body: body.into(),
        }
    }

    /// An item kept in a file is held as its last page, whatever its
    /// length. A walk makes each page it reaches, and the pages the screen
    /// has left are let go, so the item costs what its pages on screen do.
    #[test]
    fn a_long_item_costs_the_pages_a_walk_reaches() {
        use roost_core::source::Source;
        let dir = std::env::temp_dir().join(format!("roost-lazy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str| dir.join(name).into_os_string().into_string().unwrap();
        let whole = |path: &str, len: u64| Source {
            path: path.into(),
            page: 0..len,
            item: 0..len,
        };
        let put = |m: &mut BTreeMap<u64, Message>, id: u64, row: activity::Row, file| {
            earlier::put(
                m,
                activity::Folds::new(false),
                (&[], &[]),
                activity::Row { id: key(id), ..row },
                file,
            )
        };

        // Four tebibytes that hold no bytes: one message, and nothing read.
        let sparse = file("sparse");
        let len = 4 << 40;
        std::fs::File::create(&sparse)
            .unwrap()
            .set_len(len)
            .unwrap();
        let mut m = BTreeMap::new();
        let last = put(
            &mut m,
            2,
            said("agent", "vast", ""),
            Some(whole(&sparse, len)),
        );
        assert_eq!((m.len(), last, id(last)), (1, key(2) + (1 << 26) - 1, 2));
        assert!(m[&last].body.is_empty() && !m[&last].held());
        // Any page of it is one more message, made without a read.
        let middle = page(&mut m, last, 1 << 25);
        assert_eq!((middle, m.len()), (key(2) + (1 << 25), 2));
        trim(&mut m, key(1)..=key(1), |_| false);
        assert_eq!(m.keys().copied().collect::<Vec<_>>(), [last]);

        // Fifty-one pages of rows between two short messages.
        let path = file("rows");
        let text: String = (0..300_000).map(|n| format!("row {n:06}\n")).collect();
        std::fs::write(&path, &text).unwrap();
        let source = whole(&path, text.len() as u64);
        let count = source.count();
        assert_eq!(count, 51);
        let mut m = BTreeMap::new();
        put(&mut m, 1, said("you", "", "question"), None);
        let last = put(&mut m, 2, said("agent", "long", ""), Some(source.clone()));
        put(&mut m, 3, said("agent", "after", "after"), None);
        assert_eq!((m.len(), last), (3, key(2) + count - 1));
        let mut trace = trace::Recorder::default();
        // Reading on from the question reaches the first page and no other.
        let top = Page::new(&mut m, 40, false, &mut trace).locate(Some((key(1), 0)), 0, 12);
        assert_eq!(top, (key(1), 0, false));
        let shown = Page::new(&mut m, 40, false, &mut trace).show(key(1), 0, 12);
        assert_eq!((shown, m.len()), (key(2), 4));
        assert!(m[&key(2)].body.starts_with("row 000000\n") && !m[&last].held());
        // Seven thousand rows on is the second page, made as it is reached.
        let (at, row, _) =
            Page::new(&mut m, 40, false, &mut trace).locate(Some((key(1), 0)), 7000, 12);
        assert_eq!((at, m.len()), (key(2) + 1, 5));
        // The question's rows and the item's one heading come before it.
        let above = Page::new(&mut m, 40, false, &mut trace).span(key(1)) + 1;
        Page::new(&mut m, 40, false, &mut trace).show(at, row, 12);
        let line = m[&at].body.lines().nth(row).unwrap();
        assert_eq!(line, format!("row {:06}", 7000 - above));
        // The newest row of the conversation needs only the last page.
        let (at, _, following) = Page::new(&mut m, 40, false, &mut trace).locate(None, 0, 12);
        assert_eq!((at, following, m.len()), (last, true, 5));
        assert!(m[&last].body.ends_with("row 299999\n"));
        // Going back from there crosses into the page before, made then.
        let rows = Page::new(&mut m, 40, false, &mut trace).span(last);
        let back = -(rows as i64 + 20);
        let (at, row, _) =
            Page::new(&mut m, 40, false, &mut trace).locate(Some((key(3), 0)), back, 12);
        assert_eq!((at, m.len()), (last - 1, 6));
        Page::new(&mut m, 40, false, &mut trace).show(at, row, 12);
        let joined = format!("{}{}", m[&(last - 1)].body, m[&last].body);
        assert!(
            text.ends_with(&joined),
            "two neighbouring pages cover the text once"
        );
        // The pages the screen has left go. The last one stands for the
        // item and stays, as does a page that is chosen.
        trim(&mut m, last - 1..=last, |id| id == key(2));
        assert_eq!(
            m.keys().copied().collect::<Vec<_>>(),
            [key(1), key(2), last - 1, last, key(3)]
        );
        trim(&mut m, key(3)..=key(3), |_| false);
        assert_eq!(
            m.keys().copied().collect::<Vec<_>>(),
            [key(1), last, key(3)]
        );

        // The item grows while two of its pages are held: they stay where
        // they are, and the page that stands for it is the new last one.
        let more = format!("{text}{}", "more\n".repeat(40_000));
        std::fs::write(&path, &more).unwrap();
        let held = page(&mut m, last, 3);
        let grown = whole(&path, more.len() as u64);
        let newer = put(&mut m, 2, said("agent", "long", ""), Some(grown.clone()));
        assert_eq!(newer, key(2) + grown.count() - 1);
        assert_eq!(
            m.keys().copied().collect::<Vec<_>>(),
            [key(1), held, last, newer, key(3)]
        );
        assert_eq!(m[&last].file.as_ref().unwrap().source, grown.nth(count - 1));
        // Text takes the place of the file: every page of it goes.
        let text = put(&mut m, 2, said("agent", "long", "now text"), None);
        assert_eq!(
            m.keys().copied().collect::<Vec<_>>(),
            [key(1), text, key(3)]
        );
        assert!(m[&text].file.is_none() && m[&text].body == "now text");
        // A call joins the group before it and has no key of its own.
        let group = put(
            &mut m,
            4,
            said("tool", "c1", "Shell  ls\n\tstatus completed"),
            None,
        );
        let again = put(
            &mut m,
            5,
            said("tool", "c2", "Shell  pwd\n\tstatus completed"),
            None,
        );
        assert_eq!((group, again, m[&group].calls.len()), (key(4), key(4), 2));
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
