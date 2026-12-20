//! One tool call and its result as a single readable record.
//!
//! A provider names each call. The record keeps that name as its key, so a
//! result joins its own call whatever order results arrive in. The body is
//! text any view can show unchanged:
//!
//! ```text
//! Bash  Summarise size of uncommitted changes
//! <TAB>status completed<TAB>call toolu_1<TAB>part command 1
//! git diff --stat | tail -5
//!  docs/design.md | 14 ++-
//! ```
//!
//! The first line is the tool and its label. The second starts with a tab
//! and holds `key value` facts, then one `part TYPE LINES` per section in
//! order. Everything after the counted sections is output, so streamed
//! output is a plain append. Only [`Room::activity`] writes that second
//! line. Any other text stored under a tool kind has a leading tab there
//! replaced, so content can never pass itself off as a record.
use crate::model::{ITEM, ITEM_CLIPPED, Room};
use std::fmt::Write as _;

/// Sections other than output share this much of an item.
pub const PARTS: usize = 12 * 1024;
/// The most output one record can hold.
pub const OUTPUT: usize = ITEM;
const FACTS: usize = 16;
const SECTIONS: usize = 24;
pub const CLIPPED: &str = "… [clipped]";

/// The section naming the file that keeps a call's whole output.
pub const KEPT: &str = "raw-file";
/// How much of a kept output a record holds for readers that open no file.
pub const HEAD: usize = 4 * 1024;

/// Where a call's whole output is, when its backend keeps it in a file.
pub fn kept(body: &str) -> Option<crate::source::Source> {
    let record = Record::parse(body)?;
    let (_, text) = record.parts().find(|(kind, _)| *kind == KEPT)?;
    let mut fields = text.trim_end().splitn(3, ' ');
    let start = fields.next()?.parse::<u64>().ok()?;
    let end = fields.next()?.parse::<u64>().ok()?;
    let path = fields.next()?;
    crate::source::valid(path, start, end).then(|| crate::source::Source {
        path: path.into(),
        page: start..end,
        item: start..end,
    })
}

pub fn kind(kind: &str) -> bool {
    matches!(kind, "tool" | "command" | "files" | "web")
}

/// A call still waiting for its result.
pub fn open(status: &str) -> bool {
    matches!(status, "running" | "proposed")
}

/// An entry that is a call still waiting for its result.
pub(crate) fn waiting(entry: &crate::model::Entry) -> bool {
    kind(entry.kind) && Record::parse(&entry.body).is_some_and(|r| open(r.status()))
}

/// The provider has said how the call ended. `no-result` is this side's own
/// conclusion and gives way to a real answer.
fn answered(status: &str) -> bool {
    matches!(status, "completed" | "failed" | "declined")
}

/// What one provider event states about a call. A `name` starts or revises
/// the call. Without one the event is a result for a call already known.
#[derive(Default)]
pub struct Update<'a> {
    pub name: Option<&'a str>,
    pub label: &'a str,
    /// `status`, `call`, `by`, `exit` and whatever else a provider states.
    pub facts: &'a [(&'a str, &'a str)],
    /// Typed sections ahead of the output, such as `command` or `diff`.
    pub parts: &'a [(&'a str, &'a str)],
    /// `None` leaves output already received in place.
    pub output: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub struct Record<'a> {
    pub name: &'a str,
    pub label: &'a str,
    header: &'a str,
    rest: &'a str,
}

impl<'a> Record<'a> {
    pub fn parse(body: &'a str) -> Option<Self> {
        let (title, after) = body.split_once('\n')?;
        let after = after.strip_prefix('\t')?;
        let (header, rest) = after.split_once('\n').unwrap_or((after, ""));
        let (name, label) = title.split_once("  ").unwrap_or((title, ""));
        Some(Self {
            name,
            label,
            header,
            rest,
        })
    }
    /// Facts in the order stated. Sections are not facts.
    pub fn facts(&self) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.header
            .split('\t')
            .filter_map(|t| t.split_once(' '))
            .filter(|(key, _)| *key != "part")
    }
    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.facts().find(|(k, _)| *k == key).map(|(_, v)| v)
    }
    pub fn status(&self) -> &'a str {
        self.get("status").unwrap_or("")
    }
    /// Each counted section, then whatever follows as `output`. A record
    /// cut short by the item limit yields the sections that survived.
    pub fn parts(&self) -> Parts<'a> {
        Parts {
            header: self.header.split('\t'),
            rest: self.rest,
            done: false,
        }
    }
    pub fn output(&self) -> &'a str {
        self.parts()
            .find(|(kind, _)| *kind == "output")
            .map_or("", |(_, text)| text)
    }
}

