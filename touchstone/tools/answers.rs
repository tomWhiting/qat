//! Resolve a completed assignment to the original child message, not its receipt.
use crate::jobs::{SUCCESS, completion, one};
use crate::{Fields, History, Result, Value, bad};
use touchstone::Source;

fn successful_text(output: Value<'_>) -> Result<Value<'_>> {
    if !output.get("status").is_some_and(|v| v.equals_str("done")) {
        return Err(bad("agent did not finish successfully"));
    }
    output.check(&["status", "exit", "filtered", "text", "stderr"])?;
    if !output.get("exit").is_some_and(|v| v.equals_str(SUCCESS)) {
        return Err(bad("invalid agent exit"));
    }
    output
        .get("text")
        .ok_or_else(|| bad("missing agent output"))
}

fn original(h: &History, job: &str, text: Value<'_>) -> Result<String> {
    // Pin the retained branch once. No worker checkout is needed, and neither
    // an editor save nor an unrelated later assistant message moves this ID.
    let tip = h.tip(&format!("job-{job}"))?;
    let page = h.event_page(&tip, &format!("Result-For: {job}"), &[])?;
    let mut ids = page.lines();
    let (Some(revision), None) = (ids.next(), ids.next()) else {
        return Err(bad("missing or ambiguous child answer"));
    };
    let event = h.description(revision)?;
    if one(&event, "Event: ")? != "message"
        || one(&event, "Result-For: ")? != job
        || one(&event, "Role: ")? != "assistant"
        || one(&event, "Exit: ")? != SUCCESS
        || event
            .lines()
            .skip(1)
            .any(|line| line.starts_with("Status: ") && line != "Status: complete")
    {
        return Err(bad("invalid child answer"));
    }
    let path = one(&event, "Body: ")?;
    let source = Source {
        revision,
        path,
        bytes: None,
    };
    if !h.revisions(revision, path)?.lines().eq([revision]) || !text.equals_str(&h.read(&source)?) {
        return Err(bad("child message does not match agent output"));
    }
    Ok(revision.to_owned())
}

pub fn run(h: &History, mut args: impl Iterator<Item = String>) -> Result<String> {
    let (Some(job), None) = (args.next(), args.next()) else {
        return Err(bad("usage: longhand answer JOB"));
    };
    resolve(h, &job)
}

pub fn resolve(h: &History, job: &str) -> Result<String> {
    // History requires a full lowercase commit ID before any branch lookup.
    let action = h.description(job)?;
    if one(&action, "Event: ")? != "metadata"
        || one(&action, "Tool: ")? != "agent"
        || one(&action, "Run: ")? != "prompt"
        || one(&action, "Agent: ")?.trim().is_empty()
    {
        return Err(bad("expected an agent assignment"));
    }
    let key = format!("tool-{job}");
    let (id, event) = h
        .find_event(&key)?
        .ok_or_else(|| bad("agent completion unknown"))?;
    let text = successful_text(completion(&event, &key, job)?)?;
    // The observation index points at the latest event; a second completion
    // for the same assignment is ambiguous even when that last one succeeded.
    let tip = h.tip(h.branch())?;
    let page = h.event_page(&tip, &format!("Observation: {key}"), &[])?;
    if !page.lines().eq([id.as_str()]) {
        return Err(bad("missing or ambiguous agent completion"));
    }
    original(h, job, text)
}
