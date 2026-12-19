//! Project native items, history and listing pages without owning a connection.
use super::*;
#[expect(
    clippy::disallowed_types,
    reason = "assemble display text from a single bounded RPC item"
)]
pub(super) fn render_item(item: Value<'_>, complete: bool) -> Option<(&'static str, String)> {
    if let Some(call) = Call::read(item, complete) {
        return Some((call.kind, call.with(data::activity::compose)));
    }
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
        _ => return None,
    };
    Some((kind, text))
}

/// One native item that is a tool call: what ran, on what, and how it ended.
/// The item's own ID is the call's identity from start to completion.
#[expect(
    clippy::disallowed_types,
    reason = "the sections of one bounded RPC item, dropped once recorded"
)]
pub(super) struct Call {
    pub kind: &'static str,
    id: String,
    name: String,
    label: String,
    status: String,
    notes: Vec<(&'static str, String)>,
    parts: Vec<(&'static str, String)>,
    output: Option<String>,
}

/// What Codex itself says a command is for, such as `read main.rs`. A
/// command it could not classify gets no summary at all.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one label from at most four classified actions"
)]
fn purpose(actions: Option<Value<'_>>) -> String {
    let mut out = String::new();
    let list = actions.filter(|a| a.raw().starts_with(b"["));
    for action in list.into_iter().flat_map(|a| a.children()).map(|c| c.value) {
        let (path, query) = (action.text("path"), action.text("query"));
        let said = match action.text("type").as_str() {
            "read" => format!("read {}", action.text("name")),
            "listFiles" if path.is_empty() => "list files".into(),
            "listFiles" => format!("list {path}"),
            "search" if query.is_empty() => format!("search {path}"),
            "search" if path.is_empty() => format!("search {query}"),
            "search" => format!("search {query} in {path}"),
            _ => return String::new(),
        };
        if out.len() + said.len() > 160 {
            out.push_str(" …");
            break;
        }
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(&said);
    }
    out
}

const SECTION: usize = 8 * 1024;
const RAW: usize = 4 * 1024;
/// One value in the outline of what else an item carried.
const EACH: usize = 256;
/// Members shown in their own place. The rest are kept for inspection.
const SHOWN: &[&str] = &[
    "id",
    "type",
    "status",
    "command",
    "cwd",
    "aggregatedOutput",
    "exitCode",
    "durationMs",
    "changes",
    "server",
    "tool",
    "namespace",
    "arguments",
    "result.content",
    "result.structuredContent",
    "error",
    "contentItems",
    "success",
    "query",
    "action",
];

/// The text blocks of a result, with anything else named in its place.
#[expect(clippy::disallowed_types, reason = "one bounded result")]
fn said(blocks: Option<Value<'_>>, text_type: &str) -> String {
    let mut text = String::new();
    for block in each(blocks) {
        if !text.is_empty() {
            text.push('\n');
        }
        match words(block, text_type) {
            Some(words) => text.push_str(&crate::json::decode(words)),
            None => text.push_str(OTHER),
        }
    }
    text
}

const OTHER: &str = "[non-text content]";

fn each(blocks: Option<Value<'_>>) -> impl Iterator<Item = Value<'_>> {
    let list = blocks.filter(|b| b.raw().starts_with(b"["));
    list.into_iter().flat_map(|b| b.children()).map(|c| c.value)
}

/// The text of a block of the wanted type, still as the provider wrote it.
fn words<'a>(block: Value<'a>, text_type: &str) -> Option<Value<'a>> {
    block
        .get("type")
        .is_some_and(|kind| kind.equals_str(text_type))
        .then(|| block.get("text"))?
        .filter(|text| text.raw().starts_with(b"\""))
}

/// Bytes of a structured answer and its text read to tell whether the
/// text repeats the answer. Past this, both are kept without comparing.
pub(super) const COMPARE: usize = 64 * 1024;
/// Everything shown beside one structured answer, whatever its kind.
pub(super) const ALSO: usize = SECTION;
const CUT: &str = "\n…";

