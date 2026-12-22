//! Disposable search surface. Only committing a target may move the reader.
use super::*;
use roost_client::history::{LiveSearch, Speaker};
use std::sync::mpsc::TryRecvError;

const KINDS: &[(&str, Option<Speaker>)] = &[
    ("All", Some(Speaker::All)),
    ("User", Some(Speaker::User)),
    ("Assistant", Some(Speaker::Assistant)),
    ("Tools", Some(Speaker::Tools)),
    ("Tabs", None),
];

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one editor, up to 128 live slot numbers and one thread identity"
)]
pub(super) struct Live {
    editor: Draft,
    kind: usize,
    slots: Vec<usize>,
    due: Option<Instant>,
    scan: Option<LiveSearch>,
    owner: String,
    submit: bool,
    top: usize,
    paste: bool,
}

impl Live {
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.due
    }

    fn tabs(&self) -> bool {
        KINDS[self.kind].1.is_none()
    }

    fn count(&self, view: &View) -> usize {
        if self.tabs() {
            self.slots.len()
        } else {
            view.hits.len()
        }
    }

    fn reset(&mut self, v: &mut View) {
        // A fresh scan has its own receiver. An old worker can neither
        // repopulate a new query nor consume events from it.
        self.scan = None;
        self.due = None;
        self.submit = false;
        self.top = 0;
        self.slots.clear();
        self.owner.clone_from(&v.meta[v.slot - 1].thread);
        v.hits.clear();
        v.hit = 0;
        v.query.clear();
        v.notice.clear();
        if self.paste {
            return;
        }
        if self.editor.overflow {
            v.notice = "Ctrl-U to reset · use one line up to 4096 bytes".into();
            return;
        }
        let Ok(query) = std::str::from_utf8(&self.editor.text) else {
            return;
        };
        v.query.push_str(query);
        if self.tabs() {
            let query = query.to_lowercase();
            for (n, m) in v.meta.iter().enumerate() {
                if query.is_empty()
                    || [&m.title, &m.agent, &m.thread]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&query))
                {
                    self.slots.push(n + 1);
                }
            }
        } else if !query.is_empty() {
            self.due = Some(Instant::now() + Duration::from_millis(120));
        }
    }
}

#[expect(
    clippy::disallowed_macros,
    reason = "one 4096-byte filter, a 48-excerpt result set and clipped visible rows"
)]
impl View {
    pub(super) fn begin_search(&mut self) {
        if self
            .jobs
            .iter()
            .any(|j| matches!(j.task, Task::Call | Task::Search | Task::Get))
        {
            self.notice = "Already waiting for results · Esc stops waiting".into();
            return;
        }
        let mut state = Live::default();
        state.reset(self);
        self.find = Some(state);
    }

    pub(super) fn poll_search(&mut self, now: Instant) -> bool {
        let Some(state) = self.find.as_ref() else {
            return false;
        };
        if state.owner != self.meta[self.slot - 1].thread {
            let mut state = self.find.take().unwrap();
            state.reset(self);
            self.find = Some(state);
            return true;
        }
        if state.due.is_none_or(|at| now < at) {
            return false;
        }
        let mut s = self.find.take().unwrap();
        s.due = None;
        if s.scan.is_none() {
            let Some(kind) = KINDS[s.kind].1 else {
                self.find = Some(s);
                return false;
            };
            match LiveSearch::start(
                self.endpoint.clone(),
                self.slot,
                s.owner.clone(),
                self.query.clone(),
                kind,
            ) {
                Ok(job) => s.scan = Some(job),
                Err(_) => {
                    self.notice = "Could not start history search".into();
                    self.find = Some(s);
                    return true;
                }
            }
        }
        let mut changed = false;
        let job = s.scan.as_ref().unwrap();
        loop {
            match job.results.try_recv() {
                Ok(Ok(Some(found))) => {
                    self.hits.push(actions::Hit::preview(found));
                    changed = true;
                }
                Err(TryRecvError::Empty) => {
                    s.due = Some(now + Duration::from_millis(24));
                    self.find = Some(s);
                    return changed;
                }
                Ok(Ok(None)) => break,
                _ => {
                    self.hits.clear();
                    self.hit = 0;
                    self.notice = "History unavailable · check provider or history helper".into();
                    break;
                }
            }
        }
        s.scan = None;
        if !s.submit || self.hits.is_empty() {
            self.find = Some(s);
        }
        true
    }

