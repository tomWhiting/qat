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

// A result larger than this names the file that holds it. The client reads
// the bytes from there, by position, and none are sent or cut here.
const INLINE: u64 = 16 * 1024;

// A Shell receipt is bounded by construction: a head, a tail and a note.
const RECEIPT: usize = 8 * LIMIT;

pub(super) fn finish(id: &str, failed: bool, output: &str) -> Result<()> {
    if !valid(id) {
        return Ok(());
    }
    writeln!(io::stdout().lock(), "{}", finished(id, failed, output))
}

fn finished(id: &str, failed: bool, output: &str) -> String {
    // A successful RPC can carry a failed Shell receipt.
    let receipt = (output.len() <= RECEIPT)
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
        && let (Some(err), Some(exit)) = (item.get("stderr"), item.get("exit"))
        // Each member is bounded by the receipt that holds it.
        && [err, exit].iter().all(|v| v.decode(|_, _| {}).is_ok())
    {
        // Output kept as a file is named, never copied: the whole of it is
        // there for the client, whatever its size.
        if let Some(kept) = item.get("output").and_then(|o| o.get("stdout"))
            && let (Some(file), Some(bytes)) = (kept.get("file"), kept.get("bytes"))
            && path(file)
            && raw(bytes).parse::<u64>().is_ok_and(|n| n > INLINE)
        {
            return format!(
                r#"{{"event":"tool","id":{},"kind":"tool","status":"{status}","notes":[["exit",{}]],"parts":[["stderr",{}]],"file":{},"start":0,"end":{}}}"#,
                quote(id),
                code(exit),
                raw(err),
                raw(file),
                raw(bytes)
            );
        }
        if let Some(text) = item.get("text").filter(|v| v.decode(|_, _| {}).is_ok()) {
            return format!(
                r#"{{"event":"tool","id":{},"kind":"tool","status":"{status}","notes":[["exit",{}]],"parts":[["stderr",{}]],"output":{}}}"#,
                quote(id),
                code(exit),
                raw(err),
                raw(text)
            );
        }
    }
    format!(
        r#"{{"event":"tool","id":{},"kind":"tool","status":"{status}","output":{}}}"#,
        quote(id),
        preview(output)
    )
}

// A client reads the exit note as a bare code, where "0" is success. The
// recorded form stays as the platform words it.
fn code(exit: Value<'_>) -> String {
    let exit = raw(exit);
    exit.strip_prefix("\"exit status: ")
        .map_or_else(|| exit.into(), |code| format!("\"{code}"))
}

// A client accepts an absolute path of at most 1024 bytes with no controls.
fn path(v: Value<'_>) -> bool {
    let (mut len, mut plain, mut rooted) = (0, true, false);
    v.decode(|_, bytes| {
        rooted |= len == 0 && bytes.first() == Some(&b'/');
        len += bytes.len();
        plain &= !bytes.iter().any(u8::is_ascii_control);
    })
    .is_ok()
        && rooted
        && plain
        && len <= 1024
}

// Claude forwards MCP text as a string or an array of content blocks.
pub(super) fn result(id: &str, failed: bool, content: Value<'_>) -> Result<()> {
    // One display prefix with room for a final UTF-8 scalar to detect clipping.
    let mut bytes = vec![0; content.raw().len().min(RECEIPT + 4)];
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

#[cfg(test)]
mod tests {
    use super::finished;

    fn receipt(bytes: usize, text: &str) -> String {
        format!(
            r#"{{"status":"completed","items":[{{"status":"completed","exit":"exit status: 0","text":"{text}","stderr":"","output":{{"ref":"abc","stdout":{{"ref":"abc:stdout","bytes":{bytes},"file":"/h/outputs/abc/stdout"}}}}}}]}}"#
        )
    }

    #[test]
    fn a_large_result_names_its_file_and_a_small_one_carries_its_text() {
        let large = finished("call7", false, &receipt(20_000, "head only"));
        assert!(
            large.contains(r#""file":"/h/outputs/abc/stdout","start":0,"end":20000"#),
            "{large}"
        );
        assert!(
            !large.contains(r#""output""#) && !large.contains("head only"),
            "{large}"
        );
        assert!(large.contains(r#""status":"completed""#) && large.contains(r#"["exit","0"]"#));

        let small = finished("call7", false, &receipt(3, "42\\n"));
        assert!(
            small.contains(r#""output":"42\n""#) && !small.contains(r#""file""#),
            "{small}"
        );

        // A receipt longer than the display budget is still read as a receipt.
        let long = finished("call7", false, &receipt(1 << 30, &"x".repeat(40_000)));
        assert!(
            long.contains(r#""end":1073741824"#) && !long.contains("xxxx"),
            "{long}"
        );

        // Stderr that fills its own allowance does not cost the file.
        let noisy = receipt(20_000, "").replace(
            r#""stderr":"""#,
            &format!(r#""stderr":"{}""#, "e".repeat(32 * 1024)),
        );
        let noisy = finished("call7", false, &noisy);
        assert!(
            noisy.contains(r#""end":20000"#) && noisy.contains("eeee"),
            "{}",
            &noisy[..200]
        );

        // A path a client would refuse is never sent as one.
        for bad in [
            "relative/stdout".into(),
            format!("/{}", "p".repeat(1024)),
            "/a\\nb".into(),
        ] {
            let event = finished(
                "call7",
                false,
                &receipt(20_000, "head").replace("/h/outputs/abc/stdout", &bad),
            );
            assert!(
                !event.contains(r#""start""#) && event.contains("head"),
                "{event}"
            );
        }

        // A failing code and a signal both reach the client as written.
        let two = finished(
            "call7",
            false,
            &receipt(3, "x").replace("exit status: 0", "exit status: 2"),
        );
        assert!(two.contains(r#"["exit","2"]"#), "{two}");
        let killed = finished(
            "call7",
            false,
            &receipt(3, "x").replace("exit status: 0", "signal: 9 (SIGKILL)"),
        );
        assert!(
            killed.contains(r#"["exit","signal: 9 (SIGKILL)"]"#),
            "{killed}"
        );

        // A failed command says so even when its output is in a file.
        let failed = finished(
            "call7",
            false,
            &receipt(20_000, "").replace("completed", "failed"),
        );
        assert!(
            failed.contains(r#""status":"failed""#) && failed.contains(r#""file""#),
            "{failed}"
        );
    }
}