/// Append one block beside a structured answer. False ends the entire
/// listing, including non-text blocks. Provider text can itself end in
/// an ellipsis, so the caller must never infer clipping from the output.
#[expect(clippy::disallowed_types, reason = "text within the shared budget")]
pub(super) fn beside(
    answer: Value<'_>,
    text: Option<Value<'_>>,
    work: &mut usize,
    extra: &mut String,
) -> bool {
    let mark = extra.len();
    let room = ALSO.saturating_sub(mark + usize::from(mark != 0));
    if room == 0 {
        if mark <= ALSO {
            extra.push_str(CUT);
        }
        return false;
    }
    if mark != 0 {
        extra.push('\n');
    }
    let cut = if let Some(text) = text {
        let (shown, cut) = crate::json::prefix(text, room);
        let cost = text.raw().len() + answer.raw().len();
        // An MCP server may repeat its answer for older clients. Only
        // decode past the display prefix for a bounded comparison.
        if shown.trim_start().starts_with(['{', '[']) && cost <= *work {
            *work -= cost;
            let whole = cut.then(|| crate::json::decode(text));
            let json = whole.as_deref().unwrap_or(&shown);
            if let Ok(value) = Value::parse(json.as_bytes()) {
                if crate::json::same(answer, value) {
                    extra.truncate(mark);
                    return true;
                }
                return crate::json::fields(extra, value, &[], room);
            }
        }
        extra.push_str(&shown);
        cut
    } else {
        extra.push_str(&OTHER[..room.min(OTHER.len())]);
        OTHER.len() > room
    };
    if cut {
        extra.push_str(CUT);
    }
    !cut
}

/// The start of `raw` as text within `max` bytes, saying when there was
/// more. Nothing past that is copied.
#[expect(clippy::disallowed_types, reason = "one bounded section")]
fn start(raw: &[u8], max: usize) -> String {
    let head = &raw[..raw.len().min(max)];
    let valid = std::str::from_utf8(head).map_or_else(|e| e.valid_up_to(), str::len);
    let mut text = String::from_utf8_lossy(&head[..valid]).into_owned();
    if valid < raw.len() {
        text.push('\n');
        text.push_str(data::activity::CLIPPED);
    }
    text
}