    pub(super) fn search_key(&mut self, input: Input) {
        let mut state = self.find.take().unwrap();
        let count = state.count(self);
        let page = self.pointer.h.saturating_sub(4);
        let mut accept = false;
        let mut close = false;
        let mut step = 0;
        let mut cycle = 0;
        match input {
            Input::Key(Key::Escape, _) | Input::Byte(3 | 6) => close = true,
            Input::Byte(9) => cycle = 1,
            Input::Key(Key::BackTab, _) => cycle = KINDS.len() - 1,
            Input::Byte(16) => {
                state.kind = KINDS.len() - 1;
                state.reset(self);
            }
            Input::Key(Key::Up, _) => step = -1,
            Input::Key(Key::Down, _) => step = 1,
            Input::Key(Key::PageUp, _) => step = -(page as isize),
            Input::Key(Key::PageDown, _) => step = page as isize,
            Input::Byte(10 | 13) => accept = true,
            Input::Mouse(m) if m.kind == MouseKind::Press => {
                let row = usize::from(m.row);
                match m.button {
                    Button::WheelUp => step = -1,
                    Button::WheelDown => step = 1,
                    Button::Right => close = true,
                    Button::Left if row == 1 => cycle = 1,
                    Button::Left if (3..3 + page).contains(&row) => {
                        let index = state.top + row - 3;
                        if index < count {
                            self.hit = index;
                            accept = true;
                        }
                    }
                    _ => {}
                }
            }
            Input::PasteStart => {
                state.paste = true;
                state.reset(self);
            }
            Input::PasteEnd => {
                state.paste = false;
                state.reset(self);
            }
            Input::Pasted(0..=31 | 127) => state.editor.overflow = true,
            Input::Byte(15) => {}
            _ => {
                let editor = &mut state.editor;
                let before = editor.text.len();
                if before >= 4096
                    && matches!(input, Input::Byte(32..=126 | 128..=255) | Input::Pasted(_))
                {
                    editor.overflow = true;
                } else {
                    editor.edit(input);
                }
                if !state.paste
                    && (before != editor.text.len() || editor.overflow || input == Input::Byte(21))
                {
                    state.reset(self);
                }
            }
        }
        if close || accept && !state.tabs() && state.editor.text.is_empty() {
            self.hits.clear();
            self.hit = 0;
            self.query.clear();
            self.notice.clear();
            return;
        }
        if cycle > 0 {
            state.kind = (state.kind + cycle) % KINDS.len();
            state.reset(self);
        } else if step != 0 {
            self.hit = self
                .hit
                .saturating_add_signed(step)
                .min(count.saturating_sub(1));
        } else if accept && count != 0 {
            if state.tabs() {
                let slot = state.slots[self.hit];
                if slot != self.slot && slot <= self.meta.len() {
                    self.select(slot);
                }
            }
            // The regular history viewer opens the exact selected excerpt,
            // including its turn, item, copy and jump controls.
            return;
        } else if accept && state.due.is_some() {
            state.submit = true;
            state.due = Some(Instant::now());
        }
        self.find = Some(state);
    }

    pub(super) fn paint_search(
        &mut self,
        rows: &mut impl RowSink,
        w: usize,
        h: usize,
        focus: bool,
    ) -> io::Result<()> {
        let s = self.find.as_ref().unwrap();
        let count = s.count(self);
        let cap = h - 4;
        let top = self.hit.saturating_sub(cap - 1);
        let mode = KINDS[s.kind].0;
        let more = if s.due.is_some() {
            " …"
        } else if !s.tabs() && count == 48 {
            "+"
        } else {
            ""
        };
        field(
            rows,
            0,
            w,
            TEAL,
            &format!(
                "  {mode}  {}/{}{more}   ·   Tab  All / User / Assistant / Tools / Tabs",
                (self.hit + 1).min(count),
                count
            ),
        )?;
        let text = std::str::from_utf8(&s.editor.text).unwrap_or("");
        let prefix = text.get(..s.editor.caret).unwrap_or("");
        let visible = qat_view::rows::suffix(prefix, w - 5);
        let start = prefix.len() - visible.len();
        field(rows, 1, w, RESET, &format!(" › {}", &text[start..]))?;
        if focus {
            self.cursor = Some((2, 4 + table::width(visible.as_bytes(), w)));
        }
        if count == 0 {
            let hint = if !self.notice.is_empty() {
                &self.notice
            } else if s.due.is_some() {
                "Searching…"
            } else if s.tabs() {
                "No matching tabs"
            } else if text.is_empty() {
                "Type to search this conversation"
            } else if self.provider.split_whitespace().next() == Some("touchstone") {
                "No history matches · Esc then /comments TEXT to search comments"
            } else {
                "No history matches"
            };
            field(rows, 2, w, DIM, hint)?;
        }
        for index in top..count.min(top + cap) {
            let line = if s.tabs() {
                let slot = s.slots[index];
                let Some(m) = self.meta.get(slot - 1) else {
                    continue;
                };
                format!("  #{slot}  {}  {}  {}", m.agent, m.title, m.state)
            } else {
                let item = &self.hits[index];
                let pos = item.text.find(&self.query).unwrap_or(0);
                let from = item.text.ceil_char_boundary(pos.saturating_sub(w / 4));
                let to = item
                    .text
                    .floor_char_boundary((pos + w * 4).min(item.text.len()));
                format!(
                    "  {}   {}",
                    item.kind,
                    item.text[from..to].replace(['\n', '\t'], " ")
                )
            };
            field(
                rows,
                2 + index - top,
                w,
                if index == self.hit { "\x1b[7m" } else { RESET },
                &line,
            )?;
        }
        if !s.submit
            && let Some(hit) = self.hits.get(self.hit)
        {
            field(
                rows,
                h - 2,
                w,
                DIM,
                &format!("  Turn {}    Item {}", hit.turn, hit.item),
            )?;
        }
        field(
            rows,
            h - 1,
            w,
            GOLD,
            if w >= 70
                && !s.tabs()
                && count != 0
                && self.provider.split_whitespace().next() == Some("touchstone")
            {
                "  ↑↓ choose   Enter open   Tab scope   Esc back   /comments TEXT"
            } else if w >= 48 {
                "  ↑↓ choose   Enter open   Tab scope   Esc back"
            } else {
                " ↑↓  Enter  Tab  Esc"
            },
        )?;
        self.find.as_mut().unwrap().top = top;
        Ok(())
    }
}
