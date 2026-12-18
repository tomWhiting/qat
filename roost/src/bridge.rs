//! External provider protocol. Run IDs disambiguate late output from a
//! previous turn in the same slot. An adapter never chooses another slot.
use crate::{
    data::catalog::{Choices, Kind, Listing},
    json::{Json, quote},
    model::{Action, Change, Provider, Room},
    wire,
};
use lodestone_json::Value;
use std::{
    io::{self, BufRead, Read},
    sync::mpsc::SyncSender,
};

#[expect(
    clippy::disallowed_types,
    reason = "one bounded command queue and two short provider labels"
)]
pub struct Bridge {
    tx: SyncSender<String>,
    name: String,
    capabilities: String,
    commands: Choices,
    models: Choices,
    serial: u64,
}
#[expect(clippy::disallowed_types, reason = "4 KiB adapter greeting")]
pub fn hello(tx: SyncSender<String>, mut reader: impl BufRead) -> io::Result<Bridge> {
    let mut line = String::new();
    reader.by_ref().take(4096).read_line(&mut line)?;
    let v =
        Value::parse(line.as_bytes()).map_err(|_| io::Error::other("invalid provider greeting"))?;
    let name = v.text("provider");
    if !line.ends_with('\n')
        || name.is_empty()
        || name.len() > 64
        || name == "demo"
        || name == "codex"
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        || !v.get("version").is_some_and(|n| n.raw() == b"1")
    {
        return Err(io::Error::other("expected a version 1 provider greeting"));
    }
    let mut capabilities = String::from("send");
    if let Some(caps) = v.get("capabilities") {
        for cap in caps.children().take(16) {
            let s = crate::json::decode(cap.value);
            if matches!(s.as_str(), "resume" | "steer" | "interrupt" | "usage") {
                capabilities.push(' ');
                capabilities.push_str(&s)
            }
        }
    }
    let mut choices = |key, kind, field, cap| {
        let mut rows = Choices::default();
        if let Some(list) = v.get(key) {
            for item in list.children().map(|entry| entry.value) {
                rows.push(
                    kind,
                    item.text(field),
                    String::new(),
                    &item.text("description"),
                );
            }
            capabilities.push_str(cap);
        }
        rows
    };
    let commands = choices("commands", Kind::Skill, "name", " skills");
    let models = choices("models", Kind::Model, "id", " models");
    // Observation is exclusive. An adapter cannot advertise writes alongside it.
    if v.get("capabilities")
        .is_some_and(|caps| caps.children().any(|c| c.value.equals_str("observe")))
    {
        capabilities = "observe".into();
    }
    Ok(Bridge {
        tx,
        name,
        capabilities,
        commands,
        models,
        serial: 0,
    })
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded prompt or event and a short run identifier per action"
)]
impl Provider for Bridge {
    fn key(&self) -> &str {
        &self.name
    }
    fn capabilities(&self) -> &str {
        &self.capabilities
    }
    fn shutdown(&mut self) {
        let _ = self.tx.try_send(String::new());
    }
    fn discover(&mut self, _: &Room, kind: Kind, reply: Listing) -> Result<(), String> {
        let choices = match kind {
            Kind::Skill => &self.commands,
            Kind::Model => &self.models,
        };
        let _ = reply.send(Ok(choices.clone()));
        Ok(())
    }
    fn act(&mut self, rooms: &mut [Room], slot: usize, action: Action<'_>) -> Result<(), String> {
        let r = &mut rooms[slot];
        let supports = |op| self.capabilities.split_whitespace().any(|c| c == op);
        if supports("observe") {
            let Action::Resume(id) = action else {
                return Err("read-only observer".into());
            };
            if !valid(id) {
                return Err("invalid observation ID".into());
            }
            self.serial += 1;
            let run = format!("r{}-{}", std::process::id(), self.serial);
            self.tx
                .try_send(format!(
                    r#"{{"op":"observe","slot":{},"run":{},"thread":{}}}"#,
                    slot + 1,
                    quote(&run),
                    quote(id)
                ))
                .map_err(|_| "provider writer full or closed")?;
            r.observer = Some(run);
            r.thread = id.into();
            r.title = wire::label(id);
            r.model = self.name.clone();
            return Ok(());
        }
        let mut fields = String::new();
        let mut display = String::new();
        let (op, text) = match action {
            Action::Resume(id) if supports("resume") => {
                if !valid(id) {
                    return Err("invalid thread ID".into());
                }
                r.thread = id.into();
                r.model = self.name.clone();
                r.note(
                    "system",
                    "Provider conversation selected · resumes on next send",
                );
                return Ok(());
            }
            Action::Send(text) if r.turn.is_empty() => ("send", text),
            Action::Skill { name, text } if r.turn.is_empty() => {
                if self.commands.find(name).is_none() {
                    return Err("unknown provider command".into());
                }
                fields = format!(r#","command":{}"#, quote(name));
                display = format!("/skill {name} {text}");
                ("send", text)
            }
            Action::Skill { .. } => return Err("wait until the active turn finishes".into()),
            Action::Send(text) if supports("steer") => ("steer", text),
            Action::Interrupt if !r.turn.is_empty() && supports("interrupt") => ("interrupt", ""),
            _ => return Err(format!("{} supports {}", self.name, self.capabilities)),
        };
        self.serial += 1;
        let run = if op == "send" {
            if let Some(id) = &r.selected {
                fields.push_str(&format!(r#","model":{}"#, quote(id)));
            }
            format!("r{}-{}", std::process::id(), self.serial)
        } else {
            r.turn.clone()
        };
        self.tx
            .try_send(format!(
                r#"{{"op":"{op}","slot":{},"run":{},"thread":{},"text":{}{fields}}}"#,
                slot + 1,
                quote(&run),
                quote(&r.thread),
                quote(text)
            ))
            .map_err(|_| "provider writer full or closed")?;
        r.turn = run.clone();
        r.model = self.name.clone();
        if op != "interrupt" {
            r.failed = false;
            let text = if display.is_empty() { text } else { &display };
            r.put_at(&run, &format!("prompt-{}", self.serial), "you", text, false);
        }
        Ok(())
    }
    fn event(&mut self, rooms: &mut [Room], line: &str) -> Result<Change, String> {
        let v = Value::parse(line.as_bytes()).map_err(|_| "invalid provider JSON")?;
        let run = v.text("run");
        let Some(slot) = rooms
            .iter()
            .position(|r| !run.is_empty() && (r.turn == run || r.observer.as_ref() == Some(&run)))
        else {
            return Ok(Change::None);
        };
        let thread = v.text("thread");
        let observed = rooms[slot].observer.is_some();
        if observed && rooms[slot].thread != thread {
            return Ok(Change::None);
        }
        if !thread.is_empty()
            && (!valid(&thread)
                || rooms
                    .iter()
                    .enumerate()
                    .any(|(n, r)| n != slot && r.thread == thread)
                || (!rooms[slot].thread.is_empty() && rooms[slot].thread != thread))
        {
            let r = &mut rooms[slot];
            r.error("Provider reported an inconsistent thread ID");
            r.turn.clear();
            return Ok(Change::All);
        }
        let r = &mut rooms[slot];
        let new = !thread.is_empty() && r.thread.is_empty();
        if new {
            r.thread = thread;
        }
        let event = v.text("event");
        if observed && matches!(event.as_str(), "done" | "error") {
            r.observer = Some(String::new());
        }
        match event.as_str() {
            "session" if observed => {
                r.agent = wire::label(&v.text("agent"));
                r.title = wire::label(&v.text("title"));
                r.dropped |= v.get("partial").is_some_and(|x| x.raw() == b"true");
            }
            "session" => {}
            "delta" | "item" => {
                let kind = match v.text("kind").as_str() {
                    "you" if observed => "you",
                    "command" => "command",
                    "files" => "files",
                    "plan" => "plan",
                    "tool" => "tool",
                    "system" => "system",
                    _ => "agent",
                };
                let id = v.text("id");
                if !valid(&id) {
                    return Err("provider item needs an id".into());
                }
                if observed {
                    let turn = v.text("turn");
                    let at = v
                        .get("at")
                        .and_then(|x| x.raw_id().parse::<u64>().ok())
                        .filter(|t| *t > 0);
                    r.record_at(
                        if valid(&turn) { &turn } else { "" },
                        &id,
                        kind,
                        &v.text("text"),
                        event == "delta",
                        at,
                    );
                } else {
                    r.put_at(&run, &id, kind, &v.text("text"), event == "delta");
                }
                if !new {
                    return Ok(Change::Slot(slot));
                }
            }
            "usage" => r.usage = wire::label(&v.text("text")),
            "error" => {
                r.error(&v.text("text"));
                r.turn.clear();
            }
            "done" => {
                r.turn.clear();
                if v.text("status") == "interrupted" {
                    r.pause();
                    r.note("system", "Interrupted")
                }
            }
            _ => return Ok(Change::None),
        }
        Ok(Change::All)
    }
}
fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control)
}
