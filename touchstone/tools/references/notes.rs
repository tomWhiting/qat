//! A comment is a binding, not a mutable pointer. Resolve the note it names,
//! then compare the last change to that file, not the age of the conversation.
use super::{History, Result, Source, bad, quote, records};
use touchstone_history::Pin;

const CHANGED: &str = "Note changed · reopen before saving or keep a separate copy";
const NOT_NOTE: &str = "Choose a whole local Markdown note or comment";

fn validate(text: &str) -> Result<()> {
    if text.len() > 128 * 1024 || text.trim().is_empty() {
        return Err(bad("Expected a nonblank note up to 128 KiB"));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(bad(
            "Use an external editor for notes containing control characters",
        ));
    }
    Ok(())
}

// Only an original note or a revision of that note. Never interpret a
// binding's last member as its destination just because it contains text.
fn note(h: &History, id: &str) -> Result<Pin> {
    let event = h.description(id)?;
    let path = records::field(&event, "Body: ").ok_or_else(|| bad(NOT_NOTE))?;
    let first = h.original(path)?;
    let original = if id == first.revision {
        &event
    } else {
        &h.description(&first.revision)?
    };
    // A single Git commit can introduce several files. Only the one
    // identified by the message itself inherits its role.
    if records::field(original, "Body: ") != Some(path)
        || records::field(original, "Role: ") != Some("note")
        || records::field(original, "Event: ") != Some("message")
        || (id != first.revision
            && !matches!(
                records::field(&event, "Event: "),
                Some("revision" | "save" | "accept")
            ))
    {
        return Err(bad(NOT_NOTE));
    }
    Ok(first)
}

fn latest(h: &History, tip: &str, path: &str) -> Result<String> {
    h.revisions(tip, path)?
        .lines()
        .next()
        .map(str::to_owned)
        .ok_or_else(|| bad(NOT_NOTE))
}

// Search and preview never call capture. Read a single complete working
// file under the same limit as comment creation, not the smaller editor limit.
pub(super) fn working_text(h: &History, path: &str) -> Option<String> {
    use std::io::Read as _;
    let mut text = String::new();
    let available = h.matches(path, |file, len| {
        len <= 1024 * 1024
            && file
                .take(len)
                .read_to_string(&mut text)
                .is_ok_and(|bytes| bytes as u64 == len)
    });
    (available && !text.contains('\0')).then_some(text)
}

// A kept note has exactly one member. A comment must have at least
// one source before its note. Never take the tail of an arbitrary group.
fn bound_note(event: &str) -> Result<&str> {
    if records::field(event, "Event: ") != Some("metadata")
        || records::field(event, "Tool: ") != Some("bind")
    {
        return Err(bad(NOT_NOTE));
    }
    let mut ids = records::field(event, "Members: ")
        .ok_or_else(|| bad(NOT_NOTE))?
        .split_whitespace();
    let first = ids.next().ok_or_else(|| bad(NOT_NOTE))?;
    match ids.next_back() {
        None if !comment(event) => Ok(first),
        Some(last) if comment(event) => Ok(last),
        _ => Err(bad(NOT_NOTE)),
    }
}

pub fn preview(h: &History, id: &str) -> Result<String> {
    let event = h.description(id)?;
    let target = bound_note(&event)?;
    let pin = note(h, target)?;
    if pin.revision != target {
        return Err(bad(NOT_NOTE));
    }
    h.read(&Source {
        revision: &h.tip(h.branch())?,
        ..pin.source()
    })?;
    let text = working_text(h, &pin.path).ok_or_else(|| {
        bad("Current note unavailable · expected a stable UTF-8 file up to 1 MiB")
    })?;
    Ok(format!("Current note {id}\n{text}"))
}

pub fn open(h: &History, id: &str) -> Result<String> {
    let event = h.description(id)?;
    let target = if records::field(&event, "Members: ").is_some() {
        bound_note(&event)?
    } else {
        id
    };
    let _guard = records::lock(h)?;
    let pin = note(h, target)?;
    let tip = h.tip(h.branch())?;
    let mut revision = latest(h, &tip, &pin.path)?;
    if target != pin.revision && target != revision {
        return Err(bad(CHANGED));
    }
    // Include a complete external save of this note only. Unrelated drafts
    // must not be committed as a side effect of opening the editor.
    let current = Source {
        revision: &tip,
        ..pin.source()
    };
    let captured = h.capture(h.branch(), &current)?;
    let text = h.read(&captured.source())?;
    if captured.revision != tip {
        revision = captured.revision;
    } else if revision != target {
        // Revise receives only this ID. An ordinary Git commit (including
        // an amend) can change this path but describe a different note.
        let change = h.description(&revision)?;
        if records::field(&change, "Body: ") != Some(pin.path.as_str())
            || !matches!(
                records::field(&change, "Event: "),
                Some("revision" | "save" | "accept")
            )
        {
            return Err(bad(
                "Latest commit does not identify this note · use an external editor",
            ));
        }
    }
    validate(&text)?;
    // Quote the text across the terminal client's ordinary display filter.
    Ok(format!(
        r#"{{"revision":"{revision}","text":{}}}"#,
        quote(&text)
    ))
}

