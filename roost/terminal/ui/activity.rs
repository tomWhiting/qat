//! Tool calls by one caller in one turn share a row that opens in place.
//!
//! The group is a view. Each call stays the host's own record, found by its
//! local ID, so an update or a late result changes that call alone. Only an
//! open call is formatted. A closed group costs one heading.
use super::*;
use roost_core::data::activity::Record;
pub(super) use roost_core::data::activity::kind as is_tool;
use std::{fmt::Write as _, ops::Range};

/// Group visibility and individual details have independent defaults.
#[derive(Clone, Copy)]
pub(super) struct Folds {
    groups: bool,
    calls: bool,
}
impl Folds {
    pub(super) fn new(folded: bool) -> Self {
        Self {
            groups: folded,
            calls: folded,
        }
    }
}

mod format;
mod select;
use format::{details, put};
use message::Limited;

#[expect(
    clippy::disallowed_types,
    reason = "one host record within its 32 KiB item limit"
)]
pub(super) struct Call {
    pub(super) id: u64,
    pub(super) observed: u64,
    pub(super) key: String,
    pub(super) body: String,
    pub(super) open: bool,
    /// Where this call's own row sits in the group's formatted text.
    rows: Range<usize>,
}

// Older hosts sent a command line followed by free text. Shorten only a
// simple shell wrapper in the heading. Never parse or execute its contents.
fn title<'a>(kind: &str, body: &'a str) -> (&'a str, &'a str) {
    let line = body.lines().next().unwrap_or("");
    if kind != "command" || Record::parse(body).is_some() {
        return line.split_once("  ").unwrap_or((line, ""));
    }
    if let Some((shell, quoted)) = line.split_once(" -lc ")
        && matches!(shell, "/bin/zsh" | "/bin/bash" | "/bin/sh")
        && let Some(quote @ ('\'' | '"')) = quoted.chars().next()
        && let Some(command) = quoted
            .strip_prefix(quote)
            .and_then(|s| s.strip_suffix(quote))
        && !command.contains(quote)
    {
        return ("Shell", command);
    }
    ("Shell", line)
}

/// Only live tool headings from this pane's host window. Even when the
/// reader is in the archive we still receive deltas; keep no tool bodies.
#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one label of at most 384 bytes per running call in the bounded host window"
)]
pub(super) struct Running(BTreeMap<u64, Box<str>>);

impl Running {
    pub(super) fn retain_from(&mut self, first: u64) {
        while self.0.first_key_value().is_some_and(|(&id, _)| id < first) {
            self.0.pop_first();
        }
    }

    pub(super) fn observe(&mut self, id: u64, kind: &str, body: &str) {
        if is_tool(kind)
            && let Some(record) = Record::parse(body)
            && record.status() == "running"
        {
            let label = if record.label.is_empty() {
                record.name
            } else {
                record.label
            };
            let label = &label[..label.floor_char_boundary(384)];
            if self.0.get(&id).map(AsRef::as_ref) != Some(label) {
                self.0.insert(id, label.into());
            }
        } else {
            self.0.remove(&id);
        }
    }

    pub(super) fn latest(&self) -> Option<(usize, &str)> {
        self.0
            .last_key_value()
            .map(|(_, label)| (self.0.len(), label.as_ref()))
    }
}

/// What a closed row says about a call that is not simply done.
fn call_state(kind: &str, body: &str) -> Option<(&'static str, bool)> {
    let Some(record) = Record::parse(body) else {
        // The old command format put the terminal state on line two.
        // It gave no separate exit code or running marker.
        if kind != "command" {
            return None;
        }
        return match body.split_once('\n')?.1.split_once('\n')?.0 {
            "failed" => Some(("failed", true)),
            "declined" => Some(("declined", true)),
            _ => None,
        };
    };
    state(&record)
}

fn state(record: &Record<'_>) -> Option<(&'static str, bool)> {
    let exit = record.get("exit").is_some_and(|code| code != "0");
    Some(match record.status() {
        "completed" if !exit => return None,
        "" => return None,
        "running" => ("running", false),
        "proposed" => ("proposed", false),
        "no-result" => ("no result", true),
        "declined" => ("declined", true),
        _ => ("failed", true),
    })
}

