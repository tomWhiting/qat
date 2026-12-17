use super::*;

#[expect(
    clippy::disallowed_types,
    reason = "one bounded filter and at most 30 saved thread labels"
)]
pub(super) struct Picker {
    filter: Draft,
    index: usize,
    top: usize,
    visible: Vec<usize>,
    tab: std::ops::Range<usize>,
    back: std::ops::Range<usize>,
    saved: Option<Vec<Meta>>,
    attention: Option<Vec<usize>>,
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "matching indices for at most 128 slots or 30 saved thread labels"
)]
impl Picker {
    pub fn live(slot: usize) -> Self {
        Self {
            filter: Draft::default(),
            index: slot - 1,
            top: 0,
            visible: Vec::new(),
            tab: 0..0,
            back: 0..0,
            saved: None,
            attention: None,
        }
    }
    pub fn saved(text: &str) -> Self {
        let mut p = Self::live(1);
        p.saved = Some(
            text.lines()
                .skip(1)
                .take(30)
                .filter_map(|row| {
                    let (id, title) = row.split_once(' ')?;
                    Some(Meta {
                        thread: id.into(),
                        title: title.trim().into(),
                        state: "saved".into(),
                        model: String::new(),
                        usage: String::new(),
                        agent: String::new(),
                        revision: 0,
                        queued: 0,
                        read: 0,
                    })
                })
                .collect(),
        );
        p
    }
    fn matches(&self, live: &[Meta]) -> Vec<usize> {
        let needle = String::from_utf8_lossy(&self.filter.text).to_lowercase();
        self.saved
            .as_deref()
            .unwrap_or(live)
            .iter()
            .enumerate()
            .filter(|(n, _)| {
                self.attention
                    .as_ref()
                    .is_none_or(|indices| indices.binary_search(n).is_ok())
            })
            .filter(|(n, m)| {
                needle.is_empty()
                    || m.title.to_lowercase().contains(&needle)
                    || m.thread.to_lowercase().contains(&needle)
                    || (n + 1).to_string() == needle
            })
            .map(|(n, _)| n)
            .collect()
    }
    pub fn draw(
        &mut self,
        live: &[Meta],
        drafts: &BTreeMap<usize, Draft>,
        rows: &mut impl RowSink,
        w: usize,
        h: usize,
        activity: bool,
    ) -> io::Result<()> {
        let hits = self.matches(live);
        let title = if self.saved.is_some() {
            "Saved threads"
        } else if self.attention.is_some() {
            "Attention"
        } else {
            "Conversations"
        };
        let hint = if self.saved.is_some() {
            ""
        } else if self.attention.is_some() {
            "Tab all   "
        } else {
            "Tab attention   "
        };
        let filter = String::from_utf8_lossy(&self.filter.text);
        let prefix = format!("  {title}   › {filter}    ");
        let header = format!("{prefix}{hint}↑ ↓ select   Enter open   ");
        let tab = 1 + table::width(prefix.as_bytes(), w);
        let back = 1 + table::width(header.as_bytes(), w);
        self.tab = tab..tab + hint.trim_end().len();
        self.back = back..back + 8;
        field(rows, 0, w, TEAL, &format!("{header}Esc back"))?;
        self.visible.clear();
        if hits.is_empty() {
            return field(rows, 1, w, DIM, "  No matches");
        }
        self.index = self.index.min(hits.len() - 1);
        let start = self
            .top
            .min(hits.len().saturating_sub(h - 1))
            .min(self.index)
            .max((self.index + 1).saturating_sub(h - 1));
        self.top = start;
        for (i, &n) in hits.iter().enumerate().skip(start).take(h - 1) {
            self.visible.push(n);
            let m = &self.saved.as_deref().unwrap_or(live)[n];
            let draft = if self.saved.is_none() && drafts.get(&(n + 1)).is_some_and(Draft::unsent) {
                "· draft  "
            } else {
                ""
            };
            let style = if i == self.index {
                "\x1b[7m"
            } else if matches!(m.state.as_str(), "input" | "error") {
                GOLD
            } else if activity && m.unread() {
                identity::accent(n + 1)
            } else {
                RESET
            };
            field(
                rows,
                i - start + 1,
                w,
                style,
                &format!(
                    "  {:>3}  {:<8}  {draft}{}    {}",
                    n + 1,
                    if (activity || self.attention.is_some()) && m.unread() {
                        "new"
                    } else {
                        &m.state
                    },
                    m.title,
                    m.thread
                ),
            )?;
        }
        Ok(())
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one search query of at most 4096 bytes"
)]
impl View {
    pub(super) fn picker_key(&mut self, input: Input) -> bool {
        if let Some(d) = self.find.as_mut() {
            match input {
                Input::Key(Key::Escape, _) | Input::Byte(6) => self.find = None,
                Input::Byte(10 | 13) => {
                    if d.text.is_empty() {
                        self.find = None;
                    } else if d.text.len() > 4096 {
                        self.notice = "Query exceeds 4096 bytes".into();
                    } else if let Ok(q) = String::from_utf8(d.text.clone())
                        && self.start_job(Task::Search, &q)
                    {
                        self.find = None;
                    }
                }
                _ => d.edit(input),
            }
            return true;
        }
        let Some(p) = self.picker.as_mut() else {
            return false;
        };
        let hits = p.matches(&self.meta);
        let end = hits.len().saturating_sub(1);
        let input = if let Input::Mouse(m) = input {
            let (row, col) = (usize::from(m.row), usize::from(m.col));
            match m.button {
                Button::Right => Input::Byte(16),
                Button::Left if row == 1 && p.tab.contains(&col) => Input::Byte(9),
                Button::Left if row == 1 && p.back.contains(&col) => Input::Byte(16),
                Button::Left if row >= 2 => {
                    let Some(slot) = p.visible.get(row - 2) else {
                        return true;
                    };
                    let Some(index) = hits.iter().position(|n| n == slot) else {
                        return true;
                    };
                    p.index = index;
                    Input::Byte(13)
                }
                Button::WheelUp | Button::WheelDown => {
                    let shift = if m.button == Button::WheelUp { -3 } else { 3 };
                    p.top = p
                        .top
                        .saturating_add_signed(shift)
                        .min(hits.len().saturating_sub(p.visible.len()));
                    p.index = p.index.saturating_add_signed(shift).min(end);
                    return true;
                }
                _ => return true,
            }
        } else {
            input
        };
        match input {
            Input::Byte(9) if p.saved.is_none() => {
                // Freeze membership while choosing. A finishing turn must not move Enter.
                if p.attention.take().is_none() {
                    p.attention = Some(
                        self.meta
                            .iter()
                            .enumerate()
                            .filter_map(|(i, m)| m.attention().then_some(i))
                            .collect(),
                    );
                }
                p.index = 0;
            }
            Input::Key(Key::Up, _) => p.index = p.index.saturating_sub(1),
            Input::Key(Key::Down, _) => p.index = (p.index + 1).min(end),
            Input::Key(Key::Home, _) => p.index = 0,
            Input::Key(Key::End, _) => p.index = end,
            Input::Key(Key::PageUp, _) => p.index = p.index.saturating_sub(10),
            Input::Key(Key::PageDown, _) => p.index = (p.index + 10).min(end),
            Input::Byte(10 | 13) => {
                if let Some(&n) = hits.get(p.index) {
                    if let Some(saved) = &p.saved {
                        let id = saved[n].thread.clone();
                        self.picker = None;
                        if let Some(j) = self.meta.iter().position(|m| m.thread == id) {
                            self.select(j + 1);
                        } else {
                            self.command("resume", &id);
                        }
                    } else {
                        self.select(n + 1);
                    }
                }
            }
            Input::Key(Key::Escape, _) | Input::Byte(16) => self.picker = None,
            _ => {
                p.filter.edit(input);
                p.index = 0;
            }
        }
        true
    }
}
