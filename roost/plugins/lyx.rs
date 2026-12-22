//! Follow one Lyx-owned record per slot. No CLI, database, or network access.
#![forbid(unsafe_code)]
use lodestone_json::Value;
use roost_plugins::{
    json::{Json, decode, quote},
    lines,
};
use std::{
    env,
    fs::{self, File, Metadata},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::PathBuf,
    process::Command,
    sync::mpsc::{self, RecvTimeoutError},
    time::Duration,
};

const WINDOW: u64 = 2 * 1024 * 1024;
const LINE: usize = 1024 * 1024;

#[expect(clippy::disallowed_types, reason = "one local Lyx root per provider")]
fn home() -> io::Result<PathBuf> {
    if let Some(h) = env::var_os("LYX_HOME").filter(|x| !x.is_empty()) {
        return Ok(h.into());
    }
    Ok(PathBuf::from(env::var_os("HOME").ok_or(io::Error::other("set LYX_HOME"))?).join(".lyx"))
}

#[expect(
    clippy::disallowed_types,
    reason = "one session ID and optional record path from a bounded announcement"
)]
struct Session {
    id: String,
    path: PathBuf,
    stamp: (u64, u64, i64, i64),
    record: PathBuf,
    streams: PathBuf,
}

fn stamp(m: &Metadata) -> (u64, u64, i64, i64) {
    (m.dev(), m.ino(), m.mtime(), m.mtime_nsec())
}

#[expect(
    clippy::disallowed_macros,
    reason = "encoded Lyx agent segment and record filenames"
)]
impl Session {
    fn read(agent: &str) -> io::Result<Self> {
        if agent.is_empty()
            || agent.len() > 120
            || !agent
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_./~%".contains(&b))
        {
            return Err(io::Error::other("invalid Lyx agent"));
        }
        let root = home()?;
        // Same segment escaping as Lyx Home::session and Home::streams.
        let name = agent
            .replace('~', "~t")
            .replace('%', "~p")
            .replace('.', "~d")
            .replace('/', "%");
        let path = root.join("sessions").join(format!("{name}.json"));
        let file = File::open(&path)
            .map_err(|_| io::Error::other("cannot open Lyx announcement for this agent"))?;
        let meta = file.metadata()?;
        let mut buf = [0; 16384];
        if !meta.is_file() || meta.len() > buf.len() as u64 {
            return Err(io::Error::other("invalid Lyx announcement"));
        }
        let buf = &mut buf[..meta.len() as usize];
        (&file).read_exact(buf)?;
        let v = Value::parse(buf).map_err(|_| io::Error::other("invalid Lyx announcement"))?;
        let id = v.text("session");
        if id.is_empty()
            || id.len() + 1 + agent.len() > 128
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err(io::Error::other("invalid Lyx session ID"));
        }
        let record = v.text("record").into();
        Ok(Self {
            id,
            path,
            stamp: stamp(&meta),
            record,
            streams: root.join("streams").join(name),
        })
    }
    #[expect(clippy::disallowed_types, reason = "one selected local recording path")]
    fn source(&self) -> io::Result<(PathBuf, Format)> {
        let leaf = format!("{}.jsonl", self.id);
        for (path, format) in [
            (self.streams.join("codex").join(&leaf), Format::Codex),
            (self.streams.join(leaf), Format::Claude),
        ] {
            if path.is_file() {
                return Ok((path, format));
            }
        }
        if self.record.is_absolute()
            && self.record.extension().is_some_and(|ext| ext == "jsonl")
            && self.record.is_file()
        {
            return Ok((self.record.clone(), Format::Transcript));
        }
        Err(io::Error::other(
            "no local Lyx stream or transcript for this session",
        ))
    }
}

#[derive(Clone, Copy)]
enum Format {
    Codex,
    Claude,
    Transcript,
    Rollout,
}

