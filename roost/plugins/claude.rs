//! Headless Claude Code over persistent stream-json. The Roost host remains
//! the sole owner of the turn queue. This adapter owns only CLI processes.
//! Each process is initialised before use, so what it offers and the settings
//! it confirms are known before a prompt reaches it.
#![forbid(unsafe_code)]
#[path = "claude_catalog.rs"]
mod catalog;
mod claude_sessions;
mod context;
#[path = "claude_control.rs"]
mod control;
#[path = "claude_tasks.rs"]
mod tasks;
#[path = "claude_tools.rs"]
mod tools;
use catalog::{Catalog, Listing};
use lodestone_json::Value;
use roost_plugins::{
    json::{Json, decode, quote},
    lines,
};
use std::{
    collections::BTreeMap,
    env,
    io::{self, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel},
    thread,
    time::{Duration, Instant},
};

/// A process never given a prompt holds no conversation. Without a
/// configured idle interval it is still released after this long.
const WARM_IDLE: Duration = Duration::from_secs(300);
const QUIET_SETTINGS: &str = r#"{"disableAllHooks":true}"#;
/// The launch option behind `ROOST_CLAUDE_BYPASS`, as the mode table names it.
const BYPASS: &str = "allowDangerouslySkipPermissions";

#[expect(
    clippy::disallowed_types,
    reason = "one bounded stdio frame or closure per event"
)]
enum Event {
    Request(String),
    Stop,
    Output(usize, u64, Result<String, &'static str>),
}

// A slot number can outlive a process. Only accept events for its generation.
#[expect(
    clippy::disallowed_types,
    reason = "one session ID, two turns and one bounded input queue per open CLI"
)]
struct Worker {
    child: Child,
    generation: u64,
    session: String,
    input: Option<SyncSender<String>>,
    turn: Option<Turn>,
    /// A turn Claude began by itself, such as its reply to finished
    /// background work. It is reported under its own run.
    auto: Option<Turn>,
    autos: u64,
    /// No prompt has been written to this process.
    fresh: bool,
    idle_since: Instant,
    task_hold: bool,
    controls: control::Controls,
    /// What this process has reported about itself.
    listing: Listing,
    tasks: tasks::Tasks,
}

fn report_hold(session: &str, hold: bool) {
    if !session.is_empty() {
        let _ = writeln!(
            io::stdout().lock(),
            r#"{{"event":"background","thread":{},"hold":{hold}}}"#,
            quote(session)
        );
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if self.task_hold {
            report_hold(&self.session, false);
        }
    }
}

