//! Drag endpoints use offsets in the very same lines that paint the pane.
use super::*;
use std::ops::Range;

// None identifies the draft. A drag stays in its starting surface.
#[derive(Clone, Copy, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Point {
    id: Option<u64>,
    pub(super) start: usize,
    end: usize,
}

pub(super) fn point(
    id: Option<u64>,
    line: &Line<'_>,
    bytes: &[u8],
    row: usize,
    col: usize,
) -> Point {
    let Range { start, mut end } = line.hit(row, col).unwrap_or_else(|| {
        let at = line.offset(row + 1);
        at..at
    });
    // A combining mark has no separate hit. Include everything through the
    // start of the next cell, respecting QAT's own rules for emoji and tabs.
    if start != end && bytes.get(end).is_some_and(|b| !b.is_ascii()) {
        for next in col + 1..=col + 8 {
            match line.hit(row, next) {
                Some(hit) if hit.start == start => continue,
                Some(hit) => end = hit.start,
                None => end = line.offset(row + 1),
            }
            break;
        }
    }
    Point { id, start, end }
}

pub(super) fn bytes(m: &Message) -> &[u8] {
    if m.styled.is_empty() {
        m.body.as_bytes()
    } else {
        &m.styled
    }
}

// When crossing a heading, spacer or the pane edge, stop at the closest
// painted body row. Never include the text above/below a clipped viewport.
#[expect(clippy::disallowed_types, reason = "borrow the current transcript")]
pub(super) fn transcript(
    messages: &BTreeMap<u64, Message>,
    targets: &[(usize, usize, u64, usize)],
    row: usize,
    col: usize,
) -> Option<Point> {
    let (first, last, id, skip, msg) = targets
        .iter()
        .filter_map(|&(start, last, id, skip)| {
            let msg = messages.get(&id)?;
            let first = start + usize::from(skip == 0);
            (!msg.folded && first <= last).then_some((first, last, id, skip, msg))
        })
        .min_by_key(|&(first, last, ..)| row.abs_diff(row.clamp(first, last)))?;
    let y = skip.saturating_sub(1) + row.clamp(first, last) - first;
    let line = msg.line();
    if row < first || (row <= last && col < 3) {
        let start = line
            .hit(y, 0)
            .map_or_else(|| line.offset(y + 1), |cell| cell.start);
        return Some(Point {
            id: Some(id),
            start,
            end: start,
        });
    }
    let x = if row > last { msg.cols } else { col - 3 };
    Some(point(Some(id), &line, bytes(msg), y, x))
}

#[derive(Default)]
pub(super) struct Selection {
    origin: Option<(usize, usize)>,
    anchor: Point,
    tip: Option<Point>,
    expired: bool,
    heading: bool,
}

