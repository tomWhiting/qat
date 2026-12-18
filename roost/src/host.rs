use crate::{
    data::catalog::{Kind, TIMEOUT},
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
    // A queued prompt starts a new turn. Keep the front until asynchronous
    // thread creation and turn submission have both been acknowledged.
    fn advance(&mut self, slot: usize) {
        loop {
            let r = &mut self.rooms[slot];
            if r.dispatching && !r.pending {
                r.dispatching = false;
                if !r.failed {
                    r.queue.pop_front();
                }
            }
            if r.queue.is_empty() {
                r.paused = false;
                return;
            }
            if r.busy() || r.paused || self.stopping.is_some() {
                return;
            }
            let prompt = r.queue.front().unwrap().clone();
            if let Err(error) = self
                .provider
                .act(&mut self.rooms, slot, Action::Send(&prompt))
            {
                self.rooms[slot].error(&error);
                return;
            }
            let r = &mut self.rooms[slot];
            if r.title.is_empty() {
                r.title = wire::label(&prompt);
            }
            r.dispatching = true;
        }
    }
    fn advance_queues(&mut self) {
        for slot in 0..self.rooms.len() {
            if !self.rooms[slot].queue.is_empty() {
                self.advance(slot);
            }
        }
    }
    fn event(&mut self, line: &str) -> Result<(), String> {
        let change = self.provider.event(&mut self.rooms, line)?;
        if matches!(change, Change::All) {
            self.advance_queues();
        }
        self.wake(change);
        Ok(())
    }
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
    fn view(&self, n: usize, revision: &str) -> Result<String, String> {
        let timed = revision.ends_with("/2");
        let since = revision.trim_end_matches("/2").parse().unwrap_or(0);
        let room = self.rooms.get(n).ok_or("no such slot")?;
        let first = room.entries.front().map_or(0, |m| m.id);
        let mut out = format!(
            "{}\t{first}\t{}\t{}\t{}",
            room.rev,
            room.dropped,
            room.question.unwrap_or(0),
            wire::label(self.offline.as_deref().unwrap_or(""))
        );
        if timed {
            out.push_str("\t2");
        }
        out.push('\0');
        for r in &self.rooms {
            let _ = write!(
                out,
                "{}\t{}\t{}\t{}\t{}",
                r.status(),
                wire::token(&r.thread),
                wire::label(r.model()),
                wire::label(&r.title),
                wire::label(&r.usage)
            );
            if timed {
                let _ = write!(
                    out,
                    "\t{}\t{}\t{}",
                    wire::label(&r.agent),
                    r.rev,
                    r.queued()
                );
            }
            out.push('\0');
        }
        out.push('\0');
        room.emit(&mut out, since, timed);
        Ok(out)
    }
    fn command(&mut self, op: &str, number: usize, arg: &str) -> Result<String, String> {
        let slot = number.wrapping_sub(1);
        if self.stopping.is_some() {
            return Err("host shutting down".into());
        }
        let observing = self.provider.capabilities() == "observe";
        let arg = if op == "observe" {
            let (provider, id) = arg.split_once(' ').ok_or("expected provider and ID")?;
            if !observing || self.provider.key() != provider {
                return Err(
                    "another provider owns this directory · use a separate directory".into(),
                );
            }
            id
        } else {
            arg
        };
        let op = match op {
            // Resolve against the live roster under the same lock as slot
            // allocation. Two clients opening one saved ID share the slot.
            "open" | "observe" => {
                if !arg.is_empty()
                    && let Some(index) = self.rooms.iter().position(|r| r.thread == arg)
                {
                    return Ok((index + 1).to_string());
                }
                "resume"
            }
            "ensure" if self.rooms.is_empty() => "new",
            "ensure" => return Ok("1".into()),
            op => op,
        };
        if observing
            && !matches!(
                op,
                "capabilities" | "start" | "list" | "thread" | "show" | "view" | "stop" | "resume"
            )
        {
            return Err("read-only observer · send and approve in the original session".into());
        }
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
                        r#"{{"slot":{},"state":{},"thread":{},"turn":{},"model":{},"title":{},"agent":{},"usage":{},"request":{},"queued":{}}}"#,
                        i + 1,
                        quote(r.status()),
                        quote(wire::token(&r.thread)),
                        quote(wire::token(&r.turn)),
                        quote(r.model()),
                        quote(&wire::label(&r.title)),
                        quote(&r.agent),
                        quote(&wire::label(&r.usage)),
                        r.question.unwrap_or(0),
                        r.queued()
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
                r.agent.clone_from(&r.title);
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
                let mut out = format!(
                    "#{}   {}   {}   {}",
                    number,
                    r.status(),
                    r.model(),
                    r.thread
                );
                if r.queued() > 0 {
                    let _ = write!(out, "\n{} queued", r.queued());
                }
                if r.dropped {
                    out.push_str("\n[older items evicted]")
                }
                for m in &r.entries {
                    let _ = write!(out, "\n\n{}  {}", m.kind, m.body);
                }
                return Ok(out);
            }
            "stop" => {
                if arg != "--force" && self.rooms.iter().any(|r| r.busy() || !r.queue.is_empty()) {
                    return Err("work still active. Detach instead or use stop --force".into());
                }
                return Ok("stopped".into());
            }
            "view" => return self.view(slot, arg),
            "dequeue" | "unqueue" if !arg.is_empty() => {
                return Err("queue controls take no arguments".into());
            }
            "unqueue" => {
                let r = self.rooms.get_mut(slot).ok_or("no such slot")?;
                // The in-flight send is no longer a waiting message. Keep
                // its recovery copy until we know whether it was accepted.
                r.queue.truncate(usize::from(r.dispatching));
                r.paused = false;
                self.wake(Change::All);
                return Ok(number.to_string());
            }
            _ => {}
        }
        if let Some(error) = &self.offline {
            return Err(error.clone());
        }
        if arg.len() > PROMPT {
            return Err("prompt exceeds 128 KiB".into());
        }
        if arg.trim().is_empty()
            && matches!(
                op,
                "ask" | "send" | "resume" | "answer" | "queue" | "skill" | "model"
            )
        {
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
            "model" => {
                let choice = r
                    .models
                    .find(arg)
                    .ok_or("unknown model here · open /model to refresh")?;
                r.selected = Some(choice.id.clone());
                None
            }
            "queue" => {
                if r.queue.len() >= 8
                    || r.queue.iter().map(String::len).sum::<usize>() + arg.len() > PROMPT
                {
                    return Err("queue full (8 messages or 128 KiB)".into());
                }
                r.queue.push_back(arg.into());
                self.advance(index);
                None
            }
            "dequeue" => {
                if !r.paused {
                    return Err("no paused queue here".into());
                }
                r.paused = false;
                self.advance(index);
                None
            }
            "fork" | "before" => Some(Action::Fork {
                parent: slot,
                turn: arg,
                before: op == "before",
            }),
            "send" | "ask" | "skill" if r.pending || r.question.is_some() => {
                return Err("wait for the pending request or answer it first".into());
            }
            "send" | "ask" => Some(Action::Send(arg)),
            "skill" => {
                let (name, text) = arg.split_once(' ').unwrap_or((arg, ""));
                r.skills
                    .find(name)
                    .ok_or("unknown skill here · open /skills to refresh")?;
                Some(Action::Skill { name, text })
            }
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
            if r.title.is_empty() && matches!(op, "send" | "ask" | "skill") {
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
    reason = "two bounded listings per client, with one deadline outside the host lock"
)]
fn catalog(shared: &Shared, slot: usize) -> Result<String, String> {
    let (skills, skill_rx) = std::sync::mpsc::sync_channel(1);
    let (models, model_rx) = std::sync::mpsc::sync_channel(1);
    let (request, mut generation) = {
        let mut h = shared.lock().unwrap();
        if let Some(error) = &h.offline {
            return Err(error.clone());
        }
        let Host {
            rooms, provider, ..
        } = &mut *h;
        let room = rooms.get_mut(slot).ok_or("no such slot")?;
        room.catalog_request += 1;
        provider.discover(room, Kind::Skill, skills)?;
        provider.discover(room, Kind::Model, models)?;
        (room.catalog_request, room.generation)
    };
    let deadline = std::time::Instant::now() + TIMEOUT;
    let mut skills = skill_rx
        .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
        .unwrap_or_else(|_| Err("skills unavailable".into()));
    let models = model_rx
        .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
        .unwrap_or_else(|_| Err("models unavailable".into()));
    let mut h = shared.lock().unwrap();
    // A workspace edit may invalidate skills while model/list is
    // outstanding. Only the latest caller can re-read, within its original
    // deadline. Never publish a superseded path or hold the lock across IO.
    if h.rooms[slot].catalog_request == request
        && h.rooms[slot].generation != generation
        && std::time::Instant::now() < deadline
    {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let Host {
            rooms, provider, ..
        } = &mut *h;
        generation = rooms[slot].generation;
        provider.discover(&rooms[slot], Kind::Skill, tx)?;
        drop(h);
        skills = rx
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .unwrap_or_else(|_| Err("skills unavailable".into()));
        h = shared.lock().unwrap();
    }
    let mut out = format!("provider\t{}\n", h.provider.key());
    let room = &mut h.rooms[slot];
    if room.catalog_request != request {
        return Err("newer catalog requested".into());
    }
    if room.generation != generation {
        skills = Err("skills changed again · refresh to retry".into());
    }
    if let Err(error) = &skills {
        let _ = writeln!(out, "error\tskill\t{}", wire::label(error));
    }
    if let Err(error) = &models {
        let _ = writeln!(out, "error\tmodel\t{}", wire::label(error));
    }
    room.skills = skills.unwrap_or_default();
    room.models = models.unwrap_or_default();
    room.skills.emit("skill", &mut out);
    room.models.emit("model", &mut out);
    Ok(out)
}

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
                        r#"{{"provider":{},"thread":{},"name":{},"agent":{}}}"#,
                        quote(&key),
                        quote(&r.thread),
                        quote(&r.title),
                        quote(&r.agent)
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
        .and_then(|f| f.take(262145).read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    if text.len() > 262144 || text.lines().count() > SLOTS {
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
        entries.push((
            tid,
            wire::label(&v.text("name")),
            wire::label(&v.text("agent")),
        ));
    }
    let mut h = shared.lock().unwrap();
    let mut opened = 0;
    for (id, title, agent) in entries {
        if h.rooms.iter().any(|r| r.thread == id) {
            continue;
        }
        h.command("resume", 0, &id)?;
        let r = h.rooms.last_mut().unwrap();
        r.title = title;
        r.agent = agent;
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
        if op == "catalog" {
            let result = catalog(&shared, n.wrapping_sub(1));
            return wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")));
        }
        if matches!(op, "recent" | "sessions") {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let request = {
                let mut h = shared.lock().unwrap();
                if let Some(error) = &h.offline {
                    Err(error.clone())
                } else {
                    h.provider.recent(arg, op == "sessions", tx)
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
            let result = transport::read(reader, |line| state.lock().unwrap().event(line));
            let mut h = state.lock().unwrap();
            let reason = result
                .err()
                .unwrap_or_else(|| "Provider disconnected".into());
            for r in &mut h.rooms {
                r.pending = false;
                r.turn.clear();
                r.question = None;
                r.dispatching = false;
                if let Some(run) = &mut r.observer {
                    run.clear();
                }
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
                h.advance_queues();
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
                r.failed = false;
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
                r.pause();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Json;
    use lodestone_json::Value;
    use std::sync::mpsc::sync_channel;

    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "one two-slot host fixture"
    )]
    fn host(provider: impl Provider + 'static) -> Host {
        Host {
            provider: Box::new(provider),
            rooms: vec![Room::default(), Room::default()],
            watchers: vec![],
            revision: 0,
            stopping: None,
            offline: None,
        }
    }

    #[test]
    #[expect(
        clippy::disallowed_macros,
        reason = "short provider fixture with the issued run ID"
    )]
    fn observer_requires_both_ids_and_rejects_late_events() {
        let (tx, rx) = sync_channel(2);
        let mut h=host(crate::bridge::hello(tx,&b"{\"version\":1,\"provider\":\"reader\",\"capabilities\":[\"resume\",\"send\",\"observe\"]}\n"[..]).unwrap());
        h.rooms.clear();
        assert_eq!(h.command("observe", 0, "reader pinned").unwrap(), "1");
        let request = rx.recv().unwrap();
        let v = Value::parse(request.as_bytes()).unwrap();
        assert_eq!(v.text("op"), "observe");
        let run = v.text("run");
        let item = |run: &str, id: &str| {
            format!(
                r#"{{"event":"item","run":"{run}","thread":"{id}","text":"bound","kind":"you","id":"k","turn":"t","at":42}}"#
            )
        };
        h.event(&item("other", "pinned")).unwrap();
        h.event(&item(&run, "other")).unwrap();
        h.event(&item(&run, "")).unwrap();
        assert!(h.rooms[0].entries.is_empty());
        h.event(&item(&run, "pinned")).unwrap();
        let m = &h.rooms[0].entries[0];
        assert_eq!((m.kind, m.observed, m.turn.as_str()), ("you", 42, "t"));
        h.event(&format!(
            r#"{{"event":"done","run":"{run}","thread":"pinned"}}"#
        ))
        .unwrap();
        let rev = h.rooms[0].rev;
        h.event(&item(&run, "pinned")).unwrap();
        assert_eq!(h.rooms[0].rev, rev);
        assert_eq!(h.rooms[0].status(), "ended");
        assert!(h.command("send", 1, "no").is_err());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn queue_waits_for_approval_and_retries_only_on_request() {
        let (tx, rx) = sync_channel(8);
        let mut h = host(crate::codex::new(tx));
        h.rooms[0].thread = "a".into();
        h.rooms[0].turn = "first".into();
        h.event(
            r#"{"id":89,"method":"item/fileChange/requestApproval","params":{"threadId":"a"}}"#,
        )
        .unwrap();
        h.command("queue", 1, "second").unwrap();
        h.command("queue", 1, "third").unwrap();
        assert!(rx.try_recv().is_err());
        h.command("answer", 1, "deny 1").unwrap();
        assert!(rx.try_recv().unwrap().contains("decline"));
        assert!(rx.try_recv().is_err());
        h.event(r#"{"method":"turn/completed","params":{"threadId":"a","turn":{"id":"first","status":"completed"}}}"#).unwrap();
        let msg = rx.try_recv().unwrap();
        assert!(msg.contains("turn/start") && msg.contains("second"));
        h.event(r#"{"id":2,"error":{"message":"busy"}}"#).unwrap();
        assert_eq!(h.rooms[0].status(), "paused");
        assert_eq!(h.rooms[0].queued(), 2);
        assert!(h.command("stop", 0, "").is_err());
        assert!(rx.try_recv().is_err());
        h.command("dequeue", 1, "").unwrap();
        assert!(rx.try_recv().unwrap().contains("second"));
        h.event(r#"{"id":3,"result":{"turn":{"id":"second","status":"inProgress"}}}"#)
            .unwrap();
        h.event(r#"{"method":"turn/completed","params":{"threadId":"a","turn":{"id":"second","status":"interrupted"}}}"#).unwrap();
        assert_eq!(h.rooms[0].queued(), 1);
        assert!(rx.try_recv().is_err());
        h.command("unqueue", 1, "").unwrap();
        assert!(h.command("stop", 0, "").is_ok());
    }

    #[test]
    fn clearing_waiting_work_preserves_a_rejected_send() {
        let (tx, rx) = sync_channel(1);
        let mut h = host(crate::codex::new(tx));
        h.command("queue", 1, "first").unwrap();
        assert!(rx.try_recv().unwrap().contains("thread/start"));
        h.command("queue", 1, "later").unwrap();
        assert!(h.command("unqueue", 1, "oops").is_err());
        assert_eq!(h.rooms[0].queued(), 1);
        h.command("unqueue", 1, "").unwrap();
        assert_eq!(h.rooms[0].queued(), 0);
        h.event(r#"{"id":1,"error":{"message":"unavailable"}}"#)
            .unwrap();
        assert_eq!(h.rooms[0].status(), "paused");
        assert_eq!(h.rooms[0].queued(), 1);
        assert_eq!(h.rooms[0].queue[0], "first");
    }

    #[test]
    fn bound_waiting_work_per_slot() {
        let mut h = host(Demo);
        h.rooms[0].turn = "demo".into();
        for _ in 0..8 {
            h.command("queue", 1, "msg").unwrap();
        }
        assert!(h.command("queue", 1, "ninth").is_err());
        h.command("unqueue", 1, "").unwrap();
        h.command("queue", 1, &"x".repeat(PROMPT)).unwrap();
        assert!(h.command("queue", 1, "extra").is_err());
        h.command("queue", 2, "independent").unwrap();
        assert_eq!(h.rooms[1].entries[0].body, "independent");
        assert_eq!(h.rooms[1].queued(), 0);
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "one shared host for a catalog request"
    )]
    fn bridge_catalog_is_per_slot_and_command_arguments_are_data() {
        let (tx, rx) = sync_channel(2);
        let bridge = crate::bridge::hello(tx, &b"{\"version\":1,\"provider\":\"example\",\"commands\":[{\"name\":\"review\"}],\"models\":[{\"id\":\"large\"}]}\n"[..]).unwrap();
        let shared = Arc::new(Mutex::new(host(bridge)));
        let listing = catalog(&shared, 0).unwrap();
        assert!(listing.contains("skill\treview\t") && listing.contains("model\tlarge\t"));
        let mut h = shared.lock().unwrap();
        assert!(h.command("model", 2, "large").is_err());
        assert!(h.command("skill", 2, "review").is_err());
        h.command("model", 1, "large").unwrap();
        h.command("skill", 1, "review a\"b").unwrap();
        let msg = rx.try_recv().unwrap();
        let v = Value::parse(msg.as_bytes()).unwrap();
        assert_eq!(v.text("command"), "review");
        assert_eq!(v.text("text"), "a\"b");
        assert_eq!(v.text("model"), "large");
        h.command("send", 2, "plain").unwrap();
        let msg = rx.try_recv().unwrap();
        let v = Value::parse(msg.as_bytes()).unwrap();
        assert!(v.get("command").is_none() && v.get("model").is_none());
    }
}
