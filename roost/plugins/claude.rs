//! Headless Claude Code over persistent stream-json. The Roost host remains
//! the sole owner of the turn queue. This adapter owns only CLI processes.
#![forbid(unsafe_code)]
mod claude_sessions;
#[path = "claude_control.rs"]
mod control;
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
    reason = "one session ID, one turn and one bounded input queue per open CLI"
)]
struct Worker {
    child: Child,
    generation: u64,
    session: String,
    input: Option<SyncSender<String>>,
    turn: Option<Turn>,
    idle_since: Instant,
    task_hold: bool,
    controls: control::Controls,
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
        if slot == 0 {
            cmd.arg("--no-session-persistence");
        } else if !session.is_empty() {
            cmd.args(["--resume", &session]);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut writer = child.stdin.take().unwrap();
        let reader = child.stdout.take().unwrap();
        let (input, prompts) = sync_channel::<String>(6); // prompt, four controls, one answer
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
            idle_since: Instant::now(),
            task_hold: false,
            controls: control::Controls::default(),
        })
    }
    // Closing the input lets Claude flush its session before exit. A CLI that
    // ignores EOF gets a bounded grace period and is reaped by Drop.
    fn close(&mut self) {
        self.disconnected();
        if let Some(input) = self.input.take() {
            if self.turn.is_some()
                && let Ok(cancel) =
                    harness_claude::request("stop", harness_claude::names::INTERRUPT, "{}")
            {
                let _ = input.try_send(cancel);
            }
            self.idle_since = Instant::now();
        }
    }
    fn interrupted(&self) {
        if let Some(turn) = &self.turn {
            println!(
                r#"{{"run":{},"event":"done","status":"interrupted"}}"#,
                turn.run
            );
        }
    }
    fn frame(&mut self, line: &str) -> Result<(), &'static str> {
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
            return self.control_frame(line);
        }
        // SDKBackgroundTasksChangedMessage replaces the whole process set.
        // Observe it even between turns. A task_notification covers just one
        // run, and may arrive late or refer to a run from another process.
        if kind == "system" {
            let previous = self.task_hold;
            match row.text("subtype").as_str() {
                "task_started" | "task_progress" | "task_updated" => self.task_hold = true,
                "background_tasks_changed" => {
                    let clear = !self.session.is_empty()
                        && row
                            .get("session_id")
                            .is_some_and(|id| id.equals_str(&self.session))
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
        }
        if self.turn.as_ref().is_some_and(|t| t.selection.is_some()) {
            return Ok(());
        }
        let Some(turn) = self.turn.as_mut() else {
            return Ok(());
        };
        // Nested tools have independent stream indices and sometimes a
        // separate session. Their outer tool result belongs to this slot.
        if row
            .get("parent_tool_use_id")
            .is_some_and(|v| v.raw() != b"null")
        {
            return Ok(());
        }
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
        if turn.accept(&kind, row)? {
            self.withdraw();
            self.turn = None;
            self.idle_since = Instant::now();
        }
        Ok(())
    }
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one run, current stream ID and at most 512 short message IDs per turn"
)]
struct Turn {
    run: String,
    selection: Option<control::Selection>,
    current: String,
    blocks: BTreeMap<String, usize>,
    answered: bool,
}

fn failure(run: &str, reason: &str) {
    println!(
        r#"{{"run":{run},"event":"error","text":{}}}"#,
        quote(&reason[..reason.floor_char_boundary(reason.len().min(4096))])
    );
}