#[expect(clippy::disallowed_types, reason = "one bounded section")]
fn clip(text: String, max: usize) -> String {
    if text.len() > max {
        start(text.as_bytes(), max)
    } else {
        text
    }
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "the sections of one bounded RPC item, dropped once recorded"
)]
impl Call {
    pub(super) fn read(item: Value<'_>, complete: bool) -> Option<Self> {
        let kind = item.text("type");
        let string = |key: &str| {
            item.get(key)
                .filter(|v| v.raw().starts_with(b"\""))
                .map(crate::json::decode)
        };
        let number = |key: &str| {
            item.get(key)
                .map(|v| v.raw_id())
                .filter(|n| n.parse::<i64>().is_ok())
        };
        // Arguments of any shape, listed by name with the original kept.
        let arguments = |parts: &mut Vec<(&'static str, String)>| {
            if let Some(args) = item.get("arguments").filter(|a| a.raw() != b"null") {
                let mut text = String::new();
                crate::json::fields(&mut text, args, &[], RAW);
                parts.push(("fields", text));
                parts.push(("raw", start(args.raw(), RAW)));
            }
        };
        let mut call = Self {
            kind: "tool",
            id: item.text("id"),
            name: String::new(),
            label: String::new(),
            status: item.text("status"),
            notes: Vec::new(),
            parts: Vec::new(),
            output: None,
        };
        let mut waiting = "running";
        match kind.as_str() {
            "commandExecution" => {
                call.kind = "command";
                call.name = "Shell".into();
                call.label = purpose(item.get("commandActions"));
                call.parts
                    .push(("command", clip(item.text("command"), SECTION)));
                if let Some(cwd) = string("cwd").filter(|c| !c.is_empty()) {
                    call.parts.push(("fields", format!("cwd: {cwd}")));
                }
                if let Some(code) = number("exitCode") {
                    call.notes.push(("exit", code));
                }
                call.output = string("aggregatedOutput");
            }
            "fileChange" => {
                call.kind = "files";
                call.name = "Edit".into();
                waiting = "proposed";
                call.changes(item.get("changes"));
            }
            "mcpToolCall" => {
                call.name = format!("{} / {}", item.text("server"), item.text("tool"));
                arguments(&mut call.parts);
                let result = item.get("result").filter(|r| r.raw() != b"null");
                let content = result.and_then(|r| r.get("content"));
                // The server's own structured answer comes first, so nothing
                // sent with it can push it out of the record. Whatever its
                // text says follows, within one allowance.
                let data = result
                    .and_then(|r| r.get("structuredContent"))
                    .filter(|d| d.raw() != b"null");
                let mut text = String::new();
                if let Some(data) = data {
                    crate::json::fields(&mut text, data, &[], data::activity::OUTPUT);
                    let (mut work, mut extra) = (COMPARE, String::new());
                    for block in each(content) {
                        if !beside(data, words(block, "text"), &mut work, &mut extra) {
                            break;
                        }
                    }
                    if !extra.is_empty() {
                        text.push_str("\n\n[also in text]\n");
                        text.push_str(&extra);
                    }
                    call.listed(result.map_or(&[][..], |r| r.raw()));
                } else {
                    text = said(content, "text");
                    call.list(&mut text);
                }
                if let Some(reason) = item
                    .get("error")
                    .map(|e| e.text("message"))
                    .filter(|m| !m.is_empty())
                {
                    text = reason;
                }
                call.output = (complete || !text.is_empty()).then_some(text);
            }
            "dynamicToolCall" => {
                let tool = item.text("tool");
                call.name = match string("namespace").filter(|n| !n.is_empty()) {
                    Some(space) => format!("{space} / {tool}"),
                    None => tool,
                };
                arguments(&mut call.parts);
                let mut text = said(item.get("contentItems"), "inputText");
                call.list(&mut text);
                if item.get("success").is_some_and(|s| s.raw() == b"false") {
                    call.status = "failed".into();
                }
                call.output = (complete || !text.is_empty()).then_some(text);
            }
            "webSearch" => {
                call.kind = "web";
                call.name = "Web search".into();
                call.label = item.text("query");
                if let Some(action) = item.get("action").filter(|a| a.raw().starts_with(b"{")) {
                    let mut text = String::new();
                    crate::json::fields(&mut text, action, &["type"], RAW);
                    call.parts.push(("fields", text));
                }
            }
            _ => return None,
        }
        if let Some(ms) = number("durationMs") {
            call.notes.push(("ms", ms));
        }
        // Whatever else the item carried, beside the result as returned.
        let mut rest = String::new();
        crate::json::outline(&mut rest, item, SHOWN, RAW, EACH);
        call.parts.push(("raw-detail", rest));
        if call.status.is_empty() || call.status == "inProgress" {
            call.status = if complete && call.status.is_empty() {
                "completed"
            } else {
                waiting
            }
            .into();
        }
        Some(call)
    }

    /// A tool that answers with data: one JSON value is listed by name and
    /// kept as it came for inspection. Any other text is left alone.
    fn list(&mut self, text: &mut String) {
        let mut listed = String::new();
        if let Ok(value) = Value::parse(text.as_bytes())
            && matches!(value.raw().first(), Some(b'{' | b'['))
        {
            crate::json::fields(&mut listed, value, &[], data::activity::OUTPUT);
        }
        if !listed.is_empty() {
            self.listed(std::mem::replace(text, listed).as_bytes());
        }
    }
    fn listed(&mut self, original: &[u8]) {
        self.notes.push(("result", "fields".into()));
        self.parts.push(("raw-result", start(original, RAW)));
    }

