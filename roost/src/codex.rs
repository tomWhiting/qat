//! Codex v2 over a single app-server stdio connection. Only this module
//! knows the RPC vocabulary. Never pass untrusted transcript text as JSON.
use crate::model::{Action, Change, Provider, Recent, Room};
use lodestone_json::Value;
use std::{
    collections::HashMap,
    fmt::Write as _,
    io::{self, BufRead, Read, Write},
    sync::mpsc::SyncSender,
};

use crate::{
    data,
    json::{Json, quote},
};
#[expect(
    clippy::disallowed_types,
    reason = "one provider thread ID per pending page"
)]
enum Pending {
    Recent(Recent),
    Page(String, data::PageSender),
    Room(usize, Operation),
}
#[expect(
    clippy::disallowed_types,
    reason = "retain a bounded prompt until its thread opens"
)]
enum Operation {
    Fork,
    LoadFork,
    Open(Option<String>),
    Start,
    Steer,
    Interrupt,
}
#[expect(
    clippy::disallowed_types,
    reason = "one request per slot and up to 64 answer fields"
)]
struct Question {
    id: String,
    slot: usize,
    fields: Vec<String>,
}
#[expect(
    clippy::disallowed_types,
    reason = "128 queued writes, 256 pending calls, one question per slot"
)]
pub struct Codex {
    tx: SyncSender<String>,
    serial: u64,
    pending: HashMap<u64, Pending>,
    questions: HashMap<u64, Question>,
}
use crate::transport::MAX_LINE;
const INIT: &str = r#"{"id":0,"method":"initialize","params":{"clientInfo":{"name":"roost","title":"Roost","version":"0.1.0"},"capabilities":{"experimentalApi":true}}}"#;

