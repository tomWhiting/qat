//! Project a shared Codex app-server connection onto independent Roost slots.
//! The protocol crate owns wire framing. A CLI control reply goes only to its
//! requester and never enters a transcript or the turn queue.
use crate::model::{
    Action, CONTROL_LIMIT, CONTROL_TIMEOUT, Change, Observation, Provider, Recent, Room,
};
use harness_codex::{self as rpc, Kind as FrameKind, names};
use lodestone_json::Value;
use std::{
    collections::HashMap,
    fmt::Write as _,
    io::{self, BufRead, Read, Write},
    sync::mpsc::SyncSender,
    time::Instant,
};

use crate::{
    data,
    data::catalog::{Choice, Choices, Kind, Listing, TIMEOUT},
    json::{Json, quote},
};
#[expect(
    clippy::disallowed_types,
    reason = "one provider thread ID per pending page"
)]
enum Pending {
    Skills(String, Listing),
    Models(Listing),
    Policies(Listing),
    Recent(Recent, String),
    Page(String, data::PageSender),
    Control(Recent),
    Room(usize, Operation),
}

#[expect(
    clippy::disallowed_types,
    reason = "one short pinned source per turn request"
)]
enum Operation {
    Fork,
    LoadFork,
    Open(Option<Prompt>),
    Start(String),
    Steer(String),
    Interrupt,
}
#[expect(
    clippy::disallowed_types,
    reason = "one prompt and optional skill until the thread opens"
)]
struct Prompt {
    text: String,
    skill: Option<Choice>,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one selected model ID"
)]
fn model_field(r: &Room) -> String {
    r.selected
        .as_ref()
        .map(|id| format!(r#","model":{}"#, quote(id)))
        .unwrap_or_default()
}

// The legacy callback has no v2 turn id. Require the complete command or
// patch and refuse grants extending beyond this one decision.
fn legacy_details(method: &str, p: Value<'_>) -> bool {
    if p.get("threadId").is_some()
        || p.text("callId").is_empty()
        || p.get("grantRoot").is_some_and(|v| v.raw() != b"null")
    {
        return false;
    }
    match method {
        names::EXEC_COMMAND_APPROVAL => {
            !p.text("cwd").is_empty()
                && p.get("parsedCmd").is_some_and(|v| v.raw()[0] == b'[')
                && p.get("command").is_some_and(|v| {
                    v.raw()[0] == b'['
                        && v.children().next().is_some()
                        && v.children().all(|c| c.value.raw()[0] == b'"')
                })
        }
        names::APPLY_PATCH_APPROVAL => p.get("fileChanges").is_some_and(|v| {
            v.children().next().is_some()
                && harness_wire::object(harness_wire::token(v)).is_ok()
                && v.children().all(|c| {
                    let change = c.value;
                    let field = match change.text("type").as_str() {
                        "add" | "delete" => "content",
                        "update" => "unified_diff",
                        _ => return false,
                    };
                    harness_wire::object(harness_wire::token(change)).is_ok()
                        && change.get(field).is_some_and(|s| s.raw()[0] == b'"')
                })
        }),
        _ => false,
    }
}

fn context(r: &mut Room, thread: Value<'_>) {
    let path = thread.text("cwd");
    if !path.is_empty() && path.len() <= 4096 && path != r.cwd {
        r.cwd = path;
        r.generation += 1;
        r.skills = Choices::default();
    }
}
#[expect(
    clippy::disallowed_types,
    reason = "one request per slot and up to 64 answer fields"
)]
struct Question {
    id: String,
    slot: usize,
    fields: Vec<String>,
    legacy: bool,
}

