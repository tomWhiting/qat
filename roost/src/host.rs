use crate::{
    model::{Action, Change, PROMPT, Provider, Room, SLOTS},
    transport, wire,
};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::Duration;

#[expect(
    clippy::disallowed_types,
    reason = "one provider, at most 128 rooms and 64 connected views"
)]
struct Host {
    provider: Box<dyn Provider>,
    rooms: Vec<Room>,
    watchers: Vec<(usize, Weak<UnixStream>)>,
    revision: u64,
    stopping: Option<Arc<UnixStream>>,
    offline: Option<String>,
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "format one bounded snapshot or command reply per request"
)]
impl Host {
    fn wake(&mut self, change: Change) {
        if matches!(change, Change::None) {
            return;
        }
        self.revision += 1;
        self.watchers.retain(|(slot, weak)| {
            let Some(stream) = weak.upgrade() else {
                return false;
            };
            if matches!(change,Change::Slot(i) if i!=*slot) {
                return true;
            }
            // Only one outstanding four-byte notification per client.
            let _ = wire::write(&stream, "");
            false
        });
    }
    fn view(&self, n: usize, since: u64) -> Result<String, String> {
        let room = self.rooms.get(n).ok_or("no such slot")?;
        let first = room.entries.front().map_or(0, |m| m.id);
        let mut out = format!(
            "{}\t{first}\t{}\t{}\t{}\0",
            room.rev,
            room.dropped,
            room.question.unwrap_or(0),
            wire::label(self.offline.as_deref().unwrap_or(""))
        );
        for r in &self.rooms {
            let _ = write!(
                out,
                "{}\t{}\t{}\t{}\t{}\0",
                r.status(),
                wire::token(&r.thread),
                wire::label(&r.model),
                wire::label(&r.title),
                wire::label(&r.usage)
            );
        }
        out.push('\0');
        room.emit(&mut out, since);
        Ok(out)
    }
    fn command(&mut self, op: &str, number: usize, arg: &str) -> Result<String, String> {
        let slot = number.wrapping_sub(1);
        if self.stopping.is_some() {
            return Err("host shutting down".into());
        }
        let op = match op {
            "ensure" if self.rooms.is_empty() => "new",
            "ensure" => return Ok("1".into()),
            op => op,
        };
        match op {
            "capabilities" => {
                return Ok(format!(
                    "{}  {}",
                    self.provider.key(),
                    self.provider.capabilities()
                ));
            }
            "start" => {
                return Ok(format!(
                    "host {}  ·  {} slots",
                    std::process::id(),
                    self.rooms.len()
                ));
            }
            "list" if arg == "--json" => {
                use crate::json::quote;
                let mut out = format!(
                    r#"{{"provider":{},"offline":{},"slots":["#,
                    quote(self.provider.key()),
                    quote(self.offline.as_deref().unwrap_or(""))
                );
                for (i, r) in self.rooms.iter().enumerate() {
                    if i != 0 {
                        out.push(',');
                    }
                    let _ = write!(
                        out,
                        r#"{{"slot":{},"state":{},"thread":{},"turn":{},"model":{},"title":{},"usage":{},"request":{}}}"#,
                        i + 1,
                        quote(r.status()),
                        quote(wire::token(&r.thread)),
                        quote(wire::token(&r.turn)),
                        quote(&wire::label(&r.model)),
                        quote(&wire::label(&r.title)),
                        quote(&wire::label(&r.usage)),
                        r.question.unwrap_or(0)
                    );
                }
                out.push_str("]}");
                return Ok(out);
            }
            "list" => {
                let mut out =
                    String::from(" SLOT  STATE      THREAD                                TITLE");
                for (i, r) in self.rooms.iter().enumerate() {
                    let _ = write!(
                        out,
                        "\n {:>4}  {:<9}  {:<36}  {}",
                        i + 1,
                        r.status(),
                        wire::token(&r.thread),
                        wire::label(&r.title)
                    );
                }
                if let Some(e) = &self.offline {
                    let _ = write!(out, "\noffline: {e}");
                }
                return Ok(out);
            }
            "name" => {
                let r = self.rooms.get_mut(slot).ok_or("no such slot")?;
                if arg.trim().is_empty() {
                    return Err("expected a name".into());
                }
                r.title = wire::label(arg.trim());
                self.wake(Change::All);
                return Ok("Renamed".into());
            }
            "thread" => {
                let r = self.rooms.get(slot).ok_or("no such slot")?;
                if r.thread.is_empty() {
                    return Err("no saved thread".into());
                }
                return Ok(r.thread.clone());
            }
            "show" => {
                let r = self.rooms.get(slot).ok_or("no such slot")?;
                let mut out = format!("#{}   {}   {}   {}", number, r.status(), r.model, r.thread);
                if r.dropped {
                    out.push_str("\n[older items evicted]")
                }
                for m in &r.entries {
                    let _ = write!(out, "\n\n{}  {}", m.kind, m.body);
                }
                return Ok(out);
            }
            "stop" => {
                if arg != "--force" && self.rooms.iter().any(Room::busy) {
                    return Err("work still active. Detach instead or use stop --force".into());
                }
                return Ok("stopped".into());
            }
            "view" => return self.view(slot, arg.parse().unwrap_or(0)),
            _ => {}
        }
        if let Some(error) = &self.offline {
            return Err(error.clone());
        }
        if arg.len() > PROMPT {
            return Err("prompt exceeds 128 KiB".into());
        }
        if arg.trim().is_empty() && matches!(op, "ask" | "send" | "resume" | "answer") {
            return Err("empty request".into());
        }
        let create = matches!(op, "new" | "ask" | "resume" | "fork" | "before");
        let index = if create {
            if self.rooms.len() >= SLOTS {
                return Err("slot limit reached".into());
            }
            if op == "resume" && self.rooms.iter().any(|r| r.thread == arg) {
                return Err("this thread is already open".into());
            }
            self.rooms.push(Room::default());
            self.rooms.len() - 1
        } else {
            slot
        };
        let r = self.rooms.get_mut(index).ok_or("no such slot")?;
        let action = match op {
            "new" => None,
            "fork" | "before" => Some(Action::Fork {
                parent: slot,
                turn: arg,
                before: op == "before",
            }),
            "send" | "ask" if r.pending || r.question.is_some() => {
                return Err("wait for the pending request or answer it first".into());
            }
            "send" | "ask" => Some(Action::Send(arg)),
            "resume" => Some(Action::Resume(arg)),
            "interrupt" => Some(Action::Interrupt),
            "answer" => Some(Action::Answer(arg)),
            _ => return Err("unknown command".into()),
        };
        if let Some(action) = action {
            if let Err(e) = self.provider.act(&mut self.rooms, index, action) {
                if create {
                    self.rooms.pop();
                }
                return Err(e);
            }
            let r = &mut self.rooms[index];
            if r.title.is_empty() && matches!(op, "send" | "ask") {
                r.title = wire::label(arg);
            }
        }
        self.wake(Change::All);
        Ok((index + 1).to_string())
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one shared host across connection threads"
)]
type Shared = Arc<Mutex<Host>>;

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "opt-in snapshot of at most 128 provider IDs and short names"
)]
fn workspace(shared: &Shared, save: bool) -> Result<String, String> {
    use crate::json::{Json, quote};
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let path = Path::new(".roost/workspace.jsonl");
    let key = shared.lock().unwrap().provider.key().to_string();
    if key == "demo" {
        return Err("demo has no persistent workspace".into());
    }
    if save {
        let mut text = String::new();
        {
            let host = shared.lock().unwrap();
            for r in &host.rooms {
                if !r.thread.is_empty() {
                    let _ = writeln!(
                        text,
                        r#"{{"provider":{},"thread":{},"name":{}}}"#,
                        quote(&key),
                        quote(&r.thread),
                        quote(&r.title)
                    );
                }
            }
        }
        if text.is_empty() {
            return Err("no persistent threads to save".into());
        }
        let pending = path.with_extension(format!("{}.new", std::process::id()));
        let mut file = File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&pending)
            .map_err(|e| e.to_string())?;
        let result = file
            .write_all(text.as_bytes())
            .and_then(|_| file.sync_all())
            .and_then(|_| fs::rename(&pending, path));
        if let Err(e) = result {
            let _ = fs::remove_file(pending);
            return Err(e.to_string());
        }
        return Ok(format!("Saved {} threads", text.lines().count()));
    }
    let mut text = String::new();
    File::open(path)
        .and_then(|f| f.take(131073).read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    if text.len() > 131072 || text.lines().count() > SLOTS {
        return Err("oversized workspace".into());
    }
    let mut entries = Vec::new();
    for line in text.lines() {
        let v = lodestone_json::Value::parse(line.as_bytes()).map_err(|_| "invalid workspace")?;
        if v.text("provider") != key {
            return Err("workspace belongs to another provider".into());
        }
        let tid = v.text("thread");
        if tid.is_empty() || tid.len() > 128 {
            return Err("bad workspace thread".into());
        }
        entries.push((tid, wire::label(&v.text("name"))));
    }
    let mut h = shared.lock().unwrap();
    let mut opened = 0;
    for (id, title) in entries {
        if h.rooms.iter().any(|r| r.thread == id) {
            continue;
        }
        h.command("resume", 0, &id)?;
        h.rooms.last_mut().unwrap().title = title;
        opened += 1;
    }
    Ok(format!(
        "Requested {opened} threads · check list for status"
    ))
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "one page at a time, no socket I/O or provider wait under the host lock"
)]
fn history(shared: &Shared, index: usize, out: &mut UnixStream) -> Result<(), String> {
    let mut cursor = String::new();
    loop {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        {
            let mut h = shared.lock().unwrap();
            if let Some(e) = &h.offline {
                return Err(e.clone());
            }
            let Host {
                rooms, provider, ..
            } = &mut *h;
            let room = rooms.get(index).ok_or("no such slot")?;
            provider.page(room, &cursor, tx)?;
        }
        let page = rx
            .recv_timeout(Duration::from_secs(8))
            .map_err(|_| "history timed out")??;
        out.write_all(page.rows.as_bytes())
            .map_err(|e| e.to_string())?;
        if page.next.is_empty() {
            return Ok(());
        }
        if page.next == cursor {
            return Err("repeated history cursor".into());
        }
        cursor = page.next;
    }
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one socket handle and one request at a time per client"
)]
fn client(mut stream: UnixStream, shared: Shared, path: &Path) -> io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let writer = Arc::new(stream.try_clone()?);
    loop {
        let msg = wire::read(&mut stream)?;
        let mut parts = msg.splitn(3, '\t');
        let op = parts.next().unwrap_or("");
        let n = parts.next().unwrap_or("").parse::<usize>().unwrap_or(0);
        let arg = parts.next().unwrap_or("");
        if matches!(op, "save" | "restore") {
            // A terminal reuses its connection after a workspace operation.
            // Disarm its wake-up before dropping the lock for filesystem I/O.
            shared
                .lock()
                .unwrap()
                .watchers
                .retain(|(_, w)| !w.ptr_eq(&Arc::downgrade(&writer)));
            let result = workspace(&shared, op == "save");
            wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")))?;
            continue;
        }
        if op == "export" {
            let result = history(&shared, n.wrapping_sub(1), &mut stream);
            return match result {
                Ok(()) => stream.write_all(b"\0\n"),
                Err(e) => writeln!(stream, "!{}", wire::label(&e)),
            };
        }
        if op == "recent" {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let request = {
                let mut h = shared.lock().unwrap();
                if let Some(error) = &h.offline {
                    Err(error.clone())
                } else {
                    h.provider.recent(arg, tx)
                }
            };
            // No host lock while Codex looks up saved threads.
            let response = request.and_then(|_| {
                rx.recv_timeout(Duration::from_secs(8))
                    .unwrap_or_else(|_| Err("thread list unavailable".into()))
            });
            return wire::write(&writer, &response.unwrap_or_else(|e| format!("!{e}")));
        }
        let (result, rev, stop) = {
            let mut host = shared.lock().unwrap();
            host.watchers
                .retain(|(_, w)| w.strong_count() > 0 && !w.ptr_eq(&Arc::downgrade(&writer)));
            let result = host.command(op, n, arg);
            let stop = op == "stop" && result.is_ok();
            if stop {
                host.stopping = Some(writer.clone());
            }
            (result, host.revision, stop)
        };
        let watch = op == "view" && result.is_ok();
        if stop {
            // The listener acknowledges only after releasing the project lock.
            let _ = UnixStream::connect(path);
            return Ok(());
        }
        wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")))?;
        if watch {
            let mut host = shared.lock().unwrap();
            if host.revision == rev {
                host.watchers.push((n - 1, Arc::downgrade(&writer)))
            } else {
                wire::write(&writer, "")?
            }
        }
    }
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "one host, one connection worker per admitted view, at most 64"
)]
pub fn serve(path: &Path, count: usize) -> io::Result<()> {
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.try_lock()
        .map_err(|_| io::Error::other("host already running"))?;
    if let Ok(m) = path.symlink_metadata() {
        if !m.file_type().is_socket() {
            return Err(io::Error::other("refusing to replace a non-socket file"));
        }
        fs::remove_file(path)?
    }
    let mut rooms = Vec::new();
    let mut engine = None;
    let provider: Box<dyn Provider> = if count > 0 {
        for i in 0..count {
            let mut r = Room {
                thread: format!("demo-{}", i + 1),
                model: "simulator".into(),
                title: format!(
                    "{} · {:02}",
                    ["Planner", "Reviewer", "Builder", "Researcher"][i % 4],
                    i + 1
                ),
                ..Room::default()
            };
            r.note("you", "Report progress while I work in another view.");
            r.turn = "demo".into();
            rooms.push(r);
        }
        Box::new(Demo)
    } else {
        let (codex, process, reader) = transport::launch()?;
        engine = Some((process, reader));
        codex
    };
    let shared = Arc::new(Mutex::new(Host {
        rooms,
        provider,
        watchers: vec![],
        revision: 0,
        stopping: None,
        offline: None,
    }));
    let state = shared.clone();
    let mut app_server = None;
    if let Some((process, reader)) = engine {
        app_server = Some(process);
        thread::spawn(move || {
            let result = transport::read(reader, |line| {
                let mut h = state.lock().unwrap();
                let Host {
                    rooms, provider, ..
                } = &mut *h;
                let change = provider.event(rooms, line)?;
                h.wake(change);
                Ok(())
            });
            let mut h = state.lock().unwrap();
            let reason = result
                .err()
                .unwrap_or_else(|| "Provider disconnected".into());
            for r in &mut h.rooms {
                r.pending = false;
                r.turn.clear();
                r.question = None;
                r.error(&reason);
            }
            h.offline = Some(reason);
            h.wake(Change::All);
        });
    } else {
        thread::spawn(move || {
            for tick in 1..=120 {
                thread::sleep(Duration::from_millis(120));
                let mut h = state.lock().unwrap();
                for r in &mut h.rooms {
                    if r.turn == "demo" {
                        r.put(
                            "stream",
                            "agent",
                            &format!("Step {tick:03}   Checking the next batch of records.\n"),
                            true,
                        );
                        if tick == 120 {
                            r.turn.clear()
                        }
                    }
                }
                h.wake(Change::All);
            }
        });
    }
    let listener = UnixListener::bind(path)?;
    let clients = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    use std::sync::atomic::Ordering::Relaxed;
    for connection in listener.incoming() {
        let s = connection?;
        if shared.lock().unwrap().stopping.is_some() {
            break;
        }
        if clients.load(Relaxed) >= 64 {
            continue;
        }
        let (state, endpoint, clients) = (shared.clone(), path.to_owned(), clients.clone());
        clients.fetch_add(1, Relaxed);
        thread::spawn(move || {
            let _ = client(s, state, &endpoint);
            clients.fetch_sub(1, Relaxed);
        });
    }
    drop(listener);
    shared.lock().unwrap().provider.shutdown();
    fs::remove_file(path)?;
    drop(app_server);
    drop(lock);
    if let Some(writer) = &shared.lock().unwrap().stopping {
        wire::write(writer, "stopped")?;
    }
    Ok(())
}

struct Demo;
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded demo prompts and synthetic thread labels"
)]
impl Provider for Demo {
    fn act(&mut self, rooms: &mut [Room], slot: usize, a: Action<'_>) -> Result<(), String> {
        let r = &mut rooms[slot];
        match a {
            Action::Send(text) => {
                if r.thread.is_empty() {
                    r.thread = format!("demo-{}", slot + 1);
                    r.model = "simulator".into()
                }
                r.note("you", text);
                r.note(
                    "agent",
                    "Local simulation · message received. No model was contacted.",
                );
            }
            Action::Interrupt => {
                r.turn.clear();
                r.note("system", "Interrupted")
            }
            _ => return Err("unsupported in demo".into()),
        }
        Ok(())
    }
    fn event(&mut self, _: &mut [Room], _: &str) -> Result<Change, String> {
        Ok(Change::None)
    }
}
