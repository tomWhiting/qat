//! Display only. The interactive child writes one complete object at a time.
//! No event enters the prompt, tool response, or committed answer.
use crate::{Fields, Result, Value, object, quote, raw};
use std::io::{self, Write};

// One final answer per run. Commentary starts at one.
pub(super) const ANSWER: usize = 0;

pub(super) fn text(event: &str, number: usize, text: Value<'_>) -> Result<()> {
    if text.decode(|_, _| {}).is_err() {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    write!(out, r#"{{"event":"{event}","id":""#)?;
    if number == ANSWER {
        write!(out, "answer")?;
    } else {
        write!(out, "commentary-{number}")?;
    }
    writeln!(out, r#"","kind":"agent","text":{}}}"#, raw(text))
}

// The bridge rejects an invalid ID for the entire connection. Never let
// a tool overwrite a reserved text item in the same run.
fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.chars().any(char::is_control)
        && !matches!(id, "answer" | "prompt-user")
        && !id.starts_with("commentary-")
}

// Roost shows at most 32 KiB per item. Bound the display copy before
// escaping it. The provider still gets the complete receipt.
const LIMIT: usize = 32 * 1024;

fn preview(s: &str) -> String {
    if s.len() <= LIMIT {
        quote(s)
    } else {
        quote(&format!(
            "{}… [clipped]",
            &s[..s.floor_char_boundary(LIMIT)]
        ))
    }
}

pub(super) fn start(id: &str, name: &str, input: Value<'_>) -> Result<()> {
    if !valid(id) {
        return Ok(());
    }
    let label = input
        .get("description")
        .filter(|s| s.raw().len() <= LIMIT && s.decode(|_, _| {}).is_ok())
        .map_or(r#""""#, raw);
    let command = input
        .get("command")
        .filter(|v| v.raw().len() <= LIMIT && v.decode(|_, _| {}).is_ok());
    let fallback;
    let (part, body) = if let (Some(cmd), None) = (command, input.get("pipe")) {
        ("command", raw(cmd))
    } else {
        fallback = preview(raw(input));
        ("input", fallback.as_str())
    };
    writeln!(
        io::stdout().lock(),
        r#"{{"event":"tool","id":{},"kind":"tool","name":{},"label":{label},"status":"running","parts":[["{part}",{body}]]}}"#,
        quote(id),
        preview(name)
    )
}

// Touchstone writes status before items. Even when a receipt exceeds the
// display budget, a failed command is still a failed command.
fn failed_prefix(prefix: &[u8]) -> bool {
    use lodestone_json::{Field, FieldScanner};
    let mut status = false;
    let mut failed = false;
    let _ = FieldScanner::default().feed(prefix, |field, bytes, last| match field {
        Field::Name => status = last && bytes == b"status",
        Field::Text => failed |= status && last && matches!(bytes, b"failed" | b"incomplete"),
    });
    failed
}

pub(super) fn finish(id: &str, failed: bool, output: &str) -> Result<()> {
    if !valid(id) {
        return Ok(());
    }
    // A successful RPC can carry a failed Shell receipt.
    let receipt = (output.len() <= LIMIT)
        .then(|| object(output).ok())
        .flatten();
    let failed = failed
        || receipt.map_or_else(
            || failed_prefix(&output.as_bytes()[..output.len().min(LIMIT)]),
            |v| {
                v.get("status")
                    .is_some_and(|s| s.equals_str("failed") || s.equals_str("incomplete"))
            },
        );
    let status = if failed { "failed" } else { "completed" };
    // An ordinary Shell receipt encloses the command's real output. Leave
    // filtered, compound and other structured results in their original form.
    if let Some(items) = receipt.and_then(|r| r.get("items"))
        && let mut parts = items.children()
        && let Some(item) = parts.next().map(|p| p.value)
        && parts.next().is_none()
        && let (Some(text), Some(err), Some(exit)) =
            (item.get("text"), item.get("stderr"), item.get("exit"))
        && [text, err, exit]
            .iter()
            .all(|v| v.raw().len() <= LIMIT && v.decode(|_, _| {}).is_ok())
    {
        return writeln!(
            io::stdout().lock(),
            r#"{{"event":"tool","id":{},"kind":"tool","status":"{status}","notes":[["exit",{}]],"parts":[["stderr",{}]],"output":{}}}"#,
            quote(id),
            raw(exit),
            raw(err),
            raw(text)
        );
    }
    writeln!(
        io::stdout().lock(),
        r#"{{"event":"tool","id":{},"kind":"tool","status":"{status}","output":{}}}"#,
        quote(id),
        preview(output)
    )
}

// Claude forwards MCP text as a string or an array of content blocks.
pub(super) fn result(id: &str, failed: bool, content: Value<'_>) -> Result<()> {
    // One display prefix with room for a final UTF-8 scalar to detect clipping.
    let mut bytes = vec![0; content.raw().len().min(LIMIT + 4)];
    let mut size = 0;
    let mut append = |v: Value<'_>| {
        let s = v.raw();
        if s[0] == b'"' {
            let (n, _) =
                lodestone_json::decode_prefix(&s[1..s.len() - 1], false, &mut bytes[size..]);
            size += n;
        }
    };
    if content.raw()[0] == b'[' {
        for block in content.children() {
            if let Some(text) = block.value.get("text") {
                append(text);
            }
        }
    } else {
        append(content);
    }
    finish(
        id,
        failed,
        str::from_utf8(&bytes[..size]).expect("decoded text"),
    )
}