impl Selection {
    // A jump may never have loaded the pages between the endpoints.
    // Neither a reader nor a passage reference should silently omit them.
    #[expect(
        clippy::disallowed_types,
        reason = "borrow the transcript without reloading it"
    )]
    fn complete(messages: &BTreeMap<u64, Message>, first: u64, last: u64) -> bool {
        messages.contains_key(&first)
            && messages.contains_key(&last)
            && messages.range(first..=last).all(|(&id, m)| {
                let Some(page) = &m.file else { return true };
                m.folded
                    || (m.held()
                        && (id == first
                            || !page.source.continued()
                            || messages.contains_key(&(id - 1)))
                        && (id == last || m.tail() != 0 || messages.contains_key(&(id + 1))))
            })
    }

    // Styled text may hide Markdown syntax. Only map back to the source
    // when the visible selection identifies an exact, unambiguous passage.
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "One reference per selected message"
    )]
    pub(super) fn references(
        &self,
        messages: &BTreeMap<u64, Message>,
    ) -> Result<Option<String>, &'static str> {
        const LOST: &str = "Select an unambiguous passage in plain text";
        if self.expired {
            return Err("Selection expired · select again");
        }
        let Some((a, b)) = self.bounds() else {
            return Ok(None);
        };
        let (Some(first), Some(last)) = (a.id, b.id) else {
            return Err("Select conversation text first");
        };
        if !Self::complete(messages, first, last) {
            return Err(LOST);
        }
        let mut ids = Vec::new();
        for (&id, msg) in messages.range(first..=last) {
            if msg.folded {
                continue;
            }
            let data = bytes(msg);
            let Some(mut span) = self.range(Some(id), data.len()) else {
                continue;
            };
            if !matches!(msg.kind.as_str(), "agent" | "you") {
                return Err("Select text messages");
            }
            if !msg.styled.is_empty() {
                let strip = |raw: &[u8]| -> Result<String, &'static str> {
                    let mut parts = std::str::from_utf8(raw).map_err(|_| LOST)?.split('\x1b');
                    let mut text = String::from(parts.next().unwrap_or(""));
                    for part in parts {
                        text.push_str(part.split_once('m').ok_or(LOST)?.1);
                    }
                    Ok(text)
                };
                let text = strip(&data[span.clone()])?;
                if text.is_empty() {
                    return Err(LOST);
                }
                let start = if strip(data)? == msg.body {
                    strip(&data[..span.start])?.len()
                } else {
                    let at = msg.body.find(&text).ok_or(LOST)?;
                    if msg.body.rfind(&text) != Some(at) {
                        return Err(LOST);
                    }
                    at
                };
                span = start..start + text.len();
                if msg.body.get(span.clone()) != Some(&text) {
                    return Err(LOST);
                }
            }
            // The host counts a passage from the start of the item, and a
            // page kept in a file starts some way into it.
            let at = msg.file.as_ref().map_or(0, |held| held.offset as usize);
            // The host numbers items. Each page of one names its item.
            let id = window::id(id);
            ids.push(format!("{id}:{}..{}", span.start + at, span.end + at));
        }
        if ids.is_empty() {
            return Err(LOST);
        }
        Ok(Some(ids.join(",")))
    }
    pub(super) fn click(&self, row: usize, col: usize) -> Option<(u64, Point)> {
        if self.origin == Some((row, col))
            && self.tip.is_none()
            && !self.expired
            && self.anchor.start < self.anchor.end
        {
            Some((self.anchor.id?, self.anchor))
        } else {
            None
        }
    }

    pub(super) fn begin_heading(&mut self, row: usize, col: usize, id: u64) {
        self.begin(
            row,
            col,
            Point {
                id: Some(id),
                ..Point::default()
            },
        );
        self.heading = true;
    }
    pub(super) fn heading_click(&self, row: usize, col: usize) -> Option<u64> {
        if self.heading && self.origin == Some((row, col)) && self.tip.is_none() {
            self.anchor.id
        } else {
            None
        }
    }
    pub(super) fn begin(&mut self, row: usize, col: usize, anchor: Point) {
        *self = Self {
            origin: Some((row, col)),
            anchor,
            ..Self::default()
        };
    }
    pub(super) fn span(&mut self, anchor: usize, caret: usize) {
        let boundary = |at| Point {
            id: None,
            start: at,
            end: at,
        };
        *self = Self {
            anchor: boundary(anchor),
            tip: (anchor != caret).then(|| boundary(caret)),
            ..Self::default()
        };
    }
    pub(super) fn selected(&self) -> bool {
        self.tip.is_some() && !self.dragging() && !self.expired
    }
    pub(super) fn dragging(&self) -> bool {
        self.origin.is_some()
    }
    /// Retain a small selection after scrolling, not every page we walk
    /// past. An overlong drag expires instead of copying a partial reply.
    pub(super) fn pin(&mut self, chosen: Option<u64>) -> impl FnMut(u64) -> bool + '_ {
        let mut spare = 4;
        move |id| {
            if chosen == Some(id) {
                return true;
            }
            let (a, b) = self.bounds().unwrap_or((self.anchor, self.anchor));
            if !(a.id..=b.id).contains(&Some(id)) {
                return false;
            }
            if spare == 0 {
                self.expire();
                return false;
            }
            spare -= 1;
            true
        }
    }
    pub(super) fn extend_draft(
        &mut self,
        row: usize,
        col: usize,
        release: bool,
        point: Point,
    ) -> bool {
        if !self.moved(row, col, release) {
            return false;
        }
        self.tip = Some(point);
        true
    }
    fn moved(&mut self, row: usize, col: usize, release: bool) -> bool {
        let Some(origin) = self.origin else {
            return false;
        };
        if release {
            self.origin = None;
        }
        // A coalesced release can be the only indication of motion. Once
        // dragged, returning to the origin selects just that cell.
        if origin == (row, col) && self.tip.is_none() {
            if release {
                *self = Self::default();
            }
            return false;
        }
        true
    }
    fn bounds(&self) -> Option<(Point, Point)> {
        let tip = self.tip?;
        Some((self.anchor.min(tip), self.anchor.max(tip)))
    }
    fn range(&self, id: Option<u64>, len: usize) -> Option<Range<usize>> {
        let (a, b) = self.bounds()?;
        if !(a.id..=b.id).contains(&id) {
            return None;
        }
        let start = if id == a.id { a.start } else { 0 };
        let end = if id == b.id { b.end } else { len };
        (start < end && end <= len).then_some(start..end)
    }
    pub(super) fn line<'a>(&self, id: u64, msg: &'a Message) -> Line<'a> {
        let mut line = msg.line();
        if let Some(range) = self.range(Some(id), bytes(msg).len()) {
            line.select(range);
        }
        line
    }
    pub(super) fn draft(&self, text: &[u8]) -> Option<Range<usize>> {
        self.range(None, text.len())
    }
    // A new hypothesis can arrive between mouse-down and mouse-up.
    // Keep both endpoints so long as the bytes beneath them survived.
    pub(super) fn revised(&mut self, from: usize) -> bool {
        if self.anchor.end > from || self.tip.is_some_and(|p| p.end > from) {
            self.clear_draft();
        }
        self.anchor.id.is_none() && (self.tip.is_some() || self.dragging())
    }
    pub(super) fn clear_draft(&mut self) {
        if self.anchor.id.is_none() && !self.expired {
            *self = Self::default();
        }
    }
    pub(super) fn invalidate(&mut self, id: u64) {
        let (a, b) = self.bounds().unwrap_or((self.anchor, self.anchor));
        if (a.id..=b.id).contains(&Some(id)) {
            self.expire();
        }
    }
    pub(super) fn expire(&mut self) {
        *self = Self {
            expired: self.expired || self.tip.is_some() || self.dragging(),
            ..Self::default()
        };
    }
    pub(super) fn retain_from(&mut self, first: u64) {
        let earliest = self.bounds().map_or(self.anchor, |(a, _)| a);
        if let Some(id) = earliest.id
            && id < first
        {
            self.invalidate(id);
        }
    }

    #[expect(
        clippy::disallowed_types,
        reason = "one copy from the bounded rendered transcript or prompt"
    )]
    pub(super) fn copy(
        &self,
        messages: &BTreeMap<u64, Message>,
        draft: &[u8],
    ) -> Result<Option<String>, &'static str> {
        const LOST: &str = "Selection expired · Esc clears it";
        if self.expired {
            return Err(LOST);
        }
        let Some((a, b)) = self.bounds() else {
            return Ok(None);
        };
        let mut out = String::new();
        if let (Some(first), Some(last)) = (a.id, b.id) {
            if !Self::complete(messages, first, last) {
                return Err(LOST);
            }
            let mut join_next = false;
            for (&id, msg) in messages.range(first..=last) {
                if msg.folded {
                    continue;
                }
                let data = bytes(msg);
                let Some(range) = self.range(Some(id), data.len()) else {
                    continue;
                };
                let text = std::str::from_utf8(&data[range]).map_err(|_| LOST)?;
                // Only trusted renderer output contains SGR. In plain mode
                // no sequence in the message is a style delimiter.
                let before = out.len();
                if msg.styled.is_empty() {
                    out.push_str(text);
                } else {
                    let mut parts = text.split('\x1b');
                    out.push_str(parts.next().unwrap());
                    for part in parts {
                        out.push_str(part.split_once('m').ok_or(LOST)?.1);
                    }
                }
                if !join_next && before > 0 && before < out.len() && !out[..before].ends_with('\n')
                {
                    out.insert(before, '\n');
                }
                // Styled rows omit the final LF owned by a non-final page.
                // A forced page cut inside a long line has no LF to restore.
                join_next = msg.tail() == 0 && !msg.body.ends_with('\n');
            }
        } else if let Some(range) = self.draft(draft) {
            out.push_str(std::str::from_utf8(&draft[range]).map_err(|_| "Invalid UTF-8 in draft")?);
        }
        if out.is_empty() {
            return Err("No text selected · Esc clears it");
        }
        Ok(Some(out))
    }
}