    /// Each changed file with the provider's own patch text, unaltered.
    pub(super) fn changes(&mut self, changes: Option<Value<'_>>) {
        let list = changes.filter(|c| c.raw().starts_with(b"["));
        let mut count = 0;
        for change in list.into_iter().flat_map(|c| c.children()).map(|c| c.value) {
            count += 1;
            if count > 8 {
                continue;
            }
            let path = change.text("path");
            if count == 1 {
                self.label.clone_from(&path);
            }
            self.parts.push(("path", clip(path, 1024)));
            let how = change.get("kind");
            let mut note = String::new();
            let action = how.map(|k| k.text("type")).unwrap_or_default();
            if !matches!(action.as_str(), "" | "update") {
                note = format!("change: {action}");
            }
            let moved = how.map(|k| k.text("move_path")).unwrap_or_default();
            if !moved.is_empty() {
                if !note.is_empty() {
                    note.push('\n');
                }
                let _ = write!(note, "moved to: {moved}");
            }
            if !note.is_empty() {
                self.parts.push(("fields", note));
            }
            self.parts
                .push(("diff", clip(change.text("diff"), SECTION)));
        }
        if count > 1 {
            self.label = format!("{count} files");
        }
        if count > 8 {
            self.parts
                .push(("fields", format!("… {} more files not shown", count - 8)));
        }
    }

    fn with<T>(&self, apply: impl FnOnce(&data::activity::Update<'_>) -> T) -> T {
        let mut facts = vec![("status", self.status.as_str()), ("call", self.id.as_str())];
        facts.extend(self.notes.iter().map(|(k, v)| (*k, v.as_str())));
        let parts: Vec<_> = self.parts.iter().map(|(k, v)| (*k, v.as_str())).collect();
        apply(&data::activity::Update {
            name: (!self.name.is_empty()).then_some(self.name.as_str()),
            label: &self.label,
            facts: &facts,
            parts: &parts,
            output: self.output.as_deref(),
        })
    }

    pub(super) fn record(&self, r: &mut Room, turn: &str) {
        self.with(|update| r.activity(turn, &self.id, self.kind, update, None));
    }

    /// A proposed patch was revised before it was applied.
    pub(super) fn revised(id: &str, changes: Option<Value<'_>>) -> Self {
        let mut call = Self {
            kind: "files",
            id: id.into(),
            name: "Edit".into(),
            label: String::new(),
            status: "proposed".into(),
            notes: Vec::new(),
            parts: Vec::new(),
            output: None,
        };
        call.changes(changes);
        call
    }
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
                record(
                    r,
                    &id,
                    item.value,
                    true,
                    Some((started, turn.text("status") == "inProgress")),
                );
                if let Some(entry) = r.entries.back_mut().filter(|m| m.id > before) {
                    entry.observed = started;
                }
            }
        }
        // A turn that ended without answering a call will not answer it now.
        if turn.text("status") != "inProgress" {
            r.settle(&id);
        }
    }
}
#[expect(clippy::disallowed_macros, reason = "one bounded omission notice")]
pub(super) fn record(
    r: &mut Room,
    turn: &str,
    item: Value<'_>,
    complete: bool,
    restored: Option<(u64, bool)>,
) {
    let key = item.text("id");
    if key.len() > 256 {
        if r.recorder.is_some() {
            r.error("History omission · oversized item identity");
            r.recording_error = Some("Oversized item identity".into());
        }
        return;
    }
    let at = restored.map_or(0, |s| s.0);
    if r.recorder.is_some() && !matches!(item.text("type").as_str(), "agentMessage" | "userMessage")
    {
        // Preserve native action IDs, arguments and outcomes before display formatting.
        let raw = harness_wire::token(item);
        let body = if raw.len() > 1_000_000 {
            format!("Omitted: {} bytes (recording limit)", raw.len())
        } else {
            raw.into()
        };
        r.observe(Observation::Item {
            turn: turn.into(),
            id: key.clone(),
            kind: "item",
            phase: if !complete {
                "start"
            } else if restored.is_some()
                && (item.text("status") == "inProgress"
                    || (item.text("status").is_empty() && restored.is_some_and(|(_, busy)| busy)))
            {
                "snapshot"
            } else {
                "result"
            },
            body,
            at,
        });
    }
    if let Some(call) = Call::read(item, complete) {
        call.record(r, turn);
    } else if let Some((kind, text)) = render_item(item, complete)
        && !text.is_empty()
    {
        if complete && r.recorder.is_some() && matches!(kind, "agent" | "you") {
            let partial = kind == "agent" && restored.is_some_and(|s| s.1);
            r.observe(Observation::Item {
                turn: turn.into(),
                id: key.clone(),
                kind,
                phase: if partial { "incomplete" } else { "complete" },
                body: text.clone(),
                at,
            });
        }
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