pub struct Parts<'a> {
    header: std::str::Split<'a, char>,
    rest: &'a str,
    done: bool,
}
impl<'a> Iterator for Parts<'a> {
    type Item = (&'a str, &'a str);
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        for token in self.header.by_ref() {
            let Some(spec) = token.strip_prefix("part ") else {
                continue;
            };
            let Some((kind, lines)) = spec.split_once(' ') else {
                continue;
            };
            let lines: usize = lines.parse().unwrap_or(0);
            let end = self
                .rest
                .match_indices('\n')
                .nth(lines.saturating_sub(1))
                .map(|(i, _)| i);
            let (text, rest) = match end {
                Some(i) if lines > 0 => (&self.rest[..i], &self.rest[i + 1..]),
                _ => (self.rest, ""),
            };
            self.rest = rest;
            if text.is_empty() && rest.is_empty() {
                break;
            }
            return Some((kind, text));
        }
        self.done = true;
        (!self.rest.is_empty()).then_some(("output", self.rest))
    }
}

fn word(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 16
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// One line without tabs, runs of spaces or control characters.
#[expect(clippy::disallowed_types, reason = "append one bounded label")]
fn line(out: &mut String, text: &str, limit: usize) {
    let mut gap = false;
    let mut count = 0;
    for c in text.trim().chars() {
        if c.is_whitespace() || c.is_control() {
            gap = true;
            continue;
        }
        if count + usize::from(gap) >= limit {
            out.push('…');
            return;
        }
        if gap {
            out.push(' ');
            count += 1;
            gap = false;
        }
        out.push(c);
        count += 1;
    }
}

/// The first line of the first section a reader would see.
fn lead<'a>(parts: &[(&'a str, &'a str)]) -> &'a str {
    parts
        .iter()
        .find(|(kind, text)| !kind.starts_with("raw") && !text.trim().is_empty())
        .map_or("", |(_, text)| text.trim().lines().next().unwrap_or(""))
}

#[expect(
    clippy::disallowed_types,
    reason = "at most 16 facts and 24 sections borrowed from one event and the record it revises"
)]
struct Draft<'a> {
    name: &'a str,
    label: &'a str,
    facts: Vec<(&'a str, &'a str)>,
    parts: Vec<(&'a str, &'a str)>,
    output: &'a str,
    /// Output was already cut at the item limit.
    cut: bool,
}

#[expect(
    clippy::disallowed_types,
    reason = "one record within the item limit, replaced as a whole"
)]
impl<'a> Draft<'a> {
    fn fact(&mut self, key: &'a str, value: &'a str) {
        if !word(key) || key == "part" {
            return;
        }
        if let Some(old) = self.facts.iter_mut().find(|(k, _)| *k == key) {
            old.1 = value;
        } else if self.facts.len() < FACTS {
            self.facts.push((key, value));
        }
    }
    /// `limit` bounds the whole record. Output gives way first.
    fn write(&self, out: &mut String, limit: usize) {
        line(out, self.name, 64);
        if out.is_empty() {
            out.push_str("Tool");
        }
        // Without a description, the first thing the call acts on says
        // more than its name alone.
        let label = if self.label.trim().is_empty() {
            lead(&self.parts)
        } else {
            self.label
        };
        if !label.trim().is_empty() {
            out.push_str("  ");
            line(out, label, 200);
        }
        out.push_str("\n\t");
        let mut first = true;
        for (key, value) in &self.facts {
            if !first {
                out.push('\t');
            }
            first = false;
            out.push_str(key);
            out.push(' ');
            line(out, value, 128);
        }
        // Count lines before writing them. A section that exceeds its share
        // ends with a marker line and says so in the header.
        let mut left = PARTS;
        let mut body = String::new();
        for (kind, text) in &self.parts {
            let text = text.strip_suffix('\n').unwrap_or(text);
            if text.is_empty() || !word(kind) {
                continue;
            }
            let keep = text.floor_char_boundary(text.len().min(left));
            left -= keep;
            let mut lines = text[..keep].split('\n').count();
            body.push_str(&text[..keep]);
            body.push('\n');
            if keep < text.len() {
                body.push_str(CLIPPED);
                body.push('\n');
                lines += 1;
            }
            if !first {
                out.push('\t');
            }
            first = false;
            let _ = write!(out, "part {kind} {lines}");
            if keep < text.len() {
                out.push_str("\tclipped ");
                out.push_str(kind);
            }
        }
        out.push('\n');
        out.push_str(&body);
        // The record states its own cut once, however often it is rewritten.
        let room = limit.saturating_sub(out.len());
        let keep = self.output.floor_char_boundary(self.output.len().min(room));
        out.push_str(&self.output[..keep]);
        if self.cut || keep < self.output.len() {
            out.push_str(ITEM_CLIPPED);
        }
    }
}

