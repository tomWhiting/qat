//! Tool calls and their results as events keyed by Claude's own call ID.
//!
//! Arguments are read by name, not by tool. A `command`, a file path or an
//! old and new string means the same in a built-in tool, an MCP tool or one
//! released later. Every other argument is listed by name, so nothing a
//! call carried is dropped. The original arguments ride along for inspection.
use super::{DISPLAY, Json, Value, check_id, decode, quote, tool_text};
use roost_plugins::json::fields;
use std::fmt::Write as _;

const PART: usize = 8 * 1024;
const RAW: usize = 4 * 1024;
const CLIPPED: &str = "\n… [clipped]";

#[expect(clippy::disallowed_types, reason = "one bounded section")]
fn clip(mut text: String, max: usize) -> String {
    if text.len() > max {
        text.truncate(text.floor_char_boundary(max));
        text.push_str(CLIPPED);
    }
    text
}

/// Mark every line, keeping blank lines and trailing spaces as they are.
#[expect(clippy::disallowed_types, reason = "one bounded section")]
fn marked(out: &mut String, sign: char, text: &str) {
    if text.is_empty() {
        return;
    }
    for line in text.split('\n') {
        if out.len() > PART {
            return;
        }
        out.push(sign);
        out.push_str(line);
        out.push('\n');
    }
}

fn string(value: Value<'_>) -> bool {
    value.raw().first() == Some(&b'"')
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one call's sections within the display budget"
)]
fn members(id: &str, name: Option<&str>, status: &str, parts: &[(&str, String)]) -> String {
    let mut out = format!(r#""id":{},"kind":"tool""#, quote(id));
    if let Some(name) = name {
        let _ = write!(out, r#","name":{}"#, quote(name));
    }
    let _ = write!(out, r#","status":"{status}","parts":["#);
    let mut separator = "";
    for (kind, text) in parts.iter().filter(|(_, text)| !text.is_empty()) {
        let _ = write!(out, r#"{separator}["{kind}",{}]"#, quote(text));
        separator = ",";
    }
    out.push(']');
    out
}

/// The members of a `tool` event for one `tool_use` block. A block seen at
/// the start of its stream has a name and no arguments yet.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one call's sections within the display budget"
)]
pub(super) fn call(block: Value<'_>) -> Option<String> {
    let id = block.text("id");
    check_id(&id).ok()?;
    let native = block.text("name");
    // An MCP tool is named `mcp__server__tool`.
    let name = match native
        .strip_prefix("mcp__")
        .and_then(|n| n.split_once("__"))
    {
        Some((server, tool)) => format!("{server} / {tool}"),
        None => native,
    };
    let input = block
        .get("input")
        .filter(|v| v.raw().starts_with(b"{") && v.children().next().is_some());
    let mut label = String::new();
    let (mut command, mut path, mut diff) = (String::new(), String::new(), String::new());
    let (mut old, mut new, mut content) = (None, None, None);
    let (mut offset, mut limit) = (None, None);
    let mut lead = false;
    let mut shown: Vec<&str> = Vec::new();
    for member in input.into_iter().flat_map(|v| v.children()) {
        let key = member.key.map(decode).unwrap_or_default();
        let value = member.value;
        let text = string(value);
        let number = || std::str::from_utf8(value.raw()).ok()?.parse::<u64>().ok();
        match key.as_str() {
            "description" if text && label.is_empty() => {
                label = decode(value);
                shown.push("description");
            }
            "command" if text && command.is_empty() => {
                command = clip(decode(value), PART);
                shown.push("command");
            }
            "file_path" | "notebook_path" | "path" if text && path.is_empty() => {
                path = clip(decode(value), 1024);
                shown.push(match key.as_str() {
                    "file_path" => "file_path",
                    "notebook_path" => "notebook_path",
                    _ => "path",
                });
            }
            "old_string" if text => old = Some(value),
            "new_string" if text => new = Some(value),
            "content" if text => content = Some(value),
            "offset" => offset = number(),
            "limit" => limit = number(),
            _ => lead |= path.is_empty(),
        }
    }
    if old.is_some() || new.is_some() {
        marked(&mut diff, '-', &old.map(decode).unwrap_or_default());
        marked(&mut diff, '+', &new.map(decode).unwrap_or_default());
        shown.extend(["old_string", "new_string"]);
    } else if let Some(content) = content.filter(|_| !path.is_empty()) {
        marked(&mut diff, '+', &decode(content));
        shown.push("content");
    }
    let diff = clip(diff, PART);
    // A range read from a file is easier to follow beside its path.
    if label.is_empty() && !path.is_empty() && (offset.is_some() || limit.is_some()) {
        let first = offset.unwrap_or(1).max(1);
        label = match limit {
            Some(n) if n > 0 => format!("{path} · lines {first}–{}", first + n - 1),
            _ => format!("{path} · from line {first}"),
        };
        shown.extend(["offset", "limit"]);
    }
    let mut rest = String::new();
    let mut raw = String::new();
    if let Some(input) = input {
        fields(&mut rest, input, &shown, RAW);
        raw = clip(String::from_utf8_lossy(input.raw()).into_owned(), RAW);
    }
    let status = if diff.is_empty() {
        "running"
    } else {
        "proposed"
    };
    let (before, after) = if lead {
        (rest, String::new())
    } else {
        (String::new(), rest)
    };
    let mut out = members(
        &id,
        Some(&name),
        status,
        &[
            ("command", command),
            ("fields", before),
            ("path", path),
            ("diff", diff),
            ("fields", after),
            ("raw", raw),
        ],
    );
    if !label.is_empty() {
        let _ = write!(out, r#","label":{}"#, quote(&clip(label, 512)));
    }
    Some(out)
}

/// The members of a `tool` event for one `tool_result` block. `detail` is
/// the structured result Claude sends beside the text, when it belongs to
/// this block alone.
#[expect(
    clippy::disallowed_types,
    reason = "one result within the display budget"
)]
pub(super) fn result(
    block: Value<'_>,
    detail: Option<Value<'_>>,
) -> Result<Option<String>, &'static str> {
    let id = block.text("tool_use_id");
    check_id(&id)?;
    let text = tool_text(block.get("content"))?;
    let failed = block.get("is_error").is_some_and(|v| v.raw() == b"true");
    // An applied edit reports where it landed. Show that in place of the
    // proposal, which had no line numbers.
    let mut diff = String::new();
    for hunk in detail
        .and_then(|d| d.get("structuredPatch"))
        .filter(|p| p.raw().starts_with(b"["))
        .into_iter()
        .flat_map(|p| p.children())
        .map(|c| c.value)
    {
        if diff.len() > PART {
            break;
        }
        let n = |key| hunk.get(key).map(|v| v.raw_id()).unwrap_or_default();
        let _ = writeln!(
            diff,
            "@@ -{},{} +{},{} @@",
            n("oldStart"),
            n("oldLines"),
            n("newStart"),
            n("newLines")
        );
        for line in hunk
            .get("lines")
            .into_iter()
            .flat_map(|l| l.children())
            .filter(|c| string(c.value))
        {
            diff.push_str(&decode(line.value));
            diff.push('\n');
        }
    }
    let mut out = members(
        &id,
        None,
        if failed { "failed" } else { "completed" },
        &[("diff", clip(diff, PART))],
    );
    let _ = write!(
        out,
        r#","output":{}"#,
        quote(&text[..text.floor_char_boundary(text.len().min(DISPLAY))])
    );
    Ok(Some(out))
}