impl View {
    pub(super) fn drag(&mut self, row: usize, col: usize, release: bool) {
        if !self.selection.moved(row, col, release) {
            return;
        }
        let tip = if self.selection.anchor.id.is_some() {
            let Some(p) = transcript(&self.messages, &self.targets, row, col) else {
                return;
            };
            p
        } else {
            let f = &self.pointer;
            let draft = &self.drafts[&self.slot];
            let line = Line::plain(&draft.text, f.w - 3, Label::Off).with_breaks();
            let y = f.skip + row.clamp(f.first, f.h - 1 - f.gap) - f.first;
            let x = if row < f.first {
                0
            } else if row >= f.h - f.gap {
                f.w
            } else {
                col.saturating_sub(4)
            };
            self.selected = None;
            point(None, &line, &draft.text, y, x)
        };
        self.selection.tip = Some(tip);
        // Discover the shortcut on release, without resolving a selection or
        // reading any history until Keep is actually requested.
        self.notice = if release
            && self
                .provider
                .split_whitespace()
                .any(|cap| cap == "references")
            && [self.selection.anchor, tip].iter().all(|p| {
                p.id.and_then(|id| self.messages.get(&id))
                    .is_some_and(|m| matches!(m.kind.as_str(), "agent" | "you"))
            }) {
            self.keymap.help(
                "◆ {keep-touchstone} keep · /note selection · {list-touchstones} marks · {copy} copy · {read} read",
            )
        } else {
            "Ctrl-Y copy selection · F2 read · Esc clear".into()
        };
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    reason = "small in-memory transcript fixtures"
)]
mod tests {
    use super::*;

