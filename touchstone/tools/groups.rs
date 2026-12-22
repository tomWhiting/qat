//! Shell-friendly bindings use the same receipts as the JSON tool.
use crate::{Fields, History, Result, bad, call, field, object, quote};

const MAX_LAST: usize = 256;

fn last(h: &History, count: usize) -> Result<Vec<String>> {
    // Pin once. The 33rd ID starts the next page, even if the first 32
    // were all notes or commentary.
    let mut cursor = h.tip(h.branch())?;
    let mut refs = Vec::with_capacity(count);
    loop {
        let page = h.event_page(&cursor, "Event: message", &[])?;
        let mut ids = page.lines();
        for id in ids.by_ref().take(32) {
            let event = h.description(id)?;
            if field(&event, "Event: ") == Some("message")
                && matches!(field(&event, "Role: "), Some("user" | "assistant"))
            {
                refs.push(id.to_owned());
                if refs.len() == count {
                    refs.reverse();
                    return Ok(refs);
                }
            }
        }
        let Some(next) = ids.next() else {
            return Err(bad(&format!(
                "requested {count} user/assistant messages, found {}",
                refs.len()
            )));
        };
        next.clone_into(&mut cursor);
    }
}

fn members(h: &History, id: &str) -> Result<String> {
    let event = h.description(id)?;
    let refs = field(&event, "Members: ")
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| bad("expected a binding"))?;
    // Do not inspect the members: a nested binding is itself one ID.
    let mut out = String::with_capacity(refs.len());
    for member in refs.split_whitespace() {
        if member.len() != id.len()
            || !member
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(bad("invalid binding member"));
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(member);
    }
    Ok(out)
}

pub fn run(h: &History, verb: &str, mut args: impl Iterator<Item = String>) -> Result<String> {
    if verb == "members" {
        let usage = || bad("usage: longhand members BINDING");
        let id = args.next().ok_or_else(usage)?;
        if args.next().is_some() {
            return Err(usage());
        }
        return members(h, &id);
    }

    let usage = || bad("usage: longhand bind [--name NAME] (REF ... | --last N)");
    let mut first = args.next().ok_or_else(usage)?;
    let mut name = String::new();
    if first == "--name" {
        let value = args.next().ok_or_else(usage)?;
        name = format!(r#","name":{}"#, quote(&value));
        first = args.next().ok_or_else(usage)?;
    }
    let refs = if first == "--last" {
        let count = args
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| (1..=MAX_LAST).contains(n))
            .ok_or_else(|| bad(&format!("--last requires a count from 1 to {MAX_LAST}")))?;
        if args.next().is_some() {
            return Err(usage());
        }
        last(h, count)?
    } else {
        std::iter::once(first).chain(args).collect()
    };
    let ids = refs
        .iter()
        .map(|id| quote(id))
        .collect::<Vec<_>>()
        .join(",");
    let input = format!(r#"{{"description":"Bind references","brief":true{name},"refs":[{ids}]}}"#);
    let receipt = call(h, "bind", object(&input)?, &[], "")?;
    object(&receipt)?.need("ref")
}
