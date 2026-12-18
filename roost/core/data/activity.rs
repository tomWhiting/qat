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
use crate::model::Room;
use std::fmt::Write as _;

/// Sections other than output share this much of an item.
pub const PARTS: usize = 12 * 1024;
const FACTS: usize = 16;
const SECTIONS: usize = 24;
pub const CLIPPED: &str = "… [clipped]";

pub fn kind(kind: &str) -> bool {
    matches!(kind, "tool" | "command" | "files" | "web")
}

/// A call still waiting for its result.
pub fn open(status: &str) -> bool {
    matches!(status, "running" | "proposed")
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
    fn write(&self, out: &mut String) {
        line(out, self.name, 64);
        if out.is_empty() {
            out.push_str("Tool");
        }
        // Without a description, the first thing the call acts on says
        // more than its name alone.
        let label = if self.label.trim().is_empty() {
            self.parts
                .iter()
                .find(|(kind, text)| *kind != "raw" && !text.trim().is_empty())
                .map_or("", |(_, text)| text.trim().lines().next().unwrap_or(""))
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
        out.push_str(self.output);
    }
}

/// A record on its own, as a history page shows it.
#[expect(clippy::disallowed_types, reason = "one record for a history row")]
pub fn compose(update: &Update<'_>) -> String {
    let mut draft = Draft {
        name: update.name.unwrap_or("Result"),
        label: update.label,
        facts: Vec::new(),
        parts: update.parts.iter().copied().take(SECTIONS).collect(),
        output: update.output.unwrap_or(""),
    };
    for (key, value) in update.facts {
        draft.fact(key, value);
    }
    let mut out = String::new();
    draft.write(&mut out);
    out
}

#[expect(
    clippy::disallowed_types,
    reason = "one replacement record within the item limit"
)]
impl Room {
    /// Start, revise or finish the call a provider knows as `key`.
    ///
    /// A revision replaces the label and sections and keeps output already
    /// received. A repeated call event never reopens a finished call. A
    /// result for a call never seen is kept and marked `unpaired`.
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
        let found = self
            .entries
            .iter()
            .rposition(|m| m.key == key && m.turn == turn);
        let mut next = String::new();
        {
            let before = found.map_or("", |i| self.entries[i].body.as_str());
            let old = Record::parse(before);
            let mut draft = Draft {
                name: update.name.or(old.map(|o| o.name)).unwrap_or("Result"),
                label: "",
                facts: Vec::new(),
                parts: Vec::new(),
                // Output can precede the description of its call.
                output: if old.is_none() { before } else { "" },
            };
            let finished = old.is_some_and(|o| !open(o.status()) && !o.status().is_empty());
            if let Some(old) = old {
                draft.label = old.label;
                for (k, v) in old.facts() {
                    draft.fact(k, v);
                }
                draft.output = old.output();
            } else if update.name.is_none() {
                draft.fact("unpaired", "call");
            }
            if update.name.is_some() {
                draft.label = update.label;
            }
            for (k, v) in update.facts {
                let reopening = *k == "status" && finished && open(v);
                if !reopening {
                    draft.fact(k, v);
                }
            }
            // A result may restate a section, such as an applied patch for a
            // proposed one. Sections it does not mention stay as they were.
            let stated = |kind: &str| update.parts.iter().any(|(k, _)| *k == kind);
            if update.name.is_none()
                && let Some(old) = old
            {
                let mut placed = false;
                for (kind, text) in old.parts().filter(|(k, _)| *k != "output") {
                    if !stated(kind) {
                        draft.parts.push((kind, text));
                    } else if !placed {
                        placed = true;
                        draft.parts.extend(update.parts.iter().copied());
                    }
                }
                if !placed {
                    draft.parts.extend(update.parts.iter().copied());
                }
            } else {
                draft.parts.extend(update.parts.iter().copied());
            }
            draft.parts.truncate(SECTIONS);
            if let Some(output) = update.output {
                draft.output = output;
            }
            draft.write(&mut next);
        }
        let i = found.unwrap_or_else(|| self.entry(turn, key, kind));
        self.store(i, kind, &next, false, at, true);
    }

    /// Output as it arrives. Before the call itself is known the text is
    /// kept as it stands and joins the record once the call is described.
    pub fn activity_output(&mut self, turn: &str, key: &str, kind: &'static str, text: &str) {
        self.record_at(turn, key, kind, text, true, None);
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
        for i in 0..self.entries.len() {
            let m = &self.entries[i];
            if turn.is_some_and(|turn| m.turn != turn)
                || !kind(m.kind)
                || !Record::parse(&m.body).is_some_and(|r| open(r.status()))
            {
                continue;
            }
            let (turn, key, kind) = (m.turn.clone(), m.key.clone(), m.kind);
            self.activity(
                &turn,
                &key,
                kind,
                &Update {
                    facts: &[("status", "no-result")],
                    ..Update::default()
                },
                None,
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