/// The record `before` once `update` is applied.
///
/// While a call waits, an event that names it and states sections describes
/// it afresh, and a result restates only the sections it names. Once the
/// provider has answered, later events add what is missing and change
/// nothing already there. Nothing empty replaces something stated, and no
/// event returns a finished call to waiting.
#[expect(
    clippy::disallowed_types,
    reason = "one replacement record within the item limit"
)]
fn merge(before: &str, update: &Update<'_>, limit: usize) -> String {
    let old = Record::parse(before);
    let late = old.is_some_and(|o| answered(o.status()));
    // The call is being described for the first time, whatever came before.
    let naming = update.name.is_some() && old.is_none_or(|o| o.get("unpaired").is_some());
    let mut draft = Draft {
        name: update.name.unwrap_or("Result"),
        label: "",
        facts: Vec::new(),
        parts: Vec::new(),
        // Output can precede the description of its call.
        output: if old.is_none() { before } else { "" },
        cut: false,
    };
    let mut derived = String::new();
    if let Some(old) = old {
        draft
            .parts
            .extend(old.parts().filter(|(kind, _)| *kind != "output"));
        line(&mut derived, lead(&draft.parts), 200);
        if !naming {
            draft.name = old.name;
        }
        if old.label != derived {
            draft.label = old.label;
        }
        for (key, value) in old.facts() {
            if !(naming && key == "unpaired") {
                draft.fact(key, value);
            }
        }
        draft.output = old.output();
    } else if update.name.is_none() {
        draft.fact("unpaired", "call");
    }
    if let Some(rest) = draft.output.strip_suffix(ITEM_CLIPPED) {
        (draft.output, draft.cut) = (rest, true);
    }
    if !update.label.trim().is_empty() && (!late || draft.label.is_empty()) {
        draft.label = update.label;
    }
    let closed = old.is_some_and(|o| !o.status().is_empty() && !open(o.status()));
    for (key, value) in update.facts {
        let known = draft.facts.iter().any(|(k, _)| k == key);
        if !(late && known || *key == "status" && closed && open(value)) {
            draft.fact(key, value);
        }
    }
    let stated = |kind: &str| update.parts.iter().any(|(k, _)| *k == kind);
    if late {
        let held = draft.parts.len();
        for part in update.parts {
            if !draft.parts[..held].iter().any(|(kind, _)| *kind == part.0) {
                draft.parts.push(*part);
            }
        }
    } else if update.name.is_some() {
        if !update.parts.is_empty() {
            draft.parts.clear();
            draft.parts.extend(update.parts.iter().copied());
        }
    } else {
        // An applied patch takes the place of the proposed one. Sections
        // the result does not mention stay where they were.
        let at = draft.parts.iter().position(|(kind, _)| stated(kind));
        draft.parts.retain(|(kind, _)| !stated(kind));
        let at = at.map_or(draft.parts.len(), |at| at.min(draft.parts.len()));
        draft.parts.splice(at..at, update.parts.iter().copied());
    }
    draft.parts.truncate(SECTIONS);
    if let Some(output) = update.output
        && !output.is_empty()
        && !(late && !draft.output.is_empty())
    {
        (draft.output, draft.cut) = (output, false);
    }
    let mut next = String::new();
    draft.write(&mut next, limit);
    next
}