#[expect(
    clippy::disallowed_types,
    reason = "one heading and the formatted text of open calls only"
)]
impl Message {
    pub(super) fn tool(&self) -> bool {
        !self.calls.is_empty()
    }
    /// The agent that made these calls, when it is not the conversation's own.
    pub(super) fn caller(&self) -> &str {
        self.calls
            .first()
            .and_then(|c| Record::parse(&c.body))
            .and_then(|r| r.get("by"))
            .unwrap_or("")
    }
    fn accepts(&self, kind: &str, turn: &str, key: &str, body: &str) -> bool {
        let Some(first) = self.calls.first().filter(|_| self.turn == turn) else {
            return false;
        };
        match (Record::parse(&first.body), Record::parse(body)) {
            (Some(a), Some(b)) => a.get("by").unwrap_or("") == b.get("by").unwrap_or(""),
            // Plain commands have a turn and item identity but no caller
            // field. Keep adapter prose and structured calls separate.
            (None, None) => {
                self.kind == "command"
                    && kind == "command"
                    && !turn.is_empty()
                    && !first.key.is_empty()
                    && !key.is_empty()
            }
            _ => false,
        }
    }
    /// Whether the calls of `later` belong under this group's heading, as
    /// they would had they arrived after it.
    pub(super) fn continues(&self, later: &Self) -> bool {
        later
            .calls
            .first()
            .is_some_and(|c| self.accepts(&later.kind, &later.turn, &c.key, &c.body))
    }
    /// The call a heading or details view speaks for.
    pub(super) fn subject(&self) -> Option<&Call> {
        match self.focus {
            Some(id) => self.calls.iter().find(|c| c.id == id),
            None => self.calls.first(),
        }
    }
    pub(super) fn bytes(&self) -> usize {
        self.body.len() + self.calls.iter().map(|c| c.body.len()).sum::<usize>()
    }
    /// The records as the host holds them, for copying and reading aloud.
    pub(super) fn text(&self) -> std::borrow::Cow<'_, str> {
        if let Some(held) = self.file.as_ref().filter(|_| !self.held()) {
            // A page that is off screen is read for the one who asked.
            return match held.source.read() {
                Ok(read) => read.text.into(),
                Err(error) => held.source.notice(&error).into(),
            };
        }
        if self.calls.is_empty() {
            return (&self.body).into();
        }
        if self.focus.is_some() || self.calls.len() == 1 {
            return self.subject().map_or("", |c| c.body.as_str()).into();
        }
        let mut all = String::new();
        for call in &self.calls {
            if !all.is_empty() {
                all.push_str("\n\n");
            }
            all.push_str(&call.body);
        }
        all.into()
    }

    /// The heading after the speaker and time. What is waiting or went
    /// wrong follows the count or the tool directly, so a narrow pane cuts
    /// names and labels before it cuts state.
    fn summarise(&mut self) {
        self.summary.clear();
        self.urgent = 0;
        // Counted by kind, so one failure and one call left unanswered are
        // never reported as two of either.
        let mut states: [(&str, usize); 4] = [
            ("failed", 0),
            ("declined", 0),
            ("no result", 0),
            ("running", 0),
        ];
        let mut running = None;
        for call in &self.calls {
            if let Some((word, _)) = call_state(&self.kind, &call.body)
                && let Some(slot) = states.iter_mut().find(|(name, _)| *name == word)
            {
                slot.1 += 1;
                if word == "running" {
                    running = Some(call);
                }
            }
        }
        self.alert = states[..3].iter().any(|(_, count)| *count > 0);
        if let [call] = self.calls.as_slice() {
            let (name, label) = title(&self.kind, &call.body);
            if chrome::quiet() && !label.is_empty() {
                if let Some((word, _)) = call_state(&self.kind, &call.body) {
                    let _ = write!(self.summary, "{word}  ");
                    self.urgent = self.summary.len();
                }
                let _ = write!(self.summary, "{label}  · {name}");
                return;
            }
            self.summary.push_str(name);
            if let Some((word, _)) = call_state(&self.kind, &call.body) {
                let _ = write!(self.summary, " · {word}");
                self.urgent = self.summary.len();
            }
            if !label.is_empty() {
                let _ = write!(self.summary, "  {label}");
            }
            return;
        }
        let _ = write!(self.summary, "{} tools", self.calls.len());
        for (word, count) in states.iter().filter(|(_, count)| *count > 0) {
            let _ = write!(self.summary, " · {count} {word}");
            self.urgent = self.summary.len();
        }
        if chrome::quiet() {
            // One actionable description instead of a second tally by tool.
            // Prefer a still-running call even if a later one finished first.
            if self.folded
                && let Some(call) = running.or_else(|| self.calls.last())
            {
                let (name, label) = title(&self.kind, &call.body);
                let purpose = if label.is_empty() { name } else { label };
                let _ = write!(self.summary, "  ─  {purpose}");
            }
            return;
        }
        // Names in the order first used. A fifth distinct name is counted,
        // not listed.
        let mut names: [(&str, usize); 4] = [("", 0); 4];
        let mut other = 0;
        for call in &self.calls {
            let (name, _) = title(&self.kind, &call.body);
            if let Some(slot) = names
                .iter_mut()
                .find(|(n, count)| *count == 0 || *n == name)
            {
                *slot = (name, slot.1 + 1);
            } else {
                other += 1;
            }
        }
        let mut separator = " · ";
        for (name, count) in names.iter().filter(|(_, count)| *count > 0) {
            let _ = write!(self.summary, "{separator}{count} {name}");
            separator = ", ";
        }
        if other > 0 {
            let _ = write!(self.summary, ", {other} more");
        }
    }

    /// The heading row. A pane too narrow for all of it loses the time,
    /// then the speaker, before it loses what is waiting or went wrong.
    pub(super) fn heading(&self, marker: &str, agent: &str, clock: &str, width: usize) -> String {
        let glyph = if self.folded { "▸" } else { "▾" };
        let by = self.caller();
        let (link, who) = if by.is_empty() {
            ("", agent)
        } else {
            ("↳ ", by)
        };
        // The widths of the three forms, in the order they are given up.
        let lead = marker.chars().count() + 3;
        let name = link.chars().count() + who.chars().count() + 2;
        let room = width.saturating_sub(self.summary[..self.urgent].chars().count());
        let mut heading = String::new();
        let _ = write!(heading, "{marker} {glyph} ");
        if lead + name <= room && (!chrome::quiet() || !by.is_empty()) {
            let _ = write!(heading, "{link}{who}  ");
            if !chrome::quiet() && lead + name + clock.chars().count() + 2 <= room {
                let _ = write!(heading, "{clock}  ");
            }
        }
        heading + &self.summary
    }

    /// Format what is visible at this width. Closed calls cost one line
    /// each and a closed group nothing beyond its heading.
    pub(super) fn arrange(&mut self, cols: usize, rich: bool) {
        self.summarise();
        self.styled.clear();
        if self.folded {
            self.height = 1;
            return;
        }
        let single = self.calls.len() == 1;
        let total = self.calls.iter().map(|c| c.body.len()).sum::<usize>();
        let focus = self.focus;
        let mut out = Limited(&mut self.styled, 12 * total + 4096);
        let mut complete = true;
        for call in &mut self.calls {
            let start = out.0.len();
            if !single {
                let (name, label) = title(&self.kind, &call.body);
                let mark = if focus == Some(call.id) { "›" } else { " " };
                let glyph = if call.open { "▾" } else { "▸" };
                let (dim, gold, reset) = if rich {
                    (DIM, GOLD, RESET)
                } else {
                    ("", "", "")
                };
                // Styles are written here. Only the provider's words pass
                // through the filter.
                let mut row = || -> io::Result<()> {
                    write!(out, "{mark} {glyph} ")?;
                    if chrome::quiet() && !label.is_empty() {
                        if let Some((word, bad)) = call_state(&self.kind, &call.body) {
                            write!(out, "{}{word}{reset}  ", if bad { gold } else { dim })?;
                        }
                        put(&mut out, label)?;
                        write!(out, "{dim}  · ")?;
                        put(&mut out, name)?;
                        return writeln!(out, "{reset}");
                    }
                    put(&mut out, name)?;
                    if let Some((word, bad)) = call_state(&self.kind, &call.body) {
                        write!(out, " {}· {word}{reset}", if bad { gold } else { dim })?;
                    }
                    if !label.is_empty() {
                        write!(out, "  ")?;
                        put(&mut out, label)?;
                    }
                    writeln!(out)
                };
                complete &= row().is_ok();
            }
            call.rows = start..out.0.len();
            if single || call.open {
                let pad = if single { "" } else { "    " };
                complete &= details(&mut out, &call.body, pad, cols, rich).is_ok();
            }
        }
        if !complete {
            // Past the formatting budget: say so, never show half a style.
            self.styled
                .truncate(self.styled.len().min(12 * total + 4096));
            self.styled.extend_from_slice(
                "\n… display shortened · copy or open details for all\n".as_bytes(),
            );
        }
        while self.styled.last() == Some(&b'\n') {
            self.styled.pop();
        }
        self.height = if self.styled.is_empty() {
            0
        } else {
            self.line().count()
        };
    }

    /// The call whose own row is painted on this row of the formatted text.
    pub(super) fn call_at(&self, row: usize) -> Option<u64> {
        if row >= self.height {
            return None;
        }
        let mut at = self.line().offset(row);
        // A row that follows a line break is reported at the break itself.
        if self.styled.get(at) == Some(&b'\n') {
            at += 1;
        }
        self.calls
            .iter()
            .find(|c| c.rows.contains(&at))
            .map(|c| c.id)
    }
    /// The first formatted row of a call, counted from the heading.
    pub(super) fn row_of(&self, id: u64) -> usize {
        let Some(call) = self.calls.iter().find(|c| c.id == id) else {
            return 0;
        };
        if self.folded || self.styled.is_empty() {
            0
        } else {
            1 + self.line().row(call.rows.start)
        }
    }
    pub(super) fn open_group(&mut self, open: bool) {
        self.folded = !open;
        // A single call has no separate child row. In a group the
        // individual open bits survive hiding and showing the list.
        if let [call] = &mut self.calls[..] {
            call.open = open;
        }
        self.cols = 0;
    }
}