/// The structured result of a message, when the message answers one call.
pub(super) fn detail<'a>(row: Value<'a>, parts: Value<'a>) -> Option<Value<'a>> {
    let mut results = parts.children().filter(|c| {
        c.value
            .get("type")
            .is_some_and(|t| t.equals_str("tool_result"))
    });
    results.next()?;
    if results.next().is_some() {
        return None;
    }
    row.get("tool_use_result")
        .filter(|v| v.raw().starts_with(b"{"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(raw: &str) -> Value<'_> {
        Value::parse(raw.as_bytes()).unwrap()
    }
    #[expect(clippy::disallowed_types, reason = "one small parsed fixture")]
    fn event(members: &str) -> String {
        let mut line = String::from("{");
        line.push_str(members);
        line.push('}');
        value(&line);
        line
    }
    #[expect(clippy::disallowed_types, reason = "sections of one small fixture")]
    fn parts(line: &str) -> Vec<(String, String)> {
        value(line)
            .get("parts")
            .unwrap()
            .children()
            .map(|p| {
                let mut pair = p.value.children().map(|c| decode(c.value));
                (pair.next().unwrap(), pair.next().unwrap())
            })
            .collect()
    }

    #[test]
    fn arguments_are_read_by_name_and_none_is_dropped() {
        let line = event(&call(value(
            r#"{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"git diff --stat | tail -5","description":"Summarise size of uncommitted changes","timeout":5000}}"#,
        )).unwrap());
        let v = value(&line);
        assert_eq!(
            (
                v.text("id"),
                v.text("name"),
                v.text("label"),
                v.text("status")
            ),
            (
                "t1".into(),
                "Bash".into(),
                "Summarise size of uncommitted changes".into(),
                "running".into()
            )
        );
        let p = parts(&line);
        assert_eq!(p[0], ("command".into(), "git diff --stat | tail -5".into()));
        assert_eq!(p[1], ("fields".into(), "timeout: 5000".into()));
        assert!(p[2].0 == "raw" && p[2].1.starts_with(r#"{"command":"#));

        // The same names mean the same in a tool this adapter never heard of.
        let line = event(&call(value(
            r#"{"type":"tool_use","id":"t2","name":"mcp__files__patch","input":{"mode":{"dry":true},"path":"a b.rs","old_string":"x\n  y ","new_string":""}}"#,
        )).unwrap());
        let v = value(&line);
        assert_eq!(
            (v.text("name"), v.text("status"), v.get("label").is_none()),
            ("files / patch".into(), "proposed".into(), true)
        );
        let p = parts(&line);
        assert_eq!(p[0], ("fields".into(), "mode.dry: true".into()));
        assert_eq!(p[1], ("path".into(), "a b.rs".into()));
        assert_eq!(p[2], ("diff".into(), "-x\n-  y \n".into()));
        assert_eq!(p[3].0, "raw");

        let read = event(&call(value(
            r#"{"type":"tool_use","id":"t3","name":"Read","input":{"file_path":"/a/b.rs","offset":100,"limit":50}}"#,
        )).unwrap());
        assert_eq!(value(&read).text("label"), "/a/b.rs · lines 100–149");
        assert_eq!(parts(&read)[0], ("path".into(), "/a/b.rs".into()));

        // Named at the start of its stream, before any argument.
        let early = event(
            &call(value(
                r#"{"type":"tool_use","id":"t4","name":"Grep","input":{}}"#,
            ))
            .unwrap(),
        );
        assert!(parts(&early).is_empty() && value(&early).text("status") == "running");
        assert!(call(value(r#"{"type":"tool_use","id":"","name":"Grep"}"#)).is_none());
    }

    #[test]
    fn results_keep_their_call_and_state_failure_and_limits() {
        let ok = event(
            &result(
                value(r#"{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"a"},{"type":"image"}]}"#),
                None,
            )
            .unwrap()
            .unwrap(),
        );
        let v = value(&ok);
        assert_eq!(
            (v.text("id"), v.text("status"), v.text("output")),
            (
                "t1".into(),
                "completed".into(),
                "a\n[non-text content]".into()
            )
        );
        assert!(v.get("name").is_none() && parts(&ok).is_empty());

        let row = value(
            r#"{"tool_use_result":{"structuredPatch":[{"oldStart":3,"oldLines":1,"newStart":3,"newLines":2,"lines":["-old"," same","+new"]}]},"message":{"content":[{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"no"}]}}"#,
        );
        let content = row.get("message").unwrap().get("content").unwrap();
        let block = content.children().next().unwrap().value;
        let failed = event(&result(block, detail(row, content)).unwrap().unwrap());
        assert_eq!(value(&failed).text("status"), "failed");
        assert_eq!(
            parts(&failed),
            [("diff".into(), "@@ -3,1 +3,2 @@\n-old\n same\n+new\n".into())]
        );
        // A structured result shared by two answers belongs to neither.
        let two = value(
            r#"{"tool_use_result":{"structuredPatch":[]},"message":{"content":[{"type":"tool_result","tool_use_id":"a"},{"type":"tool_result","tool_use_id":"b"}]}}"#,
        );
        assert!(detail(two, two.get("message").unwrap().get("content").unwrap()).is_none());

        let big = "é".repeat(PART);
        let long = format!(
            r#"{{"type":"tool_use","id":"t5","name":"Write","input":{{"file_path":"f","content":"{big}"}}}}"#
        );
        let line = event(&call(value(&long)).unwrap());
        let p = parts(&line);
        assert!(p[1].0 == "diff" && p[1].1.ends_with("… [clipped]") && p[1].1.len() < PART + 32);
        assert!(p[2].0 == "raw" && p[2].1.ends_with("… [clipped]") && p[2].1.len() < RAW + 32);
    }
}
