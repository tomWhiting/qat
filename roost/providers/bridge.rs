//! External provider protocol. Run IDs disambiguate late output from a
//! previous turn in the same slot. An adapter never chooses another slot.
mod activity;
mod tools;
use crate::{
    data::catalog::{Choices, Kind, Listing},
    json::{Json, quote},
    model::{
        Action, CONTROL_LIMIT, CONTROL_TIMEOUT, Change, Provider, REFERENCE_TIMEOUT, Recent,
        Reference, Room,
    },
    wire,
};
use lodestone_json::Value;
use std::{
    io::{self, BufRead, Read},
    sync::mpsc::SyncSender,
    time::Instant,
};

#[expect(
    clippy::disallowed_types,
    reason = "one writer queue, 64 private replies and one approval per live slot"
)]
pub struct Bridge {
    tx: SyncSender<String>,
    name: String,
    capabilities: String,
    commands: Choices,
    models: Choices,
    serial: u64,
    controls: harness_wire::Calls<String, Reply, 64>,
    dynamic_models: bool,
    dynamic_skills: bool,
    // One outstanding question per slot. The owner may be a provider follow-up.
    approvals: Vec<(usize, String, String)>,
}
enum Reply {
    Data(Recent),
    Text(Recent),
    Prepared(usize),
    Tasks(Recent),
    Catalog(Kind, Listing),
}
// A reference reply can retire a draft. Decode the complete string or
// refuse it, never accept an intact-looking prefix. The event and run
// were matched above; repeated fields would make that match ambiguous.
#[expect(
    clippy::disallowed_types,
    reason = "one bounded reference result, moved into its reply channel"
)]
fn reference_reply(frame: Value<'_>, touchstone: bool) -> Result<String, String> {
    let invalid = || String::from("invalid reference reply");
    for name in ["event", "run", "result", "error"] {
        if frame
            .children()
            .filter(|field| field.key.is_some_and(|k| k.equals_str(name)))
            .nth(1)
            .is_some()
        {
            return Err(invalid());
        }
    }
    let (data, ok) = match (frame.get("result"), frame.get("error")) {
        (Some(result), None) => (result, true),
        (None, Some(error)) => (error, false),
        _ => return Err(invalid()),
    };
    if !touchstone && data.raw().len() > CONTROL_LIMIT {
        return Err("control result exceeds 1 MiB".into());
    }
    let mut bytes = Vec::new();
    data.decode(|_, chunk| bytes.extend_from_slice(chunk))
        .map_err(|_| invalid())?;
    let text = String::from_utf8(bytes).map_err(|_| invalid())?;
    if ok { Ok(text) } else { Err(text) }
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
            if matches!(
                s.as_str(),
                "resume"
                    | "history"
                    | "recent"
                    | "background"
                    | "steer"
                    | "interrupt"
                    | "usage"
                    | "control"
                    | "approval"
                    | "effort"
                    | "permissions"
                    | "stage-permission"
                    | "stage-effort"
                    | "prepare"
                    | "tasks"
                    | "turns"
                    | "references"
                    | "timeline"
            ) {
                capabilities.push(' ');
                capabilities.push_str(&s)
            }
        }
    }
    let dynamic_skills = v.get("commands").is_none()
        && v.get("capabilities").is_some_and(|caps| {
            caps.children()
                .take(16)
                .any(|c| c.value.equals_str("skills"))
        });
    if dynamic_skills {
        capabilities.push_str(" skills");
    }
    let dynamic_models = v.get("capabilities").is_some_and(|caps| {
        caps.children()
            .take(16)
            .any(|c| c.value.equals_str("models"))
    }) && v.get("models").is_none();
    if dynamic_models {
        capabilities.push_str(" models");
    }
    let commands = if v.get("commands").is_some() {
        capabilities.push_str(" skills");
        Choices::skills(&line).map_err(io::Error::other)?
    } else {
        Choices::default()
    };
    let models = if v.get("models").is_some() {
        capabilities.push_str(" models");
        Choices::models(&line).map_err(io::Error::other)?
    } else {
        Choices::default()
    };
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
        dynamic_models,
        dynamic_skills,
        models,
        serial: 0,
        controls: Default::default(),
        approvals: Default::default(),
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
    fn prepare(&mut self, slot: usize) {
        if self.offers("prepare") {
            // Speculative. Failure must not block or consume the first prompt.
            let _ = self.request("prepare", slot, "", Reply::Prepared(slot));
        }
    }
    fn tasks(&mut self, room: &Room, slot: usize, reply: Recent) -> Result<(), String> {
        if !self.offers("tasks") {
            return Err("provider does not report background tasks".into());
        }
        self.request("tasks", slot, &room.thread, Reply::Tasks(reply))
    }
    fn configure(
        &mut self,
        room: &Room,
        slot: usize,
        setting: &str,
        value: &str,
        reply: Recent,
    ) -> Result<(), String> {
        let capability = match setting {
            "permission" => "permissions",
            "effort" => "effort",
            _ => return Err("unknown setting".into()),
        };
        if !self
            .capabilities
            .split_whitespace()
            .any(|c| c == capability)
        {
            return Err("provider does not support this setting".into());
        }
        let now = Instant::now();
        self.controls.poll(now, |_| {});
        self.serial += 1;
        let run = format!("c{}-{}", std::process::id(), self.serial);
        self.controls.dispatch(run,Reply::Data(reply),Some(now+CONTROL_TIMEOUT),|id|{
            self.tx.try_send(format!(r#"{{"op":"configure","slot":{},"thread":{},"run":{},"setting":{},"value":{}}}"#,slot+1,quote(&room.thread),quote(id),quote(setting),quote(value))).map_err(|_|"provider writer full or closed")
        })?;
        Ok(())
    }
    fn control(
        &mut self,
        room: &Room,
        slot: usize,
        method: &str,
        params: &str,
        reply: Recent,
    ) -> Result<(), String> {
        if !self.capabilities.split_whitespace().any(|c| c == "control") {
            return Err("provider does not support native controls".into());
        }
        let now = Instant::now();
        self.controls.poll(now, |_| {});
        self.serial += 1;
        let run = format!("c{}-{}", std::process::id(), self.serial);
        self.controls.dispatch(run,Reply::Data(reply),Some(now+CONTROL_TIMEOUT),|id|{
            self.tx.try_send(format!(
                r#"{{"op":"control","slot":{},"thread":{},"run":{},"method":{},"params":{params}}}"#,
                slot+1,quote(&room.thread),quote(id),quote(method)
            )).map_err(|_|"provider writer full or closed")
        })?;
        Ok(())
    }
    fn reference(
        &mut self,
        room: &Room,
        slot: usize,
        request: Reference<'_>,
        reply: Recent,
    ) -> Result<(), String> {
        if !self.offers("references") {
            return Err(format!("{} does not offer Touchstone actions", self.name));
        }
        let mut fields = String::new();
        if let Some(run) = request.latest {
            fields.push_str(&format!(r#","latest":{}"#, quote(run)));
        }
        if !request.selection.is_empty() {
            fields.push_str(r#","selection":["#);
            for (n, item) in request.selection.iter().enumerate() {
                if n != 0 {
                    fields.push(',');
                }
                fields.push_str(&format!(
                    r#"{{"run":{},"id":{}"#,
                    quote(item.run),
                    quote(item.id)
                ));
                if let Some(text) = item.text {
                    fields.push_str(&format!(r#","text":{}"#, quote(text)));
                }
                if let Some(span) = &item.bytes {
                    fields.push_str(&format!(r#","start":{},"end":{}"#, span.start, span.end));
                }
                fields.push('}');
            }
            fields.push(']');
        }
        let now = Instant::now();
        self.controls.poll(now, |_| {});
        self.serial += 1;
        let run = format!("c{}-{}", std::process::id(), self.serial);
        self.controls.dispatch(
            run,
            Reply::Text(reply),
            Some(now + REFERENCE_TIMEOUT),
            |id| {
                self.tx
                    .try_send(format!(
                        r#"{{"op":"reference","slot":{},"run":{},"thread":{},"action":{},"argument":{}{fields}}}"#,
                        slot + 1,
                        quote(id),
                        quote(&room.thread),
                        quote(request.action),
                        quote(request.argument)
                    ))
                    .map_err(|_| "provider writer full or closed")
            },
        )?;
        Ok(())
    }
    fn recent(
        &mut self,
        request: crate::data::sessions::Query<'_>,
        reply: Recent,
    ) -> Result<(), String> {
        if !self.capabilities.split_whitespace().any(|c| c == "recent") {
            return Err("provider does not offer saved sessions".into());
        }
        let now = Instant::now();
        self.controls.poll(now, |_| {});
        self.serial += 1;
        let run = format!("c{}-{}", std::process::id(), self.serial);
        self.controls.dispatch(
            run,
            Reply::Data(reply),
            Some(now + std::time::Duration::from_secs(8)),
            |id| {
                self.tx
                    .try_send(format!(
                        r#"{{"op":"sessions","run":{},"all":{},"cursor":{},"query":{}}}"#,
                        quote(id),
                        request.all,
                        quote(request.cursor),
                        quote(request.text)
                    ))
                    .map_err(|_| "provider writer full or closed")
            },
        )?;
        Ok(())
    }
    fn discover(
        &mut self,
        room: &Room,
        slot: usize,
        kind: Kind,
        reply: Listing,
    ) -> Result<(), String> {
        let (op, dynamic) = match kind {
            Kind::Skill => ("skills", self.dynamic_skills),
            Kind::Model => ("models", self.dynamic_models),
        };
        if dynamic && self.capabilities != "observe" {
            let now = Instant::now();
            self.controls.poll(now, |_| {});
            self.serial += 1;
            let run = format!("c{}-{}", std::process::id(), self.serial);
            return self
                .controls
                .dispatch(
                    run,
                    Reply::Catalog(kind, reply),
                    Some(now + crate::data::catalog::TIMEOUT),
                    |id| {
                        self.tx
                            .try_send(format!(
                                r#"{{"op":"{op}","slot":{},"run":{},"thread":{}}}"#,
                                slot + 1,
                                quote(id),
                                quote(&room.thread)
                            ))
                            .map_err(|_| "provider writer full or closed")
                    },
                )
                .map_err(Into::into);
        }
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
        if let Action::Answer(arg) = action {
            let (op, number) = arg.split_once(' ').ok_or("expected allow N or deny N")?;
            let token = number
                .parse::<u64>()
                .map_err(|_| "expected request number")?;
            let index = self
                .approvals
                .iter()
                .position(|(n, _, _)| *n == slot && r.question == Some(token))
                .ok_or("request no longer pending here")?;
            let allow = match op {
                "allow" => true,
                "deny" => false,
                _ => return Err("expected allow N or deny N".into()),
            };
            self.tx
                .try_send(format!(
                    r#"{{"op":"answer","slot":{},"run":{},"id":{},"allow":{allow}}}"#,
                    slot + 1,
                    quote(&self.approvals[index].1),
                    quote(&self.approvals[index].2)
                ))
                .map_err(|_| "provider writer full or closed")?;
            self.approvals.swap_remove(index);
            r.question = None;
            r.note(
                "system",
                if allow {
                    "Approval sent"
                } else {
                    "Denial sent"
                },
            );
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
                if supports("history") {
                    self.serial += 1;
                    let run = format!("h{}-{}", std::process::id(), self.serial);
                    self.tx
                        .try_send(format!(
                            r#"{{"op":"history","slot":{},"run":{},"thread":{}}}"#,
                            slot + 1,
                            quote(&run),
                            quote(id)
                        ))
                        .map_err(|_| "provider writer full or closed")?;
                    r.turn = run;
                } else {
                    r.note(
                        "system",
                        "Provider conversation selected · resumes on next send",
                    );
                }
                return Ok(());
            }
            Action::Send(text) if r.turn.is_empty() => ("send", text),
            Action::Skill { name, text } if r.turn.is_empty() => {
                if r.skills.find(name).is_none() {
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
            if supports("stage-effort")
                && let Some(level) = &r.next_effort
            {
                fields.push_str(&format!(r#","effort":{}"#, quote(level)));
            }
            if supports("stage-permission")
                && let Some(policy) = &r.next_permission
            {
                fields.push_str(&format!(r#","permission":{}"#, quote(policy)));
            }
            if self.name == "touchstone" {
                let at = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|_| "invalid clock")?;
                format!("r{}-{}-{}", std::process::id(), self.serial, at.as_nanos())
            } else {
                format!("r{}-{}", std::process::id(), self.serial)
            }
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
        if r.model.is_empty() {
            r.model = self.name.clone();
        }
        if op != "interrupt" {
            r.failed = false;
            let text = if display.is_empty() { text } else { &display };
            let key = if self.name == "touchstone" {
                "prompt-user".into()
            } else {
                format!("prompt-{}", self.serial)
            };
            r.put_at(&run, &key, "you", text, false);
        }
        Ok(())
    }
    fn event(&mut self, rooms: &mut [Room], line: &str) -> Result<Change, String> {
        let v = Value::parse(line.as_bytes()).map_err(|_| "invalid provider JSON")?;
        let run = v.text("run");
        if run.starts_with('c') && v.get("event").is_some_and(|e| e.equals_str("control")) {
            // An invalid escape can leave text() with a valid run prefix.
            // Don't consume the actual pending call on that prefix.
            if !v.get("run").is_some_and(|id| id.equals_str(&run)) {
                return Ok(Change::None);
            }
            if let Some(reply) = self.controls.resolve(&run, Instant::now(), |_| {}) {
                let result = || match (v.get("result"), v.get("error")) {
                    (Some(data), None)
                        if self.name == "touchstone" || data.raw().len() <= CONTROL_LIMIT =>
                    {
                        Ok(data.raw_id())
                    }
                    (Some(_), None) => Err("control result exceeds 1 MiB".into()),
                    (None, Some(error))
                        if self.name == "touchstone" || error.raw().len() <= CONTROL_LIMIT =>
                    {
                        Err(crate::json::decode(error))
                    }
                    _ => Err("invalid control reply".into()),
                };
                match reply {
                    Reply::Prepared(slot) => {
                        if let Ok(raw) = result()
                            && let Some(room) = rooms.get_mut(slot)
                            && activity::prepared(room, &raw)
                        {
                            return Ok(Change::All);
                        }
                    }
                    Reply::Tasks(tx) => {
                        let _ = tx.try_send(result().and_then(|s| activity::snapshot(&s)));
                    }
                    Reply::Data(tx) => {
                        let _ = tx.try_send(result());
                    }
                    Reply::Text(tx) => {
                        let _ = tx.try_send(reference_reply(v, self.name == "touchstone"));
                    }
                    Reply::Catalog(kind, tx) => {
                        let _ = tx.try_send(result().and_then(|s| match kind {
                            Kind::Model => Choices::models(&s),
                            Kind::Skill => Choices::skills(&s),
                        }));
                    }
                }
            }
            return Ok(Change::None);
        }
        if let Some(change) = self.activity(rooms, &run, v) {
            return Ok(change);
        }
        // Process activity can outlive the turn that started it.
        if v.get("event").is_some_and(|e| e.equals_str("background"))
            && self
                .capabilities
                .split_whitespace()
                .any(|c| c == "background")
        {
            let id = v.text("thread");
            if !id.is_empty()
                && let Some(r) = rooms.iter_mut().find(|r| r.thread == id)
            {
                r.background_hold = !v.get("hold").is_some_and(|h| h.raw() == b"false");
                return Ok(Change::All);
            }
            return Ok(Change::None);
        }
        let Some(slot) = rooms.iter().position(|r| {
            !run.is_empty()
                && (r.turn == run
                    || r.observer.as_ref() == Some(&run)
                    || r.follow_up.as_ref() == Some(&run))
        }) else {
            return Ok(Change::None);
        };
        let thread = v.text("thread");
        let observed = rooms[slot].observer.is_some();
        // Only a host-issued history request or observer can supply past
        // speaker, time and turn identities. Live responses cannot impersonate users.
        let historical = observed || run.starts_with('h');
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
            self.close_question(slot, r, &run);
            r.error("Provider reported an inconsistent thread ID");
            r.turn.clear();
            return Ok(Change::All);
        }
        let r = &mut rooms[slot];
        // An adapter is not asked for older history again, so what leaves
        // this room's window is written to a file and not dropped. A slot
        // that follows another program's record keeps the window alone:
        // that record is the history and may grow for as long as it runs.
        r.whole = r.whole || r.observer.is_none();
        let new = !thread.is_empty() && r.thread.is_empty();
        if new {
            r.thread = thread;
        }
        let event = v.text("event");
        if matches!(event.as_str(), "done" | "error") {
            self.close_question(slot, r, &run);
        }
        if observed && matches!(event.as_str(), "done" | "error") {
            r.observer = Some(String::new());
        }
        match event.as_str() {
            "approval"
                if !observed
                    && self
                        .capabilities
                        .split_whitespace()
                        .any(|c| c == "approval") =>
            {
                let id = v.text("id");
                let text = v.text("text");
                if !valid(&id)
                    || r.question.is_some()
                    || text.trim().is_empty()
                    || text.len() > 24 * 1024
                {
                    return Err("invalid or overlapping permission request".into());
                }
                self.serial += 1;
                let n = self.serial;
                r.question = Some(n);
                self.approvals.push((slot, run.clone(), id));
                r.note("request", &format!("{text}\n/allow {n}    /deny {n}"));
            }
            "cancelled" if !observed => {
                let id = v.text("id");
                let Some(i) = self
                    .approvals
                    .iter()
                    .position(|(n, owner, key)| *n == slot && *owner == run && *key == id)
                else {
                    return Ok(Change::None);
                };
                self.approvals.swap_remove(i);
                r.question = None;
                r.note("system", "Request closed");
            }
            "session" if observed => {
                r.agent = wire::label(&v.text("agent"));
                r.title = wire::label(&v.text("title"));
                r.dropped |= v.get("partial").is_some_and(|x| x.raw() == b"true");
            }
            "session" | "settings" if !observed => {
                activity::settings(r, v);
            }
            "skills_changed" if !observed => {
                r.generation += 1;
                r.skills = Choices::default();
            }
            "delta" | "item" => {
                let kind = match v.text("kind").as_str() {
                    "you" if historical => "you",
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
                // A file and a byte range stand in place of the text. Roost
                // records where the bytes are and reads none of them here.
                if let Some(file) = v.get("file") {
                    let turn = v.text("turn");
                    let scope = if !historical {
                        run.as_str()
                    } else if valid(&turn) {
                        turn.as_str()
                    } else {
                        ""
                    };
                    let at = v
                        .get("at")
                        .and_then(|x| x.raw_id().parse::<u64>().ok())
                        .filter(|t| historical && *t > 0);
                    let range = tools::range(v);
                    if event != "item"
                        || !file.raw().starts_with(b"\"")
                        || !range.is_some_and(|range| {
                            r.file_at(scope, &id, kind, &crate::json::decode(file), range, at)
                        })
                    {
                        return Err(
                            "provider item needs a regular file that holds start..end".into()
                        );
                    }
                } else if historical {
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
            // A call and its result share the provider's call ID.
            "tool" => {
                let turn = v.text("turn");
                let at = v
                    .get("at")
                    .and_then(|x| x.raw_id().parse::<u64>().ok())
                    .filter(|t| historical && *t > 0);
                let scope = if !historical {
                    run.as_str()
                } else if valid(&turn) {
                    turn.as_str()
                } else {
                    ""
                };
                if !tools::record(r, scope, v, at, ("", "")) {
                    return Err("provider tool event needs an id and, if it names one, a regular file that holds start..end".into());
                }
                if !new {
                    return Ok(Change::Slot(slot));
                }
            }
            "usage" => r.usage = wire::label(&v.text("text")),
            "error" => {
                if !observed {
                    r.settle(&run);
                }
                r.error(&v.text("text"));
                r.turn.clear();
            }
            "done" => {
                if !observed {
                    r.settle(&run);
                }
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

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded fixtures"
)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, sync_channel};

    const GREETING: &[u8] =
        b"{\"version\":1,\"provider\":\"keeper\",\"capabilities\":[\"resume\"]}\n";

    #[test]
    fn a_valid_prefix_does_not_confirm_a_private_save() {
        let (tx, rx) = sync_channel(8);
        let greeting =
            b"{\"version\":1,\"provider\":\"touchstone\",\"capabilities\":[\"references\"]}\n";
        let mut bridge = hello(tx, greeting.as_slice()).unwrap();
        let mut rooms = [Room::default()];
        let mut submit = |tail: &str| {
            let (tx, kept) = sync_channel(1);
            bridge
                .reference(
                    &rooms[0],
                    0,
                    Reference {
                        action: "revise",
                        argument: "base typed",
                        latest: None,
                        selection: &[],
                    },
                    tx,
                )
                .unwrap();
            let request = rx.try_recv().unwrap();
            let run = Value::parse(request.as_bytes()).unwrap().text("run");
            // A broken ID sharing the entire pending prefix is not that call.
            let other =
                format!(r#"{{"event":"control","run":"{run}\ud800x","result":"wrong job"}}"#);
            bridge.event(&mut rooms, &other).unwrap();
            assert!(kept.try_recv().is_err());
            let line = format!(r#"{{"event":"control","run":"{run}",{tail}}}"#);
            bridge.event(&mut rooms, &line).unwrap();
            kept.try_recv().unwrap()
        };
        let saved = "Saved aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        for tail in [
            format!(r#""result":"{saved}\ud800not confirmed""#),
            format!(r#""result":"{saved}","result":"another revision""#),
            format!(r#""result":"{saved}","res\u0075lt":null"#),
            format!(r#""result":"{saved}","error":"failure""#),
            format!(r#""result":"{saved}","run":"unrelated""#),
            format!(r#""result":"{saved}","event":"failure""#),
            r#""result":42"#.into(),
        ] {
            assert!(submit(&tail).is_err(), "accepted: {tail}");
        }
        assert_eq!(
            submit(r#""error":"Note changed""#).unwrap_err(),
            "Note changed"
        );
        assert_eq!(
            submit(r#""result":"done \ud83d\udc15""#).unwrap(),
            "done 🐕"
        );
        assert_eq!(submit(&format!(r#""result":"{saved}""#)).unwrap(), saved);
    }

    fn started() -> (Bridge, Vec<Room>, String, Receiver<String>) {
        let (tx, rx) = sync_channel(8);
        let mut bridge = hello(tx, GREETING).unwrap();
        let mut rooms = vec![Room::default()];
        bridge.act(&mut rooms, 0, Action::Send("hello")).unwrap();
        let run = Value::parse(rx.try_recv().unwrap().as_bytes())
            .unwrap()
            .text("run");
        (bridge, rooms, run, rx)
    }

    fn fixture(name: &str, text: &str) -> String {
        let dir = std::env::temp_dir().join(format!("roost-bridge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path.into_os_string().into_string().unwrap()
    }

    /// The file is sparse. The bridge asks once whether it holds the range,
    /// records where the bytes are and reads none of them.
    #[test]
    fn an_item_naming_a_file_is_held_by_position() {
        let (mut bridge, mut rooms, run, _rx) = started();
        let path = fixture("answer.md", "");
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_len(200_003).unwrap();
        let mut event = |rest: &str| {
            bridge.event(
                &mut rooms,
                &format!(r#"{{"event":"item","run":"{run}","id":"answer","kind":"agent",{rest}}}"#),
            )
        };
        assert!(matches!(
            event(r#""text":"a preview""#),
            Ok(Change::Slot(0))
        ));
        let sent = event(&format!(r#""file":"{path}","start":3,"end":200003"#));
        assert!(matches!(sent, Ok(Change::Slot(0))));
        let past = format!(r#""file":"{path}","start":3,"end":200004"#);
        let vast = format!(r#""file":"{path}","start":0,"end":18446744073709551615"#);
        for bad in [
            past.as_str(),
            vast.as_str(),
            r#""file":"/nowhere/answer.md","start":0,"end":1"#,
            r#""file":"/nowhere/answer.md","start":0,"end":18446744073709551615"#,
            r#""file":"relative.md","start":0,"end":1"#,
            r#""file":"/a.md","start":2,"end":1"#,
            r#""file":"/a.md","start":0"#,
            r#""file":"/a.md","start":"0","end":"1""#,
            r#""file":7,"start":0,"end":1"#,
            r#""file":"/a.md","start":-1,"end":1"#,
        ] {
            assert!(event(bad).is_err(), "{bad}");
        }
        let delta = format!(
            r#"{{"event":"delta","run":"{run}","id":"more","kind":"agent","file":"/a.md","start":0,"end":1}}"#
        );
        assert!(bridge.event(&mut rooms, &delta).is_err());
        // The prompt and the answer. The file takes the preview's place as
        // one entry, whatever its length.
        let room = &rooms[0];
        assert_eq!(room.entries.len(), 2);
        let answer = &room.entries[1];
        let source = answer.source.as_ref().unwrap();
        assert!(*source.path == *path && source.item == (3..200_003));
        assert_eq!((source.page.clone(), source.count()), (3..200_003, 4));
        assert!(!answer.gone && !answer.clipped && answer.body.is_empty());
        assert!(answer.key == "answer" && answer.turn == run && room.whole);
    }

    /// The record holds the head of the output and names the file. The
    /// export a search reads carries every byte, a bounded page at a time.
    #[test]
    fn tool_output_naming_a_file_stays_in_the_file_and_is_exported_whole() {
        let (mut bridge, mut rooms, run, _rx) = started();
        let long: String = (0..9000).map(|n| format!("row {n:04}\n")).collect();
        let path = fixture("output", &format!("HEAD{long}TAIL"));
        let mut event = |id: &str, rest: &str| {
            bridge.event(
                &mut rooms,
                &format!(
                    r#"{{"event":"tool","run":"{run}","id":"{id}","name":"Shell","status":"completed",{rest}}}"#
                ),
            )
        };
        let short = format!(r#""file":"{path}","start":4,"end":22"#);
        assert!(event("short", &short).is_ok());
        let whole = format!(r#""file":"{path}","start":4,"end":{}"#, 4 + long.len());
        assert!(event("whole", &whole).is_ok());
        assert!(event("bad", r#""file":"relative","start":0,"end":1"#).is_err());
        // A file that does not hold the range refuses the event.
        let missing = r#""file":"/nowhere/output","start":0,"end":9"#;
        assert!(event("missing", missing).is_err());
        let past = format!(r#""file":"{path}","start":4,"end":{}"#, long.len() + 9);
        assert!(event("past", &past).is_err());
        let body = |key: &str| {
            let entry = rooms[0].entries.iter().find(|m| m.key == key).unwrap();
            entry.body.clone()
        };
        assert!(
            body("short").ends_with("\nrow 0000\nrow 0001\n"),
            "{}",
            body("short")
        );
        let whole = body("whole");
        assert!(whole.contains("row 0000\n") && !whole.contains("HEAD"));
        assert!(!whole.contains("[item clipped]") && !whole.contains("row 8999"));
        assert!(
            whole.len() < 6 * 1024,
            "the record holds a head, not the output"
        );
        // The head ends with one line: how much there is and how to see it.
        assert!(
            whole.ends_with(
                "… [the first 4096 of 81000 bytes · open details and press Enter for all]"
            ),
            "{}",
            &whole[whole.len() - 90..]
        );
        let kept = crate::data::activity::kept(&whole).unwrap();
        assert_eq!((&*kept.path, kept.item.clone()), (path.as_str(), 4..81_004));
        assert!(
            !rooms[0]
                .entries
                .iter()
                .any(|m| m.key == "missing" || m.key == "past")
        );
        assert!(!rooms[0].dropped);
        let mut cursor = String::new();
        let mut rows = Vec::new();
        loop {
            let (tx, rx) = sync_channel(1);
            bridge.page(&rooms[0], &cursor, tx).unwrap();
            let page = rx.recv().unwrap().unwrap();
            assert!(page.rows.len() < 300 * 1024);
            let mut written = Vec::new();
            page.write(&mut written).unwrap();
            rows.extend(
                String::from_utf8(written)
                    .unwrap()
                    .lines()
                    .map(String::from),
            );
            if page.next.is_empty() {
                break;
            }
            assert_ne!(page.next, cursor);
            cursor = page.next;
        }
        let texts: Vec<String> = rows
            .iter()
            .map(|row| Value::parse(row.as_bytes()).unwrap())
            .filter(|row| row.text("id") == "whole")
            .map(|row| row.text("text"))
            .collect();
        assert!(
            texts.len() == 3 && texts[2].starts_with("Shell"),
            "{}",
            texts.len()
        );
        assert_eq!(format!("{}{}", texts[1], texts[0]), long);
        // The record's row leaves the output to the pages: one hit a line.
        assert!(
            !texts[2].contains(&long[..40]),
            "{}",
            &texts[2][..200.min(texts[2].len())]
        );
    }
}
