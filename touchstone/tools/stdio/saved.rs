//! Read saved conversations without creating a model session or submitting a turn.
use super::{Fields, History, Result, bad, env, object, quote, records};
use std::{fs, io::Write, path::PathBuf};

fn root() -> Result<PathBuf> {
    touchstone_history::sessions(&touchstone_history::home(|k| env::var_os(k))?)
}

pub(super) fn page(line: &str) -> Result<String> {
    let request = object(line)?;
    let query = request.text("query")?.unwrap_or_default();
    let search = query.to_lowercase();
    let all = request.get("all").map(crate::raw) == Some("true");
    let cursor = request.text("cursor")?.unwrap_or_default();
    let root = root()?;
    let cwd = env::current_dir()?;
    let mut rows = Vec::new();
    for entry in std::fs::read_dir(&root)? {
        let entry = entry?;
        let Ok(id) = entry.file_name().into_string() else {
            continue;
        };
        if id.len() != 16
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
            || !entry.file_type()?.is_dir()
        {
            continue;
        }
        if let Some((at, title)) = History::summary(&root, &id, &cwd)?
            && (id.contains(&search) || title.to_lowercase().contains(&search))
        {
            rows.push((at, id, title));
        }
    }
    rows.sort_unstable_by(|a, b| b.cmp(a));
    let offset = if cursor.is_empty() {
        0
    } else {
        rows.iter()
            .position(|(_, id, _)| id == &cursor)
            .ok_or_else(|| bad("Session list changed · refresh"))?
            + 1
    };
    // One Roost page. The last ID continues the query.
    let page = &rows[offset..];
    let next = if page.len() > 30 { &page[29].1 } else { "" };
    let dir = quote(&cwd.to_string_lossy());
    let items = page
        .iter()
        .take(30)
        .map(|(at, id, title)| {
            format!(
                r#"{{"id":"{id}","preview":{},"cwd":{dir},"updated":{at},"source":"touchstone"}}"#,
                quote(title)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!(
        r#"{{"provider":"touchstone","all":{all},"query":{},"next":{},"rows":[{items}]}}"#,
        quote(&query),
        quote(next)
    ))
}

fn original(key: &str) -> Option<(String, String)> {
    fn decode(s: &str) -> Option<String> {
        if !s.is_ascii() || !s.len().is_multiple_of(2) {
            return None;
        }
        let bytes = (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
            .collect::<Option<Vec<_>>>()?;
        String::from_utf8(bytes).ok()
    }
    let (turn, item) = key.strip_prefix("complete-")?.split_once('-')?;
    Some((decode(turn)?, decode(item)?))
}

// Roost can page a file by position. A working Markdown file may have
// changed since the message, so only lend it a copy of the committed bytes.
fn content(h: &History, revision: &str, text: &str) -> Result<String> {
    if text.len() <= 16 * 1024 {
        return Ok(format!(r#""text":{}"#, quote(text)));
    }
    let path = h.git_dir().join(format!("ts-read-{revision}"));
    let name = path
        .to_str()
        .filter(|s| s.len() <= 1024 && !s.contains(char::is_control))
        .ok_or_else(|| bad("History path cannot be displayed"))?;
    if !path.try_exists()? {
        let pending = path.with_extension(format!("{}.pending", std::process::id()));
        let mut file = fs::File::create_new(&pending)?;
        let result = file
            .write_all(text.as_bytes())
            .and_then(|()| fs::rename(&pending, &path));
        if let Err(error) = result {
            let _ = fs::remove_file(pending);
            return Err(error);
        }
    } else if !path.symlink_metadata()?.is_file() || fs::read(&path)? != text.as_bytes() {
        return Err(bad("Saved message copy changed"));
    }
    Ok(format!(
        r#""file":{},"start":0,"end":{}"#,
        quote(name),
        text.len()
    ))
}

pub(super) fn stream(run: &str, line: &str) -> Result<()> {
    let thread = object(line)?.need("thread")?;
    let h = touchstone_history::resume(&root()?, &thread, &env::current_dir()?)?;
    h.context(|pins, batch| {
        let mut model = None;
        for pin in pins.iter().rev() {
            let (at, event) = batch.dated(pin)?;
            let kind = match records::field(&event, "Role: ") {
                Some("note") => continue,
                Some("user") => "you",
                Some("assistant" | "commentary") => "agent",
                _ => "system",
            };
            if let Some(value) = records::field(&event, "Requested-Model: ")
                .or_else(|| records::field(&event, "Resolved-Model: ")) {
                model = Some(crate::json::decode(crate::json::parse(value)?)?);
            }
            let (turn, id) = records::field(&event, "Observation: ").and_then(original)
                .unwrap_or_else(|| (pin.revision.clone(), "message".into()));
            let data = content(&h, &pin.revision, &batch.body(pin)?)?;
            println!(
                r#"{{"event":"item","run":{run},"turn":{},"id":{},"kind":"{kind}","at":{at},{data}}}"#,
                quote(&turn), quote(&id)
            );
        }
        if let Some(model) = model {
            println!(r#"{{"event":"settings","run":{run},"model":{}}}"#, quote(&model));
        }
        Ok(())
    })
}