#[expect(
    clippy::disallowed_types,
    reason = "one pinned recording per slot with at most one incomplete line"
)]
struct Follow {
    session: Session,
    file: BufReader<File>,
    source: PathBuf,
    identity: (u64, u64),
    format: Format,
    prefix: String,
    agent: String,
    pos: u64,
    skip: bool,
    pending: Vec<u8>,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded input line, slot labels and event identifiers"
)]
impl Follow {
    fn open(agent: &str, id: &str, prefix: String) -> io::Result<Self> {
        let session = Session::read(agent)?;
        if id != session.id {
            return Err(io::Error::other("Lyx session changed before attach"));
        }
        let (source, mut format) = session.source()?;
        let mut file = BufReader::new(File::open(&source)?);
        let meta = file.get_ref().metadata()?;
        let identity = (meta.dev(), meta.ino());
        let len = meta.len();
        // Rollout entries lack thread IDs. Only trust a pinned session_meta header.
        if matches!(format, Format::Transcript) {
            let mut head = Vec::new();
            file.by_ref().take(64 * 1024).read_until(b'\n', &mut head)?;
            if let Ok(v) = Value::parse(&head)
                && v.text("type") == "session_meta"
            {
                if v.get("payload").is_none_or(|p| p.text("id") != id) {
                    return Err(io::Error::other("rollout belongs to another session"));
                }
                format = Format::Rollout;
            }
        }
        let pos = len.saturating_sub(WINDOW);
        file.seek(SeekFrom::Start(pos.saturating_sub(1)))?;
        let skip = pos > 0 && file.by_ref().bytes().next().transpose()? != Some(b'\n');
        println!(
            r#"{{{prefix},"event":"session","agent":{},"title":{},"partial":{}}}"#,
            quote(agent),
            quote(&format!("{agent} · {id}")),
            pos > 0
        );
        Ok(Self {
            session,
            file,
            source,
            identity,
            format,
            prefix,
            agent: agent.into(),
            pos,
            skip,
            pending: Vec::new(),
        })
    }
    fn poll(&mut self) -> io::Result<bool> {
        // Lyx publishes announcements by rename. Never follow a name to another run.
        if stamp(&fs::metadata(&self.session.path)?) != self.session.stamp {
            let current = Session::read(&self.agent)?;
            if current.id != self.session.id || current.record != self.session.record {
                return Err(io::Error::other(
                    "Lyx changed sessions · reopen the agent to follow the new record",
                ));
            }
            self.session = current;
        }
        let m = fs::metadata(&self.source)?;
        if (m.dev(), m.ino()) != self.identity || m.len() < self.pos {
            return Err(io::Error::other(
                "record replaced or truncated · stopped following",
            ));
        }
        // Bound work per slot. Carry partial UTF-8 as bytes until the newline.
        let end = m.len().min(self.pos + 256 * 1024);
        while self.pos < end {
            let buf = self.file.fill_buf()?;
            if buf.is_empty() {
                return Err(io::Error::other("record shortened while reading"));
            }
            let buf = &buf[..buf.len().min((end - self.pos) as usize)];
            let n = buf
                .iter()
                .position(|b| *b == b'\n')
                .map_or(buf.len(), |i| i + 1);
            let whole = buf[n - 1] == b'\n';
            if !self.skip {
                if self.pending.len() + n > LINE {
                    self.skip = true;
                    self.pending.clear();
                    println!(
                        r#"{{{},"event":"item","kind":"system","id":"skip-{}","text":"Record over 1 MiB skipped"}}"#,
                        self.prefix, self.pos
                    );
                } else {
                    self.pending.extend_from_slice(&buf[..n])
                }
            }
            self.file.consume(n);
            self.pos += n as u64;
            if whole {
                if !self.skip
                    && let Ok(v) = Value::parse(&self.pending)
                {
                    self.emit(v);
                }
                self.skip = false;
                self.pending.clear();
                if self.pending.capacity() > 65536 {
                    self.pending = Vec::new()
                }
            }
        }
        Ok(end < m.len())
    }
    fn emit(&self, v: Value<'_>) {
        let start = self.pos - self.pending.len() as u64;
        // Keep desktop passage references stable as the replay window advances.
        // Each emitted part occupies at least one byte in this record.
        let mut local = start;
        let mut item = |id: &str, turn: &str, kind: &str, text: &str, at: u64| {
            if text.is_empty() {
                return;
            }
            local += 1;
            let fallback = format!("byte-{start}");
            let id = if id.is_empty() || id.len() > 128 || id.chars().any(char::is_control) {
                &fallback
            } else {
                id
            };
            println!(
                r#"{{{},"event":"item","local":{local},"id":{},"turn":{},"kind":"{kind}","text":{},"at":{at}}}"#,
                self.prefix,
                quote(id),
                quote(turn),
                quote(text)
            );
        };
        match self.format {
            Format::Codex => {
                if v.text("method") != "item/completed" {
                    return;
                }
                let Some(p) = v.get("params") else { return };
                if p.text("threadId") != self.session.id {
                    return;
                }
                let Some(i) = p.get("item") else { return };
                let at = p
                    .get("completedAtMs")
                    .or_else(|| v.get("emittedAtMs"))
                    .and_then(|x| x.raw_id().parse::<u64>().ok())
                    .unwrap_or(0)
                    / 1000;
                let id = i.text("id");
                let turn = p.text("turnId");
                match i.text("type").as_str() {
                    "agentMessage" => item(&id, &turn, "agent", &i.text("text"), at),
                    "userMessage" => {
                        if let Some(parts) = i.get("content") {
                            let mut text = String::new();
                            for part in parts
                                .children()
                                .map(|x| x.value)
                                .filter(|x| x.text("type") == "text")
                            {
                                text.push_str(&part.text("text"))
                            }
                            item(&id, &turn, "you", &text, at)
                        }
                    }
                    "commandExecution" => item(&id, &turn, "command", &i.text("command"), at),
                    "mcpToolCall" | "dynamicToolCall" => {
                        item(&id, &turn, "tool", &i.text("tool"), at)
                    }
                    _ => {}
                }
            }
            Format::Rollout => {
                if v.text("type") != "event_msg" {
                    return;
                }
                let Some(p) = v.get("payload") else { return };
                let kind = match p.text("type").as_str() {
                    "user_message" => "you",
                    "agent_message" => "agent",
                    _ => return,
                };
                item("", "", kind, &p.text("message"), 0)
            }
            Format::Claude | Format::Transcript => {
                if v.get("session_id")
                    .or_else(|| v.get("sessionId"))
                    .is_none_or(|x| !x.equals_str(&self.session.id))
                    || v.get("isSidechain").is_some_and(|x| x.raw() == b"true")
                    || v.get("parent_tool_use_id")
                        .is_some_and(|x| x.raw() != b"null")
                {
                    return;
                }
                let kind = match v.text("type").as_str() {
                    "user" => "you",
                    "assistant" => "agent",
                    _ => return,
                };
                let Some(parts) = v.get("message").and_then(|p| p.get("content")) else {
                    return;
                };
                let mut uuid = v.text("uuid");
                if uuid.is_empty() || uuid.len() > 110 {
                    uuid = format!("byte-{start}")
                }
                if parts.raw().starts_with(b"\"") {
                    item(&uuid, "", kind, &decode(parts), 0);
                    return;
                }
                for (n, b) in parts.children().enumerate() {
                    let id = format!("{uuid}-{n}");
                    match b.value.text("type").as_str() {
                        "text" => item(&id, "", kind, &b.value.text("text"), 0),
                        "tool_use" => item(&id, "", "tool", &b.value.text("name"), 0),
                        _ => {}
                    }
                }
            }
        }
    }
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded by the host slot limit with one shared wait for all records"
)]
fn serve() -> io::Result<()> {
    let (tx, rx) = mpsc::sync_channel(16);
    std::thread::spawn(move || {
        let _ = lines(io::stdin().lock(), 4096, |s| {
            tx.send(s).map_err(io::Error::other)
        });
    });
    println!(r#"{{"version":1,"provider":"lyx","capabilities":["observe"]}}"#);
    let mut watches: Vec<Follow> = Vec::new();
    let mut wait = Duration::ZERO;
    loop {
        let next = if watches.is_empty() {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            rx.recv_timeout(wait)
        };
        match next {
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
            Ok(line) => {
                let v = Value::parse(line.as_bytes())
                    .map_err(|_| io::Error::other("invalid provider request"))?;
                let thread = v.text("thread");
                let prefix = format!(
                    r#""run":{},"thread":{}"#,
                    quote(&v.text("run")),
                    quote(&thread)
                );
                let result = match thread.split_once('@') {
                    Some((name, id)) if v.text("op") == "observe" && watches.len() < 128 => {
                        Follow::open(name, id, prefix.clone())
                    }
                    _ => Err(io::Error::other("expected a Lyx agent@session")),
                };
                match result {
                    Ok(w) => watches.push(w),
                    Err(e) => println!(
                        r#"{{{prefix},"event":"error","text":{}}}"#,
                        quote(&format!("{e}"))
                    ),
                }
            }
        }
        // One timer per provider. Drain backlog fairly, then back off across quiet files.
        wait = (wait + Duration::from_millis(125)).min(Duration::from_secs(1));
        watches.retain_mut(|w| {
            let before = w.pos;
            match w.poll() {
                Ok(more) => {
                    if more {
                        wait = Duration::ZERO
                    } else if before != w.pos {
                        wait = wait.min(Duration::from_millis(125))
                    }
                    true
                }
                Err(e) => {
                    println!(
                        r#"{{{},"event":"error","text":{}}}"#,
                        w.prefix,
                        quote(&format!("{e}"))
                    );
                    false
                }
            }
        });
    }
}

#[expect(
    clippy::disallowed_macros,
    reason = "one pinned observation selector passed to the sibling host"
)]
fn main() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let Some(agent) = args.next() else {
        return serve();
    };
    let mode = args.next().unwrap_or_default();
    if args.next().is_some()
        || !matches!(mode.as_str(), "" | "--gui" | "--web" | "--headless")
        || agent.starts_with('-')
    {
        return Err(io::Error::other(
            "usage: roost-lyx AGENT [--headless|--gui|--web]",
        ));
    }
    let s = Session::read(&agent)?;
    s.source()?;
    let exe = env::current_exe()?.canonicalize()?;
    let roost = exe.with_file_name("roost");
    let answer = Command::new(&roost)
        .env("ROOST_PROVIDER", exe)
        .args(["observe", "lyx", &format!("{agent}@{}", s.id)])
        .output()?;
    if !answer.status.success() {
        io::Write::write_all(&mut io::stderr(), &answer.stderr)?;
        std::process::exit(1)
    }
    let slot = std::str::from_utf8(&answer.stdout)
        .unwrap_or_default()
        .trim();
    if slot.parse::<usize>().is_err() {
        return Err(io::Error::other("invalid Roost slot"));
    }
    let mut client = Command::new(roost);
    match mode.as_str() {
        "--headless" => {
            println!("{slot}");
            return Ok(());
        }
        "--gui" => client.args(["gui", slot]),
        "--web" => client.args(["gui", slot, "--web"]),
        _ => client.args(["attach", slot]),
    };
    Err(client.exec())
}
