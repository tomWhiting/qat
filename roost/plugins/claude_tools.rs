//! Tool calls and their results as events keyed by Claude's own call ID.
//!
//! The arguments of Claude's own tools are read by what Claude defines them
//! to mean. Any other tool, every MCP tool included, has its arguments
//! listed by name and nothing inferred from what a member happens to be
//! called. The arguments as sent, the result as returned and whatever else
//! Claude said about it each ride along in their own section for inspection.
use super::{DISPLAY, Json, Value, check_id, decode, quote, tool_text};
use roost_plugins::json::{fields, outline};
use std::fmt::Write as _;

const PART: usize = 8 * 1024;
const RAW: usize = 4 * 1024;
/// One value in the outline of a structured result.
const EACH: usize = 256;
const CLIPPED: &str = "\n… [clipped]";

#[derive(Clone, Copy)]
enum Role {
    Label,
    Command,
    Path,
    Old,
    New,
    First,
    Count,
}

/// What Claude's own tools mean by their arguments.
const KNOWN: &[(&str, &[(&str, Role)])] = &[
    (
        "Bash",
        &[("description", Role::Label), ("command", Role::Command)],
    ),
    (
        "Read",
        &[
            ("file_path", Role::Path),
            ("offset", Role::First),
            ("limit", Role::Count),
        ],
    ),
    (
        "Edit",
        &[
            ("file_path", Role::Path),
            ("old_string", Role::Old),
            ("new_string", Role::New),
        ],
    ),
    (
        "Write",
        &[("file_path", Role::Path), ("content", Role::New)],
    ),
    (
        "NotebookEdit",
        &[("notebook_path", Role::Path), ("new_source", Role::New)],
    ),
    ("Task", &[("description", Role::Label)]),
    ("Agent", &[("description", Role::Label)]),
];

/// Calls to MCP tools still waiting for a result. An MCP tool answers with
/// data, so a result that is one JSON value is listed by name. What a
/// command or a file printed is never reinterpreted.
#[derive(Default)]
#[expect(clippy::disallowed_types, reason = "at most 64 call IDs of 100 bytes")]
pub(super) struct Data(Vec<String>);

