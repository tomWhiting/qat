//! A read-only first page of assignments, not a Follow receipt or a process probe.
use crate::{History, Result, Value, bad, field, object};
use std::fmt::Write as _;

pub const SUCCESS: &str = "exit status: 0";

// Never let a subject or the first of two conflicting facts decide identity.
pub fn one<'a>(event: &'a str, key: &str) -> Result<&'a str> {
    let mut values = event
        .lines()
        .skip(1)
        .filter_map(|line| line.strip_prefix(key));
    match (values.next(), values.next()) {
        (Some(value), None) if !value.is_empty() => Ok(value),
        _ => Err(bad(&format!(
            "missing or ambiguous field: {}",
            key.trim_end_matches(": ")
        ))),
    }
}

pub fn completion<'a>(event: &'a str, key: &str, job: &str) -> Result<Value<'a>> {
    if one(event, "Event: ")? != "metadata"
        || one(event, "Observation: ")? != key
        || one(event, "Result: ")? != job
    {
        return Err(bad("mismatched agent completion"));
    }
    object(one(event, "Output: ")?)
}

fn status(h: &History, id: &str) -> Result<&'static str> {
    // Use the same branch-local observation index as a full receipt. Do not
    // expand the result, read referenced streams or infer liveness from a job.
    let key = format!("tool-{id}");
    let Some((_, event)) = h.find_event(&key)? else {
        return Ok("unknown");
    };
    let output = completion(&event, &key, id)?;
    let named = |name: &'static str| {
        output
            .children()
            .filter_map(move |c| c.key.is_some_and(|k| k.equals_str(name)).then_some(c.value))
    };
    let mut states = named("status");
    let (Some(state), None) = (states.next(), states.next()) else {
        return Err(bad("expected one job status"));
    };
    // A status-only record is enough to list, but an explicit exit must agree.
    if state.equals_str("done") {
        let mut exits = named("exit");
        if exits.next().is_some_and(|v| !v.equals_str(SUCCESS)) || exits.next().is_some() {
            return Err(bad("invalid agent exit"));
        }
        return Ok("done");
    }
    ["failed", "incomplete"]
        .into_iter()
        .find(|s| state.equals_str(s))
        .ok_or_else(|| bad("invalid job status"))
}

pub fn brief(h: &History) -> Result<String> {
    let page = h.event_page(&h.tip(h.branch())?, "Agent: ", &[])?;
    let mut ids = page.lines();
    let mut out = String::new();
    for id in ids.by_ref().take(32) {
        let event = h.description(id)?;
        if field(&event, "Agent: ").is_none() {
            return Err(bad("unexpected collection member"));
        }
        let description = field(&event, "Action: ")
            .filter(|s| !s.trim().is_empty() && !s.contains(char::is_control))
            .ok_or_else(|| bad("invalid job description"))?;
        let state = status(h, id)?;
        let _ = writeln!(out, "{state}\t{id}\t{description}");
    }
    if let Some(cursor) = ids.next() {
        let _ = write!(out, "# longhand show agents:{cursor}");
    } else {
        out.pop(); // The CLI supplies the final newline for nonempty output.
    }
    Ok(out)
}