/// Place one host record. An update finds its call by ID. A new call joins
/// the group before it only when both are described calls of the same turn
/// and caller and nothing else was said between them.
#[expect(
    clippy::disallowed_types,
    reason = "one decoded host record, moved into the view"
)]
pub(super) struct Row {
    pub(super) id: u64,
    pub(super) observed: u64,
    pub(super) kind: String,
    pub(super) turn: String,
    pub(super) key: String,
    pub(super) body: String,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "the bounded view and one decoded record"
)]
pub(super) fn place(
    messages: &mut BTreeMap<u64, Message>,
    fold: Folds,
    parked: (&[u64], &[u64]),
    row: Row,
) -> u64 {
    let Row {
        id,
        observed,
        kind,
        turn,
        key,
        body,
    } = row;
    if let Some((&group, message)) = messages.range_mut(..=id).next_back()
        && let Ok(at) = message.calls.binary_search_by_key(&id, |c| c.id)
    {
        let call = &mut message.calls[at];
        call.body = body;
        call.observed = observed;
        if at == 0 {
            message.observed = observed;
        }
        message.cols = 0;
        return group;
    }
    let joins = messages
        .last_key_value()
        .is_some_and(|(&last, group)| last < id && group.accepts(&kind, &turn, &key, &body));
    let call = Call {
        id,
        observed,
        key,
        open: !fold.calls ^ parked.1.binary_search(&id).is_ok(),
        rows: 0..0,
        body,
    };
    if joins && let Some(mut last) = messages.last_entry() {
        let group = *last.key();
        let message = last.get_mut();
        message.calls.push(call);
        message.cols = 0;
        return group;
    }
    messages.insert(
        id,
        Message {
            observed,
            kind,
            key: call.key.clone(),
            turn,
            body: String::new(),
            cols: 0,
            height: 0,
            styled: Vec::new(),
            folded: fold.groups ^ parked.0.binary_search(&id).is_ok(),
            calls: vec![call],
            file: None,
            summary: String::new(),
            urgent: 0,
            alert: false,
            focus: None,
        },
    );
    id
}

