use super::*;

use crate::json::Json;
use lodestone_json::Value;

#[expect(clippy::disallowed_types, reason = "one selected saved thread ID")]
pub(super) enum Destination {
    Live(usize),
    Saved(String),
}

#[expect(
    clippy::disallowed_types,
    reason = "one page of at most 30 provider results"
)]
struct Saved {
    rows: Vec<Session>,
    all: bool,
    query: String,
    next: String,
}
#[expect(clippy::disallowed_types, reason = "bounded metadata only, no turns")]
struct Session {
    thread: String,
    title: String,
    preview: String,
    cwd: String,
    source: String,
    at: u64,
}

#[expect(
    clippy::disallowed_types,
    reason = "one filter, 30 saved rows and up to 64 previous 4 KiB tokens"
)]
pub(super) struct Picker {
    filter: Draft,
    device: bool,
    provider: String,
    cursor: String,
    previous: Vec<String>,
    index: usize,
    top: usize,
    visible: Vec<usize>,
    tab: std::ops::Range<usize>,
    back: std::ops::Range<usize>,
    saved: Option<Saved>,
    loading: bool,
    shortcuts: Vec<(usize, std::ops::Range<usize>, u8)>,
    attention: Option<Vec<usize>>,
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "matching indices for at most 128 slots or 30 saved thread labels"
)]
impl Picker {
    pub fn live(slot: usize, provider: &str) -> Self {
        Self {
            filter: Draft::default(),
            device: roost_client::launch::can_route(provider),
            provider: provider.split_whitespace().next().unwrap_or("").into(),
            previous: Vec::new(),
            cursor: String::new(),
            index: slot - 1,
            top: 0,
            visible: Vec::new(),
            tab: 0..0,
            back: 0..0,
            saved: None,
            loading: false,
            shortcuts: Vec::new(),
            attention: None,
        }
    }
    pub fn loading(provider: &str) -> Self {
        Self {
            loading: true,
            ..Self::live(1, provider)
        }
    }
    pub fn saved(self, text: &str) -> Option<Self> {
        if !self.loading {
            return None;
        }
        let data = Value::parse(text.trim().as_bytes()).ok()?;
        if data
            .get("provider")
            .is_some_and(|v| !v.equals_str(&self.provider))
        {
            return None;
        }
        let mut p = self;
        p.loading = false;
        let rows = data
            .get("rows")?
            .children()
            .take(30)
            .map(|entry| {
                let row = entry.value;
                let preview = row.text("preview");
                let title = row.text("name");
                Session {
                    thread: row.text("id"),
                    title: if title.is_empty() {
                        preview.clone()
                    } else {
                        title
                    },
                    preview,
                    cwd: row.text("cwd"),
                    source: row.text("source"),
                    at: row
                        .get("updated")
                        .and_then(|x| x.raw_id().parse().ok())
                        .unwrap_or(0),
                }
            })
            .collect();
        p.saved = Some(Saved {
            rows,
            all: data.get("all")?.raw() == b"true",
            next: data.text("next"),
            query: data.text("query"),
        });
        Some(p)
    }
    fn saved_rows(
        &mut self,
        live: &[Meta],
        rows: &mut impl RowSink,
        w: usize,
        h: usize,
        hits: &[usize],
    ) -> io::Result<()> {
        let saved = self.saved.as_ref().unwrap();
        let scope = if saved.all {
            "all projects"
        } else {
            "this project"
        };
        let filter = String::from_utf8_lossy(&self.filter.text);
        let title = format!(
            "  Saved threads · {} · {scope} · {}    › {filter}",
            self.provider,
            hits.len()
        );
        field(rows, 0, w, TEAL, &title)?;
        let hint = if saved.next.is_empty() {
            ""
        } else {
            "^N older   "
        };
        let search = if saved.query.is_empty() {
            String::new()
        } else {
            format!("  ·  title = {}", saved.query)
        };
        let newer = if self.previous.is_empty() {
            ""
        } else {
            "^B newer   "
        };
        let footer = format!(
            "  ^P live  Tab scope  ^F search  ^O beside  {hint}{newer}^R latest  Enter open  Esc back{search}"
        );
        for (label, key) in [
            ("^P live", 16),
            ("^O beside", 15),
            ("Tab scope", 9),
            ("^F search", 6),
            ("^N older", 14),
            ("^B newer", 2),
            ("^R latest", 18),
            ("Enter open", 13),
            ("Esc back", 27),
        ] {
            if let Some(at) = footer.split("  ·").next().and_then(|s| s.find(label))
                && at + label.len() <= w
            {
                self.shortcuts.push((h, at + 1..at + 1 + label.len(), key));
            }
        }
        self.tab = 0..0;
        self.back = 0..0;
        self.visible.clear();
        if hits.is_empty() {
            field(
                rows,
                1,
                w,
                DIM,
                if !saved.next.is_empty() {
                    "  No matches on this page · Ctrl-N for older sessions"
                } else {
                    "  No matches on this page · Ctrl-F searches saved titles"
                },
            )?;
            return field(rows, h - 1, w, DIM, &footer);
        }
        self.index = self.index.min(hits.len() - 1);
        let cap = h - 4;
        self.top = self
            .top
            .min(hits.len().saturating_sub(cap))
            .min(self.index)
            .max((self.index + 1).saturating_sub(cap));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        for (i, &n) in hits.iter().enumerate().skip(self.top).take(cap) {
            self.visible.push(n);
            let m = &saved.rows[n];
            let state = live
                .iter()
                .position(|v| v.thread == m.thread)
                .map_or_else(|| "saved".into(), |slot| format!("live #{}", slot + 1));
            let age = match now.saturating_sub(m.at) {
                _ if m.at == 0 => String::new(),
                0..60 => "now".into(),
                t @ 60..3600 => format!("{}m", t / 60),
                t @ 3600..86400 => format!("{}h", t / 3600),
                t => format!("{}d", t / 86400),
            };
            let dir = std::path::Path::new(&m.cwd)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let project = if saved.all {
                format!("{dir} · ")
            } else {
                String::new()
            };
            field(
                rows,
                i - self.top + 1,
                w,
                if i == self.index { "\x1b[7m" } else { RESET },
                &format!(
                    "  {state:<9} {age:>5}   {project}{}    {}",
                    m.title, m.thread
                ),
            )?;
        }
        let m = &saved.rows[hits[self.index]];
        field(
            rows,
            h - 3,
            w,
            TEAL,
            &format!("  {}  {}   {}", m.thread, m.source, m.cwd),
        )?;
        let resume = if roost_client::launch::builtin(&self.provider)
            .is_some_and(|p| p.resume_on_send)
            && !live.iter().any(|v| v.thread == m.thread)
        {
            "Resume on first send · "
        } else {
            ""
        };
        field(rows, h - 2, w, RESET, &format!("  {resume}{}", m.preview))?;
        field(rows, h - 1, w, DIM, &footer)
    }
    fn matches(&self, live: &[Meta]) -> Vec<usize> {
        let needle = String::from_utf8_lossy(&self.filter.text).to_lowercase();
        if let Some(saved) = &self.saved {
            return saved
                .rows
                .iter()
                .enumerate()
                .filter(|(_, m)| {
                    let fields = [&m.title, &m.thread, &m.cwd, &m.preview, &m.source];
                    needle
                        .split_whitespace()
                        .all(|word| fields.iter().any(|v| v.to_lowercase().contains(word)))
                })
                .map(|(i, _)| i)
                .collect();
        }
        live.iter()
            .enumerate()
            .filter(|(n, _)| {
                self.attention
                    .as_ref()
                    .is_none_or(|indices| indices.binary_search(n).is_ok())
            })
            .filter(|(n, m)| {
                needle.is_empty()
                    || m.title.to_lowercase().contains(&needle)
                    || m.agent.to_lowercase().contains(&needle)
                    || m.state.to_lowercase().contains(&needle)
                    || m.thread.to_lowercase().contains(&needle)
                    || (n + 1).to_string() == needle
            })
            .map(|(n, _)| n)
            .collect()
    }
    pub(super) fn beside(&self, input: Input) -> bool {
        !self.loading
            && (input == Input::Byte(15)
                || matches!(input,Input::Mouse(m) if m.button==Button::Left &&
            self.shortcuts.iter().any(|(row,range,key)| *key==15 && *row==usize::from(m.row) && range.contains(&usize::from(m.col)))))
    }
    pub(super) fn destination(&self, live: &[Meta]) -> Option<Destination> {
        let n = *self.matches(live).get(self.index)?;
        if let Some(saved) = &self.saved {
            let id = &saved.rows[n].thread;
            if let Some(i) = live.iter().position(|m| m.thread == *id) {
                return Some(Destination::Live(i + 1));
            }
            Some(Destination::Saved(id.clone()))
        } else {
            Some(Destination::Live(n + 1))
        }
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
        self.shortcuts.clear();
        if self.loading {
            return field(
                rows,
                0,
                w,
                TEAL,
                &format!(
                    "  Looking up saved sessions · Esc back   › {}",
                    String::from_utf8_lossy(&self.filter.text)
                ),
            );
        }
        let hits = self.matches(live);
        if self.saved.is_some() {
            return self.saved_rows(live, rows, w, h, &hits);
        }
        let title = if self.attention.is_some() {
            "Attention"
        } else {
            "Conversations"
        };
        let hint = if self.attention.is_some() {
            "Tab all   "
        } else {
            "Tab attention   ^F saved   "
        };
        let filter = String::from_utf8_lossy(&self.filter.text);
        let prefix = format!("  {title}   › {filter}    {}   ", self.provider);
        let mut front = format!("{prefix}{hint}");
        if self.device {
            let col = table::width(front.as_bytes(), w) + 1;
            self.shortcuts.push((1, col..col + 9, 7));
            front.push_str("^G device   ");
        }
        let beside = table::width(front.as_bytes(), w) + 1;
        if beside + 8 <= w {
            self.shortcuts.push((1, beside..beside + 9, 15));
        }
        let header = format!("{front}^O beside   ↑ ↓ select   Enter open   ");
        let tab = 1 + table::width(prefix.as_bytes(), w);
        let back = 1 + table::width(header.as_bytes(), w);
        self.tab = tab..tab + hint.split("   ").next().unwrap_or("").len();
        if let Some(at) = hint.find("^F saved") {
            self.shortcuts.push((1, tab + at..tab + at + 8, 6))
        }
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
            let m = &live[n];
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
    clippy::disallowed_macros,
    reason = "one bounded search query and continuation token"
)]
impl View {
    pub(super) fn open_destination(&mut self, dest: Destination) -> bool {
        match dest {
            Destination::Live(n) => {
                self.select(n);
                true
            }
            Destination::Saved(id) => self.command("resume", &id),
        }
    }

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
        let input = if let Input::Mouse(m) = input
            && m.button == Button::Left
            && let Some((_, _, b)) = p.shortcuts.iter().find(|(row, range, _)| {
                *row == usize::from(m.row) && range.contains(&usize::from(m.col))
            }) {
            if *b == 27 {
                Input::Key(Key::Escape, Mods::NONE)
            } else {
                Input::Byte(*b)
            }
        } else {
            input
        };
        if p.device && input == Input::Byte(7) {
            self.jobs.retain(|j| j.task != Task::Recent);
            self.picker = None;
            self.palette = palette::Palette::field(self, "device");
            return true;
        }
        if (p.loading || p.saved.is_some()) && input == Input::Byte(16) {
            self.jobs.retain(|j| j.task != Task::Recent);
            self.picker = Some(Picker::live(self.slot, &self.provider));
            return true;
        }
        if p.loading {
            match input {
                Input::Key(Key::Escape, _) | Input::Byte(16) => {
                    self.jobs.retain(|j| j.task != Task::Recent);
                    self.picker = None;
                }
                _ => p.filter.edit(input),
            }
            return true;
        }
        if let Some(saved) = &p.saved {
            let mut all = saved.all;
            let mut cursor = "";
            let typed = String::from_utf8_lossy(&p.filter.text);
            let mut query = saved.query.as_str();
            let fetch = match input {
                Input::Byte(9) => {
                    all = !all;
                    true
                }
                Input::Byte(6) => {
                    query = typed.trim();
                    true
                }
                Input::Byte(2) if !p.previous.is_empty() => {
                    cursor = p.previous.last().unwrap();
                    true
                }
                Input::Byte(14) if !saved.next.is_empty() => {
                    cursor = &saved.next;
                    true
                }
                Input::Byte(18) => {
                    query = "";
                    true
                }
                _ => false,
            };
            if fetch {
                let request = format!("{}\t{cursor}\t{query}", if all { "all" } else { "here" });
                let cursor = String::from(cursor);
                let keep =
                    matches!(input, Input::Byte(2 | 9 | 14)).then(|| std::mem::take(&mut p.filter));
                let mut previous = std::mem::take(&mut p.previous);
                match input {
                    Input::Byte(14) => {
                        if previous.len() == 64 {
                            previous.remove(0);
                        }
                        previous.push(std::mem::take(&mut p.cursor));
                    }
                    Input::Byte(2) => {
                        previous.pop();
                    }
                    _ => previous.clear(),
                }
                self.picker = None;
                if self.start_job(Task::Recent, &request)
                    && let Some(next) = &mut self.picker
                {
                    next.previous = previous;
                    next.cursor = cursor;
                    if let Some(filter) = keep {
                        next.filter = filter;
                    }
                }
                return true;
            }
        } else if let Input::Byte(6) = input {
            let filter = std::mem::take(&mut p.filter);
            self.picker = None;
            if self.start_job(Task::Recent, "")
                && let Some(next) = &mut self.picker
            {
                next.filter = filter;
            }
            return true;
        }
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
                if let Some(dest) = p.destination(&self.meta) {
                    self.picker = None;
                    self.open_destination(dest);
                }
            }
            Input::Key(Key::Escape, _) | Input::Byte(16) => self.picker = None,
            _ => {
                let len = p.filter.text.len();
                p.filter.edit(input);
                if p.filter.text.len() != len {
                    p.index = 0;
                    p.top = 0;
                }
            }
        }
        true
    }
}
