//! Tool events from an adapter become call records keyed by the provider's
//! own call ID. The adapter states what it knows. The room joins a result
//! to its call and bounds what is kept.
use super::*;
use crate::{data::activity::Update, json::decode};

const PAIRS: usize = 24;

#[expect(
    clippy::disallowed_types,
    reason = "at most 24 bounded pairs decoded from one event"
)]
fn pairs(v: Value<'_>, key: &str) -> Vec<(String, String)> {
    v.get(key)
        .filter(|list| list.raw().starts_with(b"["))
        .into_iter()
        .flat_map(|list| list.children())
        .filter_map(|pair| {
            let mut both = pair.value.children().map(|c| c.value);
            let (name, text) = (both.next()?, both.next()?);
            (name.raw().starts_with(b"\"") && text.raw().starts_with(b"\""))
                .then(|| (decode(name), decode(text)))
        })
        .take(PAIRS)
        .collect()
}

/// Record what one event states about a call. `turn` scopes the call ID, so
/// the same ID in another turn or under another caller is another call.
#[expect(
    clippy::disallowed_types,
    reason = "borrow the decoded members of one bounded event"
)]
pub(super) fn record(
    r: &mut Room,
    turn: &str,
    v: Value<'_>,
    at: Option<u64>,
    caller: (&str, &str),
) -> bool {
    let id = v.text("id");
    if !valid(&id) {
        return false;
    }
    let kind = match v.text("kind").as_str() {
        "command" => "command",
        "files" => "files",
        "web" => "web",
        _ => "tool",
    };
    let name = v.get("name").map(decode).filter(|n| !n.is_empty());
    let label = v.text("label");
    let status = v.text("status");
    let by = v.text("by");
    let notes = pairs(v, "notes");
    let parts = pairs(v, "parts");
    let output = v.get("output").map(decode);
    let mut facts: Vec<(&str, &str)> = Vec::new();
    for (key, value) in [
        ("status", status.as_str()),
        ("call", id.as_str()),
        ("by", if by.is_empty() { caller.0 } else { &by }),
        ("parent", caller.1),
    ] {
        if !value.is_empty() {
            facts.push((key, value));
        }
    }
    facts.extend(
        notes
            .iter()
            .filter(|(key, _)| !matches!(key.as_str(), "status" | "call" | "by" | "parent"))
            .map(|(key, value)| (key.as_str(), value.as_str())),
    );
    let parts: Vec<(&str, &str)> = parts
        .iter()
        .map(|(kind, text)| (kind.as_str(), text.as_str()))
        .collect();
    r.activity(
        turn,
        &id,
        kind,
        &Update {
            name: name.as_deref(),
            label: &label,
            facts: &facts,
            parts: &parts,
            output: output.as_deref(),
        },
        at,
    );
    true
}
