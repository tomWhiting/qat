//! The whole output of one call, read by page from the file its backend
//! keeps. The record in the conversation holds only the head of it. This
//! pane walks the same pages a long message uses, so nothing is cut and
//! nothing is held beyond what is on screen. A page is made when a walk
//! reaches it, so output of any length opens at once.
use super::*;
use roost_core::data::activity::kept;

#[expect(
    clippy::disallowed_types,
    reason = "one small record for each page of the open output near the screen"
)]
pub(super) struct Output {
    title: String,
    pages: BTreeMap<u64, Message>,
    /// `None` follows the end.
    anchor: Option<(u64, usize)>,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one title and one page record per 64 KiB of the open output"
)]
impl View {
    /// Whether this call's output is kept in a file.
    pub(super) fn has_output(&self, call: u64) -> bool {
        self.call(call).is_some_and(|c| kept(&c.body).is_some())
    }
    fn call(&self, id: u64) -> Option<&activity::Call> {
        let (_, group) = self.messages.range(..=id).next_back()?;
        group.calls.iter().find(|call| call.id == id)
    }
    /// Open the output of a call at its start, or where `seek` first occurs.
    pub(super) fn open_output(&mut self, call: u64, seek: Option<&str>) -> bool {
        let Some(found) = self.call(call) else {
            return false;
        };
        let Some(whole) = kept(&found.body) else {
            return false;
        };
        let title = found.body.lines().next().unwrap_or("");
        let title = String::from(title);
        let (observed, key) = (found.observed, found.key.clone());
        // The last page stands for the output. The others are made as
        // they are reached, the first one here.
        let count = whole.count().min(window::PAGES);
        let mut pages = BTreeMap::new();
        let mut message =
            Message::said(observed, "output".into(), key, String::new(), String::new());
        message.file = Some(message::Held::new(whole.nth(count - 1)));
        pages.insert(count, message);
        let mut anchor = Some((window::page(&mut pages, count, 0), 0));
        let cols = self.pointer.w.saturating_sub(2);
        if let Some(query) = seek.filter(|q| !q.is_empty()) {
            // Each page is read in turn and let go.
            let mut buffer = [0; (roost_core::source::PAGE + roost_core::source::LOOK) as usize];
            let hit = (0..count).find(|n| {
                let read = whole.nth(*n).read_into(&mut buffer);
                read.is_ok_and(|text| text.contains(query))
            });
            if let Some(n) = hit {
                let id = window::page(&mut pages, count, n);
                let row = actions::passage(pages.get_mut(&id).unwrap(), cols, false, query);
                anchor = Some((id, row.unwrap_or(0)));
            }
        }
        self.details = None;
        self.output = Some(Output {
            title: format!(
                "{title}  ·  {:.1} KiB",
                (whole.item.end - whole.item.start) as f64 / 1024.0
            ),
            pages,
            anchor,
        });
        true
    }
    pub(super) fn output_key(&mut self, input: Input) -> bool {
        let Some(output) = &mut self.output else {
            return false;
        };
        match input {
            Input::Key(Key::Up, _) => self.scroll = self.scroll.saturating_sub(1),
            Input::Key(Key::Down, _) => self.scroll = self.scroll.saturating_add(1),
            Input::Key(Key::PageUp, mods) if mods.contains(Mods::SHIFT) => self.scroll = i64::MIN,
            Input::Key(Key::Home, _) => self.scroll = i64::MIN,
            Input::Key(Key::PageUp, _) => self.scroll = self.scroll.saturating_sub(self.page()),
            Input::Key(Key::PageDown, _) => self.scroll = self.scroll.saturating_add(self.page()),
            Input::Key(Key::End, _) => (output.anchor, self.scroll) = (None, 0),
            Input::Key(Key::Escape, _) | Input::Byte(12 | 10 | 13) => self.output = None,
            _ => {}
        }
        true
    }
    pub(super) fn paint_output(
        &mut self,
        rows: &mut impl RowSink,
        w: usize,
        h: usize,
    ) -> io::Result<()> {
        let Some(output) = &mut self.output else {
            return Ok(());
        };
        let title = format!("  Output  ·  {}", output.title);
        field(rows, 0, w, identity::accent(self.slot), &title)?;
        let visible = h - 2;
        self.page_rows = visible;
        let mut page = window::Page::new(&mut output.pages, w - 2, false, &mut self.trace);
        let (first, offset, following) = page.locate(output.anchor, self.scroll, visible);
        output.anchor = (!following).then_some((first, offset));
        let last = page.show(first, offset, visible);
        let mut row = 1;
        for (&id, page) in output.pages.range(first..=last) {
            let skip = if id == first { offset } else { 0 };
            // The first page keeps one empty row above it and the last one
            // below, where a message has its heading and its gap.
            row += usize::from(skip < page.head());
            let off = skip.saturating_sub(page.head());
            if row <= visible && off < page.height {
                let count = (visible + 1 - row).min(page.height - off);
                row += page
                    .line()
                    .paint_rows(&mut Indent(rows, b"  "), off, row, count)?;
            }
            row += page.tail();
            if row > visible {
                break;
            }
        }
        for (&id, page) in &mut output.pages {
            if page.held() && !(first..=last).contains(&id) {
                page.release();
            }
        }
        window::trim(&mut output.pages, first..=last, None);
        self.scroll = 0;
        let keys = "  ↑ ↓ PgUp PgDn scroll   Shift-PgUp start   End end   Esc back";
        field(rows, h - 1, w, DIM, keys)
    }
}
