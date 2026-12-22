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
    reason = "one provider, per-room state and connected views"
)]
struct Host {
    provider: Box<dyn Provider>,
    rooms: Vec<Room>,
    watchers: Vec<(usize, Weak<UnixStream>)>,
    revision: u64,
    stopping: Option<Arc<UnixStream>>,
    offline: Option<String>,
    /// Where rooms write what leaves their windows. Without it they keep
    /// every entry, and each new room says why.
    shelf: Result<shelf::Shelf, String>,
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
        // `/3` is `/2` from a view that reads an item's file itself.
        let files = revision.ends_with("/3");
        let timed = files || revision.ends_with("/2");
        let since = revision
            .trim_end_matches("/2")
            .trim_end_matches("/3")
            .parse()
            .unwrap_or(0);
        let room = self.rooms.get(n).ok_or("no such slot")?;
        let earlier = room.earlier();
        // A reader that is sent the window alone gets one line before it
        // that counts the earlier entries, numbered as the first item.
        let line = u64::from(!files && earlier.is_some());
        let first = room.entries.front().map_or(0, |m| m.id) - line;
        let mut out = format!(
            "{}\t{first}\t{}\t{}\t{}",
            room.rev,
            room.dropped,
            room.question.unwrap_or(0),
            wire::label(self.offline.as_deref().unwrap_or(""))
        );
        if timed {
            out.push_str("\t2\t");
            // A resumed room can belong to a different project from its host.
            if !room.cwd.is_empty() && !room.cwd.chars().any(char::is_control) {
                out.push_str(&room.cwd);
            }
            // A view that reads files itself can ask again with `/3`.
            out.push_str("\tfiles");
            // Such a view reads the earlier entries itself: how much of
            // their file is written, how many of its records were
            // replaced, and where it is.
            if let Some(earlier) = earlier.filter(|_| files) {
                let _ = write!(
                    out,
                    "\t{}\t{}\t{}",
                    earlier.len,
                    room.replaced(),
                    earlier.path
                );
            }
        }
        out.push('\0');
        for r in &self.rooms {
            let _ = write!(
                out,
                "{}\t{}\t{}\t{}\t{}",
                r.status(),
                wire::token(&r.thread),
                if timed {
                    wire::token(&r.model)
                } else {
                    wire::token(r.model())
                },
                wire::label(&r.title),
                wire::label(&r.usage)
            );
            if timed {
                let _ = write!(
                    out,
                    "\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    wire::label(&r.agent),
                    r.rev,
                    r.queued(),
                    wire::token(&r.effort),
                    wire::token(&r.permission),
                    wire::token(&r.sandbox),
                    wire::token(&r.profile),
                    wire::token(r.selected.as_deref().unwrap_or("")),
                    wire::token(r.next_effort.as_deref().unwrap_or("")),
                    wire::token(r.next_permission.as_deref().unwrap_or("")),
                    wire::token(&r.resolved)
                );
            }
            out.push('\0');
        }
        out.push('\0');
        room.emit(&mut out, since, timed, files);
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
        // Opening the browser can need a blank display slot. It must stay
        // cold even when the user opts in to warming new conversations.
        let browsing = op == "ensure" && arg == "browse";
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
            "settings" => {
                if !arg.is_empty() {
                    return Err("settings takes only a slot".into());
                }
                let room = self.rooms.get(slot).ok_or("no such slot")?;
                return Ok(settings::snapshot(self.provider.key(), room));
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
                        r#"{{"slot":{},"state":{},"thread":{},"turn":{},"model":{},"title":{},"agent":{},"usage":{},"request":{},"queued":{},"updated":{},"cwd":{},"effort":{},"permission":{},"sandbox":{},"profile":{},"nextModel":{},"nextEffort":{},"nextPermission":{}}}"#,
                        i + 1,
                        quote(r.status()),
                        quote(wire::token(&r.thread)),
                        quote(wire::token(&r.turn)),
                        quote(&r.model),
                        quote(&wire::label(&r.title)),
                        quote(&r.agent),
                        quote(&wire::label(&r.usage)),
                        r.question.unwrap_or(0),
                        r.queued(),
                        r.entries.back().map_or(0, |m| m.observed),
                        quote(&r.cwd),
                        quote(&r.effort),
                        quote(&r.permission),
                        quote(&r.sandbox),
                        quote(&r.profile),
                        quote(r.selected.as_deref().unwrap_or("")),
                        quote(r.next_effort.as_deref().unwrap_or("")),
                        quote(r.next_permission.as_deref().unwrap_or("")),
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
                if let Some(line) = r.earlier_line() {
                    let _ = write!(out, "\n{line}");
                }
                // This reply is built whole under the host lock, so only
                // the newest text kept in files is read into it.
                let (edge, part) = r.inline();
                for m in r.entries.iter().filter(|m| !m.gone) {
                    let take = match m.id.cmp(&edge) {
                        std::cmp::Ordering::Greater => u64::MAX,
                        std::cmp::Ordering::Equal => part,
                        std::cmp::Ordering::Less => 0,
                    };
                    let _ = write!(out, "\n\n{}  ", m.kind);
                    m.write(&mut out, take);
                }
                return Ok(out);
            }
            "stop" => {
                if arg != "--force"
                    && self
                        .rooms
                        .iter()
                        .any(|r| r.background_hold || r.follow_up.is_some())
                {
                    return Err(
                        "Background work may still be running. Detach instead or use stop --force"
                            .into(),
                    );
                }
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
        let native = self.provider.key() == "touchstone";
        if !native && arg.len() > PROMPT {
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
            if !native && self.rooms.len() >= SLOTS {
                return Err("slot limit reached".into());
            }
            if op == "resume" && self.rooms.iter().any(|r| r.thread == arg) {
                return Err("this thread is already open".into());
            }
            let mut room = Room::default();
            match &mut self.shelf {
                Ok(shelf) => room.earlier = shelf.log(),
                Err(reason) if !reason.is_empty() => room.note("system", reason),
                Err(_) => {}
            }
            self.rooms.push(room);
            self.rooms.len() - 1
        } else {
            slot
        };
        let r = self.rooms.get_mut(index).ok_or("no such slot")?;
        // Use the host's current turn, not the client's last snapshot.
        // Keep the usual pending-request checks ahead of automatic queueing.
        let queue_send = native
            && !r.turn.is_empty()
            && !self
                .provider
                .capabilities()
                .split_whitespace()
                .any(|c| c == "steer");
        let action = match op {
            "new" => {
                if !browsing {
                    self.provider.prepare(index);
                }
                None
            }
            "model" => {
                settings::select(r, arg, self.provider.capabilities())?;
                None
            }
            "send" | "ask" | "skill" if r.pending || r.question.is_some() || r.configuring => {
                return Err("wait for the pending request or answer it first".into());
            }
            "queue" | "send" if op == "queue" || queue_send => {
                if !native
                    && (r.queue.len() >= 8
                        || r.queue.iter().map(String::len).sum::<usize>() + arg.len() > PROMPT)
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
    reason = "one bounded selection and one private reply per request"
)]
mod references;
mod requests;
mod server;
mod settings;
mod shelf;
mod workspace;
use server::client;
/// The caller owns process configuration. The daemon owns the runtime.
pub struct Launch {
    pub cmd: std::process::Command,
    pub external: bool,
    pub identity: u64,
}

pub fn serve<R>(path: &Path, count: usize, register: impl FnOnce(&str) -> R) -> io::Result<()> {
    serve_with(path, count, None, register)
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "one host, one connection worker per admitted view, at most 64"
)]
pub fn serve_with<R>(
    path: &Path,
    count: usize,
    launch: Option<Launch>,
    register: impl FnOnce(&str) -> R,
) -> io::Result<()> {
    let identity = launch.as_ref().map(|l| l.identity);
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
            let mut r = Room::default();
            r.thread = format!("demo-{}", i + 1);
            r.model = "simulator".into();
            r.title = format!(
                "{} · {:02}",
                ["Planner", "Reviewer", "Builder", "Researcher"][i % 4],
                i + 1
            );
            r.note("you", "Report progress while I work in another view.");
            r.turn = "demo".into();
            rooms.push(r);
        }
        Box::new(Demo)
    } else {
        let (codex, process, reader) = match launch {
            Some(spec) => transport::launch_in(spec.cmd, spec.external)?,
            None => transport::launch()?,
        };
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
        shelf: shelf::Shelf::beside(path),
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
                // Nothing remains to answer a call that was still waiting.
                r.abandon();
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
    let _registration = if count == 0 {
        Some(register(shared.lock().unwrap().provider.key()))
    } else {
        None
    };
    // The daemon may keep serving other projects after this listener exits.
    // Close existing client sockets here instead of relying on process exit.
    let mut clients: Vec<Weak<UnixStream>> = Vec::new();
    for connection in listener.incoming() {
        let Ok(s) = connection else {
            // A transient descriptor shortage must not stop running jobs.
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        if shared.lock().unwrap().stopping.is_some() {
            break;
        }
        clients.retain(|c| c.strong_count() != 0);
        if clients.len() >= 64 {
            continue;
        }
        let (state, endpoint) = (shared.clone(), path.to_owned());
        let Ok(writer) = s.try_clone() else { continue };
        let writer = Arc::new(writer);
        clients.push(Arc::downgrade(&writer));
        let _ = thread::Builder::new().spawn(move || {
            let _ = client(s, writer, state, &endpoint, identity);
        });
    }
    drop(listener);
    let stopping = {
        let mut host = shared.lock().unwrap();
        host.provider.shutdown();
        // The earlier entries go with the host. A view that is still
        // reading them is told so by its next read.
        for room in &mut host.rooms {
            room.earlier = None;
        }
        host.shelf = Err(String::new());
        host.stopping.clone()
    };
    for client in clients.into_iter().filter_map(|c| c.upgrade()) {
        if stopping
            .as_ref()
            .is_none_or(|writer| !Arc::ptr_eq(writer, &client))
        {
            let _ = client.shutdown(std::net::Shutdown::Both);
        }
    }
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
            shelf: Err(String::new()),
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
    fn busy_touchstone_send_waits_in_order_without_steering() {
        let (tx, rx) = sync_channel(8);
        let hello = br#"{"version":1,"provider":"touchstone","capabilities":["send","resume","references","models"]}
"#;
        let mut h = host(crate::bridge::hello(tx, &hello[..]).unwrap());
        h.command("send", 1, "first").unwrap();
        assert!(rx.try_recv().unwrap().contains("first"));
        h.rooms[0].question = Some(42);
        assert!(h.command("send", 1, "wait").is_err());
        assert_eq!(h.rooms[0].queued(), 0);
        h.rooms[0].question = None;
        h.command("send", 1, "second").unwrap();
        h.command("queue", 1, "third").unwrap();
        assert_eq!(h.rooms[0].queued(), 2);
        for text in ["second", "third"] {
            assert!(rx.try_recv().is_err());
            h.event(&format!(
                r#"{{"event":"done","run":"{}"}}"#,
                h.rooms[0].turn
            ))
            .unwrap();
            let next = rx.try_recv().unwrap();
            assert!(next.contains(r#""op":"send""#) && next.contains(text));
        }
        assert_eq!(h.rooms[0].queued(), 0);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn touchstone_with_steer_keeps_immediate_sends() {
        let (tx, rx) = sync_channel(2);
        let hello = br#"{"version":1,"provider":"touchstone","capabilities":["send","steer"]}
"#;
        let mut h = host(crate::bridge::hello(tx, &hello[..]).unwrap());
        h.command("send", 1, "first").unwrap();
        rx.try_recv().unwrap();
        h.command("send", 1, "change").unwrap();
        assert!(rx.try_recv().unwrap().contains(r#""op":"steer""#));
        assert_eq!(h.rooms[0].queued(), 0);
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
        let listing = requests::catalog(&shared, 0).unwrap();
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