    fn message(body: &str) -> Message {
        let mut m = Message::said(0, "agent".into(), String::new(), String::new(), body.into());
        m.prepare(6, false);
        m
    }

    #[test]
    fn reading_across_pages_preserves_words_and_never_skips_released_text() {
        use roost_core::source::{PAGE, Source};
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .join(format!("roost-select-{}", std::process::id()));
        let body = "x".repeat(PAGE as usize - 3) + "seaweed";
        std::fs::write(&path, &body).unwrap();
        let source = Source {
            path: path.to_str().unwrap().into(),
            page: 0..PAGE,
            item: 0..body.len() as u64,
        };
        let mut messages = BTreeMap::new();
        for n in 0..2 {
            let mut m = message("");
            m.file = Some(message::Held::new(source.nth(n)));
            m.current(80);
            messages.insert(window::key(1) + n, m);
        }
        std::fs::remove_file(path).unwrap();
        messages.insert(window::key(2), message("next"));
        let mut s = Selection {
            anchor: Point {
                id: Some(window::key(1)),
                start: PAGE as usize - 3,
                end: PAGE as usize - 2,
            },
            tip: Some(Point {
                id: Some(window::key(2)),
                start: 3,
                end: 4,
            }),
            ..Selection::default()
        };
        window::trim(&mut messages, window::key(2)..=window::key(2), s.pin(None));
        assert_eq!(
            s.copy(&messages, b"").unwrap().as_deref(),
            Some("seaweed\nnext")
        );
        // A real line ending still separates pages, including in styled
        // mode where the renderer omits the trailing LF from its rows.
        let first = messages.get_mut(&window::key(1)).unwrap();
        first.styled.extend_from_slice(first.body.as_bytes());
        first.body.push('\n');
        assert_eq!(
            s.copy(&messages, b"").unwrap().as_deref(),
            Some("sea\nweed\nnext")
        );
        messages.get_mut(&(window::key(1) + 1)).unwrap().release();
        assert!(s.copy(&messages, b"").is_err());
        assert!(s.references(&messages).is_err());
        messages.remove(&(window::key(1) + 1));
        assert!(s.copy(&messages, b"").is_err());
    }