#[expect(
    clippy::disallowed_types,
    reason = "one initialization buffer and bounded writer queue"
)]
pub fn handshake(mut input: impl Write, mut reader: impl BufRead) -> io::Result<()> {
    writeln!(input, "{INIT}")?;
    let mut response = String::new();
    {
        loop {
            response.clear();
            if reader
                .by_ref()
                .take(MAX_LINE as u64)
                .read_line(&mut response)?
                == 0
                || !response.ends_with('\n')
            {
                return Err(io::Error::other("no initialize reply from Codex"));
            }
            let v = Value::parse(response.as_bytes())
                .map_err(|_| io::Error::other("invalid Codex reply"))?;
            if v.get("id").is_some_and(|id| id.raw() == b"0") {
                if v.get("result").is_none() {
                    return Err(io::Error::other("Codex rejected initialization"));
                }
                break;
            }
        }
    }
    input.write_all(b"{\"method\":\"initialized\",\"params\":{}}\n")?;
    Ok(())
}
#[expect(
    clippy::disallowed_types,
    reason = "one bounded request queue per host"
)]
pub fn new(tx: SyncSender<String>) -> Codex {
    Codex {
        tx,
        serial: 0,
        pending: HashMap::new(),
        questions: HashMap::new(),
    }
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded pending call and question storage, one event at a time"
)]
impl Codex {
    fn send(&self, msg: String) -> Result<(), String> {
        self.tx
            .try_send(msg)
            .map_err(|_| "Codex writer full or unavailable".into())
    }
    fn call(&mut self, pending: Pending, method: &str, params: String) -> Result<(), String> {
        if self.pending.len() >= 256 {
            return Err("too many pending requests".into());
        }
        self.serial += 1;
        let id = self.serial;
        self.send(format!(
            r#"{{"method":"{method}","id":{id},"params":{params}}}"#
        ))?;
        self.pending.insert(id, pending);
        Ok(())
    }
    fn submit(&mut self, r: &mut Room, slot: usize, text: &str) -> Result<(), String> {
        let tid = quote(&r.thread);
        let body = quote(text);
        let input = format!(r#"[{{"type":"text","text":{body},"text_elements":[]}}]"#);
        if r.turn.is_empty() {
            self.call(
                Pending::Room(slot, Operation::Start),
                "turn/start",
                format!(r#"{{"threadId":{tid},"input":{input}}}"#),
            )?;
        } else {
            let turn = quote(&r.turn);
            self.call(
                Pending::Room(slot, Operation::Steer),
                "turn/steer",
                format!(r#"{{"threadId":{tid},"expectedTurnId":{turn},"input":{input}}}"#),
            )?;
        }
        r.pending = true;
        Ok(())
    }
    fn reply(&mut self, rooms: &mut [Room], id: u64, v: Value<'_>) -> Result<Change, String> {
        let Some(pending) = self.pending.remove(&id) else {
            return Ok(Change::None);
        };
        let (slot, pending) = match pending {
            Pending::Room(slot, op) => (slot, op),
            Pending::Page(thread, tx) => {
                let _ = tx.send(page(&thread, v));
                return Ok(Change::None);
            }
            Pending::Recent(tx) => {
                let _ = tx.send(list_threads(v));
                return Ok(Change::None);
            }
        };
        let r = &mut rooms[slot];
        if !matches!(pending, Operation::Interrupt) {
            r.pending = false
        }
        if let Some(err) = v.get("error") {
            if matches!(pending, Operation::Open(None)) {
                r.thread.clear()
            }
            r.error(&err.text("message"));
            return Ok(Change::All);
        }
        let result = v.get("result").ok_or("malformed RPC response")?;
        match pending {
            Operation::Fork => {
                let thread = result.get("thread").ok_or("missing fork")?;
                r.thread = thread.text("id");
                if r.thread.is_empty() || r.thread.len() > 128 {
                    return Err("invalid fork id".into());
                }
                r.model = crate::wire::label(&result.text("model"));
                r.title = crate::wire::label(&thread.text("preview"));
                r.note("system", "Forked · independent conversation");
                match self.call(
                    Pending::Room(slot, Operation::LoadFork),
                    "thread/turns/list",
                    format!(
                        r#"{{"threadId":{},"limit":8,"sortDirection":"desc","itemsView":"full"}}"#,
                        quote(&r.thread)
                    ),
                ) {
                    Ok(()) => r.pending = true,
                    Err(e) => r.error(&e),
                }
            }
            Operation::LoadFork => {
                if let Some(data) = result.get("data") {
                    restore_turns(r, data, true);
                }
            }
            Operation::Open(prompt) => {
                let thread = result.get("thread").ok_or("missing Codex thread")?;
                r.thread = thread.text("id");
                if r.thread.is_empty() {
                    return Err("missing thread ID".into());
                }
                if r.thread.len() > 128 {
                    return Err("oversized Codex thread ID".into());
                }
                r.model = crate::wire::label(&result.text("model"));
                if let Some(text) = prompt {
                    if let Err(e) = self.submit(r, slot, &text) {
                        r.error(&e)
                    }
                } else {
                    if r.title.is_empty() {
                        r.title = crate::wire::label(&thread.text("preview"));
                    }
                    let page = result.get("initialTurnsPage");
                    let turns = page
                        .and_then(|p| p.get("data"))
                        .or_else(|| thread.get("turns"));
                    if let Some(turns) = turns {
                        restore_turns(r, turns, page.is_some());
                    }
                    r.note("system", "Resumed · recent turns only");
                }
            }
            Operation::Start => {
                if let Some(t) = result.get("turn")
                    && t.text("status") == "inProgress"
                {
                    r.turn = t.text("id");
                }
            }
            Operation::Steer | Operation::Interrupt => {}
        }
        Ok(Change::All)
    }
    fn question(
        &mut self,
        r: &mut Room,
        slot: usize,
        id: String,
        method: &str,
        p: Value<'_>,
    ) -> Result<(), String> {
        let mut fields = Vec::new();
        let mut details = String::new();
        if method == "item/tool/requestUserInput" {
            if let Some(qs) = p.get("questions") {
                for q in qs.children().map(|x| x.value) {
                    if q.get("isSecret").is_some_and(|x| x.raw() == b"true") {
                        return self.reject(&id);
                    }
                    let field = q.text("id");
                    if fields.len() >= 64 || field.len() > 256 {
                        return self.reject(&id);
                    }
                    fields.push(field);
                    let _ = writeln!(details, "{}  {}", q.text("header"), q.text("question"));
                    if let Some(options) = q.get("options") {
                        for o in options.children() {
                            let _ = writeln!(
                                details,
                                "  • {}  {}",
                                o.value.text("label"),
                                o.value.text("description")
                            );
                        }
                    }
                }
            }
            if fields.is_empty() {
                return self.reject(&id);
            }
        } else if matches!(
            method,
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval"
        ) {
            let _ = write!(details, "{method}\n{}", p.raw_id());
        } else {
            return self.reject(&id);
        }
        if r.question.is_some() || details.len() > 24 * 1024 {
            return self.reject(&id);
        }
        self.serial += 1;
        let token = self.serial;
        if fields.is_empty() {
            let _ = write!(details, "\n/allow {token}    /deny {token}");
        } else {
            let _ = write!(
                details,
                "\n/answer {token} TEXT    (separate answers with |)"
            );
        }
        self.questions.insert(token, Question { id, slot, fields });
        r.question = Some(token);
        r.note("request", &details);
        Ok(())
    }
    fn reject(&self, id: &str) -> Result<(), String> {
        self.send(format!(r#"{{"id":{id},"error":{{"code":-32601,"message":"Request not supported by this client"}}}}"#))
    }
    fn resolve(&mut self, r: &mut Room, slot: usize, arg: &str) -> Result<(), String> {
        let mut words = arg.splitn(3, ' ');
        let op = words.next().unwrap_or("");
        let token = words
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or("include the request number")?;
        let q = self
            .questions
            .get(&token)
            .filter(|q| q.slot == slot && r.question == Some(token))
            .ok_or("request no longer pending here")?;
        let id = &q.id;
        let answer =
            if q.fields.is_empty() && matches!(op, "allow" | "deny") && words.next().is_none() {
                let choice = if op == "allow" { "accept" } else { "decline" };
                format!(r#"{{"decision":"{choice}"}}"#)
            } else if op == "answer" && !q.fields.is_empty() {
                let answers: Vec<_> = words
                    .next()
                    .unwrap_or("")
                    .split('|')
                    .map(str::trim)
                    .collect();
                if answers.len() != q.fields.len() || answers.contains(&"") {
                    return Err("provide one answer per question".into());
                }
                let result = q
                    .fields
                    .iter()
                    .zip(answers)
                    .map(|(k, v)| format!(r#"{}:{{"answers":[{}]}}"#, quote(k), quote(v)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(r#"{{"answers":{{{result}}}}}"#)
            } else {
                return Err("wrong response for request".into());
            };
        self.send(format!(r#"{{"id":{id},"result":{answer}}}"#))?;
        self.questions.remove(&token);
        r.question = None;
        r.note("system", &format!("Request {token} · {op}"));
        Ok(())
    }
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "assemble display text from a single bounded RPC item"
)]
fn render_item(item: Value<'_>, complete: bool) -> Option<(&'static str, String)> {
    let (kind, text) = match item.text("type").as_str() {
        "userMessage" => (
            "you",
            item.get("content")
                .map(|a| {
                    a.children()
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
                    "\n{}  {}",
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
        "mcpToolCall" => (
            "tool",
            format!(
                "{} / {}   {}",
                item.text("server"),
                item.text("tool"),
                item.text("status")
            ),
        ),
        "webSearch" => ("web", item.text("query")),
        _ => return None,
    };
    Some((kind, text))
}
#[expect(
    clippy::disallowed_types,
    reason = "reverse a bounded window of recent turns for display"
)]
fn restore_turns(r: &mut Room, turns: Value<'_>, descending: bool) {
    let mut batch: Vec<_> = turns.children().take(16).map(|c| c.value).collect();
    if descending {
        batch.reverse()
    }
    for turn in batch {
        let id = turn.text("id");
        if turn.text("status") == "inProgress" {
            r.turn = id.clone()
        }
        if let Some(list) = turn.get("items") {
            for item in list.children() {
                record(r, &id, item.value, true);
            }
        }
    }
}
fn record(r: &mut Room, turn: &str, item: Value<'_>, complete: bool) {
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
fn page(thread: &str, v: Value<'_>) -> Result<data::Page, String> {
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
    reason = "at most 30 thread IDs and short labels"
)]
fn list_threads(v: Value<'_>) -> Result<String, String> {
    if let Some(e) = v.get("error") {
        return Err(e.text("message"));
    }
    let data = v
        .get("result")
        .and_then(|r| r.get("data"))
        .ok_or("missing thread list")?;
    let mut out = String::from("THREAD                                TITLE");
    for thread in data.children().take(30).map(|c| c.value) {
        let name = thread.text("name");
        let title = if name.is_empty() {
            thread.text("preview")
        } else {
            name
        };
        let _ = write!(
            out,
            "\n{:<36}  {}",
            crate::wire::label(&thread.text("id")),
            crate::wire::label(&title)
        );
    }
    Ok(out)
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "format one outbound operation or consume one bounded event"
)]
impl Provider for Codex {
    fn capabilities(&self) -> &str {
        "send steer interrupt resume recent fork history approvals questions usage"
    }
    fn key(&self) -> &str {
        "codex"
    }
    fn shutdown(&mut self) {
        let _ = self.tx.try_send(String::new());
    }

    fn page(&mut self, room: &Room, cursor: &str, reply: data::PageSender) -> Result<(), String> {
        if room.thread.is_empty() {
            return Err("start a conversation first".into());
        }
        let after = if cursor.is_empty() {
            String::from("null")
        } else {
            quote(cursor)
        };
        self.call(Pending::Page(room.thread.clone(),reply),"thread/turns/list",
            format!(r#"{{"threadId":{},"cursor":{after},"limit":8,"sortDirection":"desc","itemsView":"full"}}"#,quote(&room.thread)))
    }
    fn recent(&mut self, query: &str, reply: Recent) -> Result<(), String> {
        if query.len() > 4096 {
            return Err("title query too long".into());
        }
        let search = if query.is_empty() {
            String::new()
        } else {
            format!(r#","searchTerm":{}"#, quote(query))
        };
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        self.call(
            Pending::Recent(reply),
            "thread/list",
            format!(
                r#"{{"cwd":{},"limit":30,"sortKey":"updated_at","modelProviders":[]{search}}}"#,
                quote(cwd.to_str().ok_or("non-UTF8 working directory")?)
            ),
        )
    }

    fn act(&mut self, rooms: &mut [Room], slot: usize, a: Action<'_>) -> Result<(), String> {
        if let Action::Fork {
            parent,
            turn,
            before,
        } = a
        {
            let source = rooms.get(parent).ok_or("no such parent slot")?;
            if source.thread.is_empty() || turn.len() > 256 {
                return Err("invalid fork point".into());
            }
            let through = if before {
                if turn.is_empty() {
                    return Err("supply a turn ID".into());
                }
                format!(r#","beforeTurnId":{}"#, quote(turn))
            } else if turn.is_empty() {
                String::new()
            } else {
                format!(r#","lastTurnId":{}"#, quote(turn))
            };
            self.call(Pending::Room(slot,Operation::Fork),"thread/fork",
                format!(r#"{{"threadId":{},"excludeTurns":true,"deferGoalContinuation":true{through}}}"#,quote(&source.thread)))?;
            rooms[slot].pending = true;
            return Ok(());
        }
        let r = &mut rooms[slot];
        match a {
            Action::Fork { .. } => unreachable!(),
            Action::Send(text) if r.thread.is_empty() => {
                let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
                self.call(
                    Pending::Room(slot, Operation::Open(Some(text.into()))),
                    "thread/start",
                    format!(
                        r#"{{"cwd":{}}}"#,
                        quote(cwd.to_str().ok_or("non-UTF8 working directory")?)
                    ),
                )?;
                r.pending = true;
                r.failed = false;
            }
            Action::Resume(tid) => {
                if tid.len() > 128
                    || tid.is_empty()
                    || !tid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err("invalid thread id".into());
                }
                self.call(Pending::Room(slot, Operation::Open(None)), "thread/resume",
                    format!(r#"{{"threadId":{},"excludeTurns":true,"initialTurnsPage":{{"limit":8,"sortDirection":"desc","itemsView":"full"}}}}"#,quote(tid)))?;
                r.thread = tid.into();
                r.pending = true;
            }
            Action::Send(text) => {
                self.submit(r, slot, text)?;
                r.failed = false
            }
            Action::Interrupt => {
                if r.turn.is_empty() {
                    return Err("no active turn".into());
                }
                self.call(
                    Pending::Room(slot, Operation::Interrupt),
                    "turn/interrupt",
                    format!(
                        r#"{{"threadId":{},"turnId":{}}}"#,
                        quote(&r.thread),
                        quote(&r.turn)
                    ),
                )?;
            }
            Action::Answer(arg) => self.resolve(r, slot, arg)?,
        }
        Ok(())
    }
    fn event(&mut self, rooms: &mut [Room], line: &str) -> Result<Change, String> {
        let v = Value::parse(line.as_bytes()).map_err(|_| "invalid JSON from Codex")?;
        let method = v.text("method");
        if method.is_empty() {
            let id = v
                .get("id")
                .and_then(|v| v.raw_id().parse().ok())
                .ok_or("missing reply ID")?;
            return self.reply(rooms, id, v);
        }
        let Some(p) = v.get("params") else {
            return Ok(Change::None);
        };
        let tid = p.text("threadId");
        let Some(slot) = rooms
            .iter()
            .position(|r| !tid.is_empty() && r.thread == tid)
        else {
            if let Some(id) = v.get("id") {
                self.reject(&id.raw_id())?
            }
            return Ok(Change::None);
        };
        let r = &mut rooms[slot];
        if let Some(id) = v.get("id") {
            self.question(r, slot, id.raw_id(), &method, p)?;
            return Ok(Change::All);
        }
        match method.as_str() {
            "thread/tokenUsage/updated" => {
                if let Some(last) = p.get("tokenUsage").and_then(|x| x.get("last")) {
                    let count = |k| {
                        last.get(k)
                            .and_then(|n| n.raw_id().parse::<u64>().ok())
                            .unwrap_or(0)
                    };
                    r.usage = format!(
                        "{} in · {} cached · {} out",
                        count("inputTokens"),
                        count("cachedInputTokens"),
                        count("outputTokens")
                    );
                }
            }
            "turn/started" => {
                if let Some(t) = p.get("turn") {
                    r.turn = t.text("id");
                    r.failed = false;
                }
            }
            "turn/completed" => {
                if let Some(t) = p.get("turn") {
                    if !r.turn.is_empty() && r.turn != t.text("id") {
                        return Ok(Change::None);
                    }
                    r.turn.clear();
                    if let Some(n) = r.question.take() {
                        self.questions.remove(&n);
                    }
                    match t.text("status").as_str() {
                        "failed" => r.error(
                            &t.get("error")
                                .map(|e| e.text("message"))
                                .unwrap_or_else(|| "Turn failed".into()),
                        ),
                        "interrupted" => r.note("system", "Interrupted"),
                        _ => {}
                    }
                }
            }
            "serverRequest/resolved" => {
                if let Some(token) = r.question
                    && let Some(id) = p.get("requestId")
                    && self
                        .questions
                        .get(&token)
                        .is_some_and(|q| q.id == id.raw_id())
                {
                    self.questions.remove(&token);
                    r.question = None;
                }
            }
            "item/started" | "item/completed" => {
                if let Some(item) = p.get("item") {
                    record(r, &p.text("turnId"), item, method == "item/completed")
                }
                return Ok(Change::Slot(slot));
            }
            "item/agentMessage/delta" | "item/plan/delta" | "item/commandExecution/outputDelta" => {
                let key = p.text("itemId");
                if !key.is_empty() && key.len() <= 256 {
                    let kind = if method.starts_with("item/agent") {
                        "agent"
                    } else if method.starts_with("item/plan") {
                        "plan"
                    } else {
                        "command"
                    };
                    r.put_at(&p.text("turnId"), &key, kind, &p.text("delta"), true);
                }
                return Ok(Change::Slot(slot));
            }
            "error" => {
                if let Some(e) = p.get("error") {
                    r.error(&e.text("message"))
                }
            }
            _ => return Ok(Change::None),
        }
        Ok(Change::All)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_roundtrip() {
        let text = "🤝 é\n\r\t\u{0}\u{1b}\\\"";
        let encoded = quote(text);
        assert_eq!(
            crate::json::decode(Value::parse(encoded.as_bytes()).unwrap()),
            text
        );
    }
}
