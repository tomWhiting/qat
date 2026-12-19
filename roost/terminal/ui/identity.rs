//! Identity and presentation stay in the view. Helpers receive metadata only.
use super::*;
use crate::json::quote;

impl Meta {
    pub(super) fn recipient<'a>(&'a self, fallback: &'a str) -> &'a str {
        if self.agent.is_empty() {
            fallback
        } else {
            &self.agent
        }
    }
}
#[expect(clippy::disallowed_types, reason = "one short display label per view")]
pub(super) fn configured(name: &str, fallback: &str) -> String {
    std::env::var(name)
        .ok()
        .map(|s| wire::label(s.trim()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.into())
}
pub(super) fn accent(slot: usize) -> &'static str {
    [
        TEAL,
        "\x1b[0;1;38;5;177m",
        GOLD,
        "\x1b[0;1;38;5;117m",
        "\x1b[0;1;38;5;149m",
        "\x1b[0;1;38;5;210m",
    ][(slot - 1) % 6]
}

// Snapshot the local UTC offset once, outside the renderer. No process per message.
pub(super) fn offset() -> i64 {
    static OFFSET: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFFSET.get_or_init(|| {
        let z = std::process::Command::new("/bin/date")
            .arg("+%z")
            .output()
            .ok()
            .and_then(|o| {
                std::str::from_utf8(&o.stdout)
                    .ok()?
                    .trim()
                    .parse::<i64>()
                    .ok()
            })
            .filter(|v| (-1400..=1400).contains(v))
            .unwrap_or(0);
        (z / 100) * 3600 + (z % 100) * 60
    })
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "HH:MM per visible message"
)]
pub(super) fn clock(at: u64, offset: i64) -> String {
    if at == 0 {
        return String::new();
    }
    let s = (at % 86400) as i64;
    let local = (s + offset).rem_euclid(86400);
    format!("{:02}:{:02}", local / 3600, local / 60 % 60)
}

// Calendar conversion is only needed when opening the detail panel.
// Count Gregorian days since 1970, bounded even for an invalid provider time.
fn date(at: u64, offset: i64) -> Option<(u32, u32, u32)> {
    let mut days = (i64::try_from(at).ok()?.checked_add(offset)?).div_euclid(86400);
    if days == -1 {
        return Some((1969, 12, 31));
    }
    if !(0..2_932_897).contains(&days) {
        return None;
    }
    for year in 1970..=9999 {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let february = if leap { 29 } else { 28 };
        let span = 337 + february;
        if days >= span {
            days -= span;
            continue;
        }
        for (i, n) in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
            .into_iter()
            .enumerate()
        {
            if days < n {
                return Some((year, i as u32 + 1, days as u32 + 1));
            }
            days -= n;
        }
        break;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timestamps_cross_midnight() {
        assert_eq!(clock(0, 3600), "");
        assert_eq!(clock(1, -12600), "20:30");
        assert_eq!(date(1, -12600), Some((1969, 12, 31)));
        assert_eq!(date(1_735_689_600, -3600), Some((2024, 12, 31)));
        assert_eq!(date(1_709_251_200, -1), Some((2024, 2, 29)));
        assert_eq!(date(1_735_689_600, 39600), Some((2025, 1, 1)));
        assert_eq!(date(u64::MAX, 0), None);
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one helper in flight per view and a bounded description of the newest state"
)]
#[derive(Default)]
pub(super) struct Status {
    pub line: String,
    pub running: Option<Job>,
    requested: String,
    next: Option<(usize, String, String)>,
}
#[expect(
    clippy::disallowed_macros,
    reason = "one slot's labels, usage and identifiers, no conversation text"
)]
impl Status {
    pub fn update(&mut self, slot: usize, m: &Meta, default: &str, who: &str) {
        if !chrome::uses_status() || std::env::var_os("ROOST_STATUS").is_none_or(|s| s.is_empty()) {
            return;
        }
        let state = format!(
            r#"{{"slot":{slot},"thread":{},"agent":{},"user":{},"state":{},"model":{},"usage":{}}}"#,
            quote(&m.thread),
            quote(m.recipient(default)),
            quote(who),
            quote(&m.state),
            quote(&m.model),
            quote(&m.usage)
        );
        if self.requested == state {
            return;
        }
        self.requested.clone_from(&state);
        self.line.clear();
        self.next = Some((slot, m.thread.clone(), state));
    }
    // The initial fetch runs in the single-threaded owner before fork.
    // Only the renderer may spawn jobs and pipe workers.
    pub(super) fn launch(&mut self, endpoint: &crate::endpoint::Endpoint) {
        if self.running.is_some() {
            return;
        }
        if let Some((slot, thread, mut json)) = self.next.take() {
            json.push('\n');
            match Job::launch(
                Task::Status,
                slot,
                &thread,
                ("", ""),
                &json,
                endpoint,
                Default::default(),
            ) {
                Ok(j) => self.running = Some(j),
                Err(_) => self.line = "Status unavailable · check ROOST_STATUS".into(),
            }
        }
    }
    pub fn check(&mut self, endpoint: &crate::endpoint::Endpoint) -> bool {
        let Some(result) = self.running.as_mut().and_then(Job::check) else {
            return false;
        };
        self.running = None;
        if self.next.is_none() {
            self.line = match result {
                Ok(s) => s
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(512)
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect(),
                Err(_) => "Status unavailable · check ROOST_STATUS".into(),
            };
        }
        self.launch(endpoint);
        true
    }
}