    #[test]
    fn scrolling_expires_an_oversized_selection_without_retargeting_read() {
        let mut s = Selection {
            anchor: Point {
                id: Some(1),
                start: 0,
                end: 1,
            },
            tip: Some(Point {
                id: Some(6),
                start: 0,
                end: 1,
            }),
            ..Selection::default()
        };
        {
            let mut keep = s.pin(Some(2));
            assert!((1..=5).all(&mut keep));
            assert!(!keep(6));
        }
        assert!(s.copy(&BTreeMap::new(), b"draft").is_err());
        assert!(s.references(&BTreeMap::new()).is_err());
    }

    #[test]
    fn reversed_across_clipped_rows_skips_folded_and_styles() {
        let a = message("hiddenabc青e\u{301}\nend");
        let mut b = message("secret");
        b.folded = true;
        let mut c = message("raw");
        c.styled.extend_from_slice(b"\x1b[0;31mabc\x1b[0mdefhidden");
        let messages = BTreeMap::from([(1, a), (2, b), (3, c)]);
        let targets = [(2, 3, 1, 2), (5, 5, 2, 0), (6, 7, 3, 0)];
        let hit = |row, col| transcript(&messages, &targets, row, col).unwrap();
        let mut s = Selection::default();
        s.begin(7, 6, hit(7, 6));
        assert!(s.dragging());
        assert!(s.moved(2, 7, true));
        s.tip = Some(hit(2, 7));
        assert!(!s.dragging());
        assert_eq!(
            s.copy(&messages, b"").unwrap().as_deref(),
            Some("青e\u{301}\nend\nabcd")
        );
        let mut screen = Vec::new();
        s.line(1, &messages[&1])
            .paint(&mut screen, 1, 1, 1)
            .unwrap();
        assert!(
            String::from_utf8(screen)
                .unwrap()
                .contains("abc\x1b[7m青e\u{301}\x1b[27m")
        );
        s.invalidate(4);
        assert!(s.copy(&messages, b"").is_ok());
        s.retain_from(2);
        assert!(s.copy(&messages, b"").is_err());
    }

    #[test]
    fn partial_words_preserve_a_drag_until_its_text_changes() {
        let mut s = Selection::default();
        s.begin(
            1,
            1,
            Point {
                id: None,
                start: 1,
                end: 2,
            },
        );
        assert!(s.revised(3));
        assert!(s.dragging());
        s.tip = Some(Point {
            id: None,
            start: 3,
            end: 4,
        });
        assert!(s.revised(4));
        assert_eq!(s.draft(b"word more"), Some(1..4));
        assert!(!s.revised(3));
        assert!(!s.dragging());
        assert!(s.draft(b"worn").is_none());
        s.span(4, 1);
        assert!(s.revised(4));
        assert!(!s.revised(1));
    }

    #[test]
    fn single_click_vs_drag_through_tab_and_combining_mark() {
        let bytes = "x\tye\u{301}!".as_bytes();
        let line = Line::plain(bytes, 8, Label::Off).with_breaks();
        let hit = |y, x| point(None, &line, bytes, y, x);
        let mut s = Selection::default();
        s.begin(1, 3, hit(0, 2));
        assert!(!s.moved(1, 3, true));
        assert!(!s.dragging());
        assert!(s.draft(bytes).is_none());
        s.begin(1, 3, hit(0, 2));
        assert!(s.moved(2, 2, false));
        s.tip = Some(hit(1, 1));
        assert_eq!(&bytes[s.draft(bytes).unwrap()], "\tye\u{301}".as_bytes());
        s.clear_draft();
        assert!(!s.dragging());
        assert!(s.draft(bytes).is_none());
    }

    #[test]
    fn outside_release_stops_at_visible_wrap_and_change_blocks_copy() {
        let messages = BTreeMap::from([(5, message("hiddenfirst secondtail"))]);
        let targets = [(2, 3, 5, 2)];
        let hit = |row, col| transcript(&messages, &targets, row, col).unwrap();
        let mut s = Selection::default();
        s.begin(2, 3, hit(2, 3));
        assert!(s.moved(20, 1, false));
        s.tip = Some(hit(20, 1));
        assert_eq!(
            s.copy(&messages, b"").unwrap().as_deref(),
            Some("first second")
        );
        assert!(s.moved(2, 3, true));
        s.tip = Some(hit(2, 3));
        assert_eq!(s.copy(&messages, b"").unwrap().as_deref(), Some("f"));
        s.invalidate(5);
        assert!(s.copy(&messages, b"").is_err());
    }
}
