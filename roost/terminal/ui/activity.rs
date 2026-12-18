//! Tool calls by one caller in one turn share a row that opens in place.
//!
//! The group is a view. Each call stays the host's own record, found by its
//! local ID, so an update or a late result changes that call alone. Only an
//! open call is formatted. A closed group costs one heading.
use super::*;
use message::{Limited, code, render};
use roost_core::data::activity::{Record, kind as tool_kind};
use roost_markup::lang::{self, Lang};
use std::{fmt::Write as _, ops::Range};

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

/// What a closed row says about a call that is not simply done.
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

/// Provider text is shown, never obeyed. The host already replaces control
/// characters. An older host may not, so do it again where styles are built.
#[expect(
    clippy::disallowed_types,
    reason = "append to the bounded display copy"
)]
fn put(out: &mut impl Write, text: &str) -> io::Result<()> {
    if !text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return out.write_all(text.as_bytes());
    }
    let clean: String = text
        .chars()
        .map(|c| {
            if c.is_control() && c != '\n' && c != '\t' {
                '�'
            } else {
                c
            }
        })
        .collect();
    out.write_all(clean.as_bytes())
}

/// Copy formatted lines under a margin. Each line ends its own styles.
fn margin(out: &mut impl Write, first: &str, rest: &str, text: &[u8]) -> io::Result<()> {
    for (n, line) in text.split_inclusive(|&b| b == b'\n').enumerate() {
        out.write_all(if n == 0 { first } else { rest }.as_bytes())?;
        out.write_all(line)?;
    }
    if !text.ends_with(b"\n") && !text.is_empty() {
        out.write_all(b"\n")?;
    }
    Ok(())
}

/// A patch with its signs coloured and, where the file's language is known,
/// the code beside them highlighted. Each side keeps its own lexer state, so
/// a removed line cannot disturb the highlighting of what replaced it.
#[expect(
    clippy::disallowed_types,
    reason = "one highlighted line at a time within the formatting budget"
)]
fn patch(text: &str, language: Option<&'static Lang>, out: &mut impl Write) -> io::Result<()> {
    use roost_markup::{highlight::Highlighter, out::Out, style::Depth};
    const RED: &str = "\x1b[0;38;5;203m";
    let fresh = || language.map(|l| (Highlighter::new(l), Highlighter::new(l)));
    let mut sides = fresh();
    let mut scratch = Vec::new();
    for line in text.split('\n') {
        let (sign, style) = match line.as_bytes().first() {
            Some(b'@') if line.starts_with("@@") => {
                sides = fresh();
                writeln!(out, "{BLUE}{line}{RESET}")?;
                continue;
            }
            Some(b'+') => ('+', TEAL),
            Some(b'-') => ('-', RED),
            Some(b' ') => (' ', RESET),
            _ => {
                writeln!(out, "{DIM}{line}{RESET}")?;
                continue;
            }
        };
        let code = &line[1..];
        let Some((old, new)) = sides.as_mut() else {
            writeln!(out, "{style}{line}{RESET}")?;
            continue;
        };
        scratch.clear();
        {
            let mut shown = Out::terminal(&mut scratch, Depth::Ansi256);
            let mut hidden = Out::new(io::sink(), Depth::None);
            match sign {
                '-' => old.line(code.as_bytes(), &mut shown)?,
                '+' => new.line(code.as_bytes(), &mut shown)?,
                _ => {
                    old.line(code.as_bytes(), &mut hidden)?;
                    new.line(code.as_bytes(), &mut shown)?;
                }
            }
            shown.reset()?;
            shown.flush()?;
        }
        write!(out, "{style}{sign}{RESET}")?;
        out.write_all(&scratch)?;
        writeln!(out, "{RESET}")?;
    }
    Ok(())
}