impl Worker {
    #[expect(
        clippy::disallowed_types,
        reason = "one prompt in flight and one frame per reader"
    )]
    fn start(
        slot: usize,
        generation: u64,
        session: String,
        bypass: bool,
        tx: &SyncSender<Event>,
    ) -> io::Result<Self> {
        let mut cmd = Command::new(env::var_os("ROOST_CLAUDE").unwrap_or_else(|| "claude".into()));
        cmd.args([
            "--print",
            "--verbose",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--include-partial-messages",
            "--permission-prompt-tool=stdio",
        ]);
        if bypass {
            cmd.arg("--allow-dangerously-skip-permissions");
        }
        if slot == 0 {
            // A listing is not a session. Claude would otherwise run the
            // project's session-start hooks for a process that takes no prompt.
            cmd.args(["--no-session-persistence", "--settings", QUIET_SETTINGS]);
        } else if !session.is_empty() {
            cmd.args(["--resume", &session]);
        }
        context::apply(&mut cmd)?;
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut writer = child.stdin.take().unwrap();
        let reader = child.stdout.take().unwrap();
        // One prompt, one step, four controls, one answer and one interrupt.
        let (input, prompts) = sync_channel::<String>(8);
        let out = tx.clone();
        // A full input pipe in one CLI must never block interruption or a second slot.
        thread::spawn(move || {
            for prompt in prompts {
                if writeln!(writer, "{prompt}").is_err() {
                    let _ = out.send(Event::Output(
                        slot,
                        generation,
                        Err("Claude input closed before result"),
                    ));
                    break;
                }
            }
        });
        let out = tx.clone();
        thread::spawn(move || {
            let result = lines(BufReader::new(reader), 16 << 20, |line| {
                out.send(Event::Output(slot, generation, Ok(line)))
                    .map_err(|_| io::ErrorKind::BrokenPipe.into())
            });
            let reason = if result.is_err() {
                "Invalid Claude output frame"
            } else {
                "Claude exited before result"
            };
            let _ = out.send(Event::Output(slot, generation, Err(reason)));
        });
        Ok(Self {
            child,
            generation,
            session,
            input: Some(input),
            turn: None,
            auto: None,
            autos: 0,
            fresh: true,
            idle_since: Instant::now(),
            task_hold: false,
            controls: control::Controls::default(),
            listing: Listing::default(),
            tasks: tasks::Tasks::default(),
        })
    }
    fn busy(&self) -> bool {
        self.turn.is_some() || self.auto.is_some()
    }
    /// Never given a prompt and holding no work Claude has reported. Only
    /// such a process is released early or gives way to another.
    fn unused(&self) -> bool {
        self.fresh && !self.busy() && !self.task_hold && self.input.is_some()
    }
    /// The open run that asked to use a tool. Claude names the call in the
    /// message that makes it. Failing that, one open run speaking alone is
    /// taken to be the asker. Otherwise nobody is, and nobody is asked.
    fn asker(&self, tool: &str) -> Option<&Turn> {
        let prompt = self.turn.as_ref().filter(|t| t.held.is_none());
        let named = |t: &&Turn| t.tools.iter().any(|id| id == tool);
        if let Some(turn) = prompt.filter(named).or(self.auto.as_ref().filter(named)) {
            return Some(turn);
        }
        let speaking = prompt.filter(|t| t.joined.unwrap_or(!t.queued || t.started));
        match (speaking, &self.auto) {
            (Some(turn), None) => Some(turn),
            (None, Some(turn)) => Some(turn),
            _ => None,
        }
    }
    // Closing the input lets Claude flush its session before exit. A CLI that
    // ignores EOF gets a bounded grace period and is reaped by Drop.
    fn close(&mut self) {
        self.disconnected();
        if let Some(input) = self.input.take() {
            if self.busy()
                && let Ok(cancel) =
                    harness_claude::request("stop", harness_claude::names::INTERRUPT, "{}")
            {
                let _ = input.try_send(cancel);
            }
            self.idle_since = Instant::now();
        }
    }
    /// Every open run ends. One with a reason is a failure of the prompt.
    fn ended(&self, reason: Option<&str>) {
        let done = |turn: &Turn| {
            println!(
                r#"{{"run":{},"event":"done","status":"interrupted"}}"#,
                turn.run
            )
        };
        match (&self.turn, reason) {
            (Some(turn), Some(reason)) => failure(&turn.run, reason),
            (Some(turn), None) => done(turn),
            _ => {}
        }
        if let Some(turn) = &self.auto {
            done(turn);
        }
    }

    /// Whether a frame of the main conversation answers this worker's prompt.
    /// Claude echoes the IDs of the inputs a frame serves. Without an echo,
    /// a stated origin marks other work. Older releases state neither.
    fn owns(&mut self, result: bool, row: Value<'_>) -> bool {
        let Some(turn) = self.turn.as_mut().filter(|t| t.held.is_none()) else {
            return false;
        };
        let many = row
            .get("user_message_uuids")
            .filter(|l| l.raw().starts_with(b"["));
        let one = row
            .get("user_message_uuid")
            .filter(|v| v.raw().starts_with(b"\""));
        if many.is_some() || one.is_some() {
            let mine = many.is_some_and(|l| l.children().any(|c| c.value.equals_str(&turn.key)))
                || one.is_some_and(|v| v.equals_str(&turn.key));
            // A completion ends its own turn. It says nothing about the next.
            if !result {
                turn.joined = Some(mine);
            }
            return mine;
        }
        if row.get("origin").is_some_and(|o| o.raw().starts_with(b"{")) {
            return false;
        }
        turn.joined.unwrap_or(!turn.queued || turn.started)
    }

    /// What Claude states about itself between and within turns.
    fn report(&mut self, row: Value<'_>, catalog: &mut Catalog) -> Result<(), &'static str> {
        let text = |key| {
            row.get(key)
                .filter(|v| v.raw().starts_with(b"\""))
                .map(decode)
                .unwrap_or_default()
        };
        match row.text("subtype").as_str() {
            "init" => {
                self.listing.turn(row);
                self.seen_model(&text("model"));
                self.seen_mode(&text("permissionMode"), catalog)?;
            }
            "status" => self.seen_mode(&text("permissionMode"), catalog)?,
            "commands_changed" => self.listing.replaced(row),
            _ => {}
        }
        self.announce();
        Ok(())
    }

    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "one short run ID per turn Claude begins"
    )]
    fn unprompted(
        &mut self,
        kind: &str,
        row: Value<'_>,
        catalog: &mut Catalog,
    ) -> Result<(), &'static str> {
        if self.session.is_empty()
            || !row
                .get("session_id")
                .is_some_and(|id| id.equals_str(&self.session))
        {
            return Ok(());
        }
        if kind == "system" {
            return self.report(row, catalog);
        }
        if self.auto.is_none() {
            if !matches!(kind, "stream_event" | "assistant") {
                return Ok(());
            }
            self.autos += 1;
            let run: String = quote(&format!("a{}-{}", self.generation, self.autos));
            println!(
                r#"{{"run":{run},"event":"turn","thread":{},"origin":"provider"}}"#,
                quote(&self.session)
            );
            self.auto = Some(Turn {
                run,
                ..Default::default()
            });
        }
        if self.auto.as_mut().unwrap().accept(kind, row)? {
            let ended = self.auto.take().unwrap();
            self.withdraw(Some(&ended.run));
            self.idle_since = Instant::now();
        }
        Ok(())
    }

    fn frame(&mut self, line: &str, catalog: &mut Catalog) -> Result<(), &'static str> {
        if self.input.is_none() {
            return Ok(());
        }
        let row = Value::parse(line.as_bytes()).map_err(|_| "Invalid Claude output")?;
        let kind = row.text("type");
        if matches!(
            kind.as_str(),
            "control_request" | "control_response" | "control_cancel_request"
        ) {
            if !self.session.is_empty()
                && row
                    .get("session_id")
                    .is_some_and(|v| !v.equals_str(&self.session))
            {
                return Err("Claude session changed during control");
            }
            return self.control_frame(line, catalog);
        }
        let here = !self.session.is_empty()
            && row
                .get("session_id")
                .is_some_and(|id| id.equals_str(&self.session));
        // SDKBackgroundTasksChangedMessage replaces the whole process set.
        // Observe it even between turns. A task_notification covers just one
        // run, and may arrive late or refer to a run from another process.
        if kind == "system" {
            let previous = self.task_hold;
            let subtype = row.text("subtype");
            match subtype.as_str() {
                "task_started" | "task_progress" | "task_updated" => self.task_hold = true,
                "background_tasks_changed" => {
                    let clear = here
                        && row
                            .get("parent_tool_use_id")
                            .is_none_or(|p| p.raw() == b"null")
                        && row.get("tasks").is_some_and(|t| {
                            t.raw().starts_with(b"[") && t.children().next().is_none()
                        })
                        && harness_wire::object(line).is_ok();
                    if clear && self.task_hold {
                        self.idle_since = Instant::now();
                    }
                    self.task_hold = !clear;
                }
                _ => {}
            }
            if self.task_hold != previous {
                report_hold(&self.session, self.task_hold);
            }
            if here && (subtype.starts_with("task_") || subtype == "background_tasks_changed") {
                self.tasks.observe(&self.session, &subtype, row);
            }
        }
        // Nested tools have independent stream indices and sometimes a
        // separate session. Their outer tool result belongs to this slot.
        // What a child writes is reported apart from the parent's turn.
        if row
            .get("parent_tool_use_id")
            .is_some_and(|v| v.raw() != b"null")
        {
            if here && matches!(kind.as_str(), "assistant" | "user") {
                self.tasks.child(&self.session, &kind, row)?;
            }
            return Ok(());
        }
        // An echo of input, not output.
        if row.get("isReplay").is_some_and(|v| v.raw() == b"true") {
            return Ok(());
        }
        if kind == "command_lifecycle" {
            if let Some(turn) = self.turn.as_mut().filter(|t| {
                row.get("command_uuid")
                    .is_some_and(|id| id.equals_str(&t.key))
            }) {
                match row.text("state").as_str() {
                    "queued" => turn.queued = true,
                    "started" => {
                        turn.started = true;
                        turn.joined = Some(true);
                    }
                    _ => {}
                }
            }
            return Ok(());
        }
        if !self.owns(kind == "result", row) {
            return self.unprompted(&kind, row, catalog);
        }
        let turn = self.turn.as_mut().unwrap();
        let session = row.text("session_id");
        if !session.is_empty() {
            if session.len() > 128 || session.chars().any(char::is_control) {
                return Err("Invalid Claude session ID");
            }
            if self.session.is_empty() {
                println!(
                    r#"{{"run":{},"event":"session","thread":{}}}"#,
                    turn.run,
                    quote(&session)
                );
                self.session = session;
                if self.task_hold {
                    report_hold(&self.session, true);
                }
            } else if self.session != session {
                return Err("Claude session changed during turn");
            }
        }
        if kind == "result" && self.session.is_empty() {
            return Err("Missing Claude session ID");
        }
        if kind == "system" {
            return self.report(row, catalog);
        }
        if turn.accept(&kind, row)? {
            let ended = self.turn.take().unwrap();
            // An input Claude took up within its own turn shares that result.
            let both = self.auto.as_ref().map(|auto| auto.run.clone());
            self.withdraw(Some(&ended.run));
            if let Some(run) = &both {
                self.withdraw(Some(run));
            }
            if let Some(auto) = self.auto.take() {
                println!(r#"{{"run":{},"event":"done"}}"#, auto.run);
            }
            self.idle_since = Instant::now();
        }
        Ok(())
    }
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one run, message ID, withheld prompt, stream ID, at most 512 short message IDs and 96 tool call IDs per turn"
)]
struct Turn {
    run: String,
    /// Sent with the prompt. Claude names it on what the prompt produces.
    key: String,
    held: Option<control::Held>,
    queued: bool,
    started: bool,
    joined: Option<bool>,
    current: String,
    blocks: BTreeMap<String, usize>,
    answered: bool,
    /// The latest tool calls this run made, to attribute a permission request.
    tools: Vec<String>,
    data: tools::Data,
}

