//! The host retains the complete request. The transcript shows a compact
//! projection. Only an explicitly opened review owns a scrollable copy.
use super::*;
use crate::json::{Json, decode};
use lodestone_json::Value;
use std::fmt::Write as _;

#[expect(
    clippy::disallowed_types,
    reason = "one active approval, capped at 24 KiB by both providers"
)]
pub(in crate::ui) struct Review {
    raw: String,
    action: String,
    details: String,
    raw_display: Option<String>,
    offset: usize,
    page: usize,
    armed: Option<&'static str>,
}

fn split(body: &str) -> Option<(&str, &str, &str)> {
    let (description, suffix) = body.rsplit_once('\n')?;
    let (grant, deny) = suffix.strip_prefix("/allow ")?.split_once("    /deny ")?;
    if grant != deny || grant.parse::<u64>().ok()? == 0 {
        return None;
    }
    let (heading, raw) = description.split_once('\n')?;
    Some((heading, raw, grant))
}

// Terminal escapes, bidi overrides and control characters must never turn
// untrusted data into chrome. The clipboard still receives the exact source.
#[expect(
    clippy::disallowed_types,
    reason = "one bounded disclosure, escaped for the screen"
)]
fn visible(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if (c.is_control() && c != '\n')
            || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

#[expect(
    clippy::disallowed_types,
    reason = "decode one field or keep its exact JSON"
)]
fn value(v: Value<'_>) -> String {
    if v.raw()[0] == b'"' {
        decode(v)
    } else {
        v.raw_id()
    }
}