#[expect(
    clippy::disallowed_macros,
    reason = "only the active message, block numbers and clipped display text survive a frame"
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
    fn accept(&mut self, kind: &str, row: Value<'_>) -> Result<bool, &'static str> {
        match kind {
            "stream_event" => {
                let event = row.get("event").ok_or("Invalid Claude stream event")?;
                match event.text("type").as_str() {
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
                for child in parts.children() {
                    let block = child.value;
                    if !assistant {
                        if block.text("type") == "tool_result" {
                            let key = block.text("tool_use_id");
                            check_id(&key)?;
                            let text = tool_text(block.get("content"))?;
                            let label = if block.get("is_error").is_some_and(|v| v.raw() == b"true")
                            {
                                "Failed"
                            } else {
                                "Result"
                            };
                            self.item(
                                "item",
                                "tool",
                                &format!("result.{key}"),
                                &format!("{label} · {text}"),
                            );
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
                    match block.text("type").as_str() {
                        "text" => {
                            self.item("item", "agent", &key, &block.text("text"));
                            self.answered = true;
                        }
                        "tool_use" => {
                            let input = block.get("input").map(raw_prefix).unwrap_or_default();
                            self.item(
                                "item",
                                "tool",
                                &key,
                                &format!("{}\n{input}", block.text("name")),
                            );
                        }
                        _ => {}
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

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "at most 128 host slots, a bounded mailbox and one incoming prompt"
)]
fn main() -> io::Result<()> {
    let idle = idle_limit(env::var_os("ROOST_CLAUDE_IDLE_SECS").as_deref())?;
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
    // A single lazy scanner, separate from the turn and approval loop. The
    // adapter owns its record directory. A client cannot supply a file path.
    let mut scanner = None;
    let mut workers = BTreeMap::<usize, Worker>::new();
    let mut serial = 0;
    println!(
        r#"{{"version":1,"provider":"claude","capabilities":["resume","recent","background","interrupt","usage","approval","control","models"]}}"#
    );
    let mut stopping = false;
    loop {
        let now = Instant::now();
        let mut wait = Duration::from_secs(86400);
        workers.retain(|slot, w| {
            if w.input.is_some() {
                match w.service(now, &mut wait) {
                    Ok(pending) if pending || w.turn.is_some() => return true,
                    Ok(_) => {}
                    Err(reason) => {
                        w.disconnected();
                        if let Some(turn) = &w.turn {
                            failure(&turn.run, reason);
                        }
                        return false;
                    }
                }
                // Slot zero is a private, non-persisting catalogue query.
                // It cannot own a conversation or receive a user prompt.
                if *slot == 0 {
                    return false;
                }
                let Some(timeout) = idle.filter(|_| !w.task_hold) else {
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
                w.interrupted();
                return false;
            }
            wait = wait.min(grace);
            true
        });
        if stopping && workers.is_empty() {
            break;
        }
        match rx.recv_timeout(wait) {
            Err(RecvTimeoutError::Timeout) => continue,
            Err(_) => break,
            Ok(Event::Stop) => {
                stopping = true;
                for worker in workers.values_mut() {
                    worker.close();
                }
            }
            Ok(Event::Request(line)) => {
                let v = Value::parse(line.as_bytes()).map_err(|_| io::ErrorKind::InvalidData)?;
                if v.text("op") == "sessions" {
                    let run = quote(&v.text("run"));
                    let scope = if v.get("all").is_some_and(|x| x.raw() == b"true") {
                        "all"
                    } else {
                        "here"
                    };
                    let arg = format!("{scope}\t{}\t{}", v.text("cursor"), v.text("query"));
                    let sender = scanner.get_or_insert_with(|| {
                        let (tx, jobs) = sync_channel::<(String, String)>(2);
                        thread::spawn(move || {
                            for (id, arg) in jobs {
                                match claude_sessions::list(&arg) {
                                    Ok(page) => println!(
                                        r#"{{"event":"control","run":{id},"result":{page}}}"#
                                    ),
                                    Err(reason) => control::error(&id, &reason),
                                }
                            }
                        });
                        tx
                    });
                    if sender.try_send((run.clone(), arg)).is_err() {
                        control::error(&run, "Saved session search busy. Try again.");
                    }
                    continue;
                }
                if v.text("op") == "models" {
                    let run = quote(&v.text("run"));
                    let session = v.text("thread");
                    let slot = workers
                        .iter()
                        .find(|(n, w)| {
                            **n != 0
                                && !session.is_empty()
                                && w.session == session
                                && w.input.is_some()
                        })
                        .map_or(0, |(n, _)| *n);
                    if slot == 0 && !workers.contains_key(&0) {
                        serial += 1;
                        match Worker::start(0, serial, String::new(), &tx) {
                            Ok(w) => {
                                workers.insert(0, w);
                            }
                            Err(e) => {
                                control::error(&run, &format!("Cannot query Claude models: {e}"));
                                continue;
                            }
                        }
                    }
                    if let Err(reason) = workers.get_mut(&slot).unwrap().query(
                        &run,
                        harness_claude::names::LIST_MODELS,
                        "{}",
                    ) {
                        control::error(&run, reason);
                    }
                    continue;
                }
                let slot = v
                    .get("slot")
                    .and_then(|s| s.raw_id().parse::<usize>().ok())
                    .filter(|n| (1..=128).contains(n))
                    .ok_or(io::ErrorKind::InvalidData)?;
                let run = quote(&v.text("run"));
                if v.text("op") == "control" {
                    let result = workers
                        .get_mut(&slot)
                        .ok_or("No active Claude worker for this slot")
                        .and_then(|worker| worker.control(&run, v));
                    if let Err(reason) = result {
                        control::error(&run, reason);
                    }
                    continue;
                }
                if v.text("op") == "answer" {
                    if let Some(worker) = workers.get_mut(&slot)
                        && let Err(reason) = worker.answer(&run, v)
                    {
                        worker.disconnected();
                        workers.remove(&slot);
                        failure(&run, reason);
                    }
                    continue;
                }
                if v.text("op") == "interrupt" {
                    if let Some(w) = workers.get_mut(&slot)
                        && w.turn.as_ref().is_some_and(|t| t.run == run)
                    {
                        w.close();
                    }
                    continue;
                }
                if v.text("op") != "send" || workers.get(&slot).is_some_and(|w| w.turn.is_some()) {
                    failure(&run, "Claude slot busy or operation unsupported");
                    continue;
                }
                let session = v.text("thread");
                if workers.get_mut(&slot).is_some_and(|w| {
                    w.input.is_none() || w.child.try_wait().ok().flatten().is_some()
                }) && let Some(mut old) = workers.remove(&slot)
                {
                    old.disconnected();
                }
                if workers.get(&slot).is_some_and(|w| w.session != session) {
                    failure(&run, "Claude session mismatch");
                    continue;
                }
                if let std::collections::btree_map::Entry::Vacant(entry) = workers.entry(slot) {
                    serial += 1;
                    match Worker::start(slot, serial, session, &tx) {
                        Ok(w) => {
                            entry.insert(w);
                        }
                        Err(e) => {
                            failure(&run, &format!("Cannot start Claude Code: {e}"));
                            continue;
                        }
                    }
                }
                let worker = workers.get_mut(&slot).unwrap();
                let Ok(prompt) = harness_claude::user_text(&v.text("text")) else {
                    failure(&run, "Claude input too large");
                    continue;
                };
                let model = v.text("model");
                if let Err(reason) = worker.begin(&run, prompt, &model) {
                    failure(&run, reason);
                }
            }
            Ok(Event::Output(slot, generation, result)) => {
                let Some(worker) = workers
                    .get_mut(&slot)
                    .filter(|w| w.generation == generation)
                else {
                    continue;
                };
                if let Err(reason) = result.and_then(|line| worker.frame(&line)) {
                    worker.disconnected();
                    if worker.input.is_none() {
                        worker.interrupted();
                    } else if let Some(turn) = &worker.turn {
                        failure(&turn.run, reason);
                    }
                    workers.remove(&slot);
                }
            }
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