/// Drop what the host no longer holds. A group that loses its first calls
/// carries on under the first that remains, open or closed as it was.
/// Returns its old and new place and the rows it lost above that call.
#[expect(clippy::disallowed_types, reason = "the bounded view")]
pub(super) fn evict(
    messages: &mut BTreeMap<u64, Message>,
    first: u64,
) -> Option<(u64, u64, usize)> {
    while let Some(entry) = messages.first_entry() {
        let old = *entry.key();
        if old >= first {
            break;
        }
        let mut message = entry.remove();
        let Some(head) = message.calls.iter().find(|c| c.id >= first) else {
            continue;
        };
        // Rows are only known for a group laid out since it last changed.
        let lost = if message.cols == 0 {
            0
        } else {
            message.row_of(head.id).saturating_sub(1)
        };
        let new = head.id;
        message.key.clone_from(&head.key);
        message.observed = head.observed;
        message.calls.retain(|c| c.id >= first);
        // A call that has gone cannot stay chosen. One left alone has no
        // row of its own: the group is chosen in its place, and stays
        // closed if that call was.
        let alone = message.calls.len() == 1;
        message.focus = message.focus.filter(|id| *id >= first && !alone);
        message.folded |= alone && !message.calls[0].open;
        message.cols = 0;
        messages.insert(new, message);
        return Some((old, new, lost));
    }
    None
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded fixtures"
)]
mod tests {
    use super::*;
    use roost_core::{data::activity::Update, model::Room};

    #[test]
    fn running_tracks_parallel_calls_without_retaining_payloads() {
        let mut live = Running::default();
        live.observe(1, "tool", "shell  Build\n\tstatus running\nprivate output");
        live.observe(2, "tool", "follow\n\tstatus running");
        live.observe(3, "tool", "shell\n\tstatus proposed");
        live.observe(4, "agent", "shell\n\tstatus running");
        assert_eq!(live.latest(), Some((2, "follow")));
        live.observe(2, "tool", "follow\n\tstatus failed");
        assert_eq!(live.latest(), Some((1, "Build")));
        live.observe(1, "tool", roost_core::source::GONE);
        assert_eq!(live.latest(), None);
        live.observe(5, "tool", "Read\n\tstatus running");
        live.retain_from(6);
        assert_eq!(live.latest(), None);
    }