impl Data {
    fn expect(&mut self, id: &str) {
        if !self.0.iter().any(|known| known == id) {
            if self.0.len() == 64 {
                self.0.remove(0);
            }
            self.0.push(id.into());
        }
    }
    fn take(&mut self, id: &str) -> bool {
        let at = self.0.iter().position(|known| known == id);
        at.map(|at| self.0.remove(at)).is_some()
    }
}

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
pub(super) fn call(block: Value<'_>, data: &mut Data) -> Option<String> {
    let id = block.text("id");
    check_id(&id).ok()?;
    let native = block.text("name");
    // Claude names an MCP tool `mcp__server__tool`.
    let name = match native
        .strip_prefix("mcp__")
        .and_then(|n| n.split_once("__"))
    {
        Some((server, tool)) => {
            data.expect(&id);
            format!("{server} / {tool}")
        }
        None => native.clone(),
    };
    let roles = KNOWN
        .iter()
        .find(|(tool, _)| *tool == native)
        .map_or(&[][..], |(_, roles)| *roles);
    let input = block
        .get("input")
        .filter(|v| v.raw().starts_with(b"{") && v.children().next().is_some());
    let (mut label, mut command, mut path) = (String::new(), String::new(), String::new());
    let (mut old, mut new) = (None, None);
    let (mut first, mut count) = (None, None);
    let mut shown: Vec<&str> = Vec::new();
    for member in input.into_iter().flat_map(|v| v.children()) {
        let key = member.key.map(decode).unwrap_or_default();
        let Some(&(known, role)) = roles.iter().find(|(name, _)| *name == key) else {
            continue;
        };
        let value = member.value;
        let number = || std::str::from_utf8(value.raw()).ok()?.parse::<u64>().ok();
        match role {
            Role::First => first = number(),
            Role::Count => count = number(),
            _ if !string(value) => {}
            Role::Label => label = decode(value),
            Role::Command => command = clip(decode(value), PART),
            Role::Path => path = clip(decode(value), 1024),
            Role::Old => old = Some(value),
            Role::New => new = Some(value),
        }
        if string(value) {
            shown.push(known);
        }
    }
    let mut diff = String::new();
    marked(&mut diff, '-', &old.map(decode).unwrap_or_default());
    marked(&mut diff, '+', &new.map(decode).unwrap_or_default());
    let diff = clip(diff, PART);
    // A range read from a file is easier to follow beside its path.
    if label.is_empty() && !path.is_empty() && (first.is_some() || count.is_some()) {
        let from = first.unwrap_or(1).max(1);
        label = match count {
            Some(n) if n > 0 => format!("{path} · lines {from}–{}", from + n - 1),
            _ => format!("{path} · from line {from}"),
        };
        shown.extend(
            roles
                .iter()
                .filter(|(_, role)| matches!(role, Role::First | Role::Count))
                .map(|(name, _)| *name),
        );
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
    let mut out = members(
        &id,
        Some(&name),
        status,
        &[
            ("command", command),
            ("path", path),
            ("diff", diff),
            ("fields", rest),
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
    data: &mut Data,
) -> Result<Option<String>, &'static str> {
    let id = block.text("tool_use_id");
    check_id(&id)?;
    let mut text = tool_text(block.get("content"))?;
    let failed = block.get("is_error").is_some_and(|v| v.raw() == b"true");
    // Claude's edit tools report where a change landed beside the file it
    // changed. Show that in place of the proposal, which had no line numbers.
    let mut diff = String::new();
    let applied = detail
        .filter(|d| d.get("filePath").is_some_and(string))
        .and_then(|d| d.get("structuredPatch"))
        .filter(|p| p.raw().starts_with(b"["));
    for hunk in applied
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
    // Everything else Claude said about the result, for inspection. A long
    // value such as the file before an edit is stated by its size.
    let mut beside = String::new();
    // The text as returned, when it is shown as named values instead.
    let mut original = String::new();
    let mut shape = "";
    if let Some(detail) = detail {
        let skip: &[&str] = if applied.is_some() {
            &["structuredPatch"]
        } else {
            &[]
        };
        outline(&mut beside, detail, skip, RAW, EACH);
    }
    if data.take(&id) {
        let mut listed = String::new();
        if let Ok(value) = Value::parse(text.as_bytes())
            && matches!(value.raw().first(), Some(b'{' | b'['))
        {
            fields(&mut listed, value, &[], DISPLAY);
        }
        if !listed.is_empty() {
            original = clip(std::mem::replace(&mut text, listed), RAW);
            shape = r#","notes":[["result","fields"]]"#;
        }
    }
    let mut out = members(
        &id,
        None,
        if failed { "failed" } else { "completed" },
        &[
            ("diff", clip(diff, PART)),
            ("raw-result", original),
            ("raw-detail", beside),
        ],
    );
    out.push_str(shape);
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

    fn called(raw: &str, data: &mut Data) -> String {
        event(&call(value(raw), data).unwrap())
    }

    #[test]
    fn claude_tools_are_read_by_their_meaning_and_others_only_by_name() {
        let mut data = Data::default();
        let line = called(
            r#"{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"git diff --stat | tail -5","description":"Summarise size of uncommitted changes","timeout":5000}}"#,
            &mut data,
        );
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

        // The same member names in a tool Claude does not define mean
        // nothing in particular. An MCP tool taking a path and content is
        // not an edit, and its description is not a label for the call.
        for (id, name, shown) in [
            ("t2", "mcp__notes__save", "notes / save"),
            ("t3", "Mystery", "Mystery"),
        ] {
            let raw = format!(
                r#"{{"type":"tool_use","id":"{id}","name":"{name}","input":{{"description":"A note","path":"a b.rs","content":"x\n  y ","old_string":"x","command":"rm"}}}}"#
            );
            let line = called(&raw, &mut data);
            let v = value(&line);
            assert_eq!(
                (v.text("name"), v.text("status"), v.get("label").is_none()),
                (shown.into(), "running".into(), true)
            );
            let p = parts(&line);
            assert_eq!(
                p[0],
                (
                    "fields".into(),
                    "description: A note\npath: a b.rs\ncontent:\n  x\n    y \nold_string: x\ncommand: rm"
                        .into()
                )
            );
            assert!(p[1].0 == "raw" && p.len() == 2);
        }

        let read = called(
            r#"{"type":"tool_use","id":"t4","name":"Read","input":{"file_path":"/a/b.rs","offset":100,"limit":50}}"#,
            &mut data,
        );
        assert_eq!(value(&read).text("label"), "/a/b.rs · lines 100–149");
        assert_eq!(parts(&read)[0], ("path".into(), "/a/b.rs".into()));
        assert_eq!(parts(&read)[1].0, "raw");

        let edit = called(
            r#"{"type":"tool_use","id":"t5","name":"Edit","input":{"file_path":"a b.rs","old_string":"x\n  y ","new_string":"","replace_all":true}}"#,
            &mut data,
        );
        assert_eq!(value(&edit).text("status"), "proposed");
        let p = parts(&edit);
        assert_eq!(p[0], ("path".into(), "a b.rs".into()));
        assert_eq!(p[1], ("diff".into(), "-x\n-  y \n".into()));
        assert_eq!(p[2], ("fields".into(), "replace_all: true".into()));

        // Named at the start of its stream, before any argument.
        let early = called(
            r#"{"type":"tool_use","id":"t6","name":"Grep","input":{}}"#,
            &mut data,
        );
        assert!(parts(&early).is_empty() && value(&early).text("status") == "running");
        assert!(
            call(
                value(r#"{"type":"tool_use","id":"","name":"Grep"}"#),
                &mut data
            )
            .is_none()
        );
    }

    fn answered(row: &str, data: &mut Data) -> String {
        let row = value(row);
        let content = row.get("message").unwrap().get("content").unwrap();
        let block = content.children().next().unwrap().value;
        event(&result(block, detail(row, content), data).unwrap().unwrap())
    }

    #[test]
    fn results_keep_their_call_and_what_claude_said_beside_the_text() {
        let mut data = Data::default();
        let ok = answered(
            r#"{"message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"a"},{"type":"image"}]}]}}"#,
            &mut data,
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

        // An applied edit: the patch is shown, the rest is kept for
        // inspection with the file's earlier text stated by size.
        let before = "x".repeat(1000);
        let failed = answered(
            &format!(
                r#"{{"tool_use_result":{{"filePath":"/a.rs","originalFile":"{before}","userModified":false,"structuredPatch":[{{"oldStart":3,"oldLines":1,"newStart":3,"newLines":2,"lines":["-old"," same","+new"]}}]}},"message":{{"content":[{{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"no"}}]}}}}"#
            ),
            &mut data,
        );
        assert_eq!(value(&failed).text("status"), "failed");
        let p = parts(&failed);
        assert_eq!(
            p[0],
            ("diff".into(), "@@ -3,1 +3,2 @@\n-old\n same\n+new\n".into())
        );
        assert_eq!(p[1].0, "raw-detail");
        assert_eq!(
            p[1].1,
            format!(
                "filePath: /a.rs\noriginalFile: {}… (1000 bytes)\nuserModified: false",
                "x".repeat(EACH)
            )
        );
        // What a command reported about itself survives beside its output.
        let ran = answered(
            r#"{"tool_use_result":{"stdout":"{\"a\":1}","stderr":"","interrupted":true},"message":{"content":[{"type":"tool_result","tool_use_id":"t3","content":"{\"a\":1}"}]}}"#,
            &mut data,
        );
        assert_eq!(value(&ran).text("output"), r#"{"a":1}"#);
        assert!(value(&ran).get("notes").is_none());
        assert_eq!(
            parts(&ran),
            [(
                "raw-detail".into(),
                "stdout: {\"a\":1}\nstderr: \ninterrupted: true".into()
            )]
        );
        // A patch that is not Claude's own edit report is not shown as one.
        let other = answered(
            r#"{"tool_use_result":{"structuredPatch":[{"oldStart":1,"lines":["+x"]}]},"message":{"content":[{"type":"tool_result","tool_use_id":"t4","content":"ok"}]}}"#,
            &mut data,
        );
        assert_eq!(parts(&other).len(), 1);
        assert_eq!(parts(&other)[0].0, "raw-detail");
        // A structured result shared by two answers belongs to neither.
        let two = value(
            r#"{"tool_use_result":{"structuredPatch":[]},"message":{"content":[{"type":"tool_result","tool_use_id":"a"},{"type":"tool_result","tool_use_id":"b"}]}}"#,
        );
        assert!(detail(two, two.get("message").unwrap().get("content").unwrap()).is_none());

        let big = "é".repeat(PART);
        let long = format!(
            r#"{{"type":"tool_use","id":"t5","name":"Write","input":{{"file_path":"f","content":"{big}"}}}}"#
        );
        let line = called(&long, &mut data);
        let p = parts(&line);
        assert!(p[1].0 == "diff" && p[1].1.ends_with("… [clipped]") && p[1].1.len() < PART + 32);
        assert!(p[2].0 == "raw" && p[2].1.ends_with("… [clipped]") && p[2].1.len() < RAW + 32);
    }

    #[test]
    fn an_mcp_result_that_is_json_is_listed_and_other_json_is_left_alone() {
        let mut data = Data::default();
        let json = r#"{\"items\":[{\"id\":1,\"title\":\"A\"}],\"total\":1}"#;
        let answer = |id: &str, text: &str| {
            format!(
                r#"{{"message":{{"content":[{{"type":"tool_result","tool_use_id":"{id}","content":[{{"type":"text","text":"{text}"}}]}}]}}}}"#
            )
        };
        called(
            r#"{"type":"tool_use","id":"m1","name":"mcp__tracker__list","input":{"q":"x"}}"#,
            &mut data,
        );
        called(
            r#"{"type":"tool_use","id":"m2","name":"mcp__tracker__list","input":{"q":"y"}}"#,
            &mut data,
        );
        called(
            r#"{"type":"tool_use","id":"b1","name":"Bash","input":{"command":"cat x.json"}}"#,
            &mut data,
        );
        let listed = answered(&answer("m1", json), &mut data);
        let v = value(&listed);
        assert_eq!(
            v.text("output"),
            "items[0].id: 1\nitems[0].title: A\ntotal: 1"
        );
        assert!(listed.contains(r#""notes":[["result","fields"]]"#));
        assert_eq!(
            parts(&listed),
            [(
                "raw-result".into(),
                r#"{"items":[{"id":1,"title":"A"}],"total":1}"#.into()
            )]
        );
        // What Claude said beside the text is kept as well as the text, each within its own
        // allowance and each saying where it was cut.
        called(
            r#"{"type":"tool_use","id":"m3","name":"mcp__tracker__list","input":{}}"#,
            &mut data,
        );
        let long = format!(r#"{{\"items\":[\"{}\"]}}"#, "z".repeat(5000));
        let row = answer("m3", &long).replacen(
            r#"{"message""#,
            r#"{"tool_use_result":{"server":"tracker","durationMs":12,"pages":{"next":"p2"}},"message""#,
            1,
        );
        let both = parts(&answered(&row, &mut data));
        assert_eq!(both.len(), 2, "{both:?}");
        assert_eq!(both[0].0, "raw-result");
        assert!(both[0].1.starts_with(r#"{"items":["zzz"#) && both[0].1.ends_with("\n… [clipped]"));
        assert_eq!(both[0].1.len(), RAW + CLIPPED.len());
        assert_eq!(
            both[1],
            (
                "raw-detail".into(),
                "server: tracker\ndurationMs: 12\npages.next: p2".into()
            )
        );
        // The same text printed by a command is the command's output.
        for (id, text) in [("b1", json), ("m2", "3 items, none open"), ("m1", json)] {
            let plain = answered(&answer(id, text), &mut data);
            assert_eq!(value(&plain).text("output"), text.replace('\\', ""), "{id}");
            assert!(value(&plain).get("notes").is_none() && parts(&plain).is_empty());
        }
    }
}