/// Unique for the life of a conversation. Not a secret.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one 36 byte identifier per prompt"
)]
fn message_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let word = || {
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
    };
    let (a, b) = (word(), word());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        0x8000 | ((b >> 48) & 0x3fff),
        b & 0xffff_ffff_ffff
    )
}

fn failure(run: &str, reason: &str) {
    println!(
        r#"{{"run":{run},"event":"error","text":{}}}"#,
        quote(&reason[..reason.floor_char_boundary(reason.len().min(4096))])
    );
}

/// The text of one content block Claude wrote. Tool calls and results are
/// reported apart, keyed by their call.
#[expect(
    clippy::disallowed_types,
    reason = "one block within the display budget"
)]
fn block_text(assistant: bool, block: Value<'_>) -> Option<(&'static str, String)> {
    (assistant && block.text("type") == "text").then(|| ("agent", block.text("text")))
}

#[expect(
    clippy::disallowed_macros,
    reason = "only the active message, block numbers, recent call IDs and clipped display text survive a frame"
)]
impl Turn {
    fn item(&self, op: &str, kind: &str, id: &str, text: &str) {
        let clipped = &text[..text.floor_char_boundary(text.len().min(DISPLAY))];
        println!(
            r#"{{"run":{},"event":"{op}","kind":"{kind}","id":{},"text":{}}}"#,
            self.run,
            quote(id),
            quote(clipped)
        );
    }
    fn tool(&self, members: &str) {
        println!(r#"{{"run":{},"event":"tool",{members}}}"#, self.run);
    }
    fn calls(&mut self, block: Value<'_>) {
        let id = block.text("id");
        if block.text("type") == "tool_use" && check_id(&id).is_ok() && !self.tools.contains(&id) {
            if self.tools.len() == 32 {
                self.tools.remove(0);
            }
            self.tools.push(id);
        }
    }
    fn accept(&mut self, kind: &str, row: Value<'_>) -> Result<bool, &'static str> {
        match kind {
            "stream_event" => {
                let event = row.get("event").ok_or("Invalid Claude stream event")?;
                match event.text("type").as_str() {
                    "content_block_start" => {
                        // Name a call as soon as Claude begins it. Its
                        // arguments follow in the finished message.
                        if let Some(block) = event.get("content_block") {
                            self.calls(block);
                            if block.text("type") == "tool_use"
                                && let Some(members) = tools::call(block, &mut self.data)
                            {
                                self.tool(&members);
                            }
                        }
                    }
                    "message_start" => {
                        self.current = event
                            .get("message")
                            .ok_or("Missing Claude message")?
                            .text("id");
                        check_id(&self.current)?;
                    }
                    "content_block_delta" if !self.current.is_empty() => {
                        let delta = event.get("delta").ok_or("Missing Claude delta")?;
                        if delta.text("type") == "text_delta" {
                            let index = event
                                .get("index")
                                .and_then(|v| v.raw_id().parse::<usize>().ok())
                                .ok_or("Missing Claude block index")?;
                            self.item(
                                "delta",
                                "agent",
                                &format!("{}.{index}", self.current),
                                &delta.text("text"),
                            );
                        }
                    }
                    _ => {}
                }
            }
            "assistant" | "user" => {
                let body = row.get("message").ok_or("Missing Claude message")?;
                let Some(parts) = body.get("content") else {
                    return Ok(false);
                };
                let id = body.text("id");
                let assistant = kind == "assistant";
                if assistant {
                    check_id(&id)?;
                }
                let detail = (!assistant).then(|| tools::detail(row, parts)).flatten();
                for child in parts.children() {
                    let block = child.value;
                    if !assistant {
                        if block.text("type") == "tool_result"
                            && let Some(members) = tools::result(block, detail, &mut self.data)?
                        {
                            self.tool(&members);
                        }
                        continue;
                    }
                    // The CLI may emit a separate assistant envelope for each block.
                    if self.blocks.len() == 512 && !self.blocks.contains_key(&id) {
                        return Err("Too many Claude messages in one turn");
                    }
                    let index = self.blocks.entry(id.clone()).or_default();
                    let key = format!("{id}.{index}");
                    *index += 1;
                    self.calls(block);
                    if block.text("type") == "tool_use" {
                        if let Some(members) = tools::call(block, &mut self.data) {
                            self.tool(&members);
                        }
                    } else if let Some((kind, text)) = block_text(true, block) {
                        self.item("item", kind, &key, &text);
                        self.answered |= kind == "agent";
                    }
                }
            }
            "result" => {
                if row.text("subtype") != "success"
                    || row.get("is_error").is_some_and(|v| v.raw() == b"true")
                {
                    let mut reason = row.text("result");
                    if reason.is_empty() {
                        reason = row.get("errors").map(|v| v.raw_id()).unwrap_or_default();
                    }
                    failure(
                        &self.run,
                        if reason.is_empty() {
                            "Claude turn failed"
                        } else {
                            &reason
                        },
                    );
                } else {
                    let result = row.text("result");
                    if !self.answered && !result.is_empty() {
                        self.item("item", "agent", "answer", &result);
                    }
                    if let Some(usage) = row.get("usage") {
                        let count = |key| {
                            usage
                                .get(key)
                                .and_then(|v| v.raw_id().parse::<u64>().ok())
                                .unwrap_or(0)
                        };
                        println!(
                            r#"{{"run":{},"event":"usage","text":"{} in · {} cache read · {} out"}}"#,
                            self.run,
                            count("input_tokens"),
                            count("cache_read_input_tokens"),
                            count("output_tokens")
                        );
                    }
                    println!(r#"{{"run":{},"event":"done"}}"#, self.run);
                }
                return Ok(true);
            }
            _ => {}
        }
        Ok(false)
    }
}

// A tool can return a long text and inline images. Bound the display copy
// before expanding escapes. Leave one extra KiB for the host's clipping mark.
const DISPLAY: usize = 33 * 1024;
fn raw_prefix(value: Value<'_>) -> &str {
    let raw = std::str::from_utf8(value.raw()).unwrap_or_default();
    &raw[..raw.floor_char_boundary(raw.len().min(DISPLAY))]
}

#[expect(
    clippy::disallowed_types,
    reason = "one tool summary in the display budget plus one decoder interval"
)]
fn tool_text(value: Option<Value<'_>>) -> Result<String, &'static str> {
    let Some(value) = value else {
        return Ok(String::new());
    };
    let mut text = String::new();
    let append = |text: &mut String, part: Value<'_>| -> Result<(), &'static str> {
        let mut decoder = part.decoder().map_err(|_| "Expected Claude tool text")?;
        while text.len() < DISPLAY {
            if decoder
                .advance(|_, piece| text.push_str(std::str::from_utf8(piece).unwrap()))
                .map_err(|_| "Invalid Claude tool text")?
            {
                break;
            }
        }
        Ok(())
    };
    match value.raw().first() {
        Some(b'"') => append(&mut text, value)?,
        Some(b'[') => {
            for part in value.children().map(|c| c.value) {
                if text.len() >= DISPLAY {
                    break;
                }
                if !text.is_empty() {
                    text.push('\n')
                }
                if part.get("type").is_some_and(|t| t.equals_str("text")) {
                    append(
                        &mut text,
                        part.get("text").ok_or("Missing Claude tool text")?,
                    )?;
                } else {
                    text.push_str("[non-text content]");
                }
            }
        }
        _ => text.push_str(raw_prefix(value)),
    }
    Ok(text)
}

fn check_id(id: &str) -> Result<(), &'static str> {
    if id.is_empty() || id.len() > 100 || id.chars().any(char::is_control) {
        Err("Invalid Claude item ID")
    } else {
        Ok(())
    }
}

fn idle_limit(value: Option<&std::ffi::OsStr>) -> io::Result<Option<Duration>> {
    value
        .map(|s| {
            let secs = s
                .to_str()
                .and_then(|v| v.parse::<u32>().ok())
                .ok_or_else(|| io::Error::other("Invalid idle interval"))?;
            Ok(Duration::from_secs(u64::from(secs)))
        })
        .transpose()
}

/// A whole number from the environment within the stated range.
fn setting(name: &str, default: u32, range: std::ops::RangeInclusive<u32>) -> io::Result<u32> {
    match env::var_os(name) {
        None => Ok(default),
        Some(value) => value
            .to_str()
            .and_then(|v| v.parse().ok())
            .filter(|n| range.contains(n))
            .ok_or_else(|| io::Error::other("Invalid Claude adapter setting")),
    }
}

struct Options {
    idle: Option<Duration>,
    startup: Duration,
    /// Processes that may wait, initialised, for a first prompt. Zero
    /// starts a conversation's process only when it is sent a prompt.
    warm: usize,
    forward: bool,
    bypass: bool,
}

#[expect(
    clippy::disallowed_types,
    reason = "at most 128 host slots with their kept settings and one saved-session scanner"
)]
struct Adapter {
    tx: SyncSender<Event>,
    options: Options,
    workers: BTreeMap<usize, Worker>,
    /// Settings chosen for a conversation outlive the process that held them.
    kept: BTreeMap<usize, (String, control::Settings)>,
    catalog: Catalog,
    scanner: Option<SyncSender<(String, String)>>,
    serial: u64,
}