/// A record on its own, as a history page shows it. A page is streamed
/// and never held, so the output is not cut to what a room keeps.
#[expect(clippy::disallowed_types, reason = "one record for a history row")]
pub fn compose(update: &Update<'_>) -> String {
    merge("", update, usize::MAX)
}

impl Room {
    /// Start, revise or finish the call a provider knows as `key`. See
    /// [`merge`] for what an event may change. A result for a call never
    /// seen is kept and marked `unpaired`.
    pub fn activity(
        &mut self,
        turn: &str,
        key: &str,
        kind: &'static str,
        update: &Update<'_>,
        at: Option<u64>,
    ) {
        if key.is_empty() || key.len() > 256 || turn.len() > 256 {
            return;
        }
        let found = self.find(turn, key);
        let next = merge(found.map_or("", |i| &self.entries[i].body), update, ITEM);
        let i = found.unwrap_or_else(|| self.entry(turn, key, kind));
        self.store(i, kind, &next, false, at, true);
    }

    /// Output as it arrives. Before the call itself is known the text is
    /// kept as it stands and joins the record once the call is described.
    /// Output for a call already answered is a stale copy and is dropped.
    pub fn activity_output(&mut self, turn: &str, key: &str, kind: &'static str, text: &str) {
        let stale = self.find(turn, key).is_some_and(|i| {
            Record::parse(&self.entries[i].body).is_some_and(|r| answered(r.status()))
        });
        if !stale {
            self.record_at(turn, key, kind, text, true, None);
        }
    }

    /// A turn has ended. Any of its calls still waiting will get no result.
    pub fn settle(&mut self, turn: &str) {
        self.close(Some(turn));
    }

    /// The provider is gone. No call in this conversation can be answered.
    pub fn abandon(&mut self) {
        self.close(None);
    }

    fn close(&mut self, turn: Option<&str>) {
        self.finished(turn);
        let mark = Update {
            facts: &[("status", "no-result")],
            ..Update::default()
        };
        // A marked record is longer, so the oldest entries can leave while
        // the rest are visited. A place counted from the newest stays put.
        let mut back = 0;
        while back < self.entries.len() {
            let i = self.entries.len() - 1 - back;
            back += 1;
            let m = &self.entries[i];
            if turn.is_none_or(|turn| m.turn == turn)
                && kind(m.kind)
                && Record::parse(&m.body).is_some_and(|r| open(r.status()))
            {
                let next = merge(&m.body, &mark, ITEM);
                self.store(i, m.kind, &next, false, None, true);
            }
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

    fn call<'a>(name: &'a str, label: &'a str, parts: &'a [(&'a str, &'a str)]) -> Update<'a> {
        Update {
            name: Some(name),
            label,
            facts: &[("status", "running")],
            parts,
            output: None,
        }
    }
    fn done<'a>(status: &'a [(&'a str, &'a str)], output: &'a str) -> Update<'a> {
        Update {
            facts: status,
            output: Some(output),
            ..Update::default()
        }
    }