impl Question {
    // Preserve the raw ID for replies, but compare string IDs by value when
    // another client resolved a request with different JSON escaping.
    fn matches(&self, id: Value<'_>) -> bool {
        if self.id.as_bytes() == id.raw() {
            return true;
        }
        if !self.id.starts_with('"') || id.raw()[0] != b'"' {
            return false;
        }
        let Ok(original) = Value::parse(self.id.as_bytes()) else {
            return false;
        };
        let key = crate::json::decode(original);
        original.equals_str(&key) && id.equals_str(&key)
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "128 writes, 256 calls, eight samples, 64 short receipts and one question per slot"
)]
pub struct Codex {
    project: String,
    context_fields: String,
    tx: SyncSender<String>,
    serial: u64,
    pending: harness_wire::Calls<u64, Pending, 256>,
    questions: HashMap<u64, Question>,
    recording: bool,
    scoped_text: bool,
    samples: HashMap<u64, scoped::Sample>,
    receipts: std::collections::VecDeque<scoped::Receipt>,
}
use crate::transport::MAX_LINE;
const INIT: &str = r#"{"clientInfo":{"name":"roost","title":"Roost","version":"0.1.0"},"capabilities":{"experimentalApi":true}}"#;

#[expect(
    clippy::disallowed_types,
    reason = "one initialization buffer and bounded writer queue"
)]
pub fn handshake(mut input: impl Write, mut reader: impl BufRead) -> io::Result<bool> {
    let init = rpc::request(0, names::INITIALIZE, INIT).map_err(io::Error::other)?;
    writeln!(input, "{init}")?;
    let mut response = String::new();
    let scoped_text = loop {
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
        let frame = rpc::parse(&response).map_err(io::Error::other)?;
        if frame.id.is_some_and(|id| id.raw() == b"0") {
            if !matches!(frame.kind, FrameKind::Reply) {
                return Err(io::Error::other("Codex rejected initialization"));
            }
            break harness_wire::object(harness_wire::token(frame.body))
                .ok()
                .and_then(|result| result.get("scopedText"))
                .is_some_and(|flag| flag.raw() == b"true");
        }
    };
    let ready = rpc::notify(names::INITIALIZED, "{}").map_err(io::Error::other)?;
    writeln!(input, "{ready}")?;
    Ok(scoped_text)
}
#[expect(
    clippy::disallowed_types,
    reason = "one bounded request queue per host"
)]
pub fn new(tx: SyncSender<String>) -> Codex {
    Codex {
        context_fields: String::new(),
        project: std::env::current_dir()
            .ok()
            .and_then(|p| p.into_os_string().into_string().ok())
            .unwrap_or_default(),
        tx,
        serial: 0,
        pending: Default::default(),
        questions: HashMap::new(),
        recording: false,
        scoped_text: false,
        samples: HashMap::new(),
        receipts: Default::default(),
    }
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded pending call and question storage, one event at a time"
)]
impl Codex {
    pub(crate) fn in_project(mut self, project: String, context_fields: String) -> Self {
        self.project = project;
        self.context_fields = context_fields;
        self
    }
    fn cwd(&self, room: &Room) -> Result<String, String> {
        if !room.cwd.is_empty() {
            return Ok(room.cwd.clone());
        }
        if self.project.is_empty() {
            return Err("non-UTF8 project directory".into());
        }
        Ok(self.project.clone())
    }
    fn send(&self, msg: String) -> Result<(), String> {
        self.tx
            .try_send(msg)
            .map_err(|_| "Codex writer full or unavailable".into())
    }
    fn call(&mut self, pending: Pending, method: &str, params: String) -> Result<(), String> {
        // A provider ignoring discovery requests must not exhaust the RPC
        // budget after their waiting clients have already timed out.
        let now = Instant::now();
        self.pending.poll(now, |_| {});
        let deadline = match &pending {
            Pending::Room(..) => None,
            Pending::Control(_) => Some(now + CONTROL_TIMEOUT),
            _ => Some(now + TIMEOUT),
        };
        self.serial += 1;
        self.pending
            .dispatch(self.serial, pending, deadline, |id| {
                self.tx
                    .try_send(rpc::request(*id, method, &params)?)
                    .map_err(|_| "Codex writer full or unavailable")
            })?;
        Ok(())
    }
    fn submit(&mut self, r: &mut Room, slot: usize, prompt: Prompt) -> Result<(), String> {
        let tid = quote(&r.thread);
        let body = quote(&prompt.text);
        let skill = prompt
            .skill
            .map(|s| {
                format!(
                    r#",{{"type":"skill","name":{},"path":{}}}"#,
                    quote(&s.id),
                    quote(&s.path)
                )
            })
            .unwrap_or_default();
        let input = format!(r#"[{{"type":"text","text":{body},"text_elements":[]}}{skill}]"#);
        let packet = if r.turn.is_empty() {
            let mut model = model_field(r);
            if let Some(effort) = &r.next_effort {
                let _ = write!(model, r#","effort":{}"#, quote(effort));
            }
            format!(r#"{{"threadId":{tid},"input":{input}{model}}}"#)
        } else {
            let turn = quote(&r.turn);
            format!(r#"{{"threadId":{tid},"expectedTurnId":{turn},"input":{input}}}"#)
        };
        if let Some(error) = &r.recording_error {
            return Err(error.clone());
        }
        if let Some(record) = &r.recorder {
            if let Err(e) = record(
                r,
                Observation::Submit {
                    text: prompt.text.clone(),
                    packet,
                },
            ) {
                r.unsent = Some(prompt.text);
                return Err(e);
            }
        } else {
            self.recorded(r, slot, packet, String::new())?;
        }
        r.pending = true;
        Ok(())
    }
    fn send_prompt(&mut self, r: &mut Room, slot: usize, prompt: Prompt) -> Result<(), String> {
        if r.thread.is_empty() {
            let path = self.cwd(r)?;
            self.call(
                Pending::Room(slot, Operation::Open(Some(prompt))),
                names::THREAD_START,
                format!(
                    r#"{{"cwd":{}{}{}}}"#,
                    quote(&path),
                    settings::start(r),
                    self.context_fields
                ),
            )?;
            r.cwd = path;
            r.pending = true;
        } else {
            self.submit(r, slot, prompt)?;
        }
        r.failed = false;
        Ok(())
    }
    fn reply(
        &mut self,
        rooms: &mut [Room],
        id: u64,
        frame: rpc::Frame<'_>,
    ) -> Result<Change, String> {
        if let Some(sample) = self.samples.remove(&id) {
            self.remember(sample.finish(id, Some(frame)));
            return Ok(Change::None);
        }
        let v = frame.raw;
        let Some(pending) = self.pending.resolve(&id, Instant::now(), |_| {}) else {
            return Ok(Change::None);
        };
        let (slot, pending) = match pending {
            Pending::Skills(cwd, tx) => {
                let _ = tx.send(list_choices(v, Some(&cwd)));
                return Ok(Change::None);
            }
            Pending::Policies(tx) => {
                let _ = tx.send(settings::policies(v));
                return Ok(Change::None);
            }
            Pending::Models(tx) => {
                let _ = tx.send(list_choices(v, None));
                return Ok(Change::None);
            }
            Pending::Room(slot, op) => (slot, op),
            Pending::Control(tx) => {
                let answer = if frame.body.raw().len() > CONTROL_LIMIT {
                    Err("Codex reply exceeds 1 MiB".into())
                } else if frame.kind == FrameKind::Error {
                    Err(frame.body.raw_id())
                } else {
                    Ok(frame.body.raw_id())
                };
                let _ = tx.try_send(answer);
                return Ok(Change::None);
            }
            Pending::Page(thread, tx) => {
                let _ = tx.send(page(&thread, v));
                return Ok(Change::None);
            }
            Pending::Recent(tx, request) => {
                let _ = tx.send(sessions(v, &request));
                return Ok(Change::None);
            }
        };
        let r = &mut rooms[slot];
        if !matches!(pending, Operation::Interrupt) {
            r.pending = false
        }
        if let Operation::Start(source) | Operation::Steer(source) = &pending
            && !source.is_empty()
        {
            let turn = v
                .get("result")
                .and_then(|v| v.get("turn"))
                .map_or_else(|| r.turn.clone(), |t| t.text("id"));
            r.observe(Observation::Delivery {
                source: source.clone(),
                turn,
                accepted: v.get("result").is_some(),
            });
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
                context(r, thread);
                r.thread = thread.text("id");
                if r.thread.is_empty() || r.thread.len() > 128 {
                    return Err("invalid fork id".into());
                }
                settings::opened(r, result);
                r.title = crate::wire::label(&thread.text("preview"));
                r.note("system", "Forked · independent conversation");
                match self.call(
                    Pending::Room(slot, Operation::LoadFork),
                    names::THREAD_TURNS_LIST,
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
                context(r, thread);
                r.thread = thread.text("id");
                if r.thread.is_empty() {
                    return Err("missing thread ID".into());
                }
                if r.thread.len() > 128 {
                    return Err("oversized Codex thread ID".into());
                }
                settings::opened(r, result);
                if let Some(text) = prompt {
                    if r.next_permission
                        .as_ref()
                        .is_some_and(|p| p != &r.permission)
                    {
                        r.next_permission = None;
                        r.error("Codex did not confirm the requested approval policy · message not sent");
                        return Ok(Change::All);
                    }
                    r.next_permission = None;
                    if let Err(e) = self.submit(r, slot, text) {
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
            Operation::Start(_) => {
                if let Some(t) = result.get("turn")
                    && t.text("status") == "inProgress"
                {
                    r.turn = t.text("id");
                }
            }
            Operation::Steer(_) | Operation::Interrupt => {}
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
        // Never clip a decision request or accept ambiguous top-level fields.
        if id.len() > 256
            || p.raw().len() > 24 * 1024
            || harness_wire::object(harness_wire::token(p)).is_err()
            || r.question.is_some()
            || (!r.turn.is_empty() && p.get("turnId").is_some_and(|v| !v.equals_str(&r.turn)))
        {
            return self.reject(&id);
        }
        let legacy = matches!(
            method,
            names::EXEC_COMMAND_APPROVAL | names::APPLY_PATCH_APPROVAL
        );
        let mut fields = Vec::new();
        let mut details = String::new();
        if method == names::ITEM_TOOL_REQUEST_USER_INPUT {
            if let Some(qs) = p.get("questions") {
                for q in qs.children().map(|x| x.value) {
                    if harness_wire::object(harness_wire::token(q)).is_err()
                        || !q.get("isSecret").is_some_and(|x| x.raw() == b"false")
                    {
                        return self.reject(&id);
                    }
                    let field = q.text("id");
                    if fields.len() >= 64
                        || field.len() > 256
                        || field.is_empty()
                        || fields.contains(&field)
                    {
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
        } else if legacy
            || matches!(
                method,
                names::ITEM_COMMAND_EXECUTION_REQUEST_APPROVAL
                    | names::ITEM_FILE_CHANGE_REQUEST_APPROVAL
            )
        {
            if legacy && !legacy_details(method, p) {
                return self.reject(&id);
            }
            if let Some(options) = p.get("availableDecisions")
                && options.raw() != b"null"
                && !["accept", "decline"]
                    .iter()
                    .all(|d| options.children().any(|x| x.value.equals_str(d)))
            {
                return self.reject(&id);
            }
            let _ = write!(details, "{method}\n{}", harness_wire::token(p));
        } else {
            return self.reject(&id);
        }
        if details.len() > 24 * 1024 {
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
        self.questions.insert(
            token,
            Question {
                id,
                slot,
                fields,
                legacy,
            },
        );
        r.question = Some(token);
        r.note("request", &details);
        Ok(())
    }
    fn reject(&self, id: &str) -> Result<(), String> {
        self.send(rpc::reply(
            id,
            Err((-32601, "Request not supported by this client")),
        )?)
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
                match (q.legacy, op) {
                    (true, "allow") => r#"{"decision":"approved"}"#,
                    (true, _) => r#"{"decision":{"denied":{"rejection":"Denied by user"}}}"#,
                    (false, "allow") => r#"{"decision":"accept"}"#,
                    (false, _) => r#"{"decision":"decline"}"#,
                }
                .into()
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
        self.send(rpc::reply(id, Ok(&answer))?)?;
        self.questions.remove(&token);
        r.question = None;
        r.note("system", &format!("Request {token} · {op}"));
        Ok(())
    }
}

pub(crate) mod context;
mod projection;
mod scoped;
mod settings;
use projection::{list_choices, page, record, restore_turns, sessions};
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "format one outbound operation or consume one bounded event"
)]
impl Provider for Codex {
    fn recorded(
        &mut self,
        r: &Room,
        slot: usize,
        packet: String,
        source: String,
    ) -> Result<(), String> {
        let (op, method) = if r.turn.is_empty() {
            (Operation::Start(source), names::TURN_START)
        } else {
            (Operation::Steer(source), names::TURN_STEER)
        };
        self.call(Pending::Room(slot, op), method, packet)
    }
    fn capabilities(&self) -> &str {
        macro_rules! capabilities {
            () => { "send steer interrupt resume recent fork history approvals questions usage skills models control effort permissions stage-effort stage-permission concrete-default settings-events" };
        }
        if self.scoped_text && self.recording {
            concat!(capabilities!(), " recording scoped tasks worktree-agent")
        } else if self.scoped_text {
            concat!(capabilities!(), " scoped tasks")
        } else if self.recording {
            concat!(capabilities!(), " recording worktree-agent")
        } else {
            capabilities!()
        }
    }
    fn tasks(&mut self, room: &Room, _: usize, reply: Recent) -> Result<(), String> {
        self.sample_tasks(room, reply)
    }
    fn scoped(
        &mut self,
        room: &Room,
        assignment_id: &str,
        prompt: &str,
        reply: crate::model::SampleReply,
    ) -> Result<(), String> {
        self.sample_text(room, assignment_id, prompt, reply)
    }
    fn cancel_scoped(&mut self, room: &Room, assignment_id: &str) -> Result<(), String> {
        self.cancel_sample(room, assignment_id)
    }
    fn key(&self) -> &str {
        "codex"
    }
    fn shutdown(&mut self) {
        self.samples.clear();
        let _ = self.tx.try_send(String::new());
    }

    fn control(
        &mut self,
        room: &Room,
        _slot: usize,
        method: &str,
        params: &str,
        reply: Recent,
    ) -> Result<(), String> {
        if method == names::INITIALIZE {
            return Err("the host already initialized Codex".into());
        }
        if method == scoped::METHOD
            || (method == names::THREAD_SAMPLE_CANCEL
                && harness_wire::object(params)?
                    .get("requestId")
                    .and_then(|v| harness_wire::token(v).parse::<u64>().ok())
                    .is_some_and(|id| self.samples.contains_key(&id)))
        {
            return Err("use scoped work controls for private samples".into());
        }
        let params = rpc::scoped(method, params, &room.thread)?;
        self.call(Pending::Control(reply), method, params)
    }

    fn policies(&mut self, _: &Room, reply: Listing) -> Result<(), String> {
        self.call(
            Pending::Policies(reply),
            names::CONFIG_REQUIREMENTS_READ,
            "{}".into(),
        )
    }
    fn configure(
        &mut self,
        room: &Room,
        slot: usize,
        setting: &str,
        value: &str,
        reply: Recent,
    ) -> Result<(), String> {
        let params = settings::update(setting, value)?;
        self.control(room, slot, names::THREAD_SETTINGS_UPDATE, &params, reply)
    }
    fn discover(
        &mut self,
        room: &Room,
        _slot: usize,
        kind: Kind,
        reply: Listing,
    ) -> Result<(), String> {
        match kind {
            Kind::Skill => {
                let path = self.cwd(room)?;
                let params = format!(r#"{{"cwds":[{}],"forceReload":true}}"#, quote(&path));
                self.call(Pending::Skills(path, reply), names::SKILLS_LIST, params)
            }
            Kind::Model => self.call(
                Pending::Models(reply),
                names::MODEL_LIST,
                r#"{"limit":128,"includeHidden":false}"#.into(),
            ),
        }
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
        let params = format!(
            r#"{{"threadId":{},"cursor":{after},"limit":8,"sortDirection":"desc","itemsView":"full"}}"#,
            quote(&room.thread)
        );
        self.call(
            Pending::Page(room.thread.clone(), reply),
            names::THREAD_TURNS_LIST,
            params,
        )
    }
    fn recent(&mut self, request: data::sessions::Query<'_>, reply: Recent) -> Result<(), String> {
        let data::sessions::Query {
            all,
            cursor,
            text: query,
        } = request;
        let search = if query.is_empty() {
            String::new()
        } else {
            format!(r#","searchTerm":{}"#, quote(query))
        };

        let project = if all {
            String::new()
        } else {
            format!(r#","cwd":{}"#, quote(&self.project))
        };
        let page = if cursor.is_empty() {
            String::new()
        } else {
            format!(r#","cursor":{}"#, quote(cursor))
        };
        let info = format!(r#""provider":"codex","all":{all},"query":{}"#, quote(query));
        let params = format!(
            r#"{{"limit":30,"sortKey":"updated_at","modelProviders":[],"sourceKinds":["cli","vscode","appServer","exec"]{project}{search}{page}}}"#,
        );
        self.call(Pending::Recent(reply, info), names::THREAD_LIST, params)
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
            let params = format!(
                r#"{{"threadId":{},"excludeTurns":true,"deferGoalContinuation":true{through}}}"#,
                quote(&source.thread)
            );
            self.call(
                Pending::Room(slot, Operation::Fork),
                names::THREAD_FORK,
                params,
            )?;
            rooms[slot].pending = true;
            return Ok(());
        }
        let r = &mut rooms[slot];
        match a {
            Action::Fork { .. } => unreachable!(),
            Action::Resume(tid) => {
                if tid.len() > 128
                    || tid.is_empty()
                    || !tid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err("invalid thread id".into());
                }
                let params = format!(
                    r#"{{"threadId":{},"excludeTurns":true,"initialTurnsPage":{{"limit":8,"sortDirection":"desc","itemsView":"full"}}}}"#,
                    quote(tid)
                );
                self.call(
                    Pending::Room(slot, Operation::Open(None)),
                    names::THREAD_RESUME,
                    params,
                )?;
                r.thread = tid.into();
                r.pending = true;
            }
            Action::Send(text) => self.send_prompt(
                r,
                slot,
                Prompt {
                    text: text.into(),
                    skill: None,
                },
            )?,
            Action::Skill { name, text } => {
                let skill = r.skills.find(name).ok_or("skill unavailable")?.clone();
                let text = if text.is_empty() {
                    format!("${name}")
                } else {
                    format!("${name} {text}")
                };
                self.send_prompt(
                    r,
                    slot,
                    Prompt {
                        text,
                        skill: Some(skill),
                    },
                )?;
            }
            Action::Interrupt => {
                if r.turn.is_empty() {
                    return Err("no active turn".into());
                }
                self.call(
                    Pending::Room(slot, Operation::Interrupt),
                    names::TURN_INTERRUPT,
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
        let frame = rpc::parse(line)?;
        if matches!(frame.kind, FrameKind::Reply | FrameKind::Error) {
            let id = frame
                .id
                .and_then(|v| harness_wire::token(v).parse().ok())
                .ok_or("invalid Codex reply ID")?;
            return self.reply(rooms, id, frame);
        }
        let method = frame.name.as_str();
        if method == names::SKILLS_CHANGED && frame.kind == FrameKind::Event {
            for room in rooms {
                room.generation += 1;
                room.skills = Choices::default();
            }
            return Ok(Change::None);
        }
        let p = frame.body;
        // A parameterless envelope has no routing fields. Only use the
        // nested object, never look for a thread or decision on the header.
        if p.span() == frame.raw.span() {
            if let Some(id) = frame.id {
                self.reject(harness_wire::token(id))?;
            }
            return Ok(Change::None);
        }
        // Never infer a destination from focus or the last submitted call.
        // Some notices are host-wide, and legacy approval uses conversationId.
        let tid = match method {
            names::THREAD_STARTED => p.get("thread").map(|t| t.text("id")).unwrap_or_default(),
            names::EXEC_COMMAND_APPROVAL | names::APPLY_PATCH_APPROVAL => p.text("conversationId"),
            _ => p.text("threadId"),
        };
        let Some(slot) = rooms
            .iter()
            .position(|r| !tid.is_empty() && r.thread == tid)
        else {
            if let Some(id) = frame.id {
                self.reject(harness_wire::token(id))?
            }
            return Ok(Change::None);
        };
        let r = &mut rooms[slot];
        if let Some(id) = frame.id {
            self.question(r, slot, id.raw_id(), method, p)?;
            return Ok(Change::All);
        }
        match method {
            names::THREAD_STARTED | names::THREAD_SETTINGS_UPDATED => {
                let field = if method == names::THREAD_STARTED {
                    "thread"
                } else {
                    "threadSettings"
                };
                if let Some(settings) = p.get(field) {
                    context(r, settings);
                    if method == names::THREAD_SETTINGS_UPDATED {
                        settings::updated(r, settings);
                    } else if !settings.text("model").is_empty() {
                        r.model = crate::wire::label(&settings.text("model"));
                    }
                }
            }
            names::THREAD_NAME_UPDATED if r.title.is_empty() && r.agent.is_empty() => {
                r.title = crate::wire::label(&p.text("threadName"));
            }
            names::WARNING | names::GUARDIAN_WARNING => {
                r.note("system", &p.text("message"));
                return Ok(Change::Slot(slot));
            }
            names::TURN_PLAN_UPDATED => {
                let turn = p.text("turnId");
                if turn.is_empty() || turn.len() > 256 {
                    return Ok(Change::None);
                }
                let mut plan = p.text("explanation");
                if let Some(list) = p.get("plan") {
                    for step in list.children().map(|x| x.value) {
                        if plan.len() >= 32 * 1024 {
                            break;
                        }
                        let _ = write!(plan, "\n[{}] {}", step.text("status"), step.text("step"));
                    }
                }
                r.put_at(&turn, "roost:turn-plan", "plan", plan.trim(), false);
                return Ok(Change::Slot(slot));
            }
            names::THREAD_TOKEN_USAGE_UPDATED => {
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
            names::TURN_STARTED => {
                if let Some(t) = p.get("turn") {
                    r.turn = t.text("id");
                    r.failed = false;
                }
            }
            names::TURN_COMPLETED => {
                if let Some(t) = p.get("turn") {
                    if !r.turn.is_empty() && r.turn != t.text("id") {
                        return Ok(Change::None);
                    }
                    r.finish_streams(Some(&t.text("id")));
                    r.turn.clear();
                    r.settle(&t.text("id"));
                    if let Some(n) = r.question.take() {
                        self.questions.remove(&n);
                    }
                    match t.text("status").as_str() {
                        "failed" => r.error(
                            &t.get("error")
                                .map(|e| e.text("message"))
                                .unwrap_or_else(|| "Turn failed".into()),
                        ),
                        "interrupted" => {
                            r.pause();
                            r.note("system", "Interrupted");
                        }
                        _ => {}
                    }
                }
            }
            names::SERVER_REQUEST_RESOLVED => {
                if let Some(token) = r.question
                    && let Some(id) = p.get("requestId")
                    && self.questions.get(&token).is_some_and(|q| q.matches(id))
                {
                    self.questions.remove(&token);
                    r.question = None;
                }
            }
            names::ITEM_STARTED | names::ITEM_COMPLETED => {
                if let Some(item) = p.get("item") {
                    record(
                        r,
                        &p.text("turnId"),
                        item,
                        method == names::ITEM_COMPLETED,
                        None,
                    )
                }
                return Ok(Change::Slot(slot));
            }
            names::ITEM_AGENT_MESSAGE_DELTA
            | names::ITEM_PLAN_DELTA
            | names::ITEM_COMMAND_EXECUTION_OUTPUT_DELTA => {
                let key = p.text("itemId");
                if !key.is_empty() && key.len() <= 256 {
                    let turn = p.text("turnId");
                    let delta = p.text("delta");
                    if method == names::ITEM_COMMAND_EXECUTION_OUTPUT_DELTA {
                        // Output joins the command that produced it.
                        r.activity_output(&turn, &key, "command", &delta);
                    } else if method == names::ITEM_AGENT_MESSAGE_DELTA {
                        r.put_at(&turn, &key, "agent", &delta, true);
                    } else {
                        r.put_at(&turn, &key, "plan", &delta, true);
                    }
                }
                return Ok(Change::Slot(slot));
            }
            names::ITEM_FILE_CHANGE_PATCH_UPDATED => {
                let key = p.text("itemId");
                if !key.is_empty() && key.len() <= 256 {
                    projection::Call::revised(&key, p.get("changes")).record(r, &p.text("turnId"));
                }
                return Ok(Change::Slot(slot));
            }
            names::ERROR => {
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
    fn discovered_skill_and_model_reach_the_first_turn() {
        let skills = br#"{"result":{"data":[
            {"cwd":"/other","skills":[{"name":"test","enabled":true,"path":"/wrong"}]},
            {"cwd":"/project","skills":[{"name":"test","enabled":true,"path":"/good"},
                {"name":"off","enabled":false,"path":"/disabled"}]}]}}"#;
        let models = br#"{"result":{"data":[{"model":"fast"},{"model":"secret","hidden":true}]}}"#;
        let mut rooms = [Room::default()];
        rooms[0].cwd = "/project".into();
        rooms[0].skills = list_choices(Value::parse(skills).unwrap(), Some("/project")).unwrap();
        rooms[0].models = list_choices(Value::parse(models).unwrap(), None).unwrap();
        assert!(rooms[0].skills.find("off").is_none());
        assert!(rooms[0].models.find("secret").is_none());
        rooms[0].selected = Some(rooms[0].models.find("fast").unwrap().id.clone());
        let (tx, rx) = std::sync::mpsc::sync_channel(2);
        let mut provider = new(tx);
        provider
            .act(
                &mut rooms,
                0,
                Action::Skill {
                    name: "test",
                    text: "a\"b",
                },
            )
            .unwrap();
        let msg = rx.try_recv().unwrap();
        let v = Value::parse(msg.as_bytes()).unwrap();
        assert_eq!(v.text("method"), "thread/start");
        assert_eq!(v.get("params").unwrap().text("model"), "fast");
        provider
            .event(
                &mut rooms,
                r#"{"id":1,"result":{"thread":{"id":"t"},"model":"fast"}}"#,
            )
            .unwrap();
        let msg = rx.try_recv().unwrap();
        let v = Value::parse(msg.as_bytes()).unwrap();
        assert_eq!(v.text("method"), "turn/start");
        let params = v.get("params").unwrap();
        assert_eq!(params.text("model"), "fast");
        let mut items = params.get("input").unwrap().children();
        assert_eq!(items.next().unwrap().value.text("text"), "$test a\"b");
        let item = items.next().unwrap().value;
        assert_eq!(item.text("type"), "skill");
        assert_eq!(item.text("name"), "test");
        assert_eq!(item.text("path"), "/good");
        provider
            .event(&mut rooms, r#"{"method":"skills/changed"}"#)
            .unwrap();
        assert!(rooms[0].skills.find("test").is_none());
    }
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

#[cfg(test)]
mod routing;