#[expect(
    clippy::disallowed_types,
    reason = "one conversation ID and its settings"
)]
fn keep(kept: &mut BTreeMap<usize, (String, control::Settings)>, slot: usize, worker: &Worker) {
    let chosen = worker.controls.chosen();
    if slot == 0 || worker.session.is_empty() || chosen.is_empty() {
        kept.remove(&slot);
    } else {
        kept.insert(slot, (worker.session.clone(), chosen));
    }
}

fn thread_ok(thread: &str) -> bool {
    thread.len() <= 128 && !thread.chars().any(char::is_control)
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "at most 128 host slots, a bounded mailbox and one incoming prompt"
)]
impl Adapter {
    fn start(&mut self, slot: usize, session: String) -> io::Result<()> {
        self.serial += 1;
        let mut worker = Worker::start(slot, self.serial, session, self.options.bypass, &self.tx)?;
        worker.controls.startup = self.options.startup;
        if let Some((thread, chosen)) = self.kept.get(&slot)
            && !worker.session.is_empty()
            && *thread == worker.session
        {
            worker.controls.carried = chosen.clone();
        }
        worker
            .launch(self.options.forward, &mut self.catalog)
            .map_err(io::Error::other)?;
        self.workers.insert(slot, worker);
        Ok(())
    }