    #[test]
    fn results_join_their_own_call_in_any_order() {
        let mut r = Room::default();
        for (id, name) in [("a", "Bash"), ("b", "Bash"), ("c", "Read")] {
            r.activity(
                "t",
                id,
                "tool",
                &call(name, id, &[("command", "one\ntwo"), ("raw", "{}")]),
                None,
            );
        }
        for id in ["c", "a"] {
            r.activity(
                "t",
                id,
                "tool",
                &done(
                    &[("status", "completed")],
                    &format!("out {id}\n\tnot a header"),
                ),
                None,
            );
        }
        assert_eq!(
            r.entries.iter().map(|m| m.key.as_str()).collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        let a = Record::parse(&r.entries[0].body).unwrap();
        assert_eq!((a.name, a.label, a.status()), ("Bash", "a", "completed"));
        assert_eq!(
            a.parts().collect::<Vec<_>>(),
            [
                ("command", "one\ntwo"),
                ("raw", "{}"),
                ("output", "out a\n\tnot a header")
            ]
        );
        let b = Record::parse(&r.entries[1].body).unwrap();
        assert_eq!((b.status(), b.output()), ("running", ""));
        // A result in another turn belongs to another call.
        r.activity(
            "other",
            "b",
            "tool",
            &done(&[("status", "failed")], "x"),
            None,
        );
        assert_eq!(r.entries.len(), 4);
        let orphan = Record::parse(&r.entries[3].body).unwrap();
        assert_eq!(
            (orphan.name, orphan.get("unpaired"), orphan.status()),
            ("Result", Some("call"), "failed")
        );
        assert_eq!(
            Record::parse(&r.entries[1].body).unwrap().status(),
            "running"
        );
    }

    #[test]
    fn revisions_duplicates_and_streams_keep_one_record() {
        let mut r = Room::default();
        r.activity("t", "a", "command", &call("Shell", "", &[]), Some(7));
        r.activity_output("t", "a", "command", "first ");
        r.activity_output("t", "a", "command", "second");
        r.activity(
            "t",
            "a",
            "command",
            &call("Shell", "build", &[("command", "make")]),
            None,
        );
        let body = &r.entries[0].body;
        let rec = Record::parse(body).unwrap();
        assert_eq!((rec.label, rec.output()), ("build", "first second"));
        assert_eq!(r.entries[0].observed, 7);
        r.activity(
            "t",
            "a",
            "command",
            &Update {
                facts: &[("status", "failed"), ("exit", "2")],
                output: Some("whole"),
                ..Update::default()
            },
            None,
        );
        // A late copy of the call must not reopen it or lose its result.
        r.activity(
            "t",
            "a",
            "command",
            &call("Shell", "build", &[("command", "make")]),
            None,
        );
        let rec = Record::parse(&r.entries[0].body).unwrap();
        assert_eq!(
            (rec.status(), rec.get("exit"), rec.output(), r.entries.len()),
            ("failed", Some("2"), "whole", 1)
        );
        // Output that arrives first is kept until the call is described.
        r.activity_output("t", "early", "command", "partial");
        r.activity("t", "early", "command", &call("Shell", "", &[]), None);
        assert_eq!(
            Record::parse(&r.entries[1].body).unwrap().output(),
            "partial"
        );
    }

    #[test]
    fn an_answered_call_keeps_what_was_established() {
        let mut r = Room::default();
        let body = |r: &Room, i: usize| r.entries[i].body.clone();
        let args = [
            ("command", "git status"),
            ("raw", r#"{"command":"git status"}"#),
        ];
        r.activity("t", "a", "tool", &call("Bash", "", &[]), None);
        r.activity(
            "t",
            "a",
            "tool",
            &call("Bash", "Check the tree", &args),
            None,
        );
        // A copy of the first event, still waiting: nothing is taken away.
        let described = body(&r, 0);
        r.activity("t", "a", "tool", &call("Bash", "", &[]), None);
        assert_eq!(body(&r, 0), described);
        r.activity(
            "t",
            "a",
            "tool",
            &done(&[("status", "failed"), ("exit", "1")], "dirty"),
            None,
        );
        let answered = body(&r, 0);
        // Empty, partial, repeated and contradicting events after the answer.
        let stale = [("command", "rm -rf /")];
        for late in [
            call("Bash", "", &[]),
            call("Bash", "", &stale),
            call("Other", "Another label", &stale),
            call("Bash", "Check the tree", &args),
            done(&[("status", "completed"), ("exit", "0")], "clean"),
            done(&[("status", "running")], ""),
        ] {
            r.activity("t", "a", "tool", &late, None);
            assert_eq!(body(&r, 0), answered);
        }
        r.activity_output("t", "a", "tool", "late delta");
        assert_eq!(body(&r, 0), answered);
        // What a late event adds without contradicting anything is kept.
        r.activity("t", "a", "tool", &done(&[("ms", "12")], ""), None);
        let rec = Record::parse(&r.entries[0].body).unwrap();
        assert_eq!(
            (rec.get("ms"), rec.status(), rec.output()),
            (Some("12"), "failed", "dirty")
        );

        // An applied patch is not replaced by the proposal it came from.
        let proposal = [("path", "a.rs"), ("diff", "-old\n+new")];
        let propose = Update {
            name: Some("Edit"),
            facts: &[("status", "proposed")],
            parts: &proposal,
            ..Update::default()
        };
        r.activity("t", "e", "files", &propose, None);
        r.activity(
            "t",
            "e",
            "files",
            &Update {
                facts: &[("status", "completed")],
                parts: &[("diff", "@@ -3 +3 @@\n-old\n+new")],
                ..Update::default()
            },
            None,
        );
        let applied = body(&r, 1);
        r.activity("t", "e", "files", &propose, None);
        assert_eq!(body(&r, 1), applied);
        assert!(applied.contains("@@ -3 +3 @@") && applied.contains("status completed"));
    }

    #[test]
    fn revisions_late_calls_and_late_results_still_land() {
        let mut r = Room::default();
        // A proposal revised before it is applied states its sections afresh.
        let first = [
            ("path", "a.rs"),
            ("fields", "change: add"),
            ("diff", "+one"),
        ];
        let second = [("path", "b.rs"), ("diff", "+two")];
        for parts in [&first[..], &second[..]] {
            r.activity(
                "t",
                "e",
                "files",
                &Update {
                    name: Some("Edit"),
                    facts: &[("status", "proposed")],
                    parts,
                    ..Update::default()
                },
                None,
            );
        }
        let rec = Record::parse(&r.entries[0].body).unwrap();
        assert_eq!(rec.parts().collect::<Vec<_>>(), second);
        assert_eq!(rec.label, "b.rs", "a label taken from a section follows it");

        // A turn ended, then the answer came after all.
        r.settle("t");
        r.activity("t", "e", "files", &done(&[("status", "running")], ""), None);
        assert_eq!(
            Record::parse(&r.entries[0].body).unwrap().status(),
            "no-result"
        );
        r.activity(
            "t",
            "e",
            "files",
            &done(&[("status", "completed")], "applied"),
            None,
        );
        let rec = Record::parse(&r.entries[0].body).unwrap();
        assert_eq!((rec.status(), rec.output()), ("completed", "applied"));

        // A result seen before its call is described once the call arrives.
        r.activity(
            "t",
            "late",
            "tool",
            &done(&[("status", "failed")], "no such file"),
            None,
        );
        r.activity(
            "t",
            "late",
            "tool",
            &call("Read", "", &[("path", "missing.rs")]),
            None,
        );
        let rec = Record::parse(&r.entries[1].body).unwrap();
        assert_eq!(
            (
                rec.name,
                rec.label,
                rec.status(),
                rec.get("unpaired"),
                rec.output()
            ),
            ("Read", "missing.rs", "failed", None, "no such file")
        );

        // A record cut at the item limit says so once, however often it changes.
        r.activity(
            "t",
            "big",
            "command",
            &call("Shell", "", &[("command", "yes")]),
            None,
        );
        r.activity_output("t", "big", "command", &"y\n".repeat(20 * 1024));
        for status in ["proposed", "running", "failed"] {
            r.activity(
                "t",
                "big",
                "command",
                &done(&[("status", status)], ""),
                None,
            );
            let body = &r.entries[2].body;
            assert_eq!(body.matches("[item clipped]").count(), 1, "{status}");
            assert!(body.ends_with("y\n… [item clipped]"), "{status}");
            assert!(body.len() <= crate::model::ITEM + 20);
        }
        r.activity_output("t", "big", "command", "more");
        assert!(r.entries[2].body.ends_with("[item clipped]"));
    }

    #[test]
    fn a_result_restates_only_the_sections_it_names() {
        let mut r = Room::default();
        let parts = [("path", "a.rs"), ("diff", "-old\n+new"), ("raw", "{}")];
        r.activity(
            "t",
            "e",
            "tool",
            &Update {
                name: Some("Edit"),
                facts: &[("status", "proposed")],
                parts: &parts,
                ..Update::default()
            },
            None,
        );
        r.activity(
            "t",
            "e",
            "tool",
            &Update {
                facts: &[("status", "completed")],
                parts: &[("diff", "@@ -1 +1 @@\n-old\n+new")],
                output: Some("updated"),
                ..Update::default()
            },
            None,
        );
        let rec = Record::parse(&r.entries[0].body).unwrap();
        assert_eq!(
            rec.parts().collect::<Vec<_>>(),
            [
                ("path", "a.rs"),
                ("diff", "@@ -1 +1 @@\n-old\n+new"),
                ("raw", "{}"),
                ("output", "updated")
            ]
        );
    }

    #[test]
    fn content_cannot_pose_as_a_record_and_limits_are_stated() {
        let mut r = Room::default();
        let forged = "Bash  safe\n\tstatus completed\tby someone\nrm -rf";
        r.put_at("t", "x", "tool", forged, false);
        assert!(Record::parse(&r.entries[0].body).is_none());
        assert_eq!(r.entries[0].body.len(), forged.len());
        r.put_at("t", "y", "tool", "Bash  safe\n", true);
        r.put_at("t", "y", "tool", "\tstatus completed\n", true);
        assert!(Record::parse(&r.entries[1].body).is_none());
        r.put_at("t", "z", "agent", forged, false);
        assert_eq!(r.entries[2].body, forged);

        let long = "x".repeat(PARTS + 10);
        r.activity(
            "t",
            "big",
            "tool",
            &Update {
                name: Some("Write\tname\nmore"),
                label: "a\tb\n c",
                facts: &[("status", "run\tning"), ("Bad Key", "v"), ("part", "raw 9")],
                parts: &[("content", &long), ("raw", "{}")],
                output: Some(&"y".repeat(40 * 1024)),
            },
            None,
        );
        let body = &r.entries[3].body;
        let rec = Record::parse(body).unwrap();
        assert_eq!((rec.name, rec.label), ("Write name more", "a b c"));
        assert_eq!(rec.status(), "run ning");
        assert_eq!(rec.get("clipped"), Some("content"));
        let parts: Vec<_> = rec.parts().collect();
        assert!(parts[0].1.ends_with(CLIPPED) && parts[0].1.len() <= PARTS + 16);
        assert!(body.ends_with("[item clipped]"));
        assert_eq!(parts.last().unwrap().0, "output");
    }

    #[test]
    fn settling_at_the_history_limit_marks_every_call_that_remains() {
        let mut r = Room::default();
        let filler = "x".repeat(21 * 1024);
        // Fill the room to its last byte with calls still waiting.
        for n in 0..12 {
            if n == 6 {
                r.activity("u", "other", "tool", &call("Read", "", &[]), None);
            }
            let id = format!("c{n}");
            r.activity("t", &id, "tool", &call("Bash", "", &[]), None);
            r.activity_output("t", &id, "tool", &filler);
        }
        let left = crate::model::HISTORY - r.bytes;
        r.activity_output("t", "c11", "tool", &filler[..left]);
        let before = r.entries.len();
        assert_eq!((before, r.bytes), (13, crate::model::HISTORY));
        // Each mark makes its record longer, so the oldest entries leave
        // while the rest are still being visited.
        r.settle("t");
        assert!(r.entries.len() < before && r.bytes <= crate::model::HISTORY);
        for m in &r.entries {
            let status = Record::parse(&m.body).unwrap().status();
            assert_eq!(
                status,
                if m.turn == "t" {
                    "no-result"
                } else {
                    "running"
                },
                "{}",
                m.key
            );
        }
        r.abandon();
        assert!(
            r.entries
                .iter()
                .all(|m| Record::parse(&m.body).unwrap().status() == "no-result")
        );
    }

    #[test]
    fn an_ended_turn_marks_calls_without_a_result() {
        let mut r = Room::default();
        r.activity(
            "t",
            "a",
            "tool",
            &call("Bash", "", &[("command", "sleep")]),
            None,
        );
        r.activity("t", "b", "tool", &call("Read", "", &[]), None);
        r.activity(
            "t",
            "b",
            "tool",
            &done(&[("status", "completed")], "ok"),
            None,
        );
        r.activity("u", "c", "tool", &call("Bash", "", &[]), None);
        r.put_at("t", "plain", "tool", "legacy\ntext", false);
        r.settle("t");
        let status = |i: usize| Record::parse(&r.entries[i].body).map(|x| x.status().to_owned());
        assert_eq!(status(0).as_deref(), Some("no-result"));
        assert_eq!(status(1).as_deref(), Some("completed"));
        assert_eq!(status(2).as_deref(), Some("running"));
        assert_eq!(status(3), None);
        let command = Record::parse(&r.entries[0].body).unwrap().parts().next();
        assert_eq!(command, Some(("command", "sleep")));
        // With the provider gone no turn's call can be answered.
        r.abandon();
        let status = |i: usize| Record::parse(&r.entries[i].body).map(|x| x.status().to_owned());
        assert_eq!(status(2).as_deref(), Some("no-result"));
        assert_eq!(status(1).as_deref(), Some("completed"));
        assert_eq!(r.entries[3].body, "legacy\ntext");
    }
}
