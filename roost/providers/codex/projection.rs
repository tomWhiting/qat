//! Project native items, history and listing pages without owning a connection.
use super::*;
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "assemble display text from a single bounded RPC item"
)]
pub(super) fn render_item(item: Value<'_>, complete: bool) -> Option<(&'static str, String)> {
    let (kind, text) = match item.text("type").as_str() {
        "userMessage" => (
            "you",
            item.get("content")
                .map(|a| {
                    a.children()
                        .filter(|x| x.value.text("type") != "skill")
                        .map(|x| x.value.text("text"))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default(),
        ),
        "agentMessage" => ("agent", item.text("text")),
        "plan" => ("plan", item.text("text")),
        "commandExecution" => {
            let mut text = item.text("command");
            if complete {
                let _ = write!(
                    text,
                    "\n{}\n{}",
                    item.text("status"),
                    item.text("aggregatedOutput")
                );
            }
            ("command", text)
        }
        "fileChange" => (
            "files",
            item.get("changes")
                .map(|a| {
                    a.children()
                        .map(|x| format!("{}\n{}", x.value.text("path"), x.value.text("diff")))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default(),
        ),
        "mcpToolCall" => {
            let mut text = format!(
                "{} / {}   {}",
                item.text("server"),
                item.text("tool"),
                item.text("status")
            );
            if let Some(error) = item.get("error") {
                let reason = error.text("message");
                if !reason.is_empty() {
                    let _ = write!(text, "\n{reason}");
                }
            }
            if let Some(result) = item.get("result") {
                let before = text.len();
                if let Some(parts) = result.get("content") {
                    for block in parts.children() {
                        if block.value.text("type") == "text" {
                            let _ = write!(text, "\n{}", block.value.text("text"));
                        }
                    }
                }
                if text.len() == before
                    && let Some(data) = result.get("structuredContent")
                    && data.raw() != b"null"
                {
                    let _ = write!(text, "\n{}", data.raw_id());
                }
            }
            ("tool", text)
        }
        "webSearch" => ("web", item.text("query")),
        _ => return None,
    };
    Some((kind, text))
}
#[expect(
    clippy::disallowed_types,
    reason = "reverse a bounded window of recent turns for display"
)]
pub(super) fn restore_turns(r: &mut Room, turns: Value<'_>, descending: bool) {
    let mut batch: Vec<_> = turns.children().take(16).map(|c| c.value).collect();
    if descending {
        batch.reverse()
    }
    for turn in batch {
        let id = turn.text("id");
        if turn.text("status") == "inProgress" {
            r.turn = id.clone()
        }
        // History has a turn timestamp. Never stamp an old turn with resume time.
        let started = turn
            .get("startedAt")
            .and_then(|v| v.raw_id().parse().ok())
            .unwrap_or(0);
        if let Some(list) = turn.get("items") {
            for item in list.children() {
                let before = r.rev;
                record(r, &id, item.value, true);
                if let Some(entry) = r.entries.back_mut().filter(|m| m.id > before) {
                    entry.observed = started;
                }
            }
        }
    }
}
pub(super) fn record(r: &mut Room, turn: &str, item: Value<'_>, complete: bool) {
    let key = item.text("id");
    if key.len() <= 256
        && let Some((kind, text)) = render_item(item, complete)
        && !text.is_empty()
    {
        r.put_at(turn, &key, kind, &text, false);
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one Codex page, discarded before requesting its successor"
)]
pub(super) fn page(thread: &str, v: Value<'_>) -> Result<data::Page, String> {
    if let Some(e) = v.get("error") {
        return Err(e.text("message"));
    }
    let result = v.get("result").ok_or("history unavailable")?;
    let mut rows = String::new();
    for turn in result
        .get("data")
        .ok_or("missing turns")?
        .children()
        .map(|c| c.value)
    {
        let id = turn.text("id");
        if let Some(items) = turn.get("items") {
            for item in items.children().map(|c| c.value) {
                if let Some((kind, text)) = render_item(item, true) {
                    data::row(&mut rows, thread, &id, &item.text("id"), kind, &text);
                }
            }
        }
    }
    Ok(data::Page {
        rows,
        next: result.text("nextCursor"),
    })
}

#[expect(
    clippy::disallowed_types,
    reason = "one bounded discovery response, never retained as raw JSON"
)]
pub(super) fn list_choices(v: Value<'_>, cwd: Option<&str>) -> Result<Choices, String> {
    if let Some(e) = v.get("error") {
        return Err(crate::wire::label(&e.text("message")));
    }
    let data = v
        .get("result")
        .and_then(|r| r.get("data"))
        .ok_or("missing provider catalog")?;
    let mut out = Choices::default();
    if let Some(path) = cwd {
        let skills = data
            .children()
            .map(|x| x.value)
            .find(|c| c.text("cwd") == path)
            .and_then(|c| c.get("skills"))
            .ok_or("missing skills for working directory")?;
        for skill in skills.children().map(|x| x.value) {
            let path = skill.text("path");
            if path.is_empty() || !skill.get("enabled").is_some_and(|v| v.raw() == b"true") {
                continue;
            }
            let short = skill
                .get("interface")
                .map(|i| i.text("shortDescription"))
                .unwrap_or_default();
            let desc = if short.is_empty() {
                skill.text("description")
            } else {
                short
            };
            out.push(Kind::Skill, skill.text("name"), path, &desc);
        }
    } else {
        for model in data.children().take(128).map(|x| x.value) {
            if model.get("hidden").is_some_and(|v| v.raw() == b"true") {
                continue;
            }
            let id = model.text("model");
            let id = if id.is_empty() { model.text("id") } else { id };
            let desc = model.text("displayName");
            let levels = model
                .get("supportedReasoningEfforts")
                .filter(|v| v.raw().starts_with(b"["));
            out.model(
                id,
                &desc,
                levels
                    .into_iter()
                    .flat_map(|v| v.children())
                    .map(|x| x.value.text("reasoningEffort")),
                model.text("defaultReasoningEffort"),
            );
        }
    }
    Ok(out)
}

#[expect(
    clippy::disallowed_types,
    reason = "one bounded page of 30 thread metadata records"
)]
pub(super) fn sessions(v: Value<'_>, request: &str) -> Result<String, String> {
    if let Some(e) = v.get("error") {
        return Err(crate::wire::label(&e.text("message")));
    }
    let result = v.get("result").ok_or("missing result")?;
    let data = result.get("data").ok_or("missing thread list")?;
    let next = result.text("nextCursor");
    if next.len() > 4096 || next.chars().any(char::is_control) {
        return Err("invalid saved thread cursor".into());
    }
    let mut out = String::new();
    let _ = write!(out, r#"{{{request},"next":{},"rows":["#, quote(&next));
    let mut separator = "";
    for t in data.children().take(30).map(|c| c.value) {
        let id = t.text("id");
        if id.is_empty()
            || id.len() > 128
            || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            continue;
        }
        let clean = |field: &str, limit: usize| {
            quote(
                &t.text(field)
                    .chars()
                    .take(limit)
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect::<String>(),
            )
        };
        let at = t
            .get("updatedAt")
            .and_then(|a| a.raw_id().parse::<u64>().ok())
            .unwrap_or(0);
        let _ = write!(
            out,
            r#"{separator}{{"id":{},"name":{},"preview":{},"cwd":{},"source":{},"updated":{at}}}"#,
            quote(&id),
            clean("name", 128),
            clean("preview", 192),
            clean("cwd", 4096),
            clean("source", 32)
        );
        separator = ",";
    }
    out.push_str("]}");
    Ok(out)
}