    fn retire(&mut self, slot: usize) -> Option<Worker> {
        let mut worker = self.workers.remove(&slot)?;
        worker.disconnected();
        keep(&mut self.kept, slot, &worker);
        Some(worker)
    }

    /// Drop a process that has closed or exited, keeping what was chosen.
    fn reap(&mut self, slot: usize) {
        if self
            .workers
            .get_mut(&slot)
            .is_some_and(|w| w.input.is_none() || w.child.try_wait().ok().flatten().is_some())
        {
            self.retire(slot);
        }
    }

    /// Start a conversation's process ahead of its first prompt, when the
    /// user has enabled that. Only `prepare` asks for it. An unused process
    /// makes room for another. One holding reported work never does, and
    /// does not count against the allowance.
    fn warm(&mut self, slot: usize, thread: &str) -> bool {
        if self.options.warm == 0 || self.workers.contains_key(&slot) {
            return false;
        }
        let spare = |(n, w): &(&usize, &Worker)| **n != 0 && w.unused();
        if self.workers.iter().filter(spare).count() >= self.options.warm {
            let oldest = self
                .workers
                .iter()
                .filter(spare)
                .filter(|(_, w)| w.controls.quiet())
                .min_by_key(|(_, w)| w.idle_since)
                .map(|(n, _)| *n);
            match oldest {
                Some(n) => drop(self.retire(n)),
                None => return false,
            }
        }
        self.start(slot, thread.into()).is_ok()
    }

