//! Plain text is data. Only the explicit `agent` verb commissions work.
use crate::{Fields, History, Result, bad, call, object, quote, records};
use std::fmt::Write as _;
use std::io::{self, Read, Write};

const LIMIT: usize = 1024 * 1024;

fn checked(text: String) -> Result<String> {
    if text.len() > LIMIT || text.trim().is_empty() || text.contains('\0') {
        return Err(bad(
            "expected nonblank UTF-8 text without NUL, at most 1 MiB",
        ));
    }
    Ok(text)
}

fn stdin() -> Result<String> {
    let mut text = String::new();
    io::stdin()
        .take(LIMIT as u64 + 1)
        .read_to_string(&mut text)?;
    checked(text)
}

fn pinned(h: &History, id: &str) -> Result<String> {
    let event = h.description(id)?;
    let source =
        History::document(id, &event)?.ok_or_else(|| bad("expected a Markdown reference"))?;
    h.read(&source)
}

pub fn instructions(h: &History, id: &str) -> Result<String> {
    checked(pinned(h, id)?)
}

// Like Keep, but return the passage itself rather than a one-member group.
// Offsets are relative to the input; a second cut cannot widen the first.
fn passage(h: &History, id: &str, span: &str) -> Result<String> {
    let event = h.description(id)?;
    let src = History::document(id, &event)?.ok_or_else(|| bad("expected Markdown"))?;
    let bytes = crate::references::range(span)?;
    if span.contains('+') || h.read(&src)?.get(bytes.clone()).is_none() {
        return Err(bad("expected a UTF-8 range within the selected text"));
    }
    let base = src.bytes.map_or(0, |r| r.start);
    records::save(
        h,
        &format!(
            "Passage: {}:{}:{}..{}",
            src.revision,
            src.path,
            base + bytes.start,
            base + bytes.end
        ),
    )
}

fn text(h: &History, id: &str) -> Result<String> {
    if id != "-" {
        io::stdout().lock().write_all(pinned(h, id)?.as_bytes())?;
        return Ok(String::new());
    }
    let body = stdin()?;
    // Notes are available via Follow but do not become user messages in inference.
    let _guard = records::lock(h)?;
    let pin = h.observed(
        h.branch(),
        &h.tip(h.branch())?,
        &touchstone_history::stamp(0)?,
        &body,
        "Role: note\n",
    )?;
    Ok(pin.revision)
}

pub fn run(h: &History, verb: &str, mut args: impl Iterator<Item = String>) -> Result<String> {
    if matches!(verb, "find-comments" | "older-comments") {
        let older = verb == "older-comments";
        let argument = match (older, args.next(), args.next(), args.next()) {
            (false, Some(text), None, None) => text,
            (true, Some(id), Some(text), None) if !id.contains(char::is_whitespace) => {
                format!("{id} {text}")
            }
            _ => {
                return Err(bad(
                    "usage: longhand find-comments TEXT | older-comments ID TEXT",
                ));
            }
        };
        drop(records::lock(h)?);
        let mut page = crate::references::find_comments(h, &argument, older)?;
        // main supplies the final line ending.
        page.pop();
        return Ok(page);
    }
    if verb == "answer" {
        drop(records::lock(h)?);
        return crate::answers::run(h, args);
    }
    if verb == "ps" {
        return match args.next().as_deref() {
            None => show(h, "agents"),
            Some("--brief") if args.next().is_none() => {
                drop(records::lock(h)?);
                crate::jobs::brief(h)
            }
            _ => Err(bad("usage: longhand ps [--brief]")),
        };
    }
    let head = args
        .next()
        .ok_or_else(|| bad("expected a reference or - for text input"))?;
    if verb == "passage" {
        let (Some(span), None) = (args.next(), args.next()) else {
            return Err(bad("usage: longhand passage REF START..END"));
        };
        return passage(h, &head, &span);
    }
    if verb == "agent" {
        return agent(h, std::iter::once(head).chain(args));
    }
    if args.next().is_some() {
        return Err(bad("unexpected argument"));
    }
    if verb == "text" {
        text(h, &head)
    } else {
        show(h, &head)
    }
}

fn show(h: &History, id: &str) -> Result<String> {
    drop(records::lock(h)?);
    let args = format!(r#"{{"description":"Read reference","ref":{}}}"#, quote(id));
    call(h, "follow", object(&args)?, &[], "")
}

fn agent(h: &History, mut args: impl Iterator<Item = String>) -> Result<String> {
    const OPTIONS: [&str; 5] = [
        "--anchor",
        "--profile",
        "--provider",
        "--model",
        "--instructions",
    ];
    let mut seen = [false; OPTIONS.len()];
    let mut fields = String::new();
    let mut origin = String::new();
    let mut description = None;
    let missing = || bad("use agent [options] - | --from REF | -- TEXT");
    let task = loop {
        let flag = args.next().ok_or_else(missing)?;
        if flag == "-" {
            if args.next().is_some() {
                return Err(missing());
            }
            break stdin()?;
        }
        let value = args.next().ok_or_else(missing)?;
        match flag.as_str() {
            "--" => break checked(value)?,
            "--from" => {
                let text = checked(pinned(h, &value)?)?;
                origin = format!("Source: {value}\n");
                break text;
            }
            "--description" if description.is_none() => description = Some(value),
            _ => {
                let index = OPTIONS
                    .iter()
                    .position(|&opt| opt == flag)
                    .ok_or_else(missing)?;
                // Reject duplicates before reading a possibly one-shot prompt from stdin.
                if seen[index] {
                    return Err(bad("repeated field"));
                }
                seen[index] = true;
                let _ = write!(fields, ",\"{}\":{}", &flag[2..], quote(&value));
            }
        }
    };
    if args.next().is_some() {
        return Err(missing());
    }
    let title = description.as_deref().unwrap_or("Delegate from CLI");
    let input = format!(
        r#"{{"description":{},"prompt":{}{fields}}}"#,
        quote(title),
        quote(&task)
    );
    drop(records::lock(h)?);
    let receipt = call(h, "agent", object(&input)?, &[], &origin)?;
    object(&receipt)?.need("ref")
}