// A standalone document is an ordinary note with a single-member binding.
// Publish only on first save; opening or discarding a buffer leaves no record.
pub fn create(h: &History, text: &str) -> Result<String> {
    validate(text)?;
    let _guard = records::lock(h)?;
    let pin = h.observed(
        h.branch(),
        &h.tip(h.branch())?,
        &touchstone_history::stamp(0)?,
        text,
        "Role: note\n",
    )?;
    let id = pin.revision;
    h.event(
        h.branch(),
        &id,
        &format!("Action: Note {id:.12}\nTool: bind\nMembers: {id}\n"),
    )
    .map_err(|e| bad(&format!("Note {id} saved but not listed: {e}")))?;
    Ok(format!("Saved {id}"))
}

pub fn save(h: &History, argument: &str, copy: bool) -> Result<String> {
    let (base, text) = argument
        .split_once(' ')
        .ok_or_else(|| bad("Expected a base revision and Markdown"))?;
    validate(text)?;
    let guard = records::lock(h)?;
    let pin = note(h, base)?;
    let tip = h.tip(h.branch())?;
    if copy {
        // A stale base is fine for a copy, but its citation must resolve.
        h.read(&Source {
            revision: base,
            ..pin.source()
        })?;
        let new = h.observed(
            h.branch(),
            &tip,
            &touchstone_history::stamp(0)?,
            text,
            &format!("Role: note\nSource: {base}:{}\n", pin.path),
        )?;
        drop(guard);
        // A single-member binding makes the independent copy reachable in
        // the existing picker. A failed second publication must be visible.
        h.keep(&[new.source()])
            .map_err(|e| bad(&format!("Note {} saved but not listed: {e}", new.revision)))?;
        return Ok(format!("Saved {}", new.revision));
    }
    if latest(h, &tip, &pin.path)? != base {
        return Err(bad(CHANGED));
    }
    let current = Source {
        revision: &tip,
        ..pin.source()
    };
    let original = h.read(&current)?;
    if !h.unchanged(&pin.path, &original) {
        return Err(bad(CHANGED));
    }
    if original == text {
        return Ok(format!("Saved {base}"));
    }
    let saved = h.record(h.branch(), &current, text)?;
    Ok(format!("Saved {}", saved.revision))
}

pub(super) fn comment(event: &str) -> bool {
    records::field(event, "Event: ") == Some("metadata")
        && records::field(event, "Action: ") == Some("Comment")
        && records::field(event, "Tool: ") == Some("bind")
        && records::field(event, "Call: ").is_none()
}

// Two independent comments can name different Passage events for the very
// same bytes. Compare the sources behind those IDs, not labels or prose.
fn matches(h: &History, event: &str, sources: &[Source<'_>]) -> Result<bool> {
    if !comment(event) {
        return Ok(false);
    }
    let mut ids = records::field(event, "Members: ")
        .ok_or_else(|| bad(NOT_NOTE))?
        .split_whitespace();
    if ids.next_back().is_none() || ids.clone().count() != sources.len() {
        return Ok(false);
    }
    for (id, source) in ids.zip(sources) {
        if id == source.revision && source.bytes.is_none() {
            continue;
        }
        if History::document(id, &h.description(id)?)?.as_ref() != Some(source) {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn matching(h: &History, sources: &[Source<'_>]) -> Result<String> {
    use std::fmt::Write as _;
    for source in sources {
        h.read(source)?;
    }
    let mut out = String::from("Touchstones · Comments on selection\n");
    let mut cursor = h.tip(h.branch())?;
    // A matching binding must contain the first source. A whole message
    // is a member directly; ranges have separate Passage events. Narrow
    // the candidate set in Git, but still check every source in order.
    let first = sources
        .first()
        .ok_or_else(|| bad("Select conversation text first"))?;
    let passages;
    let targets = if first.bytes.is_some() {
        passages = h.event_page(&cursor, "Passage: ", &[first.revision])?;
        passages.lines().collect::<Vec<_>>()
    } else {
        vec![first.revision]
    };
    if targets.is_empty() {
        return Ok(out);
    }
    // The 33rd hit is a continuation, not the end of the set. Fall back
    // to paging all comments rather than miss an older match or reorder
    // results by the creation time of the passage instead of the binding.
    let (prefix, filter) = if targets.len() > 32 {
        ("Action: Comment", &[][..])
    } else {
        ("Members: ", targets.as_slice())
    };
    loop {
        let page = h.event_page(&cursor, prefix, filter)?;
        let mut ids = page.lines();
        for id in ids.by_ref().take(32) {
            if matches(h, &h.description(id)?, sources)? {
                let _ = writeln!(out, "{id}  pinned  Comment");
            }
        }
        let Some(next) = ids.next() else {
            return Ok(out);
        };
        next.clone_into(&mut cursor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editable_note_limits_measure_bytes_not_characters() {
        let page = "é".repeat(65536);
        assert!(validate(&page).is_ok());
        assert!(validate(&(page + "x")).is_err());
        assert!(validate("\tword  \r\n").is_ok());
        for text in ["", " \n\t", "x\u{1b}[0m", "x\u{85}", "a\0b"] {
            assert!(validate(text).is_err());
        }
    }
}