    /// A conversation's own process answers for it. Otherwise the latest
    /// handshake does. Only the first listing, or a requested refresh,
    /// needs a process, and that one is private. A listing never starts a
    /// conversation's process. Saved sessions start none at all.
    fn listing(&mut self, run: &str, slot: Option<usize>, thread: &str, refresh: bool) {
        if !refresh
            && let Some(worker) = slot
                .and_then(|n| self.workers.get_mut(&n))
                .filter(|w| w.input.is_some() && w.session == thread)
        {
            return worker.wait(run, &self.catalog);
        }
        if self.catalog.loaded() && !refresh {
            return self.catalog.reply(run, None, None);
        }
        if !self.workers.contains_key(&0)
            && let Err(e) = self.start(0, String::new())
        {
            control::error(run, &format!("Cannot query Claude: {e}"));
            return;
        }
        self.workers.get_mut(&0).unwrap().wait(run, &self.catalog);
    }

    fn sessions(&mut self, run: String, v: Value<'_>) {
        let scope = if v.get("all").is_some_and(|x| x.raw() == b"true") {
            "all"
        } else {
            "here"
        };
        let arg = format!("{scope}\t{}\t{}", v.text("cursor"), v.text("query"));
        // A single lazy scanner, separate from the turn and approval loop. The
        // adapter owns its record directory. A client cannot supply a file path.
        let sender = self.scanner.get_or_insert_with(|| {
            let (tx, jobs) = sync_channel::<(String, String)>(2);
            thread::spawn(move || {
                for (id, arg) in jobs {
                    match claude_sessions::list(&arg) {
                        Ok(page) => {
                            println!(r#"{{"event":"control","run":{id},"result":{page}}}"#)
                        }
                        Err(reason) => control::error(&id, &reason),
                    }
                }
            });
            tx
        });
        if sender.try_send((run.clone(), arg)).is_err() {
            control::error(&run, "Saved session search busy. Try again.");
        }
    }

    fn request(&mut self, line: &str) -> io::Result<()> {
        let v = Value::parse(line.as_bytes()).map_err(|_| io::ErrorKind::InvalidData)?;
        let op = v.text("op");
        let run = quote(&v.text("run"));
        let thread = v.text("thread");
        let slot = v
            .get("slot")
            .and_then(|s| s.raw_id().parse::<usize>().ok())
            .filter(|n| (1..=128).contains(n));
        match op.as_str() {
            "sessions" => {
                self.sessions(run, v);
                return Ok(());
            }
            "models" | "skills" | "catalog" => {
                if thread_ok(&thread) {
                    let refresh = v.get("refresh").is_some_and(|x| x.raw() == b"true");
                    self.listing(&run, slot, &thread, refresh);
                } else {
                    control::error(&run, "Invalid Claude session ID");
                }
                return Ok(());
            }
            _ => {}
        }
        let slot = slot.ok_or(io::ErrorKind::InvalidData)?;
        match op.as_str() {
            // Ready a conversation before its first prompt. The reply is the
            // listing, once the process has reported.
            "prepare" => {
                let matches = |w: &Worker| w.input.is_some() && w.session == thread;
                self.reap(slot);
                // An unused process readied for another conversation gives way.
                if self.options.warm > 0
                    && self
                        .workers
                        .get(&slot)
                        .is_some_and(|w| !matches(w) && w.unused() && w.controls.quiet())
                {
                    self.retire(slot);
                }
                if !thread_ok(&thread) {
                    control::error(&run, "Invalid Claude session ID");
                } else if self.workers.get(&slot).is_some_and(matches) || self.warm(slot, &thread) {
                    self.workers
                        .get_mut(&slot)
                        .unwrap()
                        .wait(&run, &self.catalog);
                } else if self.options.warm == 0 {
                    control::error(&run, "Claude warming is off · set ROOST_CLAUDE_WARM");
                } else {
                    control::error(&run, "Claude cannot prepare this conversation now");
                }
            }
            "tasks" => match self.workers.get(&slot).filter(|w| w.session == thread) {
                Some(worker) => worker.tasks.reply(&run),
                None => println!(r#"{{"event":"control","run":{run},"result":{{"tasks":[]}}}}"#),
            },
            "configure" | "control" => {
                // A setting applies to a process. A saved conversation gets
                // one, as its next prompt would have.
                if op == "configure"
                    && !thread.is_empty()
                    && thread_ok(&thread)
                    && !self.workers.contains_key(&slot)
                    && let Err(e) = self.start(slot, thread.clone())
                {
                    control::error(&run, &format!("Cannot start Claude Code: {e}"));
                    return Ok(());
                }
                let catalog = &mut self.catalog;
                let result = self
                    .workers
                    .get_mut(&slot)
                    .filter(|w| w.input.is_some())
                    .ok_or("No active Claude worker for this slot")
                    .and_then(|worker| {
                        if op == "control" {
                            worker.control(&run, v, catalog)
                        } else if worker.session != thread {
                            Err("Claude session mismatch")
                        } else {
                            worker.configure(&run, &v.text("setting"), &v.text("value"), catalog)
                        }
                    });
                match result {
                    Err("Claude startup failed") => drop(self.retire(slot)),
                    Err(reason) => control::error(&run, reason),
                    Ok(()) => {}
                }
            }
            "answer" => {
                if let Some(worker) = self.workers.get_mut(&slot)
                    && let Err(reason) = worker.answer(&run, v)
                {
                    self.retire(slot);
                    failure(&run, reason);
                }
            }
            "interrupt" => {
                if let Some(w) = self.workers.get_mut(&slot)
                    && [&w.turn, &w.auto]
                        .into_iter()
                        .flatten()
                        .any(|turn| turn.run == run)
                {
                    w.close();
                }
            }
            "send" if !self.workers.get(&slot).is_some_and(|w| w.turn.is_some()) => {
                self.send(slot, run, thread, v)
            }
            _ => failure(&run, "Claude slot busy or operation unsupported"),
        }
        Ok(())
    }

    fn send(&mut self, slot: usize, run: String, thread: String, v: Value<'_>) {
        let want = control::Settings {
            model: v.text("model"),
            effort: v.text("effort"),
            permission: v.text("permission"),
            resolved: String::new(),
        };
        if !want.acceptable() || !thread_ok(&thread) {
            return failure(&run, "Invalid Claude settings · message not sent");
        }
        self.reap(slot);
        if let Some(worker) = self.workers.get(&slot)
            && worker.session != thread
        {
            // A process that was never given a prompt holds no conversation,
            // unless Claude reports work still running in it.
            if !worker.fresh {
                return failure(&run, "Claude session mismatch");
            }
            if worker.task_hold {
                return failure(
                    &run,
                    "Claude reports background work in this slot · message not sent",
                );
            }
            self.retire(slot);
        }
        if !self.workers.contains_key(&slot)
            && let Err(e) = self.start(slot, thread)
        {
            return failure(&run, &format!("Cannot start Claude Code: {e}"));
        }
        let held = control::Held {
            text: v.text("text"),
            command: v.text("command"),
            want: Some(want),
        };
        let worker = self.workers.get_mut(&slot).unwrap();
        if let Err(reason) = worker.begin(&run, held, &mut self.catalog) {
            worker.ended(Some(reason));
            self.retire(slot);
        }
    }

    fn output(&mut self, slot: usize, generation: u64, result: Result<String, &'static str>) {
        let Some(worker) = self
            .workers
            .get_mut(&slot)
            .filter(|w| w.generation == generation)
        else {
            return;
        };
        if let Err(reason) = result.and_then(|line| worker.frame(&line, &mut self.catalog)) {
            worker.disconnected();
            worker.ended(worker.input.is_some().then_some(reason));
            self.retire(slot);
        }
    }

    /// Serve deadlines and release idle processes. Returns the next deadline.
    fn tick(&mut self, now: Instant) -> Duration {
        let mut wait = Duration::from_secs(86400);
        let Self {
            workers,
            kept,
            catalog,
            options,
            ..
        } = self;
        workers.retain(|slot, w| {
            if w.input.is_some() {
                match w.service(now, &mut wait, catalog) {
                    Ok(pending) if pending || w.busy() => return true,
                    Ok(_) => {}
                    Err(reason) => {
                        w.disconnected();
                        w.ended(Some(reason));
                        keep(kept, *slot, w);
                        return false;
                    }
                }
                // Slot zero is a private, non-persisting catalogue query.
                // It cannot own a conversation or receive a user prompt.
                if *slot == 0 {
                    return false;
                }
                let limit = if w.fresh {
                    Some(options.idle.unwrap_or(WARM_IDLE))
                } else {
                    options.idle
                };
                let Some(timeout) = limit.filter(|_| !w.task_hold) else {
                    return true;
                };
                let left = timeout.saturating_sub(now.duration_since(w.idle_since));
                if !left.is_zero() {
                    wait = wait.min(left);
                    return true;
                }
                w.close();
            }
            let grace = Duration::from_millis(650).saturating_sub(now.duration_since(w.idle_since));
            if grace.is_zero() {
                w.ended(None);
                keep(kept, *slot, w);
                return false;
            }
            wait = wait.min(grace);
            true
        });
        wait
    }
}

fn main() -> io::Result<()> {
    let options = Options {
        idle: idle_limit(env::var_os("ROOST_CLAUDE_IDLE_SECS").as_deref())?,
        startup: Duration::from_secs(u64::from(setting("ROOST_CLAUDE_INIT_SECS", 60, 1..=600)?)),
        warm: setting("ROOST_CLAUDE_WARM", 0, 0..=8)? as usize,
        forward: setting("ROOST_CLAUDE_SUBAGENT_TEXT", 0, 0..=1)? == 1,
        // Permit a later mode switch. Claude still chooses its initial mode.
        bypass: setting("ROOST_CLAUDE_BYPASS", 1, 0..=1)? == 1,
    };
    let (tx, rx) = sync_channel(4);
    let commands = tx.clone();
    thread::spawn(move || {
        let _ = lines(io::stdin().lock(), 1 << 20, |line| {
            commands
                .send(Event::Request(line))
                .map_err(|_| io::ErrorKind::BrokenPipe.into())
        });
        let _ = commands.send(Event::Stop);
    });
    let mut catalog = Catalog::default();
    if options.bypass {
        catalog.grant(BYPASS);
    }
    let mut adapter = Adapter {
        tx,
        options,
        workers: Default::default(),
        kept: Default::default(),
        catalog,
        scanner: None,
        serial: 0,
    };
    // The host keeps the capability words it knows among the first sixteen.
    // `prepare` is offered only when the user has enabled warming.
    let prepare = if adapter.options.warm > 0 {
        r#","prepare""#
    } else {
        ""
    };
    println!(
        r#"{{"version":1,"provider":"claude","capabilities":["resume","recent","background","interrupt","usage","approval","control","models","skills","effort","permissions","stage-effort","stage-permission","tasks","turns"{prepare}]}}"#
    );
    let mut stopping = false;
    loop {
        let wait = adapter.tick(Instant::now());
        if stopping && adapter.workers.is_empty() {
            break;
        }
        match rx.recv_timeout(wait) {
            Err(RecvTimeoutError::Timeout) => continue,
            Err(_) => break,
            Ok(Event::Stop) => {
                stopping = true;
                for worker in adapter.workers.values_mut() {
                    worker.close();
                }
            }
            Ok(Event::Request(line)) => adapter.request(&line)?,
            Ok(Event::Output(slot, generation, result)) => adapter.output(slot, generation, result),
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn expiry_requires_an_explicit_interval() {
    assert_eq!(idle_limit(None).unwrap(), None);
    assert_eq!(
        idle_limit(Some("0".as_ref())).unwrap(),
        Some(Duration::ZERO)
    );
    assert_eq!(
        idle_limit(Some("60".as_ref())).unwrap(),
        Some(Duration::from_secs(60))
    );
    assert!(idle_limit(Some("-1".as_ref())).is_err());
}

#[cfg(test)]
#[test]
fn message_ids_are_distinct_and_well_formed() {
    let ids: std::collections::BTreeSet<_> = (0..64).map(|_| message_id()).collect();
    assert_eq!(ids.len(), 64);
    for id in ids {
        let parts: Vec<_> = id.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert!(id.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit()));
    }
}
