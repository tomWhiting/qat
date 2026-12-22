use super::*;

use crate::json::Json;
use lodestone_json::Value;
mod snapshot;
use snapshot::{Cursor, Saved};

#[expect(clippy::disallowed_types, reason = "one selected saved thread ID")]
pub(super) enum Destination {
    Live(usize),
    Saved(String),
    Host(Endpoint, Option<usize>, String),
}

#[expect(
    clippy::disallowed_types,
    reason = "one filter, two saved pages and up to 64 pairs of previous 4 KiB tokens"
)]
pub(super) struct Picker {
    filter: Draft,
    device: bool,
    provider: String,
    cursor: Cursor,
    project: Option<String>,
    previous: Vec<Cursor>,
    index: usize,
    top: usize,
    visible: Vec<usize>,
    tab: std::ops::Range<usize>,
    back: std::ops::Range<usize>,
    saved: Option<Saved>,
    loading: bool,
    opening: Option<(Endpoint, bool)>,
    ready: Option<palette::Jump>,
    shortcuts: Vec<(usize, std::ops::Range<usize>, u8)>,
    attention: Option<Vec<usize>>,
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "matching indices within a bounded snapshot and 60 saved labels"
)]
impl Picker {
    pub fn live(slot: usize, provider: &str) -> Self {
        Self {
            filter: Draft::default(),
            device: roost_client::launch::can_route(provider),
            provider: provider.split_whitespace().next().unwrap_or("").into(),
            previous: Vec::new(),
            cursor: Default::default(),
            project: None,
            index: slot - 1,
            top: 0,
            visible: Vec::new(),
            tab: 0..0,
            back: 0..0,
            saved: None,
            loading: false,
            opening: None,
            ready: None,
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
    pub fn saved(mut self, text: &str) -> Option<Self> {
        if !self.loading {
            return None;
        }
        if let Some((host, beside)) = self.opening.take() {
            let n = text.trim().parse().ok().filter(|n| *n > 0)?;
            self.ready = Some(palette::Jump {
                host,
                beside,
                goal: palette::Goal::Live(n),
            });
            return Some(self);
        }
        let data = Value::parse(text.trim().as_bytes()).ok()?;
        let mut p = self;
        p.loading = false;
        p.saved = Some(Saved::read(data, &p.provider)?);
        Some(p)
    }
    fn saved_rows(
        &mut self,
        rows: &mut impl RowSink,
        w: usize,
        h: usize,
        hits: &[usize],
    ) -> io::Result<()> {
        let saved = self.saved.as_ref().unwrap();
        let scope = if let Some(dir) = &self.project {
            std::path::Path::new(dir)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(dir)
        } else if saved.all {
            "all projects"
        } else {
            "this project"
        };
        let filter = String::from_utf8_lossy(&self.filter.text);
        let title = if w < 72 {
            format!(" Saved threads · {} › {filter}", hits.len())
        } else {
            format!(
                "  Saved threads + Live · {scope} · {}    › {filter}",
                hits.len()
            )
        };
        field(rows, 0, w, TEAL, &title)?;
        let mut footer = String::new();
        let add = if saved.offer.is_empty() {
            String::new()
        } else {
            format!("^L +{}", saved.offer)
        };
        for (label, key) in [
            ("Tab scope", 9),
            ("^F titles", 6),
            ("^O beside", 15),
            (add.as_str(), 12),
            (if saved.all { "^T project" } else { "" }, 20),
            (if saved.older() { "^N older" } else { "" }, 14),
            (
                if self.previous.is_empty() {
                    ""
                } else {
                    "^B newer"
                },
                2,
            ),
            ("^R latest", 18),
            ("^P live", 16),
            ("Enter open", 13),
            ("Esc back", 27),
        ] {
            if label.is_empty() {
                continue;
            }
            footer.push_str("  ");
            let start = footer.len() + 1;
            footer.push_str(label);
            if footer.len() <= w {
                self.shortcuts.push((h, start..footer.len() + 1, key));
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
                if saved.older() {
                    "  No matches on this page · Ctrl-N for older sessions"
                } else {
                    "  No matches on this page · Ctrl-F searches saved titles"
                },
            )?;
            field(rows, h - 2, w, GOLD, &saved.warning)?;
            return field(rows, h - 1, w, DIM, &footer);
        }
        self.index = self.index.min(hits.len() - 1);
        let cap = h - 5;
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
            let state = m
                .slot
                .map_or_else(|| "saved".into(), |n| format!("live #{n}"));
            let age = match now.saturating_sub(m.at) {
                _ if m.at == 0 => "—".into(),
                0..60 => "now".into(),
                t @ 60..3600 => format!("{}m", t / 60),
                t @ 3600..86400 => format!("{}h", t / 3600),
                t => format!("{}d", t / 86400),
            };
            let dir = std::path::Path::new(&m.cwd)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            field(
                rows,
                i - self.top + 1,
                w,
                if i == self.index { "\x1b[7m" } else { RESET },
                &format!(
                    "  {:<6} {state:<9} {age:>5}  {}   {dir}  {}  {}",
                    roost_client::launch::display_key(&m.provider),
                    m.title,
                    m.state,
                    m.thread
                ),
            )?;
        }
        let m = &saved.rows[hits[self.index]];
        field(
            rows,
            h - 4,
            w,
            TEAL,
            &format!("  {}  {}   {}", m.thread, m.state, m.cwd),
        )?;
        field(
            rows,
            h - 3,
            w,
            RESET,
            &format!("  {}", saved.detail(m, w.saturating_sub(2))),
        )?;
        let mut hint = saved.warning.clone();
        if !saved.query.is_empty() {
            hint.push_str(&format!("  title = {}", saved.query));
        }
        field(rows, h - 2, w, DIM, &format!("  {hint}  {}", m.preview))?;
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
                    self.project.as_ref().is_none_or(|dir| dir == &m.cwd)
                        && needle
                            .split_whitespace()
                            .all(|word| m.search.contains(word))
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
            Some(saved.destination(n, live))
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
            return self.saved_rows(rows, w, h, &hits);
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
        let prefix = format!(
            "  {title}   › {filter}    {}   ",
            roost_client::launch::display_key(&self.provider)
        );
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
    pub(super) fn finish_open(&mut self, focused: bool) {
        if let Some(jump) = self.picker.as_mut().and_then(|p| p.ready.take()) {
            self.picker = None;
            if focused {
                self.jump = Some(jump);
            } else {
                self.notice = "Opened in host · focus changed · choose again in Sessions".into();
            }
        }
    }
    pub(super) fn open_destination(&mut self, dest: Destination, beside: bool) {
        let (host, id) = match dest {
            Destination::Live(n) if !beside => {
                self.select(n);
                return;
            }
            Destination::Live(n) => {
                self.jump = Some(palette::Jump {
                    host: self.endpoint.clone(),
                    goal: palette::Goal::Live(n),
                    beside,
                });
                return;
            }
            Destination::Host(host, Some(n), _) => {
                self.jump = Some(palette::Jump {
                    host,
                    goal: palette::Goal::Live(n),
                    beside,
                });
                return;
            }
            Destination::Host(host, None, id) => (host, id),
            Destination::Saved(id) => (self.endpoint.clone(), id),
        };
        // The pinned host atomically reuses an already open thread. Keep
        // waiting and cancellation outside the terminal input loop.
        match Job::launch(
            Task::Recent,
            self.slot,
            "",
            ("", ""),
            &format!("open\t{id}"),
            &host,
            self.voice,
        ) {
            Ok(job) => {
                let mut picker = Picker::loading(&self.provider);
                picker.opening = Some((host, beside));
                self.picker = Some(picker);
                self.jobs.push(job);
            }
            Err(e) => self.notice = format!("{e}"),
        }
    }

    pub(super) fn picker_key(&mut self, input: Input) -> bool {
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
            if input == Input::Byte(20) && saved.all {
                p.project = if p.project.is_some() {
                    None
                } else {
                    p.matches(&self.meta)
                        .get(p.index)
                        .map(|&i| saved.rows[i].cwd.clone())
                        .filter(|s| !s.is_empty())
                };
                p.index = 0;
                p.top = 0;
                return true;
            }
            let mut all = saved.all;
            let mut cursor = Cursor::default();
            let typed = String::from_utf8_lossy(&p.filter.text);
            let mut query = saved.query.as_str();
            let mut connect = saved.peer.as_str();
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
                    cursor = p.previous.last().unwrap().clone();
                    true
                }
                Input::Byte(14) if saved.older() => {
                    cursor = saved.next.clone();
                    true
                }
                Input::Byte(18) => {
                    query = "";
                    true
                }
                Input::Byte(12) if !saved.offer.is_empty() => {
                    connect = "connect";
                    true
                }
                _ => false,
            };
            if fetch {
                if query.len() > 4096 || query.chars().any(char::is_control) {
                    return true;
                }
                let request = format!(
                    "{}\t{query}\t{}\t{}\t{connect}",
                    if all { "all" } else { "here" },
                    cursor[0],
                    cursor[1]
                );
                let keep = matches!(input, Input::Byte(2 | 9 | 12 | 14))
                    .then(|| std::mem::take(&mut p.filter));
                let project = (input != Input::Byte(9))
                    .then(|| p.project.take())
                    .flatten();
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
                    next.project = project;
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
                    self.open_destination(dest, false);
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