    fn room() -> Room {
        let mut r = Room::default();
        r.put_at("t", "p", "you", "Check the tree", false);
        type Parts = &'static [(&'static str, &'static str)];
        let calls: [(&str, &str, &str, Parts); 4] = [
            (
                "a",
                "Bash",
                "Summarise size of uncommitted changes",
                &[
                    ("command", "git diff --stat | tail -5"),
                    ("raw", r#"{"command":"git diff --stat | tail -5"}"#),
                ],
            ),
            (
                "b",
                "Bash",
                "Show recent commits",
                &[("command", "git log --oneline | head -3")],
            ),
            ("c", "Bash", "", &[("command", "false")]),
            ("d", "Read", "", &[("path", "src/main.rs")]),
        ];
        for (id, name, label, parts) in calls {
            r.activity(
                "t",
                id,
                "tool",
                &Update {
                    name: Some(name),
                    label,
                    facts: &[("status", "running"), ("call", id)],
                    parts,
                    output: None,
                },
                None,
            );
        }
        r
    }
    fn finish(r: &mut Room, id: &str, status: &str, output: &str) {
        r.activity(
            "t",
            id,
            "tool",
            &Update {
                facts: &[("status", status)],
                output: Some(output),
                ..Update::default()
            },
            None,
        );
    }
    /// What the host would send since `rev`, placed as the view places it.
    fn sync(messages: &mut BTreeMap<u64, Message>, r: &Room, rev: u64, fold: bool) {
        let mut wire = String::new();
        r.emit(&mut wire, rev, true, true);
        for row in wire.split('\0').filter(|row| !row.is_empty()) {
            let mut f = row.splitn(6, '\t');
            let observed = f.next().unwrap().parse().unwrap();
            let id = f.next().unwrap().parse().unwrap();
            let kind = f.next().unwrap().to_owned();
            let turn = f.next().unwrap().to_owned();
            let key = f.next().unwrap().to_owned();
            let body = f.next().unwrap().to_owned();
            if is_tool(&kind) {
                let row = Row {
                    id,
                    observed,
                    kind,
                    turn,
                    key,
                    body,
                };
                place(messages, Folds::new(fold), (&[], &[]), row);
            } else {
                messages.insert(id, Message::said(observed, kind, key, turn, body));
            }
        }
    }
    #[test]
    fn opening_groups_preserves_their_calls_and_keeps_reasons_legible() {
        let mut messages = BTreeMap::new();
        sync(&mut messages, &room(), 0, true);
        let group = messages.get_mut(&2).unwrap();
        group.open_group(true);
        group.prepare(100, true);
        let shown = std::str::from_utf8(&group.styled).unwrap();
        assert!(!shown.contains("git diff"), "{shown}");
        assert!(shown.contains("Summarise size"));
        assert!(!shown.contains(&format!("{DIM}Summarise size")));
        group.calls[1].open = true;
        group.open_group(false);
        group.open_group(true);
        assert!(group.calls[1].open && !group.calls[0].open);
    }

    #[test]
    fn a_screen_row_names_the_call_painted_on_it() {
        let mut r = room();
        finish(&mut r, "c", "failed", "no");
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, true);
        let group = messages.get_mut(&2).unwrap();
        group.folded = false;
        let ids: Vec<u64> = group.calls.iter().map(|c| c.id).collect();
        // Plain, styled and wrapped: a click two rows down must never open
        // the call above it.
        for (cols, rich) in [(60, false), (60, true), (18, true)] {
            group.calls[1].open = false;
            group.cols = 0;
            group.prepare(cols, rich);
            let rows: Vec<usize> = ids.iter().map(|&id| group.row_of(id) - 1).collect();
            for (id, &row) in ids.iter().zip(&rows) {
                assert_eq!(
                    group.call_at(row),
                    Some(*id),
                    "cols={cols} rich={rich} row={row}"
                );
            }
            if cols == 60 {
                assert_eq!(rows, [0, 1, 2, 3]);
            } else {
                assert!(rows[1] > 1 && group.call_at(1) == Some(ids[0]), "{rows:?}");
            }
            // Text under an open call belongs to no call's own row.
            group.calls[1].open = true;
            group.cols = 0;
            group.prepare(cols, rich);
            let under = group.row_of(ids[2]) - 2;
            assert_eq!(group.call_at(under), None, "cols={cols}");
            assert_eq!(group.call_at(under + 1), Some(ids[2]));
            assert_eq!(group.call_at(group.height + 5), None);
        }
    }
    fn shown(m: &mut Message, cols: usize) -> String {
        m.prepare(cols, false);
        String::from_utf8(m.styled.clone()).unwrap()
    }