/// Everything one open call shows: what it ran on, what came back and how
/// it ended. The original arguments stay out of the transcript.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one formatted section at a time within the formatting budget"
)]
fn details(
    out: &mut impl Write,
    kind: &str,
    body: &str,
    pad: &str,
    cols: usize,
    rich: bool,
) -> io::Result<()> {
    let cols = cols.saturating_sub(pad.len()).max(8);
    let mut scratch = Vec::new();
    let Some(record) = Record::parse(body) else {
        // Text from an adapter that describes calls in its own words.
        let rest = body.split_once('\n').map_or("", |(_, rest)| rest);
        if rich && !rest.contains('\x1b') {
            let limit = Limited(&mut scratch, 8 * rest.len() + 2048);
            let done = match kind {
                "command" => match rest.split_once('\n') {
                    Some((state, output))
                        if matches!(state, "completed" | "failed" | "declined") =>
                    {
                        let mut limit = limit;
                        writeln!(limit, "{DIM}{state}{RESET}")
                            .and_then(|()| render(output, cols, limit))
                    }
                    _ => render(rest, cols, limit),
                },
                "files" => patch(rest, None, &mut { limit }),
                _ => render(rest, cols, limit),
            };
            if done.is_ok() {
                return margin(out, pad, pad, &scratch);
            }
            scratch.clear();
        }
        put(&mut scratch, rest)?;
        return margin(out, pad, pad, &scratch);
    };
    let mut language = None;
    let (mut ran, mut file) = (false, false);
    for (part, text) in record.parts() {
        scratch.clear();
        let plain = !rich || text.contains('\x1b');
        match part {
            "raw" => continue,
            "command" => {
                ran = true;
                if plain
                    || code(
                        text,
                        &lang::SHELL,
                        Limited(&mut scratch, 8 * text.len() + 2048),
                    )
                    .is_err()
                {
                    scratch.clear();
                    put(&mut scratch, text)?;
                }
                let prompt = if rich {
                    format!("{pad}{DIM}${RESET} ")
                } else {
                    format!("{pad}$ ")
                };
                margin(out, &prompt, &format!("{pad}  "), &scratch)?;
                continue;
            }
            "path" => {
                file = true;
                language = lang::by_path(Some(std::path::Path::new(text.trim())))
                    .filter(|l| l.kind == lang::Kind::Code);
                if rich {
                    scratch.extend_from_slice(BLUE.as_bytes());
                }
                put(&mut scratch, text)?;
                if rich {
                    scratch.extend_from_slice(RESET.as_bytes());
                }
            }
            "diff" if !plain => {
                if patch(
                    text,
                    language,
                    &mut Limited(&mut scratch, 12 * text.len() + 2048),
                )
                .is_err()
                {
                    scratch.clear();
                    put(&mut scratch, text)?;
                }
            }
            "fields" if !plain => {
                for line in text.split('\n') {
                    scratch.extend_from_slice(DIM.as_bytes());
                    put(&mut scratch, line)?;
                    scratch.extend_from_slice(RESET.as_bytes());
                    scratch.push(b'\n');
                }
            }
            // What a command or a file printed is shown as it came. Other
            // results are often tables or JSON and read better formatted.
            "output" if !plain && !ran && !file => {
                if render(text, cols, Limited(&mut scratch, 8 * text.len() + 2048)).is_err() {
                    scratch.clear();
                    put(&mut scratch, text)?;
                }
            }
            _ => put(&mut scratch, text)?,
        }
        margin(out, pad, pad, &scratch)?;
    }
    let mut note = String::new();
    if let Some((word, _)) = state(&record) {
        note.push_str(word);
    }
    if let Some(code) = record.get("exit").filter(|c| *c != "0") {
        note.push_str(if note.is_empty() {
            "exit "
        } else {
            " · exit "
        });
        note.push_str(code);
    }
    if record.get("unpaired").is_some() {
        note.push_str(if note.is_empty() { "" } else { " · " });
        note.push_str("result without a recorded call");
    }
    for (_, what) in record.facts().filter(|(key, _)| *key == "clipped") {
        note.push_str(if note.is_empty() { "" } else { " · " });
        note.push_str(what);
        note.push_str(" shortened");
    }
    if !note.is_empty() {
        let style = if rich { DIM } else { "" };
        let reset = if rich { RESET } else { "" };
        writeln!(out, "{pad}{style}{note}{reset}")?;
    }
    Ok(())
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
    fn structured(&self) -> bool {
        self.calls
            .first()
            .is_some_and(|c| Record::parse(&c.body).is_some())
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

    /// The heading after the speaker and time. Counts come from the calls.
    fn summarise(&mut self) {
        self.summary.clear();
        self.alert = false;
        // What went wrong is counted by kind, so one failure and one call
        // left unanswered are never reported as two of either.
        let mut running = 0;
        let mut bad: [(&str, usize); 3] = [("failed", 0), ("declined", 0), ("no result", 0)];
        for call in &self.calls {
            match Record::parse(&call.body).as_ref().and_then(state) {
                Some((word, true)) => {
                    if let Some(slot) = bad.iter_mut().find(|(name, _)| *name == word) {
                        slot.1 += 1;
                    }
                }
                Some(("running", _)) => running += 1,
                _ => {}
            }
        }
        self.alert = bad.iter().any(|(_, count)| *count > 0);
        if let [call] = self.calls.as_slice() {
            let title = call.body.lines().next().unwrap_or("");
            self.summary.push_str(title);
            if let Some((word, _)) = Record::parse(&call.body).as_ref().and_then(state) {
                let _ = write!(self.summary, "  · {word}");
            }
            return;
        }
        let _ = write!(self.summary, "{} tools · ", self.calls.len());
        // Names in the order first used. A fifth distinct name is counted,
        // not listed.
        let mut names: [(&str, usize); 4] = [("", 0); 4];
        let mut other = 0;
        for call in &self.calls {
            let title = call.body.lines().next().unwrap_or("");
            let name = title.split_once("  ").map_or(title, |(name, _)| name);
            if let Some(slot) = names
                .iter_mut()
                .find(|(n, count)| *count == 0 || *n == name)
            {
                *slot = (name, slot.1 + 1);
            } else {
                other += 1;
            }
        }
        let mut separator = "";
        for (name, count) in names.iter().filter(|(_, count)| *count > 0) {
            let _ = write!(self.summary, "{separator}{count} {name}");
            separator = ", ";
        }
        if other > 0 {
            let _ = write!(self.summary, ", {other} more");
        }
        for (word, count) in bad.iter().filter(|(_, count)| *count > 0) {
            let _ = write!(self.summary, "  · {count} {word}");
        }
        if running > 0 {
            let _ = write!(self.summary, "  · {running} running");
        }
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
        let kind = self.kind.as_str();
        let focus = self.focus;
        let mut out = Limited(&mut self.styled, 12 * total + 4096);
        let mut complete = true;
        for call in &mut self.calls {
            let start = out.0.len();
            if !single {
                let record = Record::parse(&call.body);
                let title = call.body.lines().next().unwrap_or("");
                let (name, label) = title.split_once("  ").unwrap_or((title, ""));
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
                    put(&mut out, name)?;
                    if !label.is_empty() {
                        write!(out, "  {dim}")?;
                        put(&mut out, label)?;
                        write!(out, "{reset}")?;
                    }
                    if let Some((word, bad)) = record.as_ref().and_then(state) {
                        write!(out, "  {}· {word}{reset}", if bad { gold } else { dim })?;
                    }
                    writeln!(out)
                };
                complete &= row().is_ok();
            }
            call.rows = start..out.0.len();
            if single || call.open {
                let pad = if single { "" } else { "    " };
                complete &= details(&mut out, kind, &call.body, pad, cols, rich).is_ok();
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
    pub(super) fn open_all(&mut self, open: bool) {
        self.folded = !open;
        for call in &mut self.calls {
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
    fold: bool,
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
    let joins = Record::parse(&body).is_some_and(|record| {
        let caller = record.get("by").unwrap_or("");
        messages.last_key_value().is_some_and(|(&last, group)| {
            last < id && group.structured() && group.turn == turn && group.caller() == caller
        })
    });
    let call = Call {
        id,
        observed,
        key,
        open: !fold ^ parked.1.binary_search(&id).is_ok(),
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
            folded: fold ^ parked.0.binary_search(&id).is_ok(),
            calls: vec![call],
            summary: String::new(),
            alert: false,
            focus: None,
        },
    );
    id
}

/// Drop what the host no longer holds. A group that loses its first calls
/// carries on under the first that remains, open or closed as it was.
#[expect(clippy::disallowed_types, reason = "the bounded view")]
pub(super) fn evict(messages: &mut BTreeMap<u64, Message>, first: u64) {
    while let Some(entry) = messages.first_entry() {
        if *entry.key() >= first {
            break;
        }
        let mut message = entry.remove();
        message.calls.retain(|c| c.id >= first);
        if let Some(head) = message.calls.first() {
            message.key.clone_from(&head.key);
            message.observed = head.observed;
            message.cols = 0;
            messages.insert(head.id, message);
            break;
        }
    }
}

pub(super) fn is_tool(kind: &str) -> bool {
    tool_kind(kind)
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "selection over the bounded view and one status notice"
)]
impl View {
    /// Every row a key can land on: each group, then the calls of an open
    /// group that holds more than one.
    fn stops(&self) -> Vec<(u64, Option<u64>)> {
        let mut stops = Vec::new();
        for (&id, message) in self.messages.iter().filter(|(_, m)| m.tool()) {
            stops.push((id, None));
            if !message.folded && message.calls.len() > 1 {
                stops.extend(message.calls.iter().map(|c| (id, Some(c.id))));
            }
        }
        stops
    }
    pub(super) fn focus(&mut self, group: u64, call: Option<u64>) {
        if let Some(old) = self.selected.and_then(|id| self.messages.get_mut(&id))
            && old.focus.take().is_some()
        {
            old.cols = 0;
        }
        self.selected = Some(group);
        let Some(message) = self.messages.get_mut(&group) else {
            return;
        };
        if message.focus != call {
            message.focus = call;
            message.cols = 0;
        }
        // A call is named by its own title, a group by what it holds.
        let label = match message.subject() {
            Some(c) if call.is_some() || message.calls.len() == 1 => {
                c.body.lines().next().unwrap_or("").to_owned()
            }
            _ => message.summary.clone(),
        };
        self.notice = format!(
            "{label}  ·  {} open or close  {} details  {} copy",
            self.keymap.hint("fold"),
            self.keymap.hint("details"),
            self.keymap.hint("copy")
        );
    }
    /// Move to the tool row before or after the selected one and keep it on
    /// screen. With nothing selected, start from the newest.
    pub(super) fn step(&mut self, back: bool) {
        let stops = self.stops();
        if stops.is_empty() {
            self.notice = "No tool activity in this conversation yet".into();
            return;
        }
        let current = self.selected.and_then(|id| {
            let focus = self.messages.get(&id)?.focus;
            stops.iter().position(|&stop| stop == (id, focus))
        });
        let next = match current {
            Some(at) if back => at.saturating_sub(1),
            Some(at) => (at + 1).min(stops.len() - 1),
            None => stops.len() - 1,
        };
        let (group, call) = stops[next];
        self.focus(group, call);
        self.reveal(group, call);
    }
    fn reveal(&mut self, group: u64, call: Option<u64>) {
        let cols = self.pointer.w.saturating_sub(2);
        let rich = self.rich;
        let Some(message) = self.messages.get_mut(&group) else {
            return;
        };
        if message.cols != cols && cols > 0 {
            message.prepare(cols, rich);
        }
        let row = call.map_or(0, |id| message.row_of(id));
        let shown = self.targets.iter().any(|&(first, last, id, skip)| {
            id == group && (first + row).saturating_sub(skip) <= last && row >= skip
        });
        if !shown {
            self.drafts.get_mut(&self.slot).unwrap().anchor = Some((group, row));
        }
    }
    /// Open or close the selected group or call. With nothing selected,
    /// every group and call follows the pane's setting.
    pub(super) fn fold_key(&mut self) {
        let selected = self
            .selected
            .filter(|id| self.messages.get(id).is_some_and(Message::tool));
        let Some(group) = selected else {
            self.fold = !self.fold;
            for d in self.drafts.values_mut() {
                d.fold_exceptions.clear();
                d.open_calls.clear();
            }
            let open = !self.fold;
            for m in self.messages.values_mut().filter(|m| m.tool()) {
                m.open_all(open);
            }
            return;
        };
        let call = self.messages[&group].focus;
        self.toggle(group, call);
    }
    pub(super) fn toggle(&mut self, group: u64, call: Option<u64>) {
        let Some(message) = self.messages.get_mut(&group) else {
            return;
        };
        let opened = match call.and_then(|id| message.calls.iter_mut().find(|c| c.id == id)) {
            Some(target) => {
                target.open = !target.open;
                target.open
            }
            None => {
                message.folded = !message.folded;
                !message.folded
            }
        };
        message.cols = 0;
        self.keep = opened.then_some((group, call));
    }
    /// Leave the selection without changing what is open.
    pub(super) fn unfocus(&mut self) {
        if let Some(message) = self
            .selected
            .take()
            .and_then(|id| self.messages.get_mut(&id))
            && message.focus.take().is_some()
        {
            message.cols = 0;
        }
    }
    /// Remember what differs from the pane's setting across a slot change.
    pub(super) fn park(&mut self) {
        let Some(draft) = self.drafts.get_mut(&self.slot) else {
            return;
        };
        draft.fold_exceptions.clear();
        draft.open_calls.clear();
        for (&id, message) in self.messages.iter().filter(|(_, m)| m.tool()) {
            if message.folded != self.fold {
                draft.fold_exceptions.push(id);
            }
            draft.open_calls.extend(
                message
                    .calls
                    .iter()
                    .filter(|c| c.open == self.fold)
                    .map(|c| c.id),
            );
        }
    }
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
        r.emit(&mut wire, rev, true);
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
                place(messages, fold, (&[], &[]), row);
            } else {
                messages.insert(id, Message::said(observed, kind, key, turn, body));
            }
        }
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
    fn four_calls_make_one_row_and_results_join_in_any_order() {
        let mut r = room();
        let mut messages = BTreeMap::new();
        sync(&mut messages, &r, 0, true);
        assert_eq!(messages.len(), 2);
        let group = *messages.keys().last().unwrap();
        let m = messages.get_mut(&group).unwrap();
        m.prepare(60, true);
        assert_eq!((m.span(), m.calls.len()), (1, 4));
        assert_eq!(m.summary, "4 tools · 3 Bash, 1 Read  · 4 running");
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
        assert_eq!(m.summary, "4 tools · 3 Bash, 1 Read  · 1 failed");
        assert!(m.alert && m.folded);
        m.folded = false;
        m.cols = 0;
        assert_eq!(
            shown(m, 60),
            "  ▸ Bash  Summarise size of uncommitted changes\n  ▸ Bash  Show recent commits\n  ▸ Bash  false  · failed\n  ▸ Read  src/main.rs"
        );
        assert_eq!(m.span(), 6);
        // One call opens alone. Its neighbours and the raw arguments stay shut.
        let first = m.calls[0].id;
        m.calls[0].open = true;
        m.cols = 0;
        let text = shown(m, 60);
        assert!(text.starts_with(
            "  ▾ Bash  Summarise size of uncommitted changes\n    $ git diff --stat | tail -5\n     docs/design.md | 14 ++-\n  ▸ Bash  Show recent commits\n"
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
        assert!(m.summary.ends_with("1 failed"), "{}", m.summary);
        assert!(text.contains("src/lib.rs") && text.contains("proposed"));
        assert!(text.contains(&format!("{TEAL}+{RESET}")) && text.contains("@@ -1,2 +1,2 @@"));
        assert!(text.contains('\t'), "whitespace inside a patch is kept");
        assert_eq!(
            text.matches('�').count(),
            2,
            "only provider text is filtered"
        );
        assert!(text.contains("failed · exit 3"));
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
        assert_eq!(m.summary, "Shell  seq 1 9000");
        m.folded = false;
        m.cols = 0;
        m.prepare(80, true);
        assert!(m.height > 5000);
        assert!(String::from_utf8_lossy(&m.styled).ends_with("[item clipped]"));
        m.folded = true;
        m.cols = 0;
        m.prepare(80, true);
        assert!(m.styled.is_empty() && m.span() == 1);
    }
}
