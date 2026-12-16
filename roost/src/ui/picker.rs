use super::*;

#[expect(
    clippy::disallowed_types,
    reason = "one bounded filter and at most 30 saved thread labels"
)]
pub(super) struct Picker {
    filter: Draft,
    index: usize,
    saved: Option<Vec<Meta>>,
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
            saved: None,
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
        &self,
        live: &[Meta],
        rows: &mut impl RowSink,
        w: usize,
        h: usize,
    ) -> io::Result<()> {
        let hits = self.matches(live);
        let title = if self.saved.is_some() {
            "Saved threads"
        } else {
            "Conversations"
        };
        let filter = String::from_utf8_lossy(&self.filter.text);
        field(
            rows,
            0,
            w,
            TEAL,
            &format!("  {title}   › {filter}    ↑ ↓ select   Enter open   Esc back"),
        )?;
        if hits.is_empty() {
            return field(rows, 1, w, DIM, "  No matches");
        }
        let start = (self.index + 1).saturating_sub(h - 1);
        for (i, &n) in hits.iter().enumerate().skip(start).take(h - 1) {
            let m = &self.saved.as_deref().unwrap_or(live)[n];
            let style = if i == self.index {
                "\x1b[7m"
            } else if m.state == "input" {
                GOLD
            } else {
                RESET
            };
            field(
                rows,
                i - start + 1,
                w,
                style,
                &format!(
                    "  {:>3}  {:<8}  {}    {}",
                    n + 1,
                    m.state,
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
        match input {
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