// File edits and access requests often encode whole documents in strings.
// Decode those for reading, keeping the original object intact for copying.
fn fields(out: &mut impl std::fmt::Write, v: Value<'_>, depth: usize) {
    for entry in v.children() {
        let Some(key) = entry.key else { continue };
        let _ = write!(out, "\n  {}  ", decode(key));
        if depth > 0 && entry.value.raw()[0] == b'{' {
            fields(out, entry.value, depth - 1);
        } else {
            let _ = out.write_str(&value(entry.value));
        }
    }
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded approval fields and a visible preview"
)]
impl Review {
    fn parse(heading: &str, raw: &str) -> Option<Self> {
        let p = Value::parse(raw.as_bytes()).ok()?;
        if p.raw()[0] != b'{' {
            return None;
        }
        let input = p.get("input");
        let name = p.text("tool_name");
        let tool = match heading {
            "item/commandExecution/requestApproval" | "execCommandApproval" => "Command",
            "item/fileChange/requestApproval" | "applyPatchApproval" => "File changes",
            _ if !name.is_empty() => &name,
            _ => heading,
        };
        let field = |key: &str| p.get(key).filter(|v| v.raw() != b"null");
        let cwd = field("cwd").or_else(|| input.and_then(|v| v.get("cwd")));
        let reason = field("decision_reason")
            .or_else(|| field("reason"))
            .or_else(|| field("description"));
        let action = if let Some(input) = input {
            match name.as_str() {
                "Bash" | "PowerShell" => input.get("command"),
                "Read" if input.children().count() == 1 => input.get("file_path"),
                _ => None,
            }
            .unwrap_or(input)
        } else {
            field("command")
                .or_else(|| field("fileChanges"))
                .or_else(|| field("grantRoot"))
                .unwrap_or(p)
        };
        let mut details = format!("Tool    {tool}\n");
        if let Some(v) = cwd {
            let _ = writeln!(details, "Folder  {}", value(v));
        }
        let _ = writeln!(
            details,
            "Reason  {}",
            reason.map(value).unwrap_or_else(|| "None supplied".into())
        );
        for (k, label) in [
            ("additionalPermissions", "Access"),
            ("networkApprovalContext", "Network"),
            ("blocked_path", "Path"),
            ("grantRoot", "Root"),
        ] {
            if let Some(v) = field(k) {
                let _ = writeln!(details, "{label}  {}", value(v));
            }
        }
        details.push_str("Action  ");
        if action.raw()[0] == b'{' && action.children().next().is_some() {
            fields(&mut details, action, 1);
        } else {
            details.push_str(&value(action));
        }
        Some(Self {
            raw: raw.into(),
            action: value(action),
            details: visible(&details),
            raw_display: None,
            offset: 0,
            page: 1,
            armed: None,
        })
    }
    pub(in crate::ui) fn compact(body: &str) -> Option<String> {
        let (heading, raw, id) = split(body)?;
        let review = Self::parse(heading, raw)?;
        let mut out = String::new();
        for (i, line) in review.details.lines().enumerate() {
            if i == 5 {
                out.push_str("…\n");
                break;
            }
            let end = line.floor_char_boundary(120.min(line.len()));
            out.push_str(&line[..end]);
            if end < line.len() {
                out.push('…');
            }
            out.push('\n');
        }
        let _ = write!(
            out,
            "Request {id} · Ctrl-G review · Ctrl-L in review for raw"
        );
        Some(out)
    }
    pub(super) fn current(
        messages: &BTreeMap<u64, Message>,
        token: &str,
        project: &std::path::Path,
    ) -> Option<Self> {
        let msg = messages.values().rev().find(|m| m.kind == "request")?;
        let (heading, raw, id) = split(&msg.body)?;
        if id != token {
            return None;
        }
        let mut review = Self::parse(heading, raw)?;
        let _ = write!(
            review.details,
            "\nProject  {}",
            visible(&project.to_string_lossy())
        );
        Some(review)
    }
    pub(in crate::ui) fn copy(&self) -> &str {
        if self.raw_display.is_some() {
            &self.raw
        } else {
            &self.action
        }
    }
    pub(in crate::ui) fn paint(
        &mut self,
        rows: &mut impl RowSink,
        w: usize,
        h: usize,
    ) -> io::Result<()> {
        let text = self.raw_display.as_deref().unwrap_or(&self.details);
        let line = plain(text, w - 2);
        self.page = h;
        self.offset = self.offset.min(line.count().saturating_sub(h));
        line.paint_rows(&mut Indent(rows, b"  "), self.offset, 1, h)?;
        Ok(())
    }
    pub(in crate::ui) fn bar(&self, w: usize) -> &'static str {
        match (w, self.raw_display.is_some()) {
            (70.., false) => {
                "A Allow once  D Deny   ^L Raw   ^Y Copy   ↑↓ scroll   Esc cancel reply"
            }
            (70.., true) => {
                "A Allow once  D Deny   ^L Back  ^Y Copy   ↑↓ scroll   Esc cancel reply"
            }
            (39.., false) => "A Allow once  D Deny   ^L Raw   ^Y Copy",
            (39.., true) => "A Allow once  D Deny   ^L Back  ^Y Copy",
            _ => "A Allow once  D Deny",
        }
    }
    pub(in crate::ui) fn prompt(&self) -> &'static str {
        match self.armed {
            Some("allow") => "Confirm allow  Enter or click Allow once again",
            Some(_) => "Confirm deny   Enter or click Deny again",
            None if self.raw_display.is_some() => "^L back · ^Y copy payload · ↑↓ scroll",
            None => "^L raw · ^Y copy action · ↑↓ scroll",
        }
    }
    pub(super) fn point(&self, col: usize, bar: &str) -> Option<Input> {
        for (label, action) in [
            (
                "A Allow once",
                Input::Byte(if self.armed == Some("allow") {
                    13
                } else {
                    b'a'
                }),
            ),
            (
                "D Deny",
                Input::Byte(if self.armed == Some("deny") { 13 } else { b'd' }),
            ),
            ("^L Raw", Input::Byte(12)),
            ("^L Back", Input::Byte(12)),
            ("^Y Copy", Input::Byte(25)),
            ("Esc cancel reply", Input::Key(Key::Escape, Mods::NONE)),
        ] {
            if let Some(at) = bar.find(label) {
                let start = 1 + bar[..at].chars().count();
                if (start..start + label.len()).contains(&col) {
                    return Some(action);
                }
            }
        }
        None
    }
    pub(super) fn key(&mut self, input: Input) -> bool {
        self.armed = None;
        match input {
            Input::Byte(b'a' | b'A') => self.armed = Some("allow"),
            Input::Byte(b'd' | b'D') => self.armed = Some("deny"),
            Input::Byte(12) => {
                if self.raw_display.take().is_none() {
                    self.raw_display = Some(visible(&self.raw));
                }
                self.offset = 0;
            }
            Input::Key(Key::Up, _) => self.offset = self.offset.saturating_sub(1),
            Input::Key(Key::Down, _) => self.offset = self.offset.saturating_add(1),
            Input::Key(Key::PageUp, _) => self.offset = self.offset.saturating_sub(self.page),
            Input::Key(Key::PageDown, _) => self.offset = self.offset.saturating_add(self.page),
            Input::Key(Key::Home, _) => self.offset = 0,
            Input::Key(Key::End, _) => self.offset = usize::MAX,
            _ => return false,
        }
        true
    }
    pub(super) fn take(&mut self) -> Option<&'static str> {
        self.armed.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(
        clippy::disallowed_macros,
        reason = "construct one long UTF-8 command and its fixture envelope"
    )]
    fn compact_is_only_a_preview() {
        let command = format!("cd project && git status #{} \x1b[2J 🪶", "α".repeat(8000));
        let raw = format!(
            r#"{{"tool_name":"Bash","input":{{"command":{}}},"decision_reason":"May execute hooks"}}"#,
            crate::json::quote(&command)
        );
        let body = format!("Title\n{raw}\n/allow 42    /deny 42");
        let summary = Review::compact(&body).unwrap();
        assert!(summary.contains("May execute hooks"));
        assert!(summary.contains("git status") && summary.len() < 320);
        let mut review = Review::parse("Title", &raw).unwrap();
        assert!(review.details.ends_with("🪶"));
        assert!(!review.details.contains('\x1b'));
        assert_eq!(review.copy(), command);
        assert!(review.key(Input::Byte(12)));
        assert_eq!(review.copy(), raw);
        assert!(Review::compact(&body.replace("/deny 42", "/deny 43")).is_none());
        assert!(Review::compact("Question\n{}\n/answer 42").is_none());
    }

    #[test]
    fn edits_preserve_source_and_reveal_access() {
        let raw = r#"{"fileChanges":{"file":{"type":"add","content":"line one\nline two"}},"grantRoot":"/project","reason":"Save the file"}"#;
        let review = Review::parse("applyPatchApproval", raw).unwrap();
        assert!(review.details.contains("line one\nline two"));
        assert!(review.details.contains("Root  /project"));
        assert_eq!(
            review.copy(),
            r#"{"file":{"type":"add","content":"line one\nline two"}}"#
        );
    }

    #[test]
    fn narrow_footer_and_paste_never_decide_by_accident() {
        let mut review = Review::parse("Command", r#"{"command":"echo example"}"#).unwrap();
        for w in 20..100 {
            let bar = review.bar(w);
            assert!(bar.chars().count() <= w);
            assert_eq!(review.point(13, bar), None);
            assert_eq!(review.point(1, bar), Some(Input::Byte(b'a')));
            assert_eq!(review.point(20, bar), Some(Input::Byte(b'd')));
        }
        review.key(Input::Byte(b'a'));
        assert_eq!(review.point(1, review.bar(20)), Some(Input::Byte(13)));
        review.key(Input::PasteStart);
        review.key(Input::Pasted(b'a'));
        assert_eq!(review.take(), None);
        review.key(Input::Byte(b'd'));
        assert_eq!(review.take(), Some("deny"));
        assert_eq!(review.take(), None);
    }
}