#[expect(
    clippy::disallowed_macros,
    reason = "one inspection panel for an existing bounded item"
)]
impl View {
    pub(super) fn detail_key(&mut self, input: Input) -> bool {
        if let Some((_, offset)) = &mut self.details {
            match input {
                Input::Key(Key::PageUp, _) | Input::Key(Key::Up, _) => {
                    *offset = offset.saturating_sub(1)
                }
                Input::Key(Key::PageDown, _) | Input::Key(Key::Down, _) => {
                    *offset = offset.saturating_add(1)
                }
                // Enter goes on to the whole output when a file holds it.
                Input::Byte(10 | 13)
                    if self
                        .details
                        .is_some_and(|(id, _)| self.open_output(id, None)) => {}
                Input::Key(Key::Escape, _) | Input::Byte(12 | 10 | 13) => self.details = None,
                _ => {}
            }
            return true;
        }
        if input != Input::Byte(12)
            || self.find.is_some()
            || self.picker.is_some()
            || !self.hits.is_empty()
        {
            return false;
        }
        if let Some(id) = self
            .selected
            .filter(|k| self.messages.contains_key(k))
            .or_else(|| self.messages.keys().next_back().copied())
        {
            // Hold the call itself, not its place in a group, so the view
            // cannot come to show another call.
            let id = self.messages[&id].subject().map_or(id, |call| call.id);
            self.details = Some((id, 0));
        } else {
            self.notice = "No messages yet".into()
        }
        true
    }
    pub(super) fn draw_details(
        &mut self,
        rows: &mut impl RowSink,
        id: u64,
        offset: usize,
        w: usize,
        h: usize,
    ) -> io::Result<()> {
        let meta = &self.meta[self.slot - 1];
        field(
            rows,
            0,
            w,
            accent(self.slot),
            &format!(
                "  Message details  ·  #{}  {}",
                self.slot,
                meta.recipient(&self.default_agent)
            ),
        )?;
        // The message with this ID, or the group that holds the call with
        // it. A call that has gone is reported, never replaced by another.
        let held = self
            .messages
            .range(..=id)
            .next_back()
            .and_then(|(&at, msg)| {
                let call = msg.calls.iter().find(|call| call.id == id);
                (call.is_some() || (at == id && msg.calls.is_empty())).then_some((msg, call))
            });
        let Some((msg, call)) = held else {
            return field(rows, 1, w, DIM, "Item evicted · Esc back");
        };
        let at = call.map_or(msg.observed, |c| c.observed);
        let time = if let Some((year, month, day)) = date(at, self.offset).filter(|_| at != 0) {
            let z = self.offset.abs() / 60;
            format!(
                "{year}-{month:02}-{day:02}  {} UTC{}{:02}:{:02}",
                clock(at, self.offset),
                if self.offset < 0 { '-' } else { '+' },
                z / 60,
                z % 60
            )
        } else {
            "unavailable".into()
        };
        let body = call.map_or(msg.body.as_str(), |c| c.body.as_str());
        let mut text = format!(
            "Kind     {}\nTime     {}\nThread   {}\nTurn     {}\nItem     {}\nModel    {}\nDisplay  {} bytes · {} lines\n{}",
            msg.kind,
            time,
            meta.thread,
            msg.turn,
            call.map_or(msg.key.as_str(), |c| c.key.as_str()),
            meta.model,
            body.len(),
            body.lines().count(),
            meta.usage
        );
        // Everything the host holds for a call, with the provider's own
        // identifiers and the arguments as they were sent.
        if let Some(call) = call {
            use std::fmt::Write as _;
            if let Some(record) = roost_core::data::activity::Record::parse(&call.body) {
                let _ = write!(text, "\n\nTool     {}", record.name);
                if !record.label.is_empty() {
                    let _ = write!(text, "\nLabel    {}", record.label);
                }
                for (key, value) in record.facts() {
                    let _ = write!(text, "\n{key:<8} {value}");
                }
                for (part, section) in record.parts() {
                    let _ = write!(text, "\n\n── {part} ──\n{section}");
                }
            } else {
                let _ = write!(text, "\n\n── text ──\n{}", call.body);
            }
        }
        let line = plain(&text, w - 2);
        let offset = offset.min(line.count().saturating_sub(h - 2));
        self.details = Some((id, offset));
        line.paint_rows(&mut Indent(rows, b"  "), offset, 1, h - 2)?;
        let keys = if self.has_output(id) {
            "  ↑ ↓ scroll   Enter whole output   Esc back"
        } else {
            "  ↑ ↓ scroll   Esc back"
        };
        field(rows, h - 1, w, DIM, keys)
    }
}
