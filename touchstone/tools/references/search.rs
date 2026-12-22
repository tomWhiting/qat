//! Read-only literal lookup. A result always addresses the original binding,
//! even when only the current working file contains the words.
use super::{History, Result, bad, binding, input, notes, records, source};
use std::fmt::Write as _;

const PAGE: usize = 32;
const PREFIX: &str = "Action: Comment";
const USAGE: &str = "Use find-comments TEXT · one nonblank line, up to 1024 bytes";

pub fn find(h: &History, argument: &str, older: bool) -> Result<String> {
    let (from, query) = if older {
        let (id, query) = argument
            .split_once(' ')
            .filter(|(id, _)| binding(id))
            .ok_or_else(|| bad("Use older-comments ID TEXT"))?;
        (Some(id), query)
    } else {
        (None, argument)
    };
    if query.trim().is_empty() || query.len() > 1024 || query.contains(char::is_control) {
        return Err(bad(USAGE));
    }
    let mut out = String::from("Touchstones · Comment search\n");
    let mut unavailable = 0;
    let mut comments = Vec::new();
    let mut hits = [const { None }; PAGE];
    let mut pending = Vec::new();
    let next = page(h, from, |id, event| {
        let row = comments.len();
        comments.push(id.to_owned());
        let mut members = records::field(event, "Members: ")
            .ok_or_else(invalid)?
            .split_whitespace();
        let note = members.next_back().ok_or_else(invalid)?;
        if members.clone().next().is_none() {
            return Err(invalid());
        }
        for (index, id) in std::iter::once(note).chain(members).enumerate() {
            pending.push((row, index == 0, id.to_owned()));
            if pending.len() == 64 {
                search(h, &pending, query, &mut hits, &mut unavailable)?;
                pending.clear();
            }
        }
        Ok(())
    })?;
    search(h, &pending, query, &mut hits, &mut unavailable)?;
    for (id, hit) in comments.into_iter().zip(hits) {
        if let Some((kind, text)) = hit {
            let _ = writeln!(out, "{id}  {kind}  {text}");
        }
    }
    if let Some(next) = next {
        let _ = writeln!(out, "{next}  older  {query}");
    }
    if unavailable != 0 {
        let _ = writeln!(out, "! Current files unavailable: {unavailable}");
    }
    Ok(out)
}

// A continuation is an inclusive comment ID on this branch, not a user-
// supplied starting tree. Check membership even after a restart. New pins
// above the cursor do not duplicate or skip any of the next page.
fn page(
    h: &History,
    mut from: Option<&str>,
    mut visit: impl FnMut(&str, &str) -> Result<()>,
) -> Result<Option<String>> {
    let mut cursor = h.tip(h.branch())?;
    let mut count = 0;
    let mut next = None;
    loop {
        let page = h.event_page(&cursor, PREFIX, &[])?;
        let mut candidates = page.lines();
        let ids = candidates.by_ref().take(PAGE).collect::<Vec<_>>();
        // A plain Bind can also have the description “Comment”. Count
        // authenticated comment events, not Git grep hits, for both the
        // cursor and the contents of a page.
        if from.is_none_or(|id| ids.contains(&id)) {
            h.describe_page(&ids, |i, event| {
                let id = ids[i];
                if next.is_some() || from.is_some_and(|start| start != id) || !notes::comment(event)
                {
                    return Ok(());
                }
                from = None;
                if count == PAGE {
                    next = Some(id.to_owned());
                } else {
                    visit(id, event)?;
                    count += 1;
                }
                Ok(())
            })?;
        }
        if next.is_some() {
            return Ok(next);
        }
        let Some(at) = candidates.next() else {
            return if from.is_some() {
                Err(bad("No such comment on this branch"))
            } else {
                Ok(None)
            };
        };
        at.clone_into(&mut cursor);
    }
}

fn invalid() -> std::io::Error {
    bad("Missing comment member")
}

type Hit = Option<(&'static str, String)>;

// Keep full IDs and locations for at most one batch. No comment body,
// original message or worktree contents survive the visit to that pin.
fn search(
    h: &History,
    pending: &[(usize, bool, String)],
    query: &str,
    hits: &mut [Hit; PAGE],
    unavailable: &mut usize,
) -> Result<()> {
    let ids = pending
        .iter()
        .map(|(_, _, id)| id.as_str())
        .collect::<Vec<_>>();
    let mut pins = Vec::new();
    h.describe_page(&ids, |i, facts| {
        if pending[i].1
            && (records::field(facts, "Body: ").is_none()
                || records::field(facts, "Role: ") != Some("note")
                || records::field(facts, "Event: ") != Some("message"))
        {
            return Err(invalid());
        }
        pins.push(input(
            History::document(ids[i], facts)?.ok_or_else(invalid)?,
        ));
        Ok(())
    })?;
    let notes = pins
        .iter()
        .zip(pending)
        .filter_map(|(pin, (_, note, _))| note.then_some(&pin.0))
        .collect::<Vec<_>>();
    let mut local = h.local_originals(&notes)?.into_iter();
    let sources = pins.iter().map(source).collect::<Vec<_>>();
    h.read_page(&sources, |i, original| {
        let (row, note, _) = pending[i];
        if note {
            let current = if local.next().ok_or_else(invalid)? {
                notes::working_text(h, sources[i].path)
            } else {
                None
            };
            hits[row] = match_note(current.as_deref(), original, query, unavailable);
        } else if hits[row].is_none() {
            hits[row] = excerpt(original, query).map(|text| ("passage", text));
        }
        Ok(())
    })
}

fn match_note(current: Option<&str>, original: &str, query: &str, unavailable: &mut usize) -> Hit {
    if current.is_none() {
        *unavailable += 1;
    }
    if let Some(text) = excerpt(original, query) {
        return Some((
            if current == Some(original) {
                "note"
            } else {
                "original"
            },
            text,
        ));
    }
    if let Some(current) = current
        && current != original
    {
        return excerpt(current, query).map(|text| ("current", text));
    }
    None
}

// Show the literal occurrence, not a generated title. Never let a newline
// in the note become a second selectable row or a continuation command.
fn excerpt(text: &str, query: &str) -> Option<String> {
    let at = text.find(query)?;
    let start = text[..at]
        .char_indices()
        .rev()
        .nth(19)
        .map_or(0, |(i, _)| i);
    let end = text[at..]
        .char_indices()
        .nth(72)
        .map_or(text.len(), |(i, _)| at + i);
    let mut out = String::new();
    if start != 0 {
        out.push('…');
    }
    out.extend(text[start..end].chars().map(|c| {
        if c.is_control() || c.is_whitespace() {
            ' '
        } else {
            c
        }
    }));
    if end != text.len() {
        out.push('…');
    }
    Some(out)
}