    #[test]
    fn plain_command_rows_keep_the_original_and_group_only_within_a_known_turn() {
        let mut r = Room::default();
        let command = "/bin/zsh -lc 'pwd && ls -A'";
        let second = "/bin/zsh -lc \"git status | awk '{print $1}'\"\ncompleted\nmain";
        r.put_at("t", "a", "command", command, false);
        r.put_at("t", "b", "command", second, false);
        r.put_at("other", "c", "command", "ls\ncompleted\nfile", false);
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, true);
        assert_eq!(messages.len(), 2);
        let rev = r.rev;
        r.put_at(
            "t",
            "a",
            "command",
            &format!("{command}\ncompleted\n/project"),
            false,
        );
        sync(&mut messages, &r, rev, true);
        let mut iter = messages.values_mut();
        let first = iter.next().unwrap();
        assert!(shown(first, 80).is_empty());
        assert_eq!(first.summary, "2 tools  ─  git status | awk '{print $1}'");
        first.folded = false;
        first.cols = 0;
        let list = shown(first, 80);
        assert!(list.contains("pwd && ls -A  · Shell"), "{list}");
        assert!(!list.contains("/project"));
        first.calls[0].open = true;
        first.cols = 0;
        assert!(shown(first, 80).contains("/project"));
        assert!(first.text().contains(command) && first.text().contains(second));
        let next = iter.next().unwrap();
        next.prepare(80, false);
        assert_eq!(next.summary, "ls  · Shell");
        let rev = r.rev;
        r.put_at("t", "b", "command", "false\nfailed\nproblem", false);
        sync(&mut messages, &r, rev, true);
        let first = messages.values_mut().next().unwrap();
        first.prepare(80, false);
        assert!(first.alert && first.summary.contains("1 failed"));
        assert!(!first.accepts("command", "t", "", "missing identity"));
        assert!(!first.accepts("tool", "t", "c", "other text"));
        assert!(!first.accepts("command", "t", "d", "Shell\n\tstatus completed"));
        assert_eq!(
            title("command", "/bin/zsh -lc 'ls' && echo 'next'").1,
            "/bin/zsh -lc 'ls' && echo 'next'"
        );
    }

    #[test]
    fn four_calls_make_one_row_and_results_join_in_any_order() {
        let mut r = room();
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, true);
        assert_eq!(messages.len(), 2);
        let group = *messages.keys().last().unwrap();
        let m = messages.get_mut(&group).unwrap();
        m.prepare(60, true);
        assert_eq!((m.span(), m.calls.len()), (1, 4));
        assert_eq!(m.summary, "4 tools · 4 running  ─  src/main.rs");
        assert!(m.styled.is_empty(), "a closed group formats nothing");

        // Results arrive last call first. Order and pairing hold.
        let rev = r.rev;
        finish(&mut r, "d", "completed", "fn main() {}");
        finish(&mut r, "c", "failed", "exit 1");
        finish(&mut r, "b", "completed", "abc123 first");
        finish(&mut r, "a", "completed", " docs/design.md | 14 ++-");
        sync(&mut messages, &r, rev, true);
        assert_eq!(messages.len(), 2);
        let m = messages.get_mut(&group).unwrap();
        m.prepare(60, false);
        assert_eq!(m.summary, "4 tools · 1 failed  ─  src/main.rs");
        assert!(m.alert && m.folded);
        m.folded = false;
        m.cols = 0;
        assert_eq!(
            shown(m, 60),
            "  ▸ Summarise size of uncommitted changes  · Bash\n  ▸ Show recent commits  · Bash\n  ▸ failed  false  · Bash\n  ▸ src/main.rs  · Read"
        );
        assert_eq!(m.span(), 6);
        // One call opens alone. Its neighbours and the raw arguments stay shut.
        let first = m.calls[0].id;
        m.calls[0].open = true;
        m.cols = 0;
        let text = shown(m, 60);
        assert!(text.starts_with(
            "  ▾ Summarise size of uncommitted changes  · Bash\n    $ git diff --stat | tail -5\n     docs/design.md | 14 ++-\n  ▸ Show recent commits  · Bash\n"
        ), "{text}");
        assert!(!text.contains('{') && !text.contains("status ") && !text.contains("folded"));
        assert_eq!(m.call_at(0), Some(first));
        assert_eq!(m.call_at(3), Some(m.calls[1].id));
        assert_eq!(m.call_at(2), None);
        assert_eq!(m.row_of(m.calls[1].id), 4);
        // The whole record is still there for inspection and copying.
        m.focus = Some(first);
        assert!(
            m.text()
                .contains(r#"{"command":"git diff --stat | tail -5"}"#)
        );
        assert!(m.text().contains("call a"));
    }

    #[test]
    fn groups_stop_at_speakers_turns_callers_and_undescribed_text() {
        let mut r = room();
        r.put_at("t", "say", "agent", "Now the child.", false);
        let child = |r: &mut Room, id: &str, by: &str| {
            r.activity(
                "child-1",
                id,
                "tool",
                &Update {
                    name: Some("Grep"),
                    facts: &[("status", "completed"), ("by", by)],
                    ..Update::default()
                },
                None,
            )
        };
        child(&mut r, "e", "Explore");
        child(&mut r, "f", "Explore");
        child(&mut r, "g", "Plan");
        r.put_at("child-1", "h", "tool", "Child · 1 · agent\nprose", false);
        r.activity(
            "u",
            "i",
            "command",
            &Update {
                name: Some("Shell"),
                facts: &[("status", "running")],
                ..Update::default()
            },
            None,
        );
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, true);
        let sizes: Vec<_> = messages
            .values()
            .map(|m| (m.calls.len(), m.caller().to_owned()))
            .collect();
        assert_eq!(
            sizes,
            [
                (0, "".into()),
                (4, "".into()),
                (0, "".into()),
                (2, "Explore".into()),
                (1, "Plan".into()),
                (1, "".into()),
                (1, "".into())
            ]
        );
        let single = messages.values_mut().nth(4).unwrap();
        single.prepare(40, false);
        assert_eq!(single.summary, "Grep");
        let legacy = messages.values_mut().nth(5).unwrap();
        legacy.folded = false;
        assert_eq!(shown(legacy, 40), "prose");
        assert_eq!(legacy.summary, "Child · 1 · agent");
    }

    #[test]
    fn expansion_survives_updates_widths_and_eviction() {
        let mut r = room();
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, true);
        let group = *messages.keys().last().unwrap();
        let m = messages.get_mut(&group).unwrap();
        m.folded = false;
        m.calls[1].open = true;
        let second = m.calls[1].id;
        let rev = r.rev;
        finish(
            &mut r,
            "b",
            "completed",
            "abc123 first\nlong line that must wrap in a narrow pane",
        );
        finish(&mut r, "a", "completed", "ok");
        sync(&mut messages, &r, rev, true);
        let m = messages.get_mut(&group).unwrap();
        assert!(!m.folded && m.calls[1].open && !m.calls[0].open && m.cols == 0);
        let wide = shown(m, 80);
        assert!(wide.contains("    abc123 first\n"));
        let rows = m.height;
        m.prepare(24, false);
        assert!(m.height > rows, "narrow panes wrap, never drop text");
        assert!(m.calls[1].open);
        // The first two calls leave the host's window. The rest stay grouped.
        evict(&mut messages, second);
        assert!(!messages.contains_key(&group));
        let m = &messages[&second];
        assert_eq!((m.calls.len(), m.folded, m.calls[0].open), (3, false, true));
        evict(&mut messages, u64::MAX);
        assert!(messages.is_empty());
    }

    #[test]
    fn edits_show_a_patch_and_content_never_styles_the_screen() {
        let mut r = Room::default();
        r.activity(
            "t",
            "e",
            "files",
            &Update {
                label: "",
                name: Some("Edit"),
                facts: &[("status", "proposed")],
                parts: &[
                    ("path", "src/lib.rs"),
                    ("diff", "@@ -1,2 +1,2 @@\n fn main() {\n-    let a = 1;\t// keep\n+    let a = \"two\";\n }"),
                ],
                output: None,
            },
            None,
        );
        r.activity(
            "t",
            "x",
            "command",
            &Update {
                label: "",
                name: Some("Shell"),
                facts: &[("status", "failed"), ("exit", "3")],
                parts: &[("command", "printf bad")],
                output: Some("plain\u{1b}[31mred\u{7}"),
            },
            None,
        );
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, false);
        let m = messages.values_mut().next().unwrap();
        assert_eq!(m.calls.len(), 2);
        m.prepare(72, true);
        let text = String::from_utf8(m.styled.clone()).unwrap();
        assert_eq!(m.summary, "2 tools · 1 failed");
        assert!(text.contains("src/lib.rs") && text.contains("proposed"));
        assert!(text.contains(&format!("{TEAL}+{RESET}")) && text.contains("@@ -1,2 +1,2 @@"));
        assert!(text.contains('\t'), "whitespace inside a patch is kept");
        assert_eq!(
            text.matches('�').count(),
            2,
            "only provider text is filtered"
        );
        assert!(text.matches("failed").count() == 1 && text.contains("exit 3"));
        // Escape and bell from a tool reach the screen as visible marks.
        assert!(!text.contains("\u{1b}[31m") && !text.contains('\u{7}'));
        assert!(text.contains("plain") && text.contains("red"));
        m.prepare(40, false);
        let plain = String::from_utf8(m.styled.clone()).unwrap();
        assert!(!plain.contains('\u{1b}') && plain.contains("-    let a = 1;\t// keep"));
    }

    #[test]
    fn a_large_result_is_formatted_only_while_open() {
        let mut r = Room::default();
        r.activity(
            "t",
            "big",
            "command",
            &Update {
                label: "",
                name: Some("Shell"),
                facts: &[("status", "completed")],
                parts: &[("command", "seq 1 9000")],
                output: Some(&(1..9000).map(|n| format!("{n}\n")).collect::<String>()),
            },
            None,
        );
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, true);
        let m = messages.values_mut().next().unwrap();
        m.prepare(80, true);
        assert_eq!((m.span(), m.styled.capacity()), (1, 0));
        assert_eq!(m.summary, "seq 1 9000  · Shell");
        // Open, it shows the start and the end and says how much lies
        // between. The record still holds all of it.
        m.folded = false;
        m.cols = 0;
        m.prepare(80, true);
        let text = String::from_utf8_lossy(&m.styled).into_owned();
        assert!(m.height <= 64 && m.styled.len() < 4096, "{}", m.height);
        assert!(text.contains("\n40\n") && !text.contains("\n41\n"));
        assert!(text.contains("more lines · open details for all"));
        assert!(text.ends_with("[item clipped]"));
        assert!(m.text().len() > 30 * 1024 && m.text().contains("\n4100\n"));
        m.folded = true;
        m.cols = 0;
        m.prepare(80, true);
        assert!(m.styled.is_empty() && m.span() == 1);
    }

    #[test]
    fn a_narrow_heading_keeps_what_is_waiting_or_went_wrong() {
        let mut r = room();
        finish(&mut r, "c", "failed", "exit 1");
        finish(&mut r, "d", "completed", "ok");
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, true);
        let m = messages.get_mut(&2).unwrap();
        m.prepare(60, false);
        let seen = |m: &Message, width: usize| -> String {
            m.heading(" ", "agent", "23:58", width)
                .chars()
                .take(width)
                .collect()
        };
        assert_eq!(
            seen(m, 80),
            "  ▸ 4 tools · 1 failed · 2 running  ─  Show recent commits"
        );
        // Preserve the outcome, then as much of the reason as fits.
        for width in [41, 47, 48] {
            assert_eq!(
                seen(m, width),
                seen(m, 80).chars().take(width).collect::<String>()
            );
        }
        assert_eq!(seen(m, 34), "  ▸ 4 tools · 1 failed · 2 running");
        for width in 34..120 {
            assert!(seen(m, width).contains("1 failed · 2 running"), "{width}");
        }
        // A single call puts the outcome before the reason.
        r.activity(
            "u",
            "x",
            "command",
            &Update {
                name: Some("Shell"),
                label: "a label long enough to be cut off by any narrow pane",
                facts: &[("status", "declined")],
                ..Update::default()
            },
            None,
        );
        sync(&mut messages, &r, 5, true);
        let single = messages.values_mut().last().unwrap();
        single.prepare(60, false);
        assert!(seen(single, 30).starts_with("  ▸ declined  a label"));
        assert!(seen(single, 20).starts_with("  ▸ declined  a"));
        // With no running call, the last reason follows the status.
        finish(&mut r, "a", "completed", "ok");
        finish(&mut r, "b", "completed", "ok");
        let mut calm = BTreeMap::new();
        r.activity("t", "c", "tool", &Update::default(), None);
        sync(&mut calm, &r, 0, true);
        let m = calm.get_mut(&2).unwrap();
        m.prepare(60, false);
        assert_eq!(m.urgent, m.summary.find("  ─  ").unwrap());
    }

    #[test]
    fn structured_results_read_as_fields_and_other_text_is_left_as_it_came() {
        let mut r = Room::default();
        let mut add = |id: &str, facts: &[(&str, &str)], parts: &[(&str, &str)], output: &str| {
            r.activity(
                id,
                id,
                "tool",
                &Update {
                    name: Some("docs / search"),
                    label: id,
                    facts,
                    parts,
                    output: Some(output),
                },
                None,
            );
        };
        let done = ("status", "completed");
        let json = r#"{"hits":[{"title":"Fold"}]}"#;
        add(
            "listed",
            &[done, ("result", "fields")],
            &[
                ("fields", "q: fold"),
                ("raw", r#"{"q":"fold"}"#),
                ("raw-result", json),
            ],
            "hits[0].title: Fold\n*not emphasis*",
        );
        add("json", &[done], &[], json);
        add("prose", &[done], &[], "**bold** claim");
        add(
            "ran",
            &[done],
            &[("command", "cat x.md")],
            "**kept** as printed",
        );
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, false);
        let mut shown = messages.values_mut().map(|m| {
            m.prepare(72, true);
            String::from_utf8(m.styled.clone()).unwrap()
        });
        // Named values, with the result as returned kept out of the way.
        let listed = shown.next().unwrap();
        assert!(
            listed.contains("hits[0].title: Fold\n*not emphasis*"),
            "{listed}"
        );
        assert!(!listed.contains('{'), "{listed}");
        // JSON that was not offered as data is shown, not recoloured or reflowed.
        assert_eq!(shown.next().unwrap(), json);
        assert!(!shown.next().unwrap().contains("**"));
        assert!(shown.next().unwrap().contains("**kept** as printed"));
        // Inspection and copy still reach everything the record holds.
        let first = messages.values().next().unwrap();
        assert!(first.text().contains(json) && first.text().contains(r#"{"q":"fold"}"#));
    }

    #[test]
    fn a_group_that_loses_its_first_calls_says_where_it_went() {
        let r = room();
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, true);
        let m = messages.get_mut(&2).unwrap();
        m.folded = false;
        m.calls[0].open = true;
        m.focus = Some(2);
        m.prepare(60, false);
        let rows = m.row_of(4) - 1;
        // The chosen call leaves with the first two. The group moves to the
        // first call that remains and reports the rows that went with them.
        assert_eq!(evict(&mut messages, 4), Some((2, 4, rows)));
        let m = &messages[&4];
        assert_eq!((m.focus, m.calls.len(), m.folded), (None, 2, false));
        // A choice that survives stays chosen. Nothing left means no move.
        let mut wide = BTreeMap::new();
        sync(&mut wide, &r, 0, true);
        wide.get_mut(&2).unwrap().focus = Some(5);
        assert_eq!(evict(&mut wide, 3), Some((2, 3, 0)));
        assert_eq!((wide[&3].focus, wide[&3].calls.len()), (Some(5), 3));
        assert_eq!(evict(&mut wide, 3), None);
        assert_eq!(evict(&mut wide, 9), None);
        assert!(wide.is_empty());
    }

    #[test]
    fn one_call_left_alone_is_the_group() {
        let mut r = room();
        for (was_open, folded) in [(false, true), (true, false)] {
            let mut messages = BTreeMap::new();
            sync(&mut messages, &r, 0, true);
            let m = messages.get_mut(&2).unwrap();
            // An open group with its last call chosen, open or closed.
            m.folded = false;
            m.calls[3].open = was_open;
            m.focus = Some(5);
            m.prepare(60, false);
            assert!(evict(&mut messages, 5).is_some());
            let m = messages.get_mut(&5).unwrap();
            // One call has no row of its own, so nothing inside the group
            // is chosen, and it shows its details only if it did before.
            assert_eq!((m.focus, m.calls.len(), m.folded), (None, 1, folded));
            m.prepare(60, false);
            assert_eq!(m.height > 1, was_open);
            assert!(!m.text().contains("Bash") && m.text().contains("Read  src/main.rs"));
        }
        // A second call joining a call that was opened alone leaves it open.
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, true);
        assert!(evict(&mut messages, 5).is_some());
        let m = messages.get_mut(&5).unwrap();
        assert!(m.folded && !m.calls[0].open);
        let rev = r.rev;
        r.activity(
            "t",
            "e",
            "tool",
            &Update {
                name: Some("Bash"),
                facts: &[("status", "running"), ("call", "e")],
                parts: &[("command", "true")],
                ..Update::default()
            },
            None,
        );
        sync(&mut messages, &r, rev, true);
        let m = &messages[&5];
        assert_eq!((m.calls.len(), m.folded, m.focus), (2, true, None));
    }
}
